use super::*;

impl Engine<'_> {
    pub(super) fn history(&self) {
        let messages = self
            .m
            .feeds
            .get(&self.focus)
            .map(|feed| feed.visible_messages(&self.m.trust))
            .unwrap_or_default();
        self.app.emit(Server::History {
            room: self.focus,
            messages,
        });
    }
    pub(super) fn screens(&self, room: Id) -> impl Iterator<Item = &Broadcast> {
        std::iter::once(&self.presence)
            .chain(self.peers.values().filter_map(|p| p.presence.as_ref()))
            .filter(move |p| p.room == room && room != 0)
            .filter_map(|p| p.live.as_ref())
    }

    pub(super) fn selected(&self) -> Option<&Broadcast> {
        let screen = self.presence.screen?;
        self.screens(self.presence.room)
            .find(|b| b.screen() == screen)
    }

    pub(super) fn default_screen(&self, except: Option<Id>) -> Option<&Broadcast> {
        self.screens(self.presence.room)
            .filter(|b| Some(b.user) != except)
            .min_by_key(|b| (b.user, b.stream))
    }

    pub(super) fn watches(&self, peer: &Peer, screen: Screen) -> bool {
        let Some(state) = &peer.presence else {
            return false;
        };
        if !state.watching || state.room == 0 || state.room != self.presence.room {
            return false;
        }
        if peer.selective {
            state.screen == Some(screen)
        } else {
            // Earlier clients can watch only the deterministic first screen.
            state.live.is_none()
                && self
                    .default_screen(None)
                    .is_some_and(|b| b.screen() == screen)
        }
    }

    fn select(&mut self, screen: Option<Screen>) {
        self.presence.screen = screen;
        self.presence.watching = screen.is_some();
    }

    pub(super) fn state(&mut self) {
        self.update_state(false);
    }

    pub(super) fn changed(&mut self) {
        self.update_state(true);
    }

    fn update_state(&mut self, mut announce: bool) {
        // A publisher may replace its encoder without ending the broadcast.
        // A real stop, departure or room change clears the subscription.
        if let Some(current) = self.presence.screen {
            let next = self
                .screens(self.presence.room)
                .find(|b| b.user == current.user)
                .map(Broadcast::screen);
            if next != Some(current) {
                self.select(next);
                announce = true;
            }
        }
        if self.refresh_offer() || announce {
            self.announce_presence();
        }
        self.sync_audio();
        self.replan();
        let c = &self.m.directory.charter;
        let guilds = vec![Guild {
            id: 1,
            name: c.name.clone(),
            icon: c.icon,
            photo: self.info.photo.clone(),
        }];
        let mut online: Vec<Person> = vec![self.presence.person(&self.m.me)];
        online.extend(
            self.peers
                .values()
                .filter_map(|p| p.presence.as_ref().map(|s| s.person(&p.permit))),
        );
        online.sort_by_key(|p| p.id);
        let contacts = online
            .iter()
            .filter(|p| p.id != self.me())
            .map(|p| (p.id, p.profile.clone()))
            .collect();
        let rooms = self
            .m
            .directory
            .channels
            .iter()
            .map(|r| Room {
                id: r.id,
                guild: 1,
                name: r.name.clone(),
                kind: r.kind,
                icon: r.icon,
                broadcasts: self.screens(r.id).cloned().collect(),
                watching: (r.id == self.presence.room)
                    .then_some(self.presence.screen)
                    .flatten(),
                members: online.iter().filter(|p| p.room == r.id).cloned().collect(),
            })
            .collect();
        let room = self.presence.room;
        let leader = online
            .iter()
            .filter(|p| p.room == room || room == 0)
            .map(|p| p.id)
            .min()
            .unwrap_or(self.me());
        if leader != self.coordinator {
            self.coordinator = leader;
        }
        self.app.emit(Server::State {
            room,
            focus: self.focus,
            rooms,
            guilds,
            online,
            contacts,
        });
        self.refresh();
    }

    pub(super) fn refresh(&mut self) {
        self.hub_sync();
        let sampled_at = Instant::now();
        self.collect_counters();
        self.meter.gauges.video = self.video_context();
        let mut links: Vec<_> = self
            .peers
            .iter()
            .map(|(k, p)| crate::LinkInfo {
                id: self.peer_id(*k),
                feedback: p.feedback,
                attachments: p.attachments.offered,
                groups: p.groups,
                group_delivery: p.delivery.is_some(),
                video: self.video_edge(k),
                path: match p.relay {
                    Some(true) => crate::PathKind::Relay,
                    Some(false) => crate::PathKind::Direct,
                    None => crate::PathKind::Pending,
                },
                rtt_ms: p.rtt,
                in_voice: self.presence.room != 0
                    && p.presence
                        .as_ref()
                        .is_some_and(|s| s.room == self.presence.room),
            })
            .collect();
        links.sort_unstable_by_key(|l| (!l.in_voice, l.id));
        let check = self.link_check();
        let watching = self
            .selected()
            .map(|b| (self.presence.room, b.user, b.stream));
        let stream = self
            .presence
            .live
            .as_ref()
            .or_else(|| self.selected())
            .map(|b| (b.user, b.stream));
        self.app
            .decoded
            .watch(watching, self.meter.recording.is_some(), sampled_at);
        let pressure = self.source_pressure(sampled_at);
        let roster = self.roster();
        let security = self.security_view();
        let library = self.board.visible_library(&self.m);
        let grants = self
            .m
            .contacts
            .items
            .iter()
            .filter(|(k, c)| {
                !self.m.trust.paused(**k) && self.m.directory.charter.permits(&c.permit)
            })
            .map(|(&k, c)| (k, c.permit.scope))
            .chain(std::iter::once((self.m.me.device, self.m.me.scope)))
            .collect::<BTreeMap<_, _>>();
        let logs = self
            .groups
            .iter()
            .filter_map(|(&id, thread)| {
                let log = thread.log.as_ref()?;
                self.valid_group(&thread.group).then(|| (id, log.clone()))
            })
            .collect::<HashMap<_, _>>();
        let g = &mut self.meter.gauges;
        g.peers = links.len() as u32;
        g.direct = links
            .iter()
            .filter(|l| l.path == crate::PathKind::Direct)
            .count() as u32;
        g.relay = links
            .iter()
            .filter(|l| l.path == crate::PathKind::Relay)
            .count() as u32;
        g.voice =
            links.iter().filter(|l| l.in_voice).count() as u32 + u32::from(self.presence.room != 0);
        let mut view = self.app.view.lock().unwrap_or_else(|e| e.into_inner());
        view.ready = true;
        if view.group_grants.as_ref() != &grants {
            view.group_grants = Arc::new(grants);
        }
        if view.group_logs.len() != logs.len()
            || logs
                .iter()
                .any(|(id, log)| view.group_logs.get(id).is_none_or(|l| !Arc::ptr_eq(l, log)))
        {
            view.group_logs = Arc::new(logs);
        }
        if view.security.as_ref() != &security {
            view.security = Arc::new(security);
        }
        view.soundboard = library;
        view.sound_status = self.board.status.clone();
        view.sound_sources = self.board.sources.clone();
        view.download_sounds = self.board.downloads;
        view.share_cached_sounds = self.board.sharing;
        view.download_photos = self.photos.downloads;
        view.share_cached_photos = self.photos.sharing;
        view.gallery = self.wall.view.clone();
        view.check = check;
        view.info = self.info.clone();
        if view.card.as_deref() != Some(&self.card) {
            view.card = Some(Arc::new(self.card.clone()));
        }
        view.coordinator = self.coordinator;
        view.rtt_ms = links.iter().filter_map(|l| l.rtt_ms).max();
        if view.links.as_ref() != links.as_slice() {
            view.links = links.into();
        }
        if view.roster.as_ref() != roster.as_slice() {
            view.roster = roster.into();
        }
        view.online = g.peers + 1;
        view.contacts = self.m.contacts.items.len() as u32;
        if self.info.owner {
            view.members = self
                .m
                .contacts
                .items
                .iter()
                .map(|(&key, contact)| crate::Member {
                    device: key,
                    id: short_id(self.info.server, key),
                    scope: contact.permit.scope,
                    online: self.peers.contains_key(&key),
                    name: self.m.aliases.get(&key).cloned(),
                })
                .collect();
        }
        view.contributed = self.contributed;
        view.gauges = *g;
        view.video_pressure = pressure;
        view.video_upload_kbps = self.upload.update(sampled_at, stream, &self.meter.totals);
        view.totals = self.meter.totals;
        view.current_recording = self.meter.recording.as_ref().map(|r| r.run.clone());
        view.tickets = self.m.tickets.list();
        view.sampled_at = sampled_at;
        view.uptime_secs = sampled_at.saturating_duration_since(self.started).as_secs();
        view.saving = self.dirty || self.backup.pending();
    }
    pub(super) fn announce_presence(&mut self) {
        for key in self.peers.keys().copied().collect::<Vec<_>>() {
            self.send_presence(key);
        }
    }
    pub(super) fn send_presence(&mut self, key: PublicKey) {
        let peer = &self.peers[&key];
        self.send(
            key,
            Op::Presence {
                state: self
                    .presence
                    .for_peer(&peer.permit, peer.selective, peer.presence.as_ref()),
            },
        );
    }
    fn send_server_image(&mut self, to: PublicKey) {
        if self.peers[&to].server_images
            && let Some(proof) = &self.m.server_image
        {
            self.send(
                to,
                Op::ServerImage {
                    proof: proof.clone(),
                },
            );
        }
    }

    fn receive_server_image(
        &mut self,
        from: PublicKey,
        proof: Arc<crate::identity::Signed>,
    ) -> Result<()> {
        ensure!(self.peers[&from].server_images, "Unexpected server image");
        if self.info.owner || self.m.server_image.is_some() {
            return Ok(());
        }
        // Directory messages precede their image on each ordered link. An
        // older image can still arrive via a peer with a stale directory.
        let Ok(photo) = self.m.directory.read_image(&proof) else {
            return Ok(());
        };
        self.info.photo = Some(photo);
        self.m.server_image = Some(proof);
        self.dirty = true;
        for key in self
            .peers
            .keys()
            .copied()
            .filter(|key| *key != from && *key != self.info.server)
            .collect::<Vec<_>>()
        {
            self.send_server_image(key);
        }
        self.state();
        Ok(())
    }

    pub(super) fn sync(&mut self, key: PublicKey) {
        let to = &self.peers[&key].permit;
        let catalog = self.m.directory.export(to);
        self.send(key, Op::Directory { catalog });
        self.send_server_image(key);
        self.send_presence(key);
        self.inventory(key);
    }
    pub(super) fn receive(&mut self, from: PublicKey, op: Op) -> Result<()> {
        match op {
            Op::Ping { nonce } => {
                self.send(
                    from,
                    Op::Pong {
                        nonce,
                        clock: now(),
                    },
                );
                if nonce == crate::wire::SOUND_OFFER {
                    self.offer_sound_cache(from);
                }
                if nonce == crate::wire::SOUND_CACHE_OFFER {
                    self.negotiate_sound_cache(from);
                }
                if nonce == crate::wire::SOUND_RELAY_OFFER {
                    self.negotiate_sound_relay(from);
                }
                if nonce == crate::wire::SERVER_IMAGE_OFFER && !self.peers[&from].server_images {
                    self.peers.get_mut(&from).unwrap().server_images = true;
                    self.send_server_image(from);
                }
                if nonce == crate::wire::PHOTO_OFFER {
                    self.negotiate_photos(from);
                }
                if nonce == crate::wire::GROUP_OFFER {
                    self.peers.get_mut(&from).unwrap().groups = true;
                }
                if nonce == crate::wire::GROUP_DELIVERY && self.peers[&from].groups {
                    self.peers
                        .get_mut(&from)
                        .unwrap()
                        .delivery
                        .get_or_insert_default();
                }
                if nonce == crate::wire::FEEDBACK_OFFER && !self.peers[&from].feedback {
                    self.peers.get_mut(&from).unwrap().feedback = true;
                    self.feedback_inventory(from);
                }
                if nonce == crate::wire::PACKAGE_OFFER
                    && self.peers[&from].hub.sent
                    && !self.peers[&from].hub.packages
                {
                    self.peers.get_mut(&from).unwrap().hub.packages = true;
                    self.hub_sync();
                }
                if nonce == crate::wire::HUB_OFFER
                    && self.peers[&from].hub.sent
                    && !self.peers[&from].hub.offered
                {
                    let link = &mut self.peers.get_mut(&from).unwrap().hub;
                    link.offered = true;
                    link.refill();
                    self.hub_sync();
                }
                if nonce == crate::wire::ATTACHMENT_OFFER {
                    let link = &mut self.peers.get_mut(&from).unwrap().attachments;
                    if !link.offered {
                        link.offered = true;
                        link.refill();
                    }
                }
                if nonce == crate::wire::WALL_OFFER {
                    self.peers.get_mut(&from).unwrap().wall.offered = true;
                }
                if nonce == crate::wire::PHOTO_CACHE_OFFER {
                    self.negotiate_photo_cache(from);
                }
                if nonce == crate::wire::ROSTER_OFFER && self.peers[&from].roster.is_none() {
                    self.peers.get_mut(&from).unwrap().roster = Some(Vec::new());
                    self.send(from, Op::Away { away: self.away });
                    self.send_roster(from);
                }
                if nonce == crate::wire::SCREEN_OFFER && !self.peers[&from].selective {
                    self.peers.get_mut(&from).unwrap().selective = true;
                    self.send_presence(from);
                    self.state();
                }
            }
            Op::Pong { nonce, clock } => {
                let p = self.peers.get_mut(&from).unwrap();
                if let Some((echo, sent)) = p.ping
                    && echo == nonce
                {
                    let ms = sent.elapsed().as_millis().min(60000) as u32;
                    p.ping = None;
                    p.rtt = Some(ms);
                    p.delay.sample(ms);
                    p.offset = (clock as i128 + ms as i128 / 2 - now() as i128)
                        .clamp(-86_400_000, 86_400_000) as i64;
                    self.meter.rtt(ms);
                }
            }
            Op::Away { away } => {
                let peer = self.peers.get_mut(&from).unwrap();
                ensure!(peer.roster.is_some(), "Missing presence offer");
                if peer.away != away {
                    peer.away = away;
                    self.refresh();
                }
            }
            Op::SoundUpdate { update } => self.board_update(from, update)?,
            Op::SoundCached {
                author,
                update,
                available,
            } => self.sound_cached(from, author, update, available)?,
            Op::SoundShared {
                proof,
                update,
                available,
            } => self.sound_shared(from, proof, update, available)?,
            Op::SoundMiss { request } => self.sound_miss(from, request)?,
            Op::SoundCancel { request } => self.sound_cancel(from, request)?,
            Op::SoundCacheGet {
                author,
                slot,
                revision,
                request,
            } => self.sound_cache_get(
                from,
                crate::soundboard::Id {
                    author,
                    slot,
                    revision,
                },
                request,
            )?,
            Op::SoundPlay {
                room,
                author,
                slot,
                revision,
            } => self.sound_action(
                from,
                room,
                crate::soundboard::Id {
                    author,
                    slot,
                    revision,
                },
                crate::soundboard::EffectAction::Play,
            )?,
            Op::SoundPause {
                room,
                author,
                slot,
                revision,
                paused,
            } => self.sound_action(
                from,
                room,
                crate::soundboard::Id {
                    author,
                    slot,
                    revision,
                },
                if paused {
                    crate::soundboard::EffectAction::Pause
                } else {
                    crate::soundboard::EffectAction::Resume
                },
            )?,
            Op::SoundEdit {
                slot,
                revision,
                labels,
            } => self.board_edit(from, slot, revision, labels)?,
            Op::SoundGet {
                slot,
                revision,
                request,
            } => self.sound_get(from, slot, revision, request)?,
            Op::SoundChunk {
                request,
                offset,
                data,
            } => self.sound_chunk(from, request, offset, &data)?,
            Op::PhotoUpdate { update } => self.receive_photo_update(from, update)?,
            Op::Hub { frame } => self.hub_frame(from, frame)?,
            Op::Attachment { frame } => self.receive_attachment(from, frame)?,
            Op::Wall { frame } => self.receive_wall(from, frame)?,
            Op::PhotoGet { version } => self.serve_photo(from, version)?,
            Op::PhotoData { version, png } => self.receive_photo(from, version, &png)?,
            Op::PhotoCached {
                author,
                update,
                available,
            } => self.receive_cached_update(from, author, update, available)?,
            Op::PhotoCacheGet { author, version } => {
                self.serve_cached_photo(from, author, version)?
            }
            Op::PhotoCacheData {
                author,
                version,
                png,
            } => self.receive_cached_photo(from, author, version, &png)?,
            Op::Roster { members } => self.receive_roster(from, members)?,
            Op::Plan { assignment } => self.assignment(from, assignment)?,
            Op::Fallback { stream, epoch } => self.fallback(from, stream, epoch),
            Op::Cut { stream } => {
                ensure!(from == self.info.server, "Only the owner can end a stream");
                if self
                    .presence
                    .live
                    .as_ref()
                    .is_some_and(|l| l.stream == stream)
                {
                    self.presence.live = None;
                    self.app.emit(Server::OffAir {
                        stream,
                        message: "O proprietário encerrou a transmissão.".into(),
                    });
                    self.changed();
                }
            }
            Op::GroupSync { members, frame } => {
                // A group may have been blocked or cleared while in flight.
                let _ = self.receive_mail(from, members, frame);
            }
            Op::Group { members, note } => {
                let _ = self.group_received(from, members, note);
            }
            Op::Direct { note } => {
                let _ = self.direct(from, note, false);
            }
            Op::Find { target } => self.advertise(from, target),
            Op::Peers { cards } => self.learn(from, cards)?,
            Op::Feedback { room, frame } => self.receive_feedback(from, room, frame)?,
            Op::Have {
                room,
                generation,
                fingerprints,
            } => self.have(from, room, generation, fingerprints, false)?,
            Op::History {
                room,
                events,
                fresh,
            } => self.events(from, room, events, fresh, false)?,
            Op::Typing { room } => {
                if room == self.focus && self.peers[&from].permit.allows(room) {
                    self.app.emit(Server::Typing {
                        id: self.peer_id(from),
                    });
                }
            }
            Op::Directory { catalog } => self.catalog(catalog)?,
            Op::ServerImage { proof } => self.receive_server_image(from, proof)?,
            Op::Presence { state } => {
                let p = self.peers.get_mut(&from).unwrap();
                if state.watching && p.selective != state.screen.is_some() {
                    return Ok(());
                }
                if state
                    .validate(&p.permit, &self.m.me, &self.m.directory)
                    .is_ok()
                    && p.presence.as_ref() != Some(&state)
                {
                    self.dirty |= self
                        .m
                        .remember_profile(from, p.permit.scope, &state.profile);
                    if self.info.owner && self.m.aliases.get(&from) != Some(&state.profile.name) {
                        self.m.aliases.insert(from, state.profile.name.clone());
                        self.dirty = true;
                    }
                    let update_legacy = !p.selective
                        && self.presence.live.is_some()
                        && p.presence.as_ref().is_some_and(|old| old.live.is_none())
                            != state.live.is_none();
                    p.presence = Some(state);
                    if update_legacy {
                        self.send_presence(from);
                    }
                    self.state();
                }
            }
            _ => bail!("Unexpected control message"),
        }
        Ok(())
    }

    pub(super) fn catalog(&mut self, catalog: Catalog) -> Result<()> {
        if self.info.owner {
            return Ok(());
        }
        let old = &self.m.directory;
        let Ok(new) = Directory::import(catalog, &self.m.me, self.info.policy, Some(old)) else {
            return Ok(());
        };
        if new.charter.revision == old.charter.revision && new.channels.len() <= old.channels.len()
        {
            return Ok(());
        }
        let access_removed = new.charter.banned != old.charter.banned
            || old
                .charter
                .channels
                .iter()
                .any(|c| !new.charter.channels.iter().any(|next| c.id == next.id));
        if new.charter.revision != old.charter.revision {
            self.m.server_image = None;
            self.info.photo = None;
        }
        self.info.name = new.charter.name.clone();
        self.info.icon = new.charter.icon;
        self.m.install(new);
        self.dirty = true;
        self.directory_changed();
        if access_removed && let Err(error) = self.save() {
            // Never continue exchanging content with a stale durable policy.
            // The normal shutdown path will attempt one last checkpoint.
            self.ended = true;
            self.app
                .error("O acesso mudou e a gravação falhou. A conexão foi encerrada.");
            return Err(error);
        }
        Ok(())
    }

    pub(super) fn directory_changed(&mut self) {
        self.prune_photos();
        let d = &self.m.directory;
        if !d.charter.permits(&self.m.me) {
            for peer in self.peers.values() {
                peer.pipe.cut_off();
            }
            self.peers.clear();
            self.pending.clear();
            self.distribution = Default::default();
            self.app.error("O proprietário revogou seu acesso.");
            self.app.emit(Server::Denied {
                message: "O proprietário revogou seu acesso.".into(),
            });
            self.ended = true;
        }
        self.retry
            .retain(|key, _| self.m.contacts.items.contains_key(key));
        self.protection_failures
            .retain(|key| self.m.contacts.items.contains_key(key));
        let removed: Vec<_> = self
            .peers
            .iter()
            .filter_map(|(k, p)| (!d.charter.permits(&p.permit)).then_some(*k))
            .collect();
        if d.channel(self.focus).is_none() {
            self.focus = d.channels.first().map_or(0, |r| r.id);
        }
        if self.presence.room != 0
            && !d
                .channel(self.presence.room)
                .is_some_and(|c| c.kind == Kind::Voice)
        {
            self.presence = Presence::idle(self.info.profile.clone());
        }
        for k in removed {
            if let Some(p) = self.peers.remove(&k) {
                self.file_disconnected(k);
                self.disband(k);
                self.retire(p.pipe, &p.permit);
            }
        }
        if self.ended {
            return;
        }
        for key in self.peers.keys().copied().collect::<Vec<_>>() {
            self.sync(key);
        }
        self.state();
        self.history();
    }

    fn stop_screen(&mut self, screen: Screen) {
        if !self
            .screens(self.presence.room)
            .any(|b| b.screen() == screen)
        {
            return;
        }
        if screen.user == self.me() {
            self.presence.live = None;
        } else if self.info.owner
            && let Some(k) = self.key_for(screen.user)
        {
            self.send(
                k,
                Op::Cut {
                    stream: screen.stream,
                },
            );
        }
    }

    pub(super) fn client(&mut self, packet: Packet<Client>) -> Result<()> {
        if let Packet::Video(video) = packet {
            return self.publish(video);
        }
        if let Packet::Audio(audio) = packet {
            return self.speak(audio);
        }
        let Packet::Control(cmd) = packet else {
            return Ok(());
        };
        match cmd {
            Client::Ping { time } => {
                let slowest = self.peers.values().filter_map(|p| p.rtt).max().unwrap_or(0);
                self.app.emit(Server::Pong {
                    time: time.saturating_sub(slowest as u64),
                });
                return Ok(());
            }
            Client::PinMessage { room, id, pinned } => {
                return self.write_feedback(room, id, crate::history::Feedback::Pin(pinned));
            }
            Client::ChannelChat { room, action } => return self.write_in(room, action),
            Client::Direct { peer, action } => return self.whisper(peer, action),
            Client::Say { text } => return self.write_chat(room_model::DirectAction::Say { text }),
            Client::Edit { id, text } => {
                return self.write_chat(room_model::DirectAction::Edit { id, text });
            }
            Client::Remove { id } => {
                return self.write_chat(room_model::DirectAction::Remove { id });
            }
            Client::React { id, icon } => {
                return self.write_chat(room_model::DirectAction::React { id, icon });
            }
            Client::Typing => return self.write_chat(room_model::DirectAction::Typing),
            Client::Browse { room } => {
                ensure!(
                    self.m.me.allows(room) && self.m.directory.channel(room).is_some(),
                    "Canal indisponível."
                );
                self.focus = room;
                self.state();
                self.history();
                return Ok(());
            }
            Client::Join { room } => {
                let r = self
                    .m
                    .directory
                    .channel(room)
                    .context("Canal indisponível.")?;
                if r.kind == Kind::Voice && self.presence.room != room {
                    self.presence.room = room;
                    self.presence.mic = false;
                    self.presence.live = None;
                    self.select(None);
                }
                self.focus = room;
                self.changed();
                self.history();
                return Ok(());
            }
            Client::LeaveVoice => {
                self.presence.room = 0;
                self.presence.mic = false;
                self.presence.live = None;
                self.select(None);
            }
            Client::Status { room, mic, deaf } => {
                if room != self.presence.room {
                    return Ok(());
                }
                self.presence.mic = room != 0 && mic && !deaf;
                self.presence.deaf = deaf;
            }
            Client::Start {
                room,
                replace,
                quality,
                audio,
                demo,
                stream,
            } => {
                let previous = self.presence.live.clone();
                let allowed = match (replace, previous.as_ref()) {
                    (None, None) => true,
                    (Some(old), Some(l)) => l.user == self.me() && l.stream == old && stream != old,
                    _ => false,
                };
                if !allowed
                    || room == 0
                    || room != self.presence.room
                    || !quality.valid()
                    || stream == 0
                {
                    self.app.emit(Server::OffAir {
                        stream,
                        message: "Sua transmissão mudou ou o formato é inválido.".into(),
                    });
                    return Ok(());
                }
                self.presence.live = Some(Broadcast {
                    user: self.me(),
                    quality,
                    audio,
                    demo,
                    since: previous.map_or_else(now, |l| l.since),
                    stream,
                });
            }
            Client::Stop { stream } => {
                // The legacy command addresses our own capture first. Never
                // moderate a different user on an ambiguous stream number.
                let screen = self
                    .presence
                    .live
                    .as_ref()
                    .filter(|b| b.stream == stream)
                    .map(Broadcast::screen)
                    .or_else(|| {
                        let mut matching = self
                            .screens(self.presence.room)
                            .filter(|b| b.stream == stream);
                        let target = matching.next()?.screen();
                        matching.next().is_none().then_some(target)
                    });
                if let Some(target) = screen {
                    self.stop_screen(target)
                }
            }
            Client::StopScreen { screen } => self.stop_screen(screen),
            Client::NoAudio { stream } => {
                if let Some(l) = &mut self.presence.live
                    && l.stream == stream
                {
                    l.audio = false;
                }
            }
            Client::Watch { enabled } => {
                let screen = if enabled {
                    let mut feeds = self
                        .screens(self.presence.room)
                        .filter(|b| b.user != self.me());
                    let Some(b) = feeds.next() else { return Ok(()) };
                    if feeds.next().is_some() {
                        return Ok(());
                    }
                    Some(b.screen())
                } else {
                    None
                };
                self.select(screen);
            }
            Client::SelectScreen { room, screen } => {
                if room == 0
                    || room != self.presence.room
                    || screen.is_some_and(|wanted| {
                        wanted.user == self.me()
                            || !self.screens(room).any(|b| b.screen() == wanted)
                    })
                {
                    return Ok(());
                }
                self.select(screen);
            }
            Client::UpdateProfile { profile } => {
                crate::access::check_profile(&profile)?;
                self.info.profile = profile.clone();
                self.presence.profile = profile;
                self.dirty = true;
            }
            admin => return self.manage(admin),
        }
        self.changed();
        Ok(())
    }
}
