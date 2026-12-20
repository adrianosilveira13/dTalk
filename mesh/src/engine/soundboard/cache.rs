//! A helper relays the signed record, never its own description of a clip.
//! An announcement is only a source hint and does not authorize a download.
use super::*;

#[derive(Default)]
pub(super) struct Cache {
    pub scanning: bool,
    indexed: bool,
    candidates: HashSet<Hash>,
    epoch: Option<u64>,
    pub pending: HashSet<Hash>,
    pub local: HashSet<Hash>,
    pub checked: HashSet<Hash>,
    // Never refill evicted objects in a loop when the library exceeds the
    // configured space, or immediately undo a deliberate cache cleanup.
    pub attempted: HashSet<Hash>,
    // Retry failed writes on an explicit rescan, not on every network tick.
    pub unsaved: HashSet<Hash>,
}

impl Cache {
    pub fn found(&mut self, hash: Hash, present: bool) {
        self.checked.insert(hash);
        if present {
            self.local.insert(hash);
            self.attempted.insert(hash);
        } else {
            self.local.remove(&hash);
        }
    }
    pub fn inventory(&mut self, hashes: Option<Vec<Hash>>) {
        if let Some(hashes) = hashes {
            self.indexed = true;
            self.candidates = hashes.into_iter().collect();
            self.local
                .retain(|h| self.candidates.contains(h) && self.checked.contains(h));
        }
    }
}

impl Engine<'_> {
    pub(super) fn sound_found(&mut self, hash: Hash, present: bool) {
        let recovered = present && !self.board.cache.local.contains(&hash);
        self.board.cache.found(hash, present);
        if recovered {
            // A lost original may return via a helper or a folder restore.
            // Peers that received a miss can try this same revision again.
            for track in &self.m.board.view.sounds {
                if track.id.author == self.m.me.device && track.hash == hash {
                    for peer in self.peers.values_mut().filter(|p| p.board.relay) {
                        peer.board.sent.remove(&Key::Slot(track.id.slot));
                    }
                }
            }
        }
    }

    pub(in crate::engine) fn offer_sound_cache(&mut self, from: PublicKey) {
        let link = &mut self.peers.get_mut(&from).unwrap().board;
        if !link.offered {
            link.offered = true;
            self.send(
                from,
                Op::Ping {
                    nonce: crate::wire::SOUND_CACHE_OFFER,
                },
            );
        }
    }
    pub(in crate::engine) fn negotiate_sound_cache(&mut self, from: PublicKey) {
        if self.board_link(from) && !self.peers[&from].board.extended {
            self.peers.get_mut(&from).unwrap().board.extended = true;
            self.send(
                from,
                Op::Ping {
                    nonce: crate::wire::SOUND_RELAY_OFFER,
                },
            );
        }
    }
    pub(in crate::engine) fn negotiate_sound_relay(&mut self, from: PublicKey) {
        if !self.board_link(from) {
            return;
        }
        let link = &mut self.peers.get_mut(&from).unwrap().board;
        if link.extended && !link.relay {
            link.relay = true;
            // The proof bit in advertised causes the same revision to be
            // offered again without invalidating an in-flight dTsnd002 get.
            link.deferred.clear();
        }
    }
    pub(in crate::engine) fn download_sounds(&mut self, on: bool) {
        if on && !self.board.downloads {
            self.board
                .cache
                .attempted
                .clone_from(&self.board.cache.local);
        }
        self.board.downloads = on;
        if !on
            && self
                .board
                .preview
                .as_ref()
                .is_some_and(|d| matches!(d.purpose, Fetch::Preload))
        {
            self.cancel_download();
        }
    }
    pub(in crate::engine) fn share_cached_sounds(&mut self, on: bool) {
        if on && !self.board.sharing {
            // A rapid off/on can occur before the withdrawal is flushed.
            for peer in self.peers.values_mut() {
                peer.board
                    .advertised
                    .retain(|_, (_, available, _)| !*available);
            }
        }
        self.board.sharing = on;
        if !on {
            let me = self.key.public();
            let mut cancelled = Vec::new();
            for (&key, peer) in &mut self.peers {
                let link = &mut peer.board;
                if link.relay
                    && let Some((id, request)) = link
                        .queued
                        .or(link.requested)
                        .or_else(|| link.upload.as_ref().map(|u| (u.id, u.request)))
                    && id.author != me
                {
                    cancelled.push((key, request));
                }
                link.queued = link.queued.filter(|(id, _)| id.author == me);
                link.requested = link.requested.filter(|(id, _)| id.author == me);
                link.upload = link.upload.take().filter(|u| u.id.author == me);
            }
            // Do not make an active reader wait for the library's regular
            // announcement interval before trying a second holder.
            for (key, request) in cancelled {
                if self.board_link(key) {
                    self.send(key, Op::SoundMiss { request });
                }
            }
        }
    }
    pub(in crate::engine) fn rescan_sounds(&mut self) {
        self.board.trim = true;
        self.board.cache.checked.clear();
        for hash in self.board.cache.unsaved.drain() {
            self.board.cache.attempted.remove(&hash);
        }
    }
    /// Require all three grant intersections, even for relayed metadata.
    pub(super) fn sound_scope(&self, peer: PublicKey, author: PublicKey) -> bool {
        if self.m.trust.paused(author)
            || !self.board_link(peer)
            || !self.peers[&peer].board.extended
        {
            return false;
        }
        // A helper can also return a lost recording to its own author.
        // No metadata from the helper can advance the author's own slot.
        if author == peer || author == self.m.me.device {
            return self.peers[&peer].board.relay;
        }
        self.m
            .sound_author(author)
            .is_some_and(|(p, _)| p.device == author && self.author_scope(peer, p))
    }
    fn author_scope(&self, peer: PublicKey, author: &Permit) -> bool {
        self.m.directory.charter.permits(author)
            && self.m.me.overlaps(author)
            && self.peers[&peer].permit.overlaps(author)
    }
    pub(super) fn announce_cache(&mut self, to: PublicKey) {
        let link = &self.peers[&to].board;
        if !link.extended
            || self.board.confirmed != self.m.board.epoch
            || link
                .last_update
                .is_some_and(|t| t.elapsed() < Duration::from_millis(200))
        {
            return;
        }
        // At most one change per link and interval, including withdrawals,
        // relabels, current permissions and signed deletion records.
        for (key, record) in &self.m.board.records {
            let author = key.0;
            if author == self.m.me.device {
                continue; // Own changes use sound_update, even when sharing is off.
            }
            let previous = link.advertised.get(key);
            if !self.board.sharing && !previous.is_some_and(|(_, active, _)| *active) {
                continue;
            }
            let available = self.board.sharing
                && matches!(&record.change, Change::Slot { sound: Some(track), .. }
                if self.board.cache.local.contains(&track.hash));
            let state = (record.revision, available, link.relay);
            if previous == Some(&state)
                || (author == to && !available && previous.is_none())
                || !self.sound_scope(to, author)
            {
                continue;
            }
            let update = record.signed.clone();
            let op = if link.relay {
                let Some((_, proof)) = self.m.sound_author(author) else {
                    continue;
                };
                Op::SoundShared {
                    proof: proof.clone(),
                    update,
                    available,
                }
            } else {
                Op::SoundCached {
                    author,
                    update,
                    available,
                }
            };
            let link = &mut self.peers.get_mut(&to).unwrap().board;
            link.last_update = Some(Instant::now());
            link.advertised.insert(key.clone(), state);
            self.send(to, op);
            break;
        }
    }
    pub(in crate::engine) fn sound_shared(
        &mut self,
        from: PublicKey,
        proof: Signed,
        update: Signed,
        available: bool,
    ) -> Result<()> {
        ensure!(
            self.board_link(from) && self.peers[&from].board.relay,
            "Unexpected sound relay"
        );
        let author = Permit::open(&proof, self.info.server)?;
        let key = author.device;
        if key == from || self.m.trust.paused(key) || !self.author_scope(from, &author) {
            return Ok(());
        }
        let grant = if key == self.m.me.device {
            ensure!(
                self.m.me.scope == author.scope,
                "Conflicting author permission"
            );
            None
        } else if let Some((known, _)) = self.m.sound_author(key) {
            ensure!(known.scope == author.scope, "Conflicting author permission");
            None
        } else {
            // Do not accept a display roster, a bare public key, or a
            // helper's opinion as the missing third grant.
            if self.m.board_grants.len() >= crate::access::MAX_DEVICES
                || self.m.contacts.check(&self.m.me, &author).is_err()
                || self
                    .m
                    .profiles
                    .get(&key)
                    .is_some_and(|p| p.scope != author.scope)
            {
                return Ok(());
            }
            Some((author, proof))
        };
        let record = Record::open(self.info.server, key, update)?;
        self.merge_copy(from, record, grant, available)
    }
    pub(in crate::engine) fn sound_cached(
        &mut self,
        from: PublicKey,
        author: PublicKey,
        update: Signed,
        available: bool,
    ) -> Result<()> {
        ensure!(
            self.board_link(from) && self.peers[&from].board.extended,
            "Unexpected sound cache"
        );
        if author == from || author == self.m.me.device || self.m.trust.paused(author) {
            return Ok(());
        }
        if !self.sound_scope(from, author) {
            let link = &mut self.peers.get_mut(&from).unwrap().board;
            if !link.relay
                && self.m.sound_author(author).is_none()
                && !self.m.directory.charter.banned.contains(&author)
                && update.sig.len() == 86
                && let Ok(sig) = crate::identity::bytes::<64>(&update.sig)
            {
                if !available {
                    link.deferred.remove(&(author, sig));
                } else if link.deferred.len() < 512 {
                    link.deferred.insert((author, sig));
                }
            }
            return Ok(());
        }
        let record = Record::open(self.info.server, author, update)?;
        self.merge_copy(from, record, None, available)
    }
    pub(super) fn confirm_sound_hints(&mut self, author: PublicKey, slot: u8) {
        let Some(record) = self.m.board.slot(author, slot) else {
            return;
        };
        let revision = record.revision;
        let Ok(sig) = crate::identity::bytes::<64>(&record.signed.sig) else {
            return;
        };
        if self
            .m
            .board
            .view
            .find(Id {
                author,
                slot,
                revision,
            })
            .is_none()
        {
            return;
        }
        let offers: Vec<_> = self
            .peers
            .iter()
            .filter_map(|(&key, p)| {
                (p.board.deferred.contains(&(author, sig)) && self.sound_scope(key, author))
                    .then_some(key)
            })
            .collect();
        for key in offers {
            let link = &mut self.peers.get_mut(&key).unwrap().board;
            link.deferred.remove(&(author, sig));
            link.copies.insert((author, slot), revision);
        }
    }
    fn merge_copy(
        &mut self,
        from: PublicKey,
        record: Record,
        grant: Option<(Permit, Signed)>,
        available: bool,
    ) -> Result<()> {
        let author = record.author;
        let revision = record.revision;
        let key = record.key();
        if author == self.m.me.device {
            if !self
                .m
                .board
                .records
                .get(&(author, key.clone()))
                .is_some_and(|mine| mine.signed == record.signed)
            {
                return Ok(());
            }
        } else {
            self.accept_sound(record, grant)?;
        }
        if let Key::Slot(slot) = key
            && self
                .m
                .board
                .slot(author, slot)
                .is_some_and(|r| r.revision == revision)
        {
            let id = Id {
                author,
                slot,
                revision,
            };
            let link = &mut self.peers.get_mut(&from).unwrap().board;
            if available && self.m.board.view.find(id).is_some() {
                if link.copies.insert((author, slot), revision) != Some(revision) {
                    link.failed.remove(&id);
                }
            } else {
                link.copies.remove(&(author, slot));
            }
        }
        Ok(())
    }
    pub(super) fn source_ready(&self, id: Id, from: PublicKey) -> bool {
        let Some(peer) = self.peers.get(&from) else {
            return false;
        };
        if peer.board.failed.contains_key(&id) {
            return false;
        }
        if id.author == from {
            self.board_link(from)
        } else {
            peer.board.copies.get(&(id.author, id.slot)) == Some(&id.revision)
                && self.sound_scope(from, id.author)
        }
    }
    pub(super) fn source(&self, id: Id) -> Option<PublicKey> {
        if self.source_ready(id, id.author) {
            return Some(id.author);
        }
        // Spread simultaneous newcomers across eligible helpers. Ordering
        // stays stable for this recipient as long as the candidates do.
        let me = self.m.me.device;
        self.peers
            .range(me..)
            .chain(self.peers.range(..me))
            .map(|(&key, _)| key)
            .find(|&from| self.source_ready(id, from))
    }
    pub(super) fn sync_sounds(&mut self) {
        let cache = &mut self.board.cache;
        let library = &self.m.board.view;
        if cache.epoch != Some(self.m.board.epoch) {
            cache.epoch = Some(self.m.board.epoch);
            let active: HashSet<_> = library.sounds.iter().map(|s| s.hash).collect();
            cache.attempted.retain(|h| active.contains(h));
            cache.unsaved.retain(|h| active.contains(h));
            cache.local.retain(|h| active.contains(h));
            cache.candidates.retain(|h| active.contains(h));
            cache.checked.retain(|h| active.contains(h));
            let valid: HashSet<_> = library.sounds.iter().map(|s| s.id).collect();
            for peer in self.peers.values_mut() {
                peer.board.failed.retain(|id, _| valid.contains(id));
                peer.board.copies.retain(|&(author, slot), revision| {
                    valid.contains(&Id {
                        author,
                        slot,
                        revision: *revision,
                    })
                });
                peer.board
                    .advertised
                    .retain(|k, _| self.m.board.records.contains_key(k));
            }
        }
        for peer in self.peers.values_mut() {
            peer.board
                .failed
                .retain(|_, t| t.is_none_or(|t| t.elapsed() < Duration::from_secs(30)));
        }
        let mut next = None;
        if !cache.scanning && !self.board.trim {
            let batch: Vec<_> = cache
                .candidates
                .difference(&cache.checked)
                .take(8)
                .copied()
                .collect();
            if !batch.is_empty() && self.board.disk.push(Work::Verify(batch)).is_ok() {
                cache.scanning = true;
            }
        }
        let mut states = HashMap::with_capacity(library.sounds.len());
        let mut sources = HashMap::new();
        let cache = &self.board.cache;
        for sound in &library.sounds {
            let id = sound.id;
            if self.m.trust.paused(id.author) {
                continue;
            }
            let hash = sound.hash;
            let state = if cache.local.contains(&hash) {
                Availability::Local
            } else if cache.pending.contains(&hash)
                || (cache.candidates.contains(&hash) && !cache.checked.contains(&hash))
            {
                Availability::Downloading
            } else if let Some(d) = self.board.preview.as_ref().filter(|d| d.id == id) {
                if let Some(from) = d.source {
                    sources.insert(id, from);
                }
                Availability::Downloading
            } else if let Some(from) = self.source(id) {
                sources.insert(id, from);
                Availability::Remote
            } else {
                Availability::Unavailable
            };
            if next.is_none()
                && self.board.preview.is_none()
                && !cache.scanning
                && !self.board.trim
                && !cache.pending.contains(&hash)
                && ((!cache.indexed && !cache.checked.contains(&hash))
                    || (self.board.downloads
                        && state == Availability::Remote
                        && !cache.attempted.contains(&hash)))
            {
                next = Some(id);
            }
            states.insert(id, state);
        }
        let changed = self.board.status.as_ref() != &states;
        if changed {
            self.board.status = Arc::new(states);
        }
        let moved = self.board.sources.as_ref() != &sources;
        if moved {
            self.board.sources = Arc::new(sources);
        }
        if changed || moved {
            // A small download or a source change can fit between two
            // one-second statistics updates. Publish the pair atomically.
            let mut view = self.app.view.lock().unwrap_or_else(|e| e.into_inner());
            view.sound_status = self.board.status.clone();
            view.sound_sources = self.board.sources.clone();
        }
        if let Some(id) = next {
            let _ = self.fetch_sound(id, Fetch::Preload);
        }
    }
}
