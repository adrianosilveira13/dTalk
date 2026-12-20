//! A cache is an alternative source of bytes, never a signing authority.
//! Direct and relayed photos share the same request and response budgets.
use super::*;

fn due(last: Option<Instant>) -> bool {
    last.is_none_or(|t| t.elapsed() >= Duration::from_millis(650))
}

impl Engine<'_> {
    pub(in crate::engine) fn negotiate_photo_cache(&mut self, from: PublicKey) {
        if self.photo_link(from) {
            self.peers.get_mut(&from).unwrap().photo.cached = true;
        }
    }

    pub(in crate::engine) fn share_cached_photos(&mut self, on: bool) {
        self.photos.sharing = on;
        if !on {
            for peer in self.peers.values_mut() {
                peer.photo.sent.clear();
                peer.photo.queued = peer.photo.queued.filter(|r| r.author == self.m.me.device);
            }
        }
    }

    // Retained contacts have a verified server grant. A roster entry alone
    // cannot establish the author's rights or authorize a third party.
    fn cache_scope(&self, peer: PublicKey, author: PublicKey) -> bool {
        author != peer
            && author != self.m.me.device
            && !self.m.trust.paused(author)
            && self.photo_link(peer)
            && self.peers[&peer].photo.cached
            && self.m.contacts.items.get(&author).is_some_and(|c| {
                c.permit.device == author
                    && self.m.directory.charter.permits(&c.permit)
                    && self.m.me.overlaps(&c.permit)
                    && self.peers[&peer].permit.overlaps(&c.permit)
            })
    }

    // One changed revision per tick per link. Send the signed replacement
    // even if bytes are pending so an older thumbnail can be retired now.
    fn announce_cached(&mut self, to: PublicKey) {
        let link = &self.peers[&to].photo;
        if !self.photos.sharing || !link.cached {
            return;
        }
        for (&author, record) in &self.m.photos {
            let available = record
                .hash
                .is_some_and(|h| self.photos.received.contains_key(&h));
            let state = (record.version, available);
            if link.sent.get(&author) == Some(&state) || !self.cache_scope(to, author) {
                continue;
            }
            let update = record.signed.clone();
            self.peers
                .get_mut(&to)
                .unwrap()
                .photo
                .sent
                .insert(author, state);
            self.send(
                to,
                Op::PhotoCached {
                    author,
                    update,
                    available,
                },
            );
            break;
        }
    }

    pub(in crate::engine) fn receive_cached_update(
        &mut self,
        from: PublicKey,
        author: PublicKey,
        update: Signed,
        available: bool,
    ) -> Result<()> {
        // Contact discovery and permission changes can cross an offer.
        if !self.cache_scope(from, author) {
            return Ok(());
        }
        let record = Record::open(self.info.server, author, update)?;
        ensure!(
            !available || record.hash.is_some(),
            "Removed photo marked available"
        );
        self.accept_record(from, author, record, available)
    }

    pub(in crate::engine) fn serve_cached_photo(
        &mut self,
        from: PublicKey,
        author: PublicKey,
        version: u64,
    ) -> Result<()> {
        ensure!(version > 0, "Invalid photo version");
        if self.photos.sharing && self.cache_scope(from, author) {
            let link = &mut self.peers.get_mut(&from).unwrap().photo;
            if link.sent.get(&author) == Some(&(version, true)) && link.queued.is_none() {
                link.queued = Some(Request { author, version });
            }
        }
        Ok(())
    }

    pub(in crate::engine) fn receive_cached_photo(
        &mut self,
        from: PublicKey,
        author: PublicKey,
        version: u64,
        png: &str,
    ) -> Result<()> {
        ensure!(version > 0, "Invalid photo version");
        if self.cache_scope(from, author) {
            self.accept_data(from, Request { author, version }, png)?;
        }
        Ok(())
    }

    fn reply_photo(&mut self, to: PublicKey) {
        let link = &mut self.peers.get_mut(&to).unwrap().photo;
        if !due(link.last_response) {
            return;
        }
        let Some(Request { author, version }) = link.queued.take() else {
            return;
        };
        let Some(record) = self.m.photos.get(&author).filter(|r| r.version == version) else {
            return;
        };
        let reply = if author == self.m.me.device {
            let Some(local) = &self.photos.local else {
                return;
            };
            if self.photos.publication != Publication::Ready || record.hash != Some(local.sha256())
            {
                return;
            }
            Op::PhotoData {
                version,
                png: encode(local.png()),
            }
        } else {
            // Authorization, the sharing switch and the exact revision must
            // still hold at send time, including after a queued response.
            if !self.photos.sharing || !self.cache_scope(to, author) {
                return;
            }
            let Some(photo) = self.member_photo(author) else {
                return;
            };
            Op::PhotoCacheData {
                author,
                version,
                png: encode(photo.png()),
            }
        };
        self.peers.get_mut(&to).unwrap().photo.last_response = Some(Instant::now());
        self.send(to, reply);
    }

    fn request_photo(&mut self, from: PublicKey, direct: bool) {
        let link = &self.peers[&from].photo;
        if link.requested.is_some() || !due(link.last_request) {
            return;
        }
        for (&author, source) in &link.sources {
            if direct != (author == from)
                || source
                    .last_attempt
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(20))
                || !direct && !self.cache_scope(from, author)
            {
                continue;
            }
            let version = source.version;
            let Some(hash) = self
                .m
                .photos
                .get(&author)
                .filter(|r| r.version == version)
                .and_then(|r| r.hash)
            else {
                continue;
            };
            if self.photos.received.contains_key(&hash)
                || self.photos.cache.as_ref().is_some_and(|c| c.busy(&hash))
                || self.peers.values().any(|p| {
                    p.photo.requested.is_some_and(|r| {
                        self.m
                            .photos
                            .get(&r.author)
                            .is_some_and(|record| record.hash == Some(hash))
                    })
                })
            {
                continue;
            }
            let link = &mut self.peers.get_mut(&from).unwrap().photo;
            link.requested = Some(Request { author, version });
            link.last_request = Some(Instant::now());
            link.sources.get_mut(&author).unwrap().last_attempt = link.last_request;
            self.send(
                from,
                if direct {
                    Op::PhotoGet { version }
                } else {
                    Op::PhotoCacheGet { author, version }
                },
            );
            break;
        }
    }

    pub(super) fn exchange_photos(&mut self) {
        let keys: Vec<_> = self
            .peers
            .keys()
            .copied()
            .filter(|&k| self.photo_link(k))
            .collect();
        for &key in &keys {
            self.announce_cached(key);
            self.reply_photo(key);
            let link = &mut self.peers.get_mut(&key).unwrap().photo;
            // A helper can stop sharing without dropping its connection.
            // Give other sources a turn, then back off this one until retry.
            if link
                .last_request
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(5))
            {
                link.requested = None;
            }
        }
        if self.photos.downloads {
            for direct in [true, false] {
                for &key in &keys {
                    self.request_photo(key, direct);
                }
            }
        }
    }
}
