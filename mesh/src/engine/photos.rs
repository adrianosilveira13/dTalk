//! Optional profile photos. The authenticated link identifies the source,
//! while only the author can sign a revision for this membership.
use super::*;
use crate::{
    Photo,
    identity::{Signed, decode, digest, encode},
    photo::{MAX_PNG, Record},
};
mod cache;
mod exchange;
#[cfg(test)]
mod tests;
use cache::Cache;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Request {
    author: PublicKey,
    version: u64,
}

struct Source {
    version: u64,
    last_attempt: Option<Instant>,
}

#[derive(Default)]
pub(super) struct Link {
    offered: bool,
    cached: bool,
    // Entries are restricted to verified contacts under the current charter.
    sent: BTreeMap<PublicKey, (u64, bool)>,
    sources: BTreeMap<PublicKey, Source>,
    requested: Option<Request>,
    last_request: Option<Instant>,
    queued: Option<Request>,
    last_response: Option<Instant>,
}

#[derive(PartialEq)]
enum Publication {
    Unset,
    Saving,
    Ready,
}

pub(super) struct Session {
    pub(super) downloads: bool,
    pub(super) sharing: bool,
    pub(super) local: Option<Photo>,
    publication: Publication,
    received: HashMap<[u8; 32], Photo>,
    cache: Option<Cache>,
}

impl Session {
    pub(super) fn new(vault: &dyn Vault, m: &Membership) -> Self {
        let mut cache = vault
            .photo_cache()
            .and_then(|store| Cache::new(store, m.me.server));
        if let Some(c) = &mut cache {
            for (author, record) in &m.photos {
                if *author != m.me.device
                    && let Some(hash) = record.hash
                {
                    c.read(hash);
                }
            }
        }
        Self {
            downloads: vault.download_photos(),
            sharing: vault.share_cached_photos(),
            local: None,
            publication: Publication::Unset,
            received: HashMap::new(),
            cache,
        }
    }

    pub(super) fn saving(&self) -> bool {
        self.publication == Publication::Saving
    }
}

impl Engine<'_> {
    fn photo_link(&self, key: PublicKey) -> bool {
        let charter = &self.m.directory.charter;
        !self.ended
            && charter.permits(&self.m.me)
            && self.peers.get(&key).is_some_and(|p| {
                p.photo.offered
                    && p.permit.device == key
                    && self.m.me.overlaps(&p.permit)
                    && charter.permits(&p.permit)
            })
    }

    pub(super) fn negotiate_photos(&mut self, key: PublicKey) {
        if let Some(p) = self.peers.get_mut(&key)
            && !p.photo.offered
        {
            p.photo.offered = true;
            self.send(
                key,
                Op::Ping {
                    nonce: crate::wire::PHOTO_CACHE_OFFER,
                },
            );
            self.announce_photo(key);
        }
    }

    fn announce_photo(&mut self, to: PublicKey) {
        if self.photos.publication == Publication::Ready
            && self.photo_link(to)
            && let Some(own) = self.m.photos.get(&self.key.public())
        {
            self.send(
                to,
                Op::PhotoUpdate {
                    update: own.signed.clone(),
                },
            );
        }
    }

    pub(super) fn set_photo(&mut self, image: Option<Photo>) -> Result<()> {
        let me = self.key.public();
        let old = self.m.photos.get(&me);
        let hash = image.as_ref().map(Photo::sha256);
        let changed = old.and_then(|r| r.hash) != hash;
        if !changed && self.photos.publication == Publication::Ready {
            return Ok(());
        }
        // The app must explicitly reload the current local selection. Never
        // publish a stale digest from the snapshot while the disk is loading.
        if changed {
            let prior = old.map_or(0, |r| r.version);
            let version = prior
                .checked_add(1)
                .context("Versão da foto esgotada.")?
                .max(now());
            let record = Record::create(self.info.server, &self.key, version, image.as_ref())?;
            self.m.photos.insert(me, record);
            for p in self.peers.values_mut() {
                p.photo.queued = p.photo.queued.filter(|r| r.author != me);
            }
        }
        self.photos.local = image;
        let needs_save = changed || self.photos.saving();
        self.photos.publication = Publication::Saving;
        if needs_save {
            // A restart must never reuse a published revision for new bytes.
            self.dirty = true;
            self.start_backup()?;
        } else {
            self.confirm_photo();
        }
        Ok(())
    }

    pub(super) fn confirm_photo(&mut self) {
        if self.photos.saving() {
            self.photos.publication = Publication::Ready;
            for key in self.peers.keys().copied().collect::<Vec<_>>() {
                self.announce_photo(key);
            }
        }
    }

    pub(super) fn receive_photo_update(&mut self, from: PublicKey, update: Signed) -> Result<()> {
        ensure!(self.photo_link(from), "Photo link not authorized");
        let record = Record::open(self.info.server, from, update)?;
        let available = record.hash.is_some();
        self.accept_record(from, from, record, available)
    }

    fn accept_record(
        &mut self,
        from: PublicKey,
        author: PublicKey,
        record: Record,
        available: bool,
    ) -> Result<()> {
        let version = record.version;
        let old = self.m.photos.get(&author);
        if let Some(old) = old {
            if version < old.version {
                return Ok(());
            }
            ensure!(
                version != old.version || record.hash == old.hash,
                "Conflicting photo revision"
            );
        }
        let changed = old.is_none_or(|r| r.version != version);
        if changed {
            if let Some(hash) = record.hash
                && !self.photos.received.contains_key(&hash)
                && let Some(cache) = &mut self.photos.cache
            {
                cache.read(hash);
            }
            self.m.photos.insert(author, record);
            self.dirty = true;
            self.prune_photos();
            self.refresh();
        }
        // An equal revision on a different link adds an independent source.
        // Repeated advertisements cannot bypass the download backoff.
        let link = &mut self.peers.get_mut(&from).unwrap().photo;
        if available {
            link.sources.entry(author).or_insert(Source {
                version,
                last_attempt: None,
            });
        } else {
            link.sources.remove(&author);
            link.requested = link.requested.filter(|r| r.author != author);
        }
        Ok(())
    }

    pub(super) fn download_photos(&mut self, on: bool) {
        self.photos.downloads = on;
        if !on {
            for p in self.peers.values_mut() {
                p.photo.requested = None;
                for source in p.photo.sources.values_mut() {
                    source.last_attempt = None;
                }
            }
        }
    }

    pub(super) fn member_photo(&self, key: PublicKey) -> Option<Photo> {
        if self.m.trust.paused(key) {
            return None;
        }
        let hash = self.m.photos.get(&key)?.hash?;
        self.photos.received.get(&hash).cloned()
    }

    pub(super) fn prune_photos(&mut self) {
        let current = |author: &PublicKey, version| {
            self.m
                .photos
                .get(author)
                .is_some_and(|r| r.version == version)
        };
        for peer in self.peers.values_mut() {
            let link = &mut peer.photo;
            link.sent.retain(|k, (v, _)| current(k, *v));
            link.sources.retain(|k, s| current(k, s.version));
            link.requested = link.requested.filter(|r| current(&r.author, r.version));
            link.queued = link.queued.filter(|r| current(&r.author, r.version));
        }
        self.photos.received.retain(|hash, _| {
            self.m
                .photos
                .iter()
                .any(|(k, r)| *k != self.m.me.device && r.hash == Some(*hash))
        });
    }

    pub(super) fn serve_photo(&mut self, from: PublicKey, version: u64) -> Result<()> {
        ensure!(
            version > 0 && self.photo_link(from),
            "Unexpected photo request"
        );
        let author = self.m.me.device;
        if self.photos.publication == Publication::Ready
            && self.photos.local.is_some()
            && self
                .m
                .photos
                .get(&author)
                .is_some_and(|r| r.version == version)
        {
            self.peers.get_mut(&from).unwrap().photo.queued = Some(Request { author, version });
        }
        Ok(())
    }

    pub(super) fn receive_photo(&mut self, from: PublicKey, version: u64, png: &str) -> Result<()> {
        ensure!(
            version > 0 && self.photo_link(from),
            "Unexpected photo data"
        );
        self.accept_data(
            from,
            Request {
                author: from,
                version,
            },
            png,
        )
    }

    fn accept_data(&mut self, from: PublicKey, request: Request, png: &str) -> Result<()> {
        let link = &mut self.peers.get_mut(&from).unwrap().photo;
        if !self.photos.downloads || link.requested != Some(request) {
            // An old response can cross a removal, a retry or a local opt-out.
            return Ok(());
        }
        let Some(hash) = self
            .m
            .photos
            .get(&request.author)
            .filter(|r| r.version == request.version)
            .and_then(|r| r.hash)
        else {
            return Ok(());
        };
        ensure!(png.len() <= (MAX_PNG * 4).div_ceil(3), "Photo too large");
        let bytes = decode(png)?;
        ensure!(digest(&bytes) == hash, "Photo digest mismatch");
        let photo = Photo::from_png(bytes)?;
        link.requested = None;
        if let Some(cache) = &self.photos.cache {
            cache.store(photo.clone());
        }
        self.photos.received.insert(hash, photo);
        self.refresh();
        Ok(())
    }

    // One outstanding download and one coalesced reply per connection.
    // Pace large responses independently of the normal control token budget.
    pub(super) fn poll_photos(&mut self) {
        let mut changed = false;
        if let Some(cache) = &mut self.photos.cache {
            while let Some((hash, image)) = cache.next() {
                if let Some(image) = image
                    && self
                        .m
                        .photos
                        .iter()
                        .any(|(k, r)| *k != self.m.me.device && r.hash == Some(hash))
                {
                    self.photos.received.insert(hash, image);
                    changed = true;
                }
            }
        }
        if changed {
            self.refresh();
        }
        self.exchange_photos();
    }
}
