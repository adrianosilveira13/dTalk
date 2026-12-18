//! A helper relays the signed record, never its own description of a clip.
//! An announcement is only a source hint and does not authorize a download.
use super::*;

#[derive(Default)]
pub(super) struct Cache {
    pub scanning: bool,
    indexed: bool,
    epoch: Option<u64>,
    pub pending: HashSet<Hash>,
    pub local: HashSet<Hash>,
    pub checked: HashSet<Hash>,
    // Never refill evicted objects in a loop when the library exceeds the
    // configured space, or immediately undo a deliberate cache cleanup.
    pub attempted: HashSet<Hash>,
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
            self.local = hashes.into_iter().collect();
            self.attempted.extend(self.local.iter().copied());
        }
    }
}

impl Engine<'_> {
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
        if self.board_link(from) {
            self.peers.get_mut(&from).unwrap().board.extended = true;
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
                .is_some_and(|d| d.reply.is_none())
        {
            self.board.preview = None;
        }
    }
    pub(in crate::engine) fn share_cached_sounds(&mut self, on: bool) {
        self.board.sharing = on;
        if !on {
            let me = self.key.public();
            for peer in self.peers.values_mut() {
                let link = &mut peer.board;
                link.queued = link.queued.filter(|(id, _)| id.author == me);
                link.requested = link.requested.filter(|(id, _)| id.author == me);
                link.upload = link.upload.take().filter(|u| u.id.author == me);
            }
        }
    }
    pub(in crate::engine) fn rescan_sounds(&mut self) {
        self.board.trim = true;
        self.board.cache.checked.clear();
    }
    /// Require all three grant intersections, even for relayed metadata.
    pub(super) fn sound_scope(&self, peer: PublicKey, author: PublicKey) -> bool {
        author != peer
            && author != self.m.me.device
            && self.board_link(peer)
            && self.peers[&peer].board.extended
            && self.m.contacts.items.get(&author).is_some_and(|contact| {
                contact.permit.device == author
                    && self.m.directory.charter.permits(&contact.permit)
                    && self.m.me.overlaps(&contact.permit)
                    && self.peers[&peer].permit.overlaps(&contact.permit)
            })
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
            let previous = link.advertised.get(key);
            if !self.board.sharing && !previous.is_some_and(|(_, active)| *active) {
                continue;
            }
            let available = self.board.sharing
                && matches!(&record.change, Change::Slot { sound: Some(track), .. }
                if self.board.cache.local.contains(&track.hash));
            let state = (record.revision, available);
            if previous == Some(&state) || !self.sound_scope(to, author) {
                continue;
            }
            let update = record.signed.clone();
            let link = &mut self.peers.get_mut(&to).unwrap().board;
            link.last_update = Some(Instant::now());
            link.advertised.insert(key.clone(), state);
            self.send(
                to,
                Op::SoundCached {
                    author,
                    update,
                    available,
                },
            );
            break;
        }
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
        // A contact or a directory update may still be in flight.
        if !self.sound_scope(from, author) {
            return Ok(());
        }
        let record = Record::open(self.info.server, author, update)?;
        let revision = record.revision;
        let key = record.key();
        self.accept_sound(record)?;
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
        self.peers
            .keys()
            .copied()
            .find(|&from| self.source_ready(id, from))
    }
    pub(super) fn sync_sounds(&mut self) {
        let cache = &mut self.board.cache;
        let library = &self.m.board.view;
        if cache.epoch != Some(self.m.board.epoch) {
            cache.epoch = Some(self.m.board.epoch);
            let active: HashSet<_> = library.sounds.iter().map(|s| s.hash).collect();
            cache.attempted.retain(|h| active.contains(h));
            cache.local.retain(|h| active.contains(h));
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
                .retain(|_, t| t.elapsed() < Duration::from_secs(30));
        }
        let mut next = None;
        let mut states = HashMap::with_capacity(library.sounds.len());
        let cache = &self.board.cache;
        for sound in &library.sounds {
            let id = sound.id;
            let hash = sound.hash;
            let state = if cache.local.contains(&hash) {
                Availability::Local
            } else if cache.pending.contains(&hash)
                || self.board.preview.as_ref().is_some_and(|d| d.id == id)
            {
                Availability::Downloading
            } else if self.source(id).is_some() {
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
        if self.board.status.as_ref() != &states {
            self.board.status = Arc::new(states);
        }
        if let Some(id) = next {
            let _ = self.fetch_sound(id, None);
        }
    }
}
