//! Optional, direct-only profile photos. The link authenticates the sender,
//! the signed record binds the content to one author and server, and only a
//! request for our current revision can obtain bytes.
use super::*;
use crate::{
    Photo,
    identity::{Signed, decode, digest, encode},
    photo::{MAX_PNG, Record},
};
mod cache;
use cache::Cache;

#[derive(Default)]
pub(super) struct Link {
    offered: bool,
    announced: Option<u64>,
    requested: bool,
    last_request: Option<Instant>,
    queued: bool,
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
                p.photo.queued = false;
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
        let version = record.version;
        if let Some(old) = self.m.photos.get(&from) {
            if version < old.version {
                return Ok(());
            }
            if version == old.version {
                ensure!(record.hash == old.hash, "Conflicting photo revision");
                // An equal record freshly received over a new link confirms
                // the source is available. Replays never reset a request.
                self.peers.get_mut(&from).unwrap().photo.announced = Some(version);
                return Ok(());
            }
        }
        let link = &mut self.peers.get_mut(&from).unwrap().photo;
        link.announced = Some(version);
        link.requested = false;
        if let Some(hash) = record.hash
            && !self.photos.received.contains_key(&hash)
            && let Some(cache) = &mut self.photos.cache
        {
            cache.read(hash);
        }
        self.m.photos.insert(from, record);
        self.dirty = true;
        self.prune_photos();
        self.refresh();
        Ok(())
    }

    pub(super) fn download_photos(&mut self, on: bool) {
        self.photos.downloads = on;
        if !on {
            for p in self.peers.values_mut() {
                p.photo.requested = false;
            }
        }
    }

    pub(super) fn member_photo(&self, key: PublicKey) -> Option<Photo> {
        let hash = self.m.photos.get(&key)?.hash?;
        self.photos.received.get(&hash).cloned()
    }

    pub(super) fn prune_photos(&mut self) {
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
        if self.photos.publication == Publication::Ready
            && self.photos.local.is_some()
            && self
                .m
                .photos
                .get(&self.key.public())
                .is_some_and(|r| r.version == version)
        {
            self.peers.get_mut(&from).unwrap().photo.queued = true;
        }
        Ok(())
    }

    pub(super) fn receive_photo(&mut self, from: PublicKey, version: u64, png: &str) -> Result<()> {
        ensure!(
            version > 0 && self.photo_link(from),
            "Unexpected photo data"
        );
        let link = &mut self.peers.get_mut(&from).unwrap().photo;
        if !self.photos.downloads || !link.requested || link.announced != Some(version) {
            // A previous response may cross a removal or a local opt-out.
            return Ok(());
        }
        let Some(hash) = self
            .m
            .photos
            .get(&from)
            .filter(|r| r.version == version)
            .and_then(|r| r.hash)
        else {
            return Ok(());
        };
        ensure!(png.len() <= (MAX_PNG * 4).div_ceil(3), "Photo too large");
        let bytes = decode(png)?;
        ensure!(digest(&bytes) == hash, "Photo digest mismatch");
        let photo = Photo::from_png(bytes)?;
        link.requested = false;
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
        let due =
            |last: Option<Instant>| last.is_none_or(|t| t.elapsed() >= Duration::from_millis(650));
        for key in self.peers.keys().copied().collect::<Vec<_>>() {
            if !self.photo_link(key) {
                continue;
            }
            let link = &mut self.peers.get_mut(&key).unwrap().photo;
            if self.photos.downloads
                && !link.requested
                && due(link.last_request)
                && let Some(record) = self.m.photos.get(&key)
                && link.announced == Some(record.version)
                && let Some(hash) = record.hash
                && !self.photos.received.contains_key(&hash)
                && !self.photos.cache.as_ref().is_some_and(|c| c.busy(&hash))
            {
                link.requested = true;
                link.last_request = Some(Instant::now());
                self.send(
                    key,
                    Op::PhotoGet {
                        version: record.version,
                    },
                );
            }
            let link = &mut self.peers.get_mut(&key).unwrap().photo;
            if link.queued
                && due(link.last_response)
                && self.photos.publication == Publication::Ready
                && let Some(local) = &self.photos.local
                && let Some(record) = self.m.photos.get(&self.m.me.device)
                && record.hash == Some(local.sha256())
            {
                link.queued = false;
                link.last_response = Some(Instant::now());
                self.send(
                    key,
                    Op::PhotoData {
                        version: record.version,
                        png: encode(local.png()),
                    },
                );
            }
        }
    }
}
