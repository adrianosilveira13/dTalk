use super::*;
use crate::{Choices, Help};

impl Engine<'_> {
    pub(super) fn history(&self) {
        let messages = self
            .m
            .feeds
            .get(&self.focus)
            .map(Feed::messages)
            .unwrap_or_default();
        self.app.emit(Server::History {
            room: self.focus,
            messages,
        });
    }
    pub(super) fn visible_live(&self, room: Id) -> Option<Broadcast> {
        let local = std::iter::once(&self.presence);
        local
            .chain(self.peers.values().filter_map(|p| p.presence.as_ref()))
            .filter(|p| p.room == room)
            .filter_map(|p| p.live.as_ref())
            .min_by_key(|l| (l.user, l.stream))
            .cloned()
    }
    pub(super) fn state(&mut self) {
        self.resolve_live();
        self.sync_audio();
        self.replan();
        let c = &self.m.directory.charter;
        let guilds = vec![Guild {
            id: 1,
            name: c.name.clone(),
            icon: c.icon,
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
                live: self.visible_live(r.id),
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
        let sampled_at = Instant::now();
        self.collect_counters();
        self.meter.gauges.video = self.video_context();
        let mut links: Vec<_> = self
            .peers
            .iter()
            .map(|(k, p)| crate::LinkInfo {
                id: self.peer_id(*k),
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
        let stream = self
            .visible_live(self.presence.room)
            .map(|live| (live.user, live.stream));
        let watching = stream
            .filter(|(user, _)| self.presence.watching && *user != self.me())
            .map(|(user, stream)| (self.presence.room, user, stream));
        self.app
            .decoded
            .watch(watching, self.meter.recording.is_some(), sampled_at);
        let pressure = self.source_pressure(sampled_at);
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
    /// Concurrent starts (including a partition healing) converge without a host.
    fn resolve_live(&mut self) {
        let Some(ours) = self.presence.live.as_ref() else {
            return;
        };
        if self
            .visible_live(self.presence.room)
            .is_some_and(|l| l.user != self.me())
        {
            self.app.emit(Server::OffAir {
                stream: ours.stream,
                message: "Outra transmissão começou ao mesmo tempo e ficou com o canal.".into(),
            });
            self.presence.live = None;
            for key in self.peers.keys().copied().collect::<Vec<_>>() {
                self.send_presence(key);
            }
        }
    }
    pub(super) fn changed(&mut self) {
        let Choices { help, mbps, .. } = self.info.choices;
        let can_help = crate::distribution::Budget::accepting(self.info.choices, self.contributed);
        self.presence.help = if can_help { help } else { Help::Never };
        self.presence.mbps = if self.presence.help == Help::Never {
            0
        } else {
            mbps
        };
        for key in self.peers.keys().copied().collect::<Vec<_>>() {
            self.send_presence(key);
        }
        self.state();
    }
    pub(super) fn send_presence(&mut self, key: PublicKey) {
        self.send(
            key,
            Op::Presence {
                state: self.presence.for_peer(&self.peers[&key].permit),
            },
        );
    }
    pub(super) fn sync(&mut self, key: PublicKey) {
        let to = &self.peers[&key].permit;
        let catalog = self.m.directory.export(to);
        self.send(key, Op::Directory { catalog });
        self.send_presence(key);
        self.inventory(key);
    }
    pub(super) fn receive(&mut self, from: PublicKey, op: Op) -> Result<()> {
        match op {
            Op::Ping { nonce } => self.send(
                from,
                Op::Pong {
                    nonce,
                    clock: now(),
                },
            ),
            Op::Pong { nonce, clock } => {
                let p = self.peers.get_mut(&from).unwrap();
                if let Some((echo, sent)) = p.ping
                    && echo == nonce
                {
                    let ms = sent.elapsed().as_millis().min(60000) as u32;
                    p.ping = None;
                    p.rtt = Some(ms);
                    p.offset = (clock as i128 + ms as i128 / 2 - now() as i128)
                        .clamp(-86_400_000, 86_400_000) as i64;
                    self.meter.rtt(ms);
                }
            }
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
            Op::Direct { note } => {
                let _ = self.direct(from, &note, false);
            }
            Op::Find { target } => self.advertise(from, target),
            Op::Peers { cards } => self.learn(from, cards)?,
            Op::Have {
                room,
                generation,
                fingerprints,
            } => self.have(from, room, generation, fingerprints)?,
            Op::History {
                room,
                events,
                fresh,
            } => self.events(from, room, events, fresh)?,
            Op::Typing { room } => {
                if room == self.focus && self.peers[&from].permit.allows(room) {
                    self.app.emit(Server::Typing {
                        id: self.peer_id(from),
                    });
                }
            }
            Op::Directory { catalog } => self.catalog(catalog)?,
            Op::Presence { state } => {
                let p = self.peers.get_mut(&from).unwrap();
                if state
                    .validate(&p.permit, &self.m.me, &self.m.directory)
                    .is_ok()
                    && p.presence.as_ref() != Some(&state)
                {
                    if self.info.owner && self.m.aliases.get(&from) != Some(&state.profile.name) {
                        self.m.aliases.insert(from, state.profile.name.clone());
                        self.dirty = true;
                    }
                    p.presence = Some(state);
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
        self.info.name = new.charter.name.clone();
        self.m.install(new);
        self.dirty = true;
        self.directory_changed();
        Ok(())
    }

    pub(super) fn directory_changed(&mut self) {
        let d = &self.m.directory;
        if !d.charter.permits(&self.m.me) {
            self.app.error("O proprietário revogou seu acesso.");
            self.app.emit(Server::Denied {
                message: "O proprietário revogou seu acesso.".into(),
            });
            self.ended = true;
        }
        self.retry
            .retain(|key, _| self.m.contacts.items.contains_key(key));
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
                    self.presence.watching = true;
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
                self.presence.watching = false;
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
                let previous = self.visible_live(room);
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
                        message: "Já existe uma transmissão ou o formato é inválido.".into(),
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
                let Some(live) = self
                    .visible_live(self.presence.room)
                    .filter(|l| l.stream == stream)
                else {
                    return Ok(());
                };
                if live.user == self.me() {
                    self.presence.live = None;
                } else if self.info.owner
                    && let Some(k) = self.key_for(live.user)
                {
                    self.send(k, Op::Cut { stream });
                }
            }
            Client::NoAudio { stream } => {
                if let Some(l) = &mut self.presence.live
                    && l.stream == stream
                {
                    l.audio = false;
                }
            }
            Client::Watch { enabled } => {
                self.presence.watching = enabled && self.presence.room != 0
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
