//! The existing vault encrypts this manifest with the server scope and stores
//! only explicitly submitted, approved or privately received objects here.
use super::*;
use collective::{MAX_APPROVED, MAX_IMAGE, MAX_PENDING, Snapshot};

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub(in crate::platform::peers::files) struct GalleryFiles {
    journal: String,
    pub(in crate::platform::peers::files) images: BTreeSet<String>,
}

impl GalleryFiles {
    pub(in crate::platform::peers::files) fn valid(&self) -> bool {
        self.journal.len() <= 64 * 1024
            && self.images.len() <= MAX_APPROVED + MAX_PENDING
            && self.images.iter().all(|k| valid(k))
    }
}

struct GalleryStore {
    local: LocalVault,
    checked: BTreeSet<String>,
}

impl LocalVault {
    pub(crate) fn gallery_store(&self) -> Box<dyn collective::Store> {
        Box::new(GalleryStore {
            local: self.clone(),
            checked: BTreeSet::new(),
        })
    }
}

impl collective::Store for GalleryStore {
    fn load(&mut self, server: PublicKey) -> Result<Snapshot> {
        let _dir = folder::DIRECTORY.read_recursive();
        let _cache = CACHE.lock();
        self.checked.clear();
        let store = Store::load(&self.local)?;
        let Some(saved) = store
            .indexes
            .get(&scope(Some(server)))
            .and_then(|i| i.gallery.as_ref())
        else {
            return Ok(Snapshot::default());
        };
        let mut images = Vec::new();
        for key in &saved.images {
            if let Ok(bytes) = store.read_object(key)
                && bytes.len() <= MAX_IMAGE
            {
                self.checked.insert(key.clone());
                images.push(bytes.into());
            }
        }
        Ok(Snapshot {
            journal: saved.journal.as_bytes().to_vec(),
            images,
        })
    }

    fn save(&mut self, server: PublicKey, snapshot: &Snapshot) -> Result<()> {
        ensure!(
            snapshot.journal.len() <= 64 * 1024
                && snapshot.images.len() <= MAX_APPROVED + MAX_PENDING
                && snapshot.images.iter().all(|im| im.len() <= MAX_IMAGE),
            "Galeria de fundos muito grande."
        );
        let journal = String::from_utf8(snapshot.journal.clone())?;
        let keys: Vec<_> = snapshot
            .images
            .iter()
            .map(|im| blake3::hash(im).to_hex().to_string())
            .collect();
        let _dir = folder::DIRECTORY.read_recursive();
        let _cache = CACHE.lock();
        ensure!(self.local.exists(server), "Servidor indisponível.");
        let id = scope(Some(server));
        let mut store = Store::load(&self.local)?;
        for (key, data) in keys.iter().zip(&snapshot.images) {
            // Avoid decrypting every verified image on each change to the
            // presentation. Broken and missing objects must still be repaired.
            if !self.checked.contains(key)
                || !store.sizes.contains_key(key)
                || !store
                    .indexes
                    .get(&id)
                    .and_then(|i| i.gallery.as_ref())
                    .is_some_and(|g| g.images.contains(key))
            {
                store.put(data)?;
            }
        }
        let images: BTreeSet<_> = keys.into_iter().collect();
        store.indexes.entry(id).or_default().gallery = Some(GalleryFiles {
            journal,
            images: images.clone(),
        });
        store.commit()?;
        self.checked = images;
        Ok(())
    }
}
