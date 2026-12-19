//! A matching object in another server is never authority to read a clip.
use super::*;
pub(super) mod import;
use peer_rooms::soundboard::{Clip, Store as SoundStore};

impl SoundStore for LocalVault {
    fn load(&mut self, server: PublicKey, hash: [u8; 32]) -> Result<Option<Clip>> {
        let _dir = folder::DIRECTORY.read_recursive();
        let _cache = CACHE.lock();
        ensure!(self.exists(server), "Servidor ausente.");
        let id = scope(Some(server));
        let mut store = Store::load(self)?;
        store.trim(now(), u64::from(store.policy.mib) * 1024 * 1024);
        let Some(index) = store.indexes.get(&id) else {
            return Ok(None);
        };
        let data = if let Some((key, _)) = index.originals.iter().find(|(_, h)| **h == hash) {
            store.read_object(key)?
        } else {
            let key = index
                .cache
                .iter()
                .find(|(_, c)| c.kind == Kind::Sound && c.remote == Some(hash))
                .map(|(k, _)| k.clone());
            let Some(key) = key else { return Ok(None) };
            let data = store.cached(&id, &key);
            if data.is_none() {
                store.indexes.get_mut(&id).unwrap().cache.remove(&key);
            }
            store.commit()?;
            let Some(data) = data else { return Ok(None) };
            data
        };
        let clip = Clip::from_bytes(data)?;
        ensure!(clip.sha256() == hash, "Conteúdo local inválido.");
        Ok(Some(clip))
    }

    fn inventory(&mut self, server: PublicKey) -> Result<Option<Vec<[u8; 32]>>> {
        let _dir = folder::DIRECTORY.read_recursive();
        let _cache = CACHE.lock();
        ensure!(self.exists(server), "Servidor ausente.");
        let mut store = Store::load(self)?;
        store.trim(now(), u64::from(store.policy.mib) * 1024 * 1024);
        // A local index is only a hint. The worker verifies objects before
        // advertising them and load() validates each actual use again.
        let mut hashes = Vec::new();
        if let Some(index) = store.indexes.get(&scope(Some(server))) {
            hashes.extend(
                index
                    .originals
                    .iter()
                    .filter(|(key, _)| store.sizes.contains_key(*key))
                    .map(|(_, hash)| *hash),
            );
            hashes.extend(
                index
                    .cache
                    .values()
                    .filter(|copy| copy.kind == Kind::Sound)
                    .filter_map(|copy| copy.remote),
            );
        }
        Ok(Some(hashes))
    }

    fn verify(&mut self, server: PublicKey, hashes: &[[u8; 32]]) -> Result<Vec<[u8; 32]>> {
        let _dir = folder::DIRECTORY.read_recursive();
        let _cache = CACHE.lock();
        ensure!(self.exists(server), "Servidor ausente.");
        let mut store = Store::load(self)?;
        store.trim(now(), u64::from(store.policy.mib) * 1024 * 1024);
        let Some(index) = store.indexes.get(&scope(Some(server))) else {
            return Ok(Vec::new());
        };
        // Read through this server's references only. Unlike playback, a
        // library scan must never count as use or keep expired files alive.
        let cached = index
            .cache
            .iter()
            .filter_map(|(key, entry)| (entry.kind == Kind::Sound).then_some((key, entry.remote?)));
        let mut verified = Vec::new();
        for (key, hash) in index.originals.iter().map(|(k, h)| (k, *h)).chain(cached) {
            if hashes.contains(&hash)
                && !verified.contains(&hash)
                && let Ok(clip) = store.read_object(key).and_then(Clip::from_bytes)
                && clip.sha256() == hash
            {
                verified.push(hash);
            }
        }
        Ok(verified)
    }

    fn store(&mut self, server: PublicKey, clip: &Clip, original: bool) -> Result<()> {
        let _dir = folder::DIRECTORY.read_recursive();
        let _cache = CACHE.lock();
        ensure!(self.exists(server), "Servidor ausente.");
        let id = scope(Some(server));
        let mut store = Store::load(self)?;
        if original {
            let key = store.put(clip.bytes())?;
            store
                .indexes
                .entry(id)
                .or_default()
                .originals
                .insert(key, clip.sha256());
        } else {
            let key = store.cache(&id, clip.bytes(), Kind::Sound, None)?;
            store
                .indexes
                .get_mut(&id)
                .unwrap()
                .cache
                .get_mut(&key)
                .unwrap()
                .remote = Some(clip.sha256());
        }
        store.commit()
    }

    fn retain(
        &mut self,
        server: PublicKey,
        originals: &[[u8; 32]],
        active: &[[u8; 32]],
    ) -> Result<()> {
        let _dir = folder::DIRECTORY.read_recursive();
        let _cache = CACHE.lock();
        let mut store = Store::load(self)?;
        if let Some(index) = store.indexes.get_mut(&scope(Some(server))) {
            let before = index.originals.len() + index.cache.len();
            index.originals.retain(|_, h| originals.contains(h));
            index.cache.retain(|_, c| {
                c.kind != Kind::Sound || c.remote.is_none_or(|h| active.contains(&h))
            });
            if before != index.originals.len() + index.cache.len() {
                return store.commit();
            }
        }
        Ok(())
    }
}
