//! Per-server, DPAPI-bound indexes are the only way to look up files.
//! Identical bytes share an encrypted object. The cache budget counts each
//! unpinned object once, independently of how many memberships refer to it.
use super::*;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

mod photo;
mod sounds;
pub mod wall;
pub use photo::{SIDE as PHOTO_SIDE, load_photo, pixels};
pub use sounds::import::import_sound;
#[cfg(test)]
mod tests;

static SOUND_GENERATION: AtomicU64 = AtomicU64::new(0);
pub fn sound_generation() -> u64 {
    SOUND_GENERATION.load(Ordering::Relaxed)
}

const BASE: &str = "Arquivos";
const OBJECTS: &str = "objetos";
const HOME: &str = "perfil";
const INDEX_FILE: &str = "indice.mfi";
const LIMIT: usize = 4 * 1024 * 1024;
const PREFS: &[u8] = b"Manga/cache/preferences/1";
static CACHE: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct Policy {
    pub mib: u32,
    pub days: u32,
}
impl Default for Policy {
    fn default() -> Self {
        Self { mib: 256, days: 30 }
    }
}
impl Policy {
    pub const SIZES: [u32; 8] = [16, 32, 64, 128, 256, 512, 1024, 2048];
    pub const PERIODS: [u32; 7] = [1, 3, 7, 14, 30, 60, 90];
    fn validate(self) -> Result<Self> {
        ensure!(
            Self::SIZES.contains(&self.mib) && Self::PERIODS.contains(&self.days),
            "Preferências de cache inválidas."
        );
        Ok(self)
    }
}

#[derive(Default, Debug)]
pub struct Usage {
    pub name: String,
    pub images: u64,
    pub sounds: u64,
    pub other: u64,
}
#[derive(Default)]
pub struct Report {
    pub policy: Policy,
    pub cached: u64,
    pub total: u64,
    pub servers: Vec<Usage>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Image,
    Sound,
    Other,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
struct Copy {
    kind: Kind,
    last_used: u64,
    // A thumbnail can be reused only for the exact authorized original.
    source: Option<String>,
    // Signed network digest. The local object name still uses BLAKE3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    remote: Option<[u8; 32]>,
}
#[derive(Default, Serialize, Deserialize, Clone, PartialEq, Eq)]
enum Photo {
    #[default]
    Inherit,
    BuiltIn,
    Selected(String),
}
#[derive(Default, Serialize, Deserialize, Clone, PartialEq, Eq)]
struct Index {
    photo: Photo,
    // Older versions promised local-only photos. Require a deliberate
    // choice before making any pre-existing thumbnail available to peers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shared: Option<bool>,
    cache: BTreeMap<String, Copy>,
    // Originals are separate from disposable previews, including when
    // multiple authors upload the same recording.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    originals: BTreeMap<String, [u8; 32]>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    backgrounds: BTreeMap<u32, wall::Wallpaper>,
    /// Explicitly shared gallery only. Never derive this from local backgrounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gallery: Option<wall::GalleryFiles>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn scope(server: Option<PublicKey>) -> String {
    server.map_or_else(
        || HOME.to_owned(),
        |k| blake3::hash(k.as_bytes()).to_hex().to_string(),
    )
}
fn valid(key: &str) -> bool {
    key.len() == 64
        && key
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
fn ordinary_dir(path: &Path) -> Result<()> {
    if !path.try_exists()? {
        fs::create_dir(path)?;
    }
    folder::ordinary(path, true)
}
fn read(path: &Path, purpose: &[u8]) -> Result<Vec<u8>> {
    folder::ordinary(path, false)?;
    let mut buf = Vec::new();
    fs::File::open(path)?
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut buf)?;
    ensure!(buf.len() <= LIMIT, "Arquivo de mídia muito grande.");
    Ok(open(&buf, purpose)?.to_vec())
}
fn index_purpose(id: &str) -> String {
    format!("Manga/files/index/1/{id}")
}
fn object_purpose(key: &str) -> String {
    format!("Manga/files/object/1/{key}")
}

// Never recurse into arbitrary user directories. This allowlist is shared by
// the verified folder migration, disk accounting and orphan collection.
pub(super) fn records(root: &Path) -> Result<Vec<PathBuf>> {
    let base = root.join(BASE);
    if !base.try_exists()? {
        return Ok(vec![]);
    }
    folder::ordinary(&base, true)?;
    let mut result = vec![];
    for entry in fs::read_dir(&base)? {
        let entry = entry?;
        let dir = entry.path();
        let name = entry.file_name();
        let id = name.to_string_lossy();
        if id == OBJECTS {
            folder::ordinary(&dir, true)?;
            for object in fs::read_dir(&dir)? {
                let file = object?.path();
                if file.extension().is_some_and(|e| e == "mgb")
                    && file.file_stem().and_then(|n| n.to_str()).is_some_and(valid)
                {
                    folder::ordinary(&file, false)?;
                    result.push(file);
                }
            }
        } else if id == HOME || valid(&id) {
            folder::ordinary(&dir, true)?;
            let index = dir.join(INDEX_FILE);
            if index.try_exists()? {
                folder::ordinary(&index, false)?;
                result.push(index);
            }
        }
    }
    Ok(result)
}

struct Store {
    base: PathBuf,
    policy: Policy,
    indexes: BTreeMap<String, Index>,
    original: BTreeMap<String, Index>,
    sizes: BTreeMap<String, u64>,
}

impl Store {
    fn load(vault: &LocalVault) -> Result<Self> {
        let policy = vault.file_policy()?;
        let root = vault.servers()?;
        if root.try_exists()? {
            folder::ordinary(&root, true)?;
        }
        let base = root.join(BASE);
        let mut indexes = BTreeMap::new();
        let mut sizes = BTreeMap::new();
        for file in records(&root)? {
            if file.ends_with(INDEX_FILE) {
                let id = file
                    .parent()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap();
                let index: Index =
                    serde_json::from_slice(&read(&file, index_purpose(id).as_bytes())?)?;
                ensure!(
                    index
                        .cache
                        .keys()
                        .chain(index.originals.keys())
                        .all(|k| valid(k))
                        && !matches!(&index.photo, Photo::Selected(k) if !valid(k))
                        && index.gallery.as_ref().is_none_or(wall::GalleryFiles::valid)
                        && index
                            .backgrounds
                            .iter()
                            .all(|(&room, wall)| room != 0 && wall.valid()),
                    "Índice de mídia inválido."
                );
                indexes.insert(id.to_owned(), index);
            } else {
                let key = file.file_stem().unwrap().to_str().unwrap();
                sizes.insert(key.to_owned(), fs::metadata(&file)?.len());
            }
        }
        Ok(Self {
            base,
            policy,
            original: indexes.clone(),
            indexes,
            sizes,
        })
    }

    fn object(&self, key: &str) -> PathBuf {
        self.base.join(OBJECTS).join(format!("{key}.mgb"))
    }
    fn read_object(&self, key: &str) -> Result<Vec<u8>> {
        ensure!(
            valid(key) && self.sizes.contains_key(key),
            "Arquivo indisponível."
        );
        let data = read(&self.object(key), object_purpose(key).as_bytes())?;
        ensure!(
            blake3::hash(&data).to_hex().as_str() == key,
            "Conteúdo local inválido."
        );
        Ok(data)
    }
    fn previously_managed(&self, key: &str) -> bool {
        self.original.values().any(|i| {
            i.cache.contains_key(key)
                || i.originals.contains_key(key)
                || i.gallery
                    .as_ref()
                    .is_some_and(|gallery| gallery.images.contains(key))
                || i.backgrounds.values().any(|w| w.keys().any(|k| k == key))
                || matches!(&i.photo, Photo::Selected(id) if id == key)
        })
    }

    fn put(&mut self, bytes: &[u8]) -> Result<String> {
        let key = blake3::hash(bytes).to_hex().to_string();
        if self.read_object(&key).is_err() {
            ensure!(
                !self.object(&key).try_exists()? || self.previously_managed(&key),
                "Há um arquivo desconhecido no destino da mídia."
            );
            self.ensure_base()?;
            ordinary_dir(&self.base.join(OBJECTS))?;
            let encrypted = protect(bytes, object_purpose(&key).as_bytes())?;
            ensure!(
                encrypted.len() <= LIMIT,
                "Arquivo muito grande para o cache."
            );
            replace(&self.object(&key), &encrypted)?;
            self.sizes.insert(key.clone(), encrypted.len() as u64);
        }
        Ok(key)
    }
    fn ensure_base(&self) -> Result<()> {
        ordinary_dir(self.base.parent().unwrap())?;
        ordinary_dir(&self.base)
    }
    fn cache(
        &mut self,
        id: &str,
        bytes: &[u8],
        kind: Kind,
        source: Option<String>,
    ) -> Result<String> {
        let key = self.put(bytes)?;
        let copy = self
            .indexes
            .entry(id.to_owned())
            .or_default()
            .cache
            .entry(key.clone())
            .or_insert(Copy {
                kind,
                last_used: now(),
                source: None,
                remote: None,
            });
        if source.is_some() {
            copy.source = source;
        }
        copy.last_used = now();
        Ok(key)
    }
    fn cached(&mut self, id: &str, key: &str) -> Option<Vec<u8>> {
        self.indexes.get(id)?.cache.get(key)?;
        let data = self.read_object(key).ok()?;
        self.indexes.get_mut(id)?.cache.get_mut(key)?.last_used = now();
        Some(data)
    }
    fn selected(&self, id: &str) -> Option<String> {
        match self.indexes.get(id).map(|i| &i.photo) {
            Some(Photo::Selected(key)) => Some(key.clone()),
            Some(Photo::BuiltIn) => None,
            _ if id != HOME => self.selected(HOME),
            _ => None,
        }
    }
    fn shared(&self, id: &str) -> bool {
        match self.indexes.get(id) {
            Some(index) if matches!(index.photo, Photo::Selected(_)) => index.shared == Some(true),
            Some(index) if index.photo == Photo::BuiltIn => false,
            _ => id != HOME && self.shared(HOME),
        }
    }
    fn pinned(&self) -> BTreeSet<String> {
        self.indexes
            .values()
            .filter_map(|i| match &i.photo {
                Photo::Selected(key) => Some(key.clone()),
                _ => None,
            })
            .chain(
                self.indexes
                    .values()
                    .flat_map(|i| i.originals.keys().cloned()),
            )
            .chain(
                self.indexes
                    .values()
                    .flat_map(|i| i.backgrounds.values())
                    .flat_map(|w| w.keys().cloned()),
            )
            .chain(
                self.indexes
                    .values()
                    .filter_map(|i| i.gallery.as_ref())
                    .flat_map(|gallery| gallery.images.iter().cloned()),
            )
            .collect()
    }

    fn trim(&mut self, time: u64, budget: u64) {
        let home = self.selected(HOME);
        let pinned = self.pinned();
        let mut recent = BTreeMap::<String, u64>::new();
        let max_age = u64::from(self.policy.days) * 86_400;
        for (id, index) in &mut self.indexes {
            // Delete superseded renditions, including inherited home photos.
            let current = match &index.photo {
                Photo::Selected(key) => Some(key),
                Photo::Inherit if id != HOME => home.as_ref(),
                _ => None,
            };
            index.cache.retain(|key, copy| {
                if copy.remote.is_some() && copy.source.as_ref() != current {
                    copy.source = None;
                }
                let keep = self.sizes.contains_key(key)
                    && time.saturating_sub(copy.last_used) < max_age
                    && copy.source.as_ref().is_none_or(|src| Some(src) == current);
                if keep && !pinned.contains(key) {
                    let last = recent.entry(key.clone()).or_default();
                    *last = (*last).max(copy.last_used);
                }
                keep
            });
        }
        let mut order: Vec<_> = recent.into_iter().collect();
        order.sort_unstable_by_key(|(_, last)| *last);
        let mut used: u64 = order.iter().map(|(key, _)| self.sizes[key]).sum();
        for (key, _) in order {
            if used <= budget {
                break;
            }
            for index in self.indexes.values_mut() {
                index.cache.remove(&key);
            }
            used -= self.sizes[&key];
        }
    }

    fn commit(&mut self) -> Result<()> {
        self.trim(now(), u64::from(self.policy.mib) * 1024 * 1024);
        self.indexes.retain(|_, i| {
            !i.cache.is_empty()
                || !i.originals.is_empty()
                || !i.backgrounds.is_empty()
                || i.gallery.is_some()
                || i.photo != Photo::Inherit
        });
        let mut keep = self.pinned();
        for (id, index) in &self.indexes {
            keep.extend(index.cache.keys().cloned());
            if self.original.get(id) != Some(index) {
                self.ensure_base()?;
                let dir = self.base.join(id);
                ordinary_dir(&dir)?;
                let data = protect(&serde_json::to_vec(index)?, index_purpose(id).as_bytes())?;
                ensure!(data.len() <= LIMIT, "Índice de arquivos cheio.");
                replace(&dir.join(INDEX_FILE), &data)?;
            }
        }
        for id in self
            .original
            .keys()
            .filter(|k| !self.indexes.contains_key(*k))
        {
            let dir = self.base.join(id);
            fs::remove_file(dir.join(INDEX_FILE))?;
            let _ = fs::remove_dir(dir);
        }
        // Delete objects only after every reference update is durable.
        for key in self.sizes.keys().filter(|k| !keep.contains(*k)) {
            // A matching filename alone is insufficient. Orphans from a
            // failed write still authenticate against the content digest.
            if self.previously_managed(key) || self.read_object(key).is_ok() {
                fs::remove_file(self.object(key))?;
            }
        }
        if self.original.iter().any(|(server, index)| {
            index.cache.iter().any(|(key, copy)| {
                copy.kind == Kind::Sound
                    && !self
                        .indexes
                        .get(server)
                        .is_some_and(|next| next.cache.contains_key(key))
            })
        }) {
            SOUND_GENERATION.fetch_add(1, Ordering::Relaxed);
        }
        self.sizes.retain(|key, _| keep.contains(key));
        Ok(())
    }
}

pub enum PhotoChange {
    Load,
    #[cfg(test)]
    Choose(PathBuf, bool),
    Cropped(image::RgbaImage, bool),
    Share(bool),
    Remove,
    Restore,
}

pub struct Portrait {
    pub image: Option<peer_rooms::Photo>,
    pub shared: bool,
    pub custom: bool,
    pub unavailable: bool,
}
pub enum Change {
    Inspect,
    Clear,
    Configure(Policy),
}

impl LocalVault {
    fn file_policy(&self) -> Result<Policy> {
        let path = self.0.join("Cache.mfp");
        if !path.try_exists()? {
            return Ok(Policy::default());
        }
        serde_json::from_slice::<Policy>(&read(&path, PREFS)?)?.validate()
    }

    pub fn photo(&self, server: Option<PublicKey>, action: PhotoChange) -> Result<Portrait> {
        // Decode the user's input outside both locks so it cannot delay a
        // profile save or a folder move. Cancelling never changes the index.
        let change = match action {
            #[cfg(test)]
            PhotoChange::Choose(ref path, _) => Some(photo::import(path)?),
            PhotoChange::Cropped(ref pixels, _) => Some(photo::cropped(pixels)?),
            _ => None,
        };
        let _dir = folder::DIRECTORY.read_recursive();
        let _cache = CACHE.lock();
        let id = scope(server);
        let mut store = Store::load(self)?;
        store.trim(now(), u64::from(store.policy.mib) * 1024 * 1024);
        let selection = match action {
            PhotoChange::Load => None,
            #[cfg(test)]
            PhotoChange::Choose(_, share) => Some((
                Photo::Selected(store.put(change.as_ref().unwrap())?),
                Some(share),
            )),
            PhotoChange::Cropped(_, share) => Some((
                Photo::Selected(store.put(change.as_ref().unwrap())?),
                Some(share),
            )),
            PhotoChange::Share(on) => {
                let key = store.selected(&id).context("Escolha uma foto primeiro.")?;
                Some((Photo::Selected(key), Some(on)))
            }
            PhotoChange::Remove if server.is_some() => Some((Photo::BuiltIn, None)),
            PhotoChange::Remove | PhotoChange::Restore => Some((Photo::Inherit, None)),
        };
        if let Some((next, shared)) = selection {
            let index = store.indexes.entry(id.clone()).or_default();
            index.photo = next;
            index.shared = shared;
        }
        let custom = store
            .indexes
            .get(&id)
            .is_some_and(|i| i.photo != Photo::Inherit);
        let selected = store.selected(&id);
        let mut image = None;
        if let Some(key) = selected.as_deref() {
            let hit = store.indexes.get(&id).and_then(|i| {
                i.cache
                    .iter()
                    .find_map(|(k, v)| (v.source.as_deref() == Some(key)).then(|| k.clone()))
            });
            image = hit
                .and_then(|hash| store.cached(&id, &hash))
                .and_then(|bytes| peer_rooms::Photo::from_png(bytes).ok());
            if image.is_none()
                && let Ok(bytes) = store.read_object(key)
                && let Ok(preview) = photo::preview(&bytes)
            {
                image = Some(peer_rooms::Photo::from_png(preview.clone())?);
                store.cache(&id, &preview, Kind::Image, Some(key.to_owned()))?;
            }
        }
        store.commit()?;
        Ok(Portrait {
            shared: store.shared(&id),
            unavailable: selected.is_some() && image.is_none(),
            image,
            custom,
        })
    }

    pub fn expire_files(&self) -> Result<()> {
        let _dir = folder::DIRECTORY.read_recursive();
        let _cache = CACHE.lock();
        Store::load(self)?.commit()
    }

    pub fn files(&self, change: Change) -> Result<Report> {
        let _dir = folder::DIRECTORY.read_recursive();
        let _cache = CACHE.lock();
        let mut store = Store::load(self)?;
        let (servers, _) = self.saved()?;
        match change {
            Change::Inspect => {}
            Change::Configure(policy) => {
                store.policy = policy.validate()?;
                replace(
                    &self.0.join("Cache.mfp"),
                    &protect(&serde_json::to_vec(&policy)?, PREFS)?,
                )?;
            }
            Change::Clear => {
                for index in store.indexes.values_mut() {
                    index.cache.clear();
                }
            }
        }
        store.commit()?;
        let pinned = store.pinned();
        let mut report = Report {
            policy: store.policy,
            total: store.sizes.values().sum(),
            cached: store
                .sizes
                .iter()
                .filter(|(key, _)| !pinned.contains(*key))
                .map(|(_, n)| n)
                .sum(),
            servers: Vec::new(),
        };
        let mut names = vec![(HOME.to_owned(), "Perfil geral".to_owned())];
        names.extend(servers.into_iter().map(|s| (scope(Some(s.server)), s.name)));
        for (id, name) in names {
            let mut usage = Usage {
                name,
                ..Default::default()
            };
            if let Some(index) = store.indexes.get(&id) {
                let mut items: BTreeMap<_, _> =
                    index.cache.iter().map(|(key, c)| (key, c.kind)).collect();
                if let Photo::Selected(key) = &index.photo {
                    items.insert(key, Kind::Image);
                }
                items.extend(index.originals.keys().map(|k| (k, Kind::Sound)));
                for wall in index.backgrounds.values() {
                    items.extend(wall.keys().map(|k| (k, Kind::Image)));
                }
                if let Some(gallery) = &index.gallery {
                    items.extend(gallery.images.iter().map(|k| (k, Kind::Image)));
                }
                for (key, kind) in items {
                    let bytes = store.sizes.get(key).copied().unwrap_or(0);
                    match kind {
                        Kind::Image => usage.images += bytes,
                        Kind::Sound => usage.sounds += bytes,
                        Kind::Other => usage.other += bytes,
                    }
                }
            }
            report.servers.push(usage);
        }
        Ok(report)
    }

    pub(super) fn forget_files(&self, key: PublicKey) -> Result<()> {
        let _cache = CACHE.lock();
        let mut store = Store::load(self)?;
        store.indexes.remove(&scope(Some(key)));
        store.commit()
    }
}

impl peer_rooms::PhotoCache for LocalVault {
    fn load(&mut self, server: PublicKey, hash: [u8; 32]) -> Result<Option<peer_rooms::Photo>> {
        let _dir = folder::DIRECTORY.read_recursive();
        let _cache = CACHE.lock();
        let mut store = Store::load(self)?;
        let id = scope(Some(server));
        store.trim(now(), u64::from(store.policy.mib) * 1024 * 1024);
        let key = store.indexes.get(&id).and_then(|i| {
            i.cache
                .iter()
                .find(|(_, entry)| entry.kind == Kind::Image && entry.remote == Some(hash))
                .map(|(key, _)| key.clone())
        });
        let Some(key) = key else { return Ok(None) };
        let found = store
            .cached(&id, &key)
            .and_then(|bytes| peer_rooms::Photo::from_png(bytes).ok())
            .filter(|p| p.sha256() == hash);
        if found.is_none() {
            store.indexes.get_mut(&id).unwrap().cache.remove(&key);
        }
        store.commit()?;
        Ok(found)
    }

    fn store(&mut self, server: PublicKey, image: &peer_rooms::Photo) -> Result<()> {
        let _dir = folder::DIRECTORY.read_recursive();
        let _cache = CACHE.lock();
        ensure!(self.exists(server), "Servidor ausente.");
        let id = scope(Some(server));
        let mut store = Store::load(self)?;
        let key = store.cache(&id, image.png(), Kind::Image, None)?;
        store
            .indexes
            .get_mut(&id)
            .unwrap()
            .cache
            .get_mut(&key)
            .unwrap()
            .remote = Some(image.sha256());
        store.commit()
    }
}
