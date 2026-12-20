//! The portable archive names no paths. It has per-server indexes followed by
//! the exact set of objects they pin. A digest alone is never read authority.
use super::*;
use zeroize::Zeroizing;

pub(in crate::platform::peers) fn recovery_empty(vault: &LocalVault) -> Result<bool> {
    let _cache = CACHE.lock();
    let store = Store::load(vault)?;
    if store.indexes.keys().any(|scope| scope != HOME) {
        return Ok(false);
    }
    for key in store.pinned() {
        let _verified = Zeroizing::new(store.read_object(&key)?);
    }
    Ok(true)
}

/// Both indexes can legitimately point at the same image, e.g. the new PC's
/// home photo and the restored override. Verify both ciphertexts independently.
pub(in crate::platform::peers) fn matching_object(first: &Path, second: &Path) -> Result<bool> {
    let Some(key) = first
        .file_stem()
        .and_then(|k| k.to_str())
        .filter(|k| valid(k))
    else {
        return Ok(false);
    };
    if first.extension().is_none_or(|e| e != "mgb") || second.file_name() != first.file_name() {
        return Ok(false);
    }
    for path in [first, second] {
        let data = Zeroizing::new(read(path, object_purpose(key).as_bytes())?);
        if blake3::hash(&data).to_hex().as_str() != key {
            return Ok(false);
        }
    }
    Ok(true)
}

#[derive(Default)]
struct Use {
    photo: bool,
    wallpaper: bool,
    gallery: bool,
    sound: Option<[u8; 32]>,
}

pub(in crate::platform::peers) struct RecoveryFiles {
    store: Store,
    objects: BTreeMap<String, Use>,
    index_bytes: usize,
}

impl RecoveryFiles {
    pub(in crate::platform::peers) const MAX_BYTES: usize = LIMIT;
    const MAX_FILES: usize = 8192;
    const MAX_INDEXES: usize = 32 * 1024 * 1024;

    /// The caller holds DIRECTORY. No cache lock is held while streaming a
    /// large backup. A concurrent removal fails the backup instead of silently
    /// omitting an object. Existing objects are immutable under their digest.
    pub(in crate::platform::peers) fn read(vault: &LocalVault) -> Result<Self> {
        let _cache = CACHE.lock();
        let mut store = Store::load(vault)?;
        store.original.clear();
        store.indexes.remove(HOME);
        for index in store.indexes.values_mut() {
            index.cache.clear();
        }
        Ok(Self {
            store,
            objects: BTreeMap::new(),
            index_bytes: 0,
        })
    }

    pub(in crate::platform::peers) fn staging(vault: &LocalVault) -> Result<Self> {
        let store = Store::load(vault)?;
        ensure!(
            store.indexes.is_empty() && store.sizes.is_empty(),
            "Pasta de preparação ocupada."
        );
        Ok(Self {
            store,
            objects: BTreeMap::new(),
            index_bytes: 0,
        })
    }

    fn include(&mut self, index: &Index, bytes: usize) -> Result<()> {
        self.index_bytes += bytes;
        ensure!(
            self.index_bytes <= Self::MAX_INDEXES,
            "Índices muito grandes."
        );
        ensure!(
            index.valid() && index.cache.is_empty(),
            "Índice de mídia inválido."
        );
        if let Photo::Selected(key) = &index.photo {
            self.objects.entry(key.clone()).or_default().photo = true;
        }
        for key in index.backgrounds.values().flat_map(wall::Wallpaper::keys) {
            self.objects.entry(key.clone()).or_default().wallpaper = true;
        }
        if let Some(gallery) = &index.gallery {
            for key in &gallery.images {
                self.objects.entry(key.clone()).or_default().gallery = true;
            }
        }
        for (key, digest) in &index.originals {
            let usage = self.objects.entry(key.clone()).or_default();
            ensure!(
                usage.sound.is_none_or(|d| d == *digest),
                "Gravação inconsistente."
            );
            usage.sound = Some(*digest);
        }
        ensure!(
            self.objects.len() <= Self::MAX_FILES,
            "Há arquivos demais para uma cópia."
        );
        Ok(())
    }

    pub(in crate::platform::peers) fn take_index(
        &mut self,
        server: PublicKey,
    ) -> Result<Zeroizing<Vec<u8>>> {
        let index = self
            .store
            .indexes
            .remove(&scope(Some(server)))
            .unwrap_or_default();
        let data = Zeroizing::new(serde_json::to_vec(&index)?);
        self.include(&index, data.len())?;
        Ok(data)
    }

    pub(in crate::platform::peers) fn put_index(
        &mut self,
        server: PublicKey,
        data: &[u8],
    ) -> Result<()> {
        let index: Index = serde_json::from_slice(data)?;
        self.include(&index, data.len())?;
        ensure!(
            self.store
                .indexes
                .insert(scope(Some(server)), index)
                .is_none(),
            "Servidor repetido."
        );
        Ok(())
    }

    pub(in crate::platform::peers) fn keys(&self) -> Vec<String> {
        self.objects.keys().cloned().collect()
    }

    fn validate(&self, key: &str, data: &[u8]) -> Result<()> {
        let usage = self.objects.get(key).context("Arquivo sem referência.")?;
        ensure!(
            blake3::hash(data).to_hex().as_str() == key,
            "Arquivo incorreto."
        );
        if let Some(digest) = usage.sound {
            let clip = peer_rooms::soundboard::Clip::from_bytes(data.to_vec())?;
            ensure!(digest == clip.sha256(), "Gravação incorreta.");
        }
        if usage.gallery {
            peer_rooms::wall::Picture::from_jpeg(data.into())?;
        }
        if usage.photo || usage.wallpaper {
            let image = photo::decode_image(data, usage.wallpaper)?;
            ensure!(
                !usage.photo || (image.width(), image.height()) == (PHOTO_SIDE, PHOTO_SIDE),
                "Foto inválida."
            );
        }
        Ok(())
    }

    pub(in crate::platform::peers) fn get(&self, key: &str) -> Result<Zeroizing<Vec<u8>>> {
        let data = Zeroizing::new(self.store.read_object(key)?);
        self.validate(key, &data)?;
        Ok(data)
    }

    pub(in crate::platform::peers) fn put(&mut self, key: &str, data: &[u8]) -> Result<()> {
        self.validate(key, data)?;
        ensure!(self.store.put(data)? == key, "Objeto incorreto.");
        let check = Zeroizing::new(self.store.read_object(key)?);
        ensure!(check.as_slice() == data, "Objeto incompleto.");
        Ok(())
    }

    pub(in crate::platform::peers) fn finish(mut self, vault: &LocalVault) -> Result<()> {
        ensure!(
            self.store.pinned() == self.store.sizes.keys().cloned().collect(),
            "Arquivos de recuperação incompletos."
        );
        self.store.commit()?;
        let check = Store::load(vault)?;
        ensure!(
            check.indexes == self.store.indexes && check.sizes == self.store.sizes,
            "Índice incompleto."
        );
        Ok(())
    }
}
