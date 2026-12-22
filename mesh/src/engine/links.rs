use super::*;
use crate::Policy;

impl Peer {
    /// Delay optional file chunks when the writer or this route is backed up.
    pub(super) fn bulk_ready(&self) -> bool {
        !self.bad
            && self.pipe.bulk_ready()
            && self.ping.is_none_or(|(_, at)| {
                at.elapsed() < Duration::from_millis(800 + u64::from(self.rtt.unwrap_or(0)))
            })
    }
}

impl Engine<'_> {
    pub(super) fn offer(&mut self, peer: PublicKey, bytes: Arc<[u8]>) -> bool {
        let Some(p) = self.peers.get_mut(&peer) else {
            return false;
        };
        let charter = &self.m.directory.charter;
        if self.ended
            || self.m.trust.paused(peer)
            || !charter.permits(&self.m.me)
            || !charter.permits(&p.permit)
            || !self.m.me.overlaps(&p.permit)
        {
            return false;
        }
        let size = bytes.len() as u64;
        let control = bytes[0] == 0;
        let audio = bytes[0] == 1;
        if p.pipe.offer(bytes) {
            self.meter.totals.up_bytes += size;
            true
        } else {
            if control {
                p.bad = true;
            }
            if audio && let Some(session) = &self.app.contribution {
                session.pressure(true);
            }
            self.meter.totals.queue_dropped += 1;
            false
        }
    }
    pub(super) fn send(&mut self, to: PublicKey, op: Op) {
        if let Ok(bytes) = op.pack() {
            self.offer(to, bytes);
        }
    }
    pub(super) fn open(&mut self, pipe: Pipe) {
        if self.pending.len() >= MAX_PEOPLE * 2
            || pipe.peer == self.key.public()
            || self.m.trust.paused(pipe.peer)
            || self.ended
            || self.relay_status == crate::RelayStatus::Unavailable
        {
            return;
        }
        if pipe.outgoing {
            // A dial can complete after an incoming Hello has already won.
            // Starting another handshake here can retire a live chat between
            // advertising file transfer and receiving the first message.
            if self.peers.get(&pipe.peer).is_some_and(|p| !p.pipe.closed())
                || self.dial_pending(pipe.peer)
            {
                return;
            }
            let Ok(bytes) = (Op::Hello {
                card: self.card.clone(),
            })
            .pack() else {
                return;
            };
            if !pipe.offer(bytes) {
                return;
            }
        }
        self.pending.insert(
            pipe.id,
            Pending {
                pipe,
                opened: Instant::now(),
                enrolled: false,
            },
        );
    }
    fn dial_pending(&self, key: PublicKey) -> bool {
        self.pending
            .values()
            .any(|p| p.pipe.peer == key && p.pipe.outgoing && !p.pipe.closed())
    }

    fn enroll(&mut self, peer: PublicKey, token: &str) -> Result<Op> {
        ensure!(
            self.info.owner && self.peers.len() < MAX_PEOPLE - 1,
            "No admission"
        );
        let mut tickets = self.m.tickets.clone();
        let proof = tickets.redeem(&self.key, &self.m.directory, peer, token)?;
        let permit = Permit::open(&proof, self.info.server)?;
        self.m.contacts.check(&self.m.me, &permit)?;
        ensure!(
            !self.m.contacts.items.contains_key(&peer),
            "Already enrolled"
        );
        if let Err(e) = self.commit_tickets(tickets) {
            self.app
                .error("Falha ao salvar o acesso. O convite continua disponível.");
            return Err(e);
        }
        Ok(Op::Grant {
            owner: self.card.clone(),
            proof,
            catalog: self.m.directory.export(&permit),
        })
    }

    fn pending_op(&mut self, mut pending: Pending, op: Op) -> Result<()> {
        let pipe = &pending.pipe;
        ensure!(
            !self.m.trust.paused(pipe.peer) && !self.ended,
            "Device paused"
        );
        let card = match op {
            Op::Enroll { token } if !pipe.outgoing && !pending.enrolled => {
                let grant = self.enroll(pipe.peer, &token).unwrap_or(Op::Refuse);
                let ok = pipe.offer(grant.pack()?);
                if ok && !matches!(grant, Op::Refuse) {
                    pending.enrolled = true;
                    pending.opened = Instant::now();
                    self.pending.insert(pipe.id, pending);
                } else if ok && self.retiring.len() < MAX_PEOPLE {
                    self.retiring.push((Instant::now(), pending.pipe));
                }
                return Ok(());
            }
            Op::Hello { card } if !pipe.outgoing => card,
            Op::Welcome { card } if pipe.outgoing => card,
            Op::Directory { catalog } if pipe.outgoing => {
                return self.catalog(catalog);
            }
            _ => bail!("Unexpected handshake"),
        };
        let contact = card.verify(
            self.info.server,
            self.info.policy,
            self.info.local,
            pipe.observed_ip,
            &self.network.relays,
        )?;
        let key = pipe.peer;
        ensure!(key == contact.permit.device, "Device mismatch");
        if !self.m.directory.charter.permits(&contact.permit) {
            self.retire(pending.pipe, &contact.permit);
            return Ok(());
        }
        self.m.contacts.check(&self.m.me, &contact.permit)?;
        // Resolve crossing Hellos before acknowledging the losing socket.
        // Only a live outbound Hello counts. A dial that is merely scheduled
        // or still connecting must never block an incoming connection.
        let prefer_out = self.key.public() < key;
        ensure!(
            pipe.outgoing || !prefer_out || !self.dial_pending(key),
            "Duplicate connection"
        );
        if let Some(old) = self.peers.get(&key) {
            ensure!(
                old.pipe.closed()
                    || (pipe.outgoing == prefer_out && old.pipe.outgoing != prefer_out),
                "Duplicate connection"
            );
        } else {
            ensure!(self.peers.len() < MAX_PEOPLE - 1, "No seats");
        }
        let permit = contact.permit.clone();
        self.remember(contact)?;
        if !pipe.outgoing {
            ensure!(
                pipe.offer(
                    Op::Welcome {
                        card: self.card.clone()
                    }
                    .pack()?
                ),
                "Handshake queue"
            );
        }
        let now = Instant::now();
        let peer = Peer {
            pipe: pending.pipe,
            permit,
            presence: None,
            selective: false,
            server_images: false,
            photo: Default::default(),
            wall: Default::default(),
            hub: Default::default(),
            attachments: Default::default(),
            feedback: false,
            groups: false,
            delivery: None,
            board: Default::default(),
            away: false,
            roster: None,
            last: now,
            ping: None,
            rtt: None,
            delay: Default::default(),
            offset: 0,
            relay: if self.info.policy == Policy::Isolated {
                Some(false)
            } else {
                None
            },
            stats: (0, 0),
            bad: false,
            tokens: 500,
            advertised: now,
            pages: Default::default(),
            thread: Default::default(),
            audio: Default::default(),
        };
        self.protection_failures.remove(&key);
        if let Some(old) = self.peers.insert(key, peer) {
            old.pipe.cut_off();
            self.sound_link_replaced(key);
            self.disband(key);
        } else {
            self.meter.totals.opens += 1;
            if !self.seen.insert(key) {
                self.meter.totals.reconnects += 1;
            }
        }
        self.retry.remove(&key);
        self.send(
            key,
            Op::Ping {
                nonce: crate::wire::SCREEN_OFFER,
            },
        );
        self.send(
            key,
            Op::Ping {
                nonce: crate::wire::ROSTER_OFFER,
            },
        );
        self.send(
            key,
            Op::Ping {
                nonce: crate::wire::PHOTO_OFFER,
            },
        );
        self.send(
            key,
            Op::Ping {
                nonce: crate::wire::SOUND_OFFER,
            },
        );
        self.send(
            key,
            Op::Ping {
                nonce: crate::wire::SERVER_IMAGE_OFFER,
            },
        );
        self.send(
            key,
            Op::Ping {
                nonce: crate::wire::ATTACHMENT_OFFER,
            },
        );
        self.send(
            key,
            Op::Ping {
                nonce: crate::wire::FEEDBACK_OFFER,
            },
        );
        self.send(
            key,
            Op::Ping {
                nonce: crate::wire::GROUP_OFFER,
            },
        );
        self.send(
            key,
            Op::Ping {
                nonce: crate::wire::GROUP_DELIVERY,
            },
        );
        if self.hub.enabled() {
            self.peers.get_mut(&key).unwrap().hub.sent = true;
            self.send(
                key,
                Op::Ping {
                    nonce: crate::wire::HUB_OFFER,
                },
            );
            self.send(
                key,
                Op::Ping {
                    nonce: crate::wire::PACKAGE_OFFER,
                },
            );
        }
        self.sync(key);
        self.send(
            key,
            Op::Find {
                target: self.key.public(),
            },
        );
        self.announce(key);
        self.state();
        Ok(())
    }

    pub(super) fn reconnect(&mut self, expected: Option<PublicKey>, code: &str) -> Result<()> {
        let contact = Card::from_code(code)?
            .verify(
                self.info.server,
                self.info.policy,
                self.info.local,
                None,
                &self.network.relays,
            )
            .context("Confira o código e se ele pertence a este servidor.")?;
        let key = contact.permit.device;
        ensure!(
            key != self.key.public(),
            "Use o código de outro participante."
        );
        if let Some(expected) = expected {
            self.confirmable_contact(expected)?;
        }
        if let Some(old) = self.m.contacts.items.get(&key) {
            ensure!(
                contact.counter > old.counter || contact.card == old.card,
                "Endereço desatualizado. Peça um código novo."
            );
        }
        self.remember(contact)
            .context("Os dispositivos precisam ter acesso a um canal em comum.")?;
        if let Some(expected) = expected
            && expected != key
        {
            self.pause_device(key, Some(expected))?;
            bail!(
                "O código pertence a outro dispositivo. Confira a identidade antes de continuar."
            );
        }
        ensure!(!self.m.trust.paused(key), "Este dispositivo está pausado.");
        self.retry.remove(&key);
        if self.dirty {
            self.save()?;
        }
        let status = if self.peers.contains_key(&key) {
            "Esse dispositivo já está conectado."
        } else {
            "Endereço verificado. Tentando reconectar…"
        };
        let _ = self.app.notices.try_send(Notice::Info(status.into()));
        Ok(())
    }

    fn remember(&mut self, contact: Contact) -> Result<()> {
        let key = contact.permit.device;
        ensure!(
            self.m
                .board_grants
                .get(&key)
                .is_none_or(|(p, _)| p.scope == contact.permit.scope),
            "Conflicting scope for sound author"
        );
        if self
            .m
            .contacts
            .remember(&self.m.me, &self.m.directory.charter, contact)?
        {
            self.m.board_grants.remove(&key);
            self.dirty = true;
            self.retry.remove(&key);
            if self.check.as_ref().is_some_and(|c| c.includes(key)) {
                self.check = None;
            }
        }
        Ok(())
    }

    pub(super) fn advertise(&mut self, to: PublicKey, target: PublicKey) {
        let cards = self
            .m
            .contacts
            .closest(&self.peers[&to].permit, target, |p| {
                self.peers.contains_key(p)
            });
        if !cards.is_empty() {
            self.send(to, Op::Peers { cards });
        }
    }
    fn announce(&mut self, key: PublicKey) {
        let Some(contact) = self.m.contacts.items.get(&key) else {
            return;
        };
        let targets: Vec<_> = self
            .peers
            .iter()
            .filter(|(k, p)| **k != key && p.permit.overlaps(&contact.permit))
            .map(|(k, _)| *k)
            .collect();
        let card = contact.card.clone();
        for to in targets {
            self.send(
                to,
                Op::Peers {
                    cards: vec![card.clone()],
                },
            );
        }
    }
    pub(super) fn learn(&mut self, from: PublicKey, cards: Vec<Card>) -> Result<()> {
        ensure!(cards.len() < MAX_PEOPLE, "Too many cards");
        for card in cards {
            let Ok(c) = card.verify(
                self.info.server,
                self.info.policy,
                self.info.local,
                None,
                &self.network.relays,
            ) else {
                continue;
            };
            if self.peers[&from].permit.overlaps(&c.permit) {
                let key = c.permit.device;
                let same_card = self.check.is_some()
                    && self
                        .m
                        .contacts
                        .items
                        .get(&key)
                        .is_some_and(|known| known.card == c.card);
                if self.remember(c).is_ok()
                    && same_card
                    && let Some(check) = &mut self.check
                {
                    check.note(from, key);
                }
            }
        }
        Ok(())
    }

    pub(super) fn gone(&mut self, key: PublicKey) {
        let Some(removed) = self.peers.remove(&key) else {
            return;
        };
        self.file_disconnected(key);
        self.disband(key);
        removed.pipe.cut_off();
        let was_coordinator = self.peer_id(key) == self.coordinator;
        self.meter.totals.departures += 1;
        self.retry.remove(&key);
        self.state();
        if was_coordinator {
            self.meter.handover(removed.last.elapsed());
        }
    }

    pub(super) fn event(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Ready(route) => {
                self.m.serial = self.m.serial.checked_add(1).context("Serial overflow")?;
                let card = Card::publish(
                    &self.key,
                    &self.m.me,
                    self.m.proof.clone(),
                    route.clone(),
                    self.m.serial,
                )?;
                // Retry a failed write on the maintenance tick. Keep existing
                // calls and the last committed contact card working meanwhile.
                self.pending_route = Some((route, card));
                if let Err(error) = self.save() {
                    self.app.error(error.to_string());
                }
            }
            Event::Unavailable(s) => bail!(s),
            Event::Opened(pipe) => {
                if pipe.outgoing
                    && let Some(r) = self.retry.get_mut(&pipe.peer)
                {
                    r.in_flight = None;
                }
                self.open(pipe);
            }
            Event::Gone { id } => {
                self.pending.remove(&id);
                if let Some(key) = self.find_link(id) {
                    // The retired pipe may close before the simultaneous dial
                    // delivers its Welcome. Preserve the in-flight sound only
                    // for an already pending handshake with this same peer.
                    if self.pending.values().any(|p| p.pipe.peer == key) {
                        self.sound_link_replaced(key);
                        self.disband(key);
                    }
                    self.gone(key);
                }
            }
            Event::DialFailed(peer) => {
                if let Some(r) = self.retry.get_mut(&peer) {
                    r.in_flight = None;
                }
            }
            Event::ProtectionFailed(peer) => {
                if let Some(r) = self.retry.get_mut(&peer) {
                    r.in_flight = None;
                }
                self.protection_failed(peer);
            }
            Event::Relay(available) => self.relay_availability(available),
            Event::Path {
                id,
                relay,
                sent,
                lost,
            } => {
                if self.info.choices.relay_only && !relay {
                    self.relay_availability(false);
                    bail!("Rota direta recusada. A preferência por relay foi mantida.");
                }
                if let Some(p) = self.find_link(id).and_then(|k| self.peers.get_mut(&k)) {
                    self.meter.totals.quic_sent += sent.saturating_sub(p.stats.0);
                    self.meter.totals.quic_lost += lost.saturating_sub(p.stats.1);
                    p.stats = (sent, lost);
                    let previous = p.relay.replace(relay);
                    if previous.is_some_and(|old| old != relay) {
                        p.delay = Default::default();
                    }
                    self.meter.path(previous, relay);
                }
            }
            Event::Packet { id, bytes, .. } => {
                if self.pending.contains_key(&id) && bytes[0] != 0 {
                    return Ok(());
                }
                if let Some(pending) = self.pending.remove(&id) {
                    if let Ok(op) = Op::unpack(&bytes) {
                        let _ = self.pending_op(pending, op);
                    }
                } else if let Some(from) = self.find_link(id) {
                    self.meter.totals.down_bytes += bytes.len() as u64;
                    let p = self.peers.get_mut(&from).unwrap();
                    p.last = Instant::now();
                    if bytes[0] == 2 {
                        if self.render(from, &bytes).is_err() {
                            self.meter.totals.video_dropped += 1;
                        }
                    } else if bytes[0] == 1 {
                        let _ = self.hear(from, bytes);
                    } else if bytes[0] == 0 {
                        let cost = 3 + bytes.len() as u32 / 1024;
                        let op = Op::unpack(&bytes);
                        let file_data = op
                            .as_ref()
                            .is_ok_and(|op| self.attachments.receiving(from, op));
                        let within_budget = if let Ok(Op::Hub { frame }) = &op {
                            p.hub.accept(frame, bytes.len())
                        } else if file_data {
                            p.attachments.accept(bytes.len())
                        } else {
                            p.allow(cost)
                        };
                        if !within_budget || op.and_then(|op| self.receive(from, op)).is_err() {
                            self.gone(from);
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn find_link(&self, id: u64) -> Option<PublicKey> {
        self.peers
            .iter()
            .find(|(_, p)| p.pipe.id == id)
            .map(|(k, _)| *k)
    }

    pub(super) fn maintain(&mut self) {
        let now = Instant::now();
        self.expire_media_key(now);
        self.adjust_upload(now);
        self.retiring
            .retain(|(at, _)| at.elapsed() < Duration::from_millis(600));
        self.pending
            .retain(|_, p| p.opened.elapsed() < Duration::from_secs(10) && !p.pipe.closed());
        let dialing = self
            .retry
            .values()
            .filter(|r| r.in_flight.is_some_and(|until| until > now))
            .count();
        let mut slots = 8usize.saturating_sub(self.pending.len() + dialing);
        // New addresses and overdue retries must get a turn even when the
        // first eight cached addresses all time out on every attempt.
        let mut candidates = Vec::new();
        if slots > 0
            && self.peers.len() < MAX_PEOPLE - 1
            && self.relay_status != crate::RelayStatus::Unavailable
        {
            for (key, contact) in &self.m.contacts.items {
                if self.m.trust.paused(*key)
                    || self.peers.contains_key(key)
                    || self.pending.values().any(|p| p.pipe.peer == *key)
                {
                    continue;
                }
                let prior = self.retry.get(key);
                if prior.is_some_and(|r| now < r.at || r.in_flight.is_some_and(|until| until > now))
                {
                    continue;
                }
                candidates.push((prior.map(|r| r.at), key, contact));
            }
            candidates.sort_by_key(|(at, _, _)| *at);
        }
        for (_, key, c) in candidates {
            if slots == 0 {
                break;
            }
            let retry = self.retry.entry(*key).or_insert(Retry {
                at: now,
                in_flight: None,
                attempts: 0,
            });
            if self.network.dial(*key, c.route.clone()).is_ok() {
                slots -= 1;
                retry.in_flight = Some(now + Duration::from_secs(19));
                retry.at = now
                    + Duration::from_millis((1000 << retry.attempts.min(6)) + random_id() % 500);
                retry.attempts = retry.attempts.saturating_add(1);
            } else {
                retry.at = now + Duration::from_secs(5);
            }
        }
        self.flush_pages();
        self.poll_backup();
        self.poll_photos();
        self.poll_walls();
        self.poll_sounds();
        self.poll_attachments();
        self.flush_mail();
        self.retry_hub();
        if now.duration_since(self.last_tick) < Duration::from_secs(1) {
            return;
        }
        self.last_tick = now;
        if let Some(away) = self.app.idle.and_then(|probe| probe()) {
            self.set_away(away);
        }
        self.check_parent();
        for key in self.peers.keys().copied().collect::<Vec<_>>() {
            let p = self.peers.get_mut(&key).unwrap();
            p.tokens = 500;
            p.attachments.refill();
            p.hub.refill();
            if p.bad || p.pipe.closed() || p.last.elapsed() > Duration::from_secs(11) {
                self.gone(key);
                continue;
            }
            let check = p.advertised.elapsed() > Duration::from_secs(30);
            if check {
                p.advertised = now;
                if self.coordinator == self.me() || self.coordinator == self.peer_id(key) {
                    self.inventory(key);
                }
                self.send(
                    key,
                    Op::Find {
                        target: self.key.public(),
                    },
                );
            }
            let p = self.peers.get_mut(&key).unwrap();
            if p.ping
                .is_none_or(|(_, at)| at.elapsed() > Duration::from_secs(4))
            {
                let nonce = random_id();
                p.ping = Some((nonce, now));
                self.send(key, Op::Ping { nonce });
            }
        }
        self.send_rosters();
        if let Err(e) = self.periodic_backup() {
            self.rollback_sounds();
            self.app.error(e.to_string());
        }
        self.refresh();
        self.record(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Channel;
    use room_model::Profile;

    #[derive(Default)]
    struct Interruptible {
        saved: Vec<u8>,
        writes: u32,
    }
    impl Vault for Interruptible {
        fn store(&mut self, _: &Summary, bytes: &[u8]) -> Result<()> {
            self.writes += 1;
            ensure!(!matches!(self.writes, 2 | 3), "Simulated storage error");
            self.saved = bytes.to_vec();
            Ok(())
        }
    }

    #[test]
    fn a_failed_route_write_keeps_the_last_card_until_a_retry_commits() -> Result<()> {
        let mut vault = Interruptible::default();
        let device = Device::create(
            "Test".into(),
            1,
            Policy::Isolated,
            vec![Channel::new("Test", Kind::Voice, 0)],
            Profile {
                name: "Tester".into(),
                avatar: 1,
            },
        )?;
        let (app, node) = App::channels(device.summary().clone(), device.public_key());
        let online = bootstrap::connect(device, &app, &mut vault)?;
        let mut e = Engine::attach(online, &app, &mut vault)?;
        let before = node.control.view().recovery_code()?;
        let later = Route::Lan("127.0.0.1:45102".parse()?);
        for route in [Route::Lan("127.0.0.1:45101".parse()?), later.clone()] {
            e.event(Event::Ready(route))?;
            e.refresh();
            let view = node.control.view();
            assert!(view.saving && view.ready);
            assert_eq!(view.recovery_code()?, before);
            assert!(matches!(node.control.notices.try_recv()?, Notice::Error(_)));
        }
        e.save()?;
        e.refresh();
        let view = node.control.view();
        assert!(view.ready && !view.saving);
        let contact = Card::from_code(&view.recovery_code()?)?.stored(
            view.device,
            Policy::Isolated,
            &Default::default(),
        )?;
        assert!(contact.route == later);
        assert_eq!(contact.counter, 3);
        drop(e);
        let restarted = Device::restore(&vault.saved)?;
        let online = bootstrap::connect(restarted, &app, &mut vault)?;
        assert_eq!(online.m.serial, contact.counter + 1);
        Ok(())
    }
}
