//! Server-scoped sound libraries. Every slot has a single authenticated
//! writer. Editing someone else's labels asks that writer to sign a revision.
//! Library updates cannot trigger audio. Call effects use a separate,
//! negotiated action and never contain arbitrary bytes.
mod clip;
use crate::{
    PublicKey,
    identity::{Signed, decode, encode},
};
use anyhow::{Result, ensure};
pub(crate) use clip::size;
pub use clip::{Clip, MAX_FRAMES, RATE};
use iroh::SecretKey;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub const DEFAULT_CATEGORIES: [&str; 3] = ["Reações", "Jogos", "Efeitos"];
pub const ICON_SIDE: usize = 64;
pub const EMOJI: [&str; 16] = [
    "🎧", "🏆", "👏", "🥁", "🔔", "🚀", "✨", "🪙", "📣", "💜", "⚡", "🎮", "🫧", "🎯", "💫", "😂",
];
const DOMAIN: &str = "soundboard";
const MAX_ENTRIES: usize = 512;
const MAX_CATEGORIES: usize = 512;
const MAX_PER_MEMBER: usize = 128;
const MAX_RECORD: usize = 23 * 1024;

/// Protected storage supplied by the application. Author originals are pinned
/// separately from disposable previews. All callbacks run on a worker.
pub trait Store: Send + 'static {
    fn load(&mut self, server: PublicKey, hash: [u8; 32]) -> Result<Option<Clip>>;
    fn store(&mut self, server: PublicKey, clip: &Clip, original: bool) -> Result<()>;
    /// Digests referenced by this server, without touching last-use times.
    /// Return None to probe on the worker one clip at a time.
    fn inventory(&mut self, _server: PublicKey) -> Result<Option<Vec<[u8; 32]>>> {
        Ok(None)
    }
    /// Check a small batch of existing objects before advertising them. An
    /// indexed store should avoid refreshing eviction dates during startup.
    fn verify(&mut self, server: PublicKey, hashes: &[[u8; 32]]) -> Result<Vec<[u8; 32]>> {
        Ok(hashes
            .iter()
            .copied()
            .filter(|hash| {
                self.load(server, *hash)
                    .ok()
                    .flatten()
                    .is_some_and(|clip| clip.sha256() == *hash)
            })
            .collect())
    }
    /// Called only after the snapshot recording a change is durable.
    fn retain(
        &mut self,
        server: PublicKey,
        originals: &[[u8; 32]],
        active: &[[u8; 32]],
    ) -> Result<()>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Id {
    pub author: PublicKey,
    pub slot: u8,
    pub revision: u64,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Icon {
    Emoji(u8),
    /// Fixed 64x64 straight RGBA, without any container or metadata.
    Photo(Arc<str>),
}
impl Icon {
    pub fn photo(rgba: &[u8]) -> Result<Self> {
        ensure!(rgba.len() == ICON_SIDE * ICON_SIDE * 4, "Recorte inválido.");
        Ok(Self::Photo(encode(rgba).into()))
    }
    pub fn pixels(&self) -> Option<Vec<u8>> {
        let Self::Photo(data) = self else { return None };
        let n = ICON_SIDE * ICON_SIDE * 4;
        (data.len() == (n * 4).div_ceil(3))
            .then(|| decode(data).ok())
            .flatten()
            .filter(|p| p.len() == n)
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Labels {
    pub name: String,
    pub category: String,
    pub icon: Icon,
}

pub fn clean(raw: &str, limit: usize) -> Option<String> {
    let s = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    (!s.is_empty()
        && s.chars().count() <= limit
        && !s.chars().any(|v| {
            v.is_control()
                || matches!(v,
        '\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{feff}')
        }))
    .then_some(s)
}

pub fn category(name: &str) -> Option<String> {
    clean(name, 36).filter(|s| s.to_lowercase() != "todos")
}

impl Labels {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            clean(&self.name, 32).as_ref() == Some(&self.name),
            "Escolha um nome de até 32 caracteres."
        );
        ensure!(
            category(&self.category).as_ref() == Some(&self.category),
            "Categoria inválida."
        );
        match &self.icon {
            Icon::Emoji(i) => ensure!((*i as usize) < EMOJI.len(), "Emoji inválido."),
            Icon::Photo(_) => ensure!(self.icon.pixels().is_some(), "Ícone de foto inválido."),
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    pub edit: bool,
    /// Only gates explicit playback in a call. Never gates local previews.
    pub broadcast: bool,
}
impl Default for Permissions {
    fn default() -> Self {
        Self {
            edit: false,
            broadcast: true,
        }
    }
}

#[derive(Clone)]
pub struct Sound {
    pub id: Id,
    pub labels: Labels,
    pub frames: u32,
    pub hash: [u8; 32],
}

/// Cheap snapshots for UI readers. No audio is present until explicitly requested.
#[derive(Clone)]
pub struct Library {
    pub categories: Vec<String>,
    /// Count signed declarations separately from the deduplicated labels.
    pub category_counts: BTreeMap<PublicKey, usize>,
    pub sounds: Vec<Sound>,
    pub permissions: Permissions,
}
impl Default for Library {
    fn default() -> Self {
        Self {
            categories: DEFAULT_CATEGORIES.map(str::to_owned).into(),
            category_counts: BTreeMap::new(),
            sounds: vec![],
            permissions: Permissions::default(),
        }
    }
}
impl Library {
    pub fn sound_limit(&self, device: PublicKey) -> Option<String> {
        if self.sounds.len() >= MAX_ENTRIES {
            Some(format!(
                "A biblioteca atingiu o limite de {MAX_ENTRIES} sons."
            ))
        } else if self.sounds.iter().filter(|s| s.id.author == device).count() >= MAX_PER_MEMBER {
            Some(format!(
                "Você atingiu o limite de {MAX_PER_MEMBER} sons neste servidor."
            ))
        } else {
            None
        }
    }

    pub fn category_limit(&self, device: PublicKey) -> Option<String> {
        if self.category_counts.values().sum::<usize>() >= MAX_CATEGORIES {
            Some(format!(
                "Limite de {MAX_CATEGORIES} categorias do servidor atingido."
            ))
        } else if self.category_counts.get(&device).copied().unwrap_or(0) >= MAX_PER_MEMBER {
            Some(format!(
                "Você atingiu o limite de {MAX_PER_MEMBER} categorias."
            ))
        } else {
            None
        }
    }

    pub fn find(&self, id: Id) -> Option<&Sound> {
        self.sounds.iter().find(|s| s.id == id)
    }
    pub fn has_category(&self, name: &str) -> bool {
        self.categories
            .iter()
            .any(|s| s.to_lowercase() == name.to_lowercase())
    }
}

/// Local snapshot. Never serialized as part of the library or the backup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Local,
    Downloading,
    Remote,
    Unavailable,
}

/// Each play has its own cursor. Pause and resume refer to existing cursors
/// for the authenticated sender, voice room and exact recording revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectAction {
    Play,
    Pause,
    Resume,
}

/// An authenticated, ephemeral action. The sender can differ from the author.
#[derive(Clone, Copy, Debug)]
pub struct Effect {
    pub action: EffectAction,
    pub sender: PublicKey,
    pub room: room_model::Id,
    pub sound: Id,
    pub received: std::time::Instant,
}

pub enum Request {
    Category(String),
    Add(Labels, Clip),
    Edit(Id, Labels),
    Remove(Id),
    Permissions(Permissions),
    Preview(Id),
    /// Explicit cache fetch. Returns no audio and never triggers playback.
    Download(Id),
    /// Explicit broadcast, distinct from a private preview.
    Play(Id),
    /// Bind the click to the voice room shown by the UI, even if a channel
    /// change is processed first on the independent presence queue.
    InCall {
        room: room_model::Id,
        sound: Id,
        action: EffectAction,
    },
    /// Cache-only playback. Never starts a transfer or cancels a preview.
    Local(Id),
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Track {
    pub labels: Labels,
    pub frames: u32,
    #[serde(with = "wire_hash")]
    pub hash: [u8; 32],
}
mod wire_hash {
    use super::*;
    pub fn serialize<S: serde::Serializer>(hash: &[u8; 32], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&encode(hash))
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(reader: D) -> Result<[u8; 32], D::Error> {
        crate::identity::bytes(&String::deserialize(reader)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, tag = "kind", rename_all = "snake_case")]
pub(crate) enum Change {
    Category { name: String },
    Slot { slot: u8, sound: Option<Track> },
    Rules { permissions: Permissions },
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    server: PublicKey,
    author: PublicKey,
    revision: u64,
    change: Change,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Key {
    Rules,
    Category(String),
    Slot(u8),
}

pub(crate) struct Record {
    pub author: PublicKey,
    pub revision: u64,
    pub signed: Signed,
    pub change: Change,
}

impl Record {
    pub fn create(
        server: PublicKey,
        key: &SecretKey,
        revision: u64,
        change: Change,
    ) -> Result<Self> {
        let doc = Document {
            server,
            author: key.public(),
            revision,
            change,
        };
        let signed = Signed::make(key, DOMAIN, &doc)?;
        Self::open(server, key.public(), signed)
    }
    pub fn open(server: PublicKey, author: PublicKey, signed: Signed) -> Result<Self> {
        let doc: Document = signed.read(author, DOMAIN, MAX_RECORD)?;
        ensure!(
            doc.server == server && doc.author == author && doc.revision > 0,
            "Invalid soundboard scope"
        );
        // Padding a tombstone to the size of a photo would let a single
        // peer retain several MiB of useless data in every checkpoint.
        let has_photo = matches!(&doc.change, Change::Slot { sound: Some(track), .. }
            if matches!(track.labels.icon, Icon::Photo(_)));
        ensure!(
            has_photo || signed.data.len() <= (1024usize * 4).div_ceil(3),
            "Oversized sound metadata"
        );
        match &doc.change {
            Change::Category { name } => ensure!(
                category(name).as_ref() == Some(name)
                    && !DEFAULT_CATEGORIES
                        .iter()
                        .any(|c| c.to_lowercase() == name.to_lowercase()),
                "Categoria inválida."
            ),
            Change::Rules { .. } => ensure!(
                author == server,
                "Só o proprietário pode alterar as permissões."
            ),
            Change::Slot { slot, sound } => {
                ensure!((*slot as usize) < MAX_PER_MEMBER, "Invalid sound slot");
                if let Some(track) = sound {
                    track.labels.validate()?;
                    size(track.frames)?;
                }
            }
        }
        Ok(Self {
            author,
            revision: doc.revision,
            change: doc.change,
            signed,
        })
    }
    pub fn key(&self) -> Key {
        match &self.change {
            Change::Rules { .. } => Key::Rules,
            Change::Category { name } => Key::Category(name.to_lowercase()),
            Change::Slot { slot, .. } => Key::Slot(*slot),
        }
    }
    fn live(&self) -> bool {
        matches!(self.change, Change::Slot { sound: Some(_), .. })
    }
}

#[derive(Default, Clone)]
pub(crate) struct Catalog {
    pub records: BTreeMap<(PublicKey, Key), Arc<Record>>,
    pub view: Arc<Library>,
    pub epoch: u64,
}
impl Catalog {
    pub fn slot(&self, author: PublicKey, slot: u8) -> Option<&Record> {
        self.records
            .get(&(author, Key::Slot(slot)))
            .map(AsRef::as_ref)
    }
    pub fn vacant(&self, author: PublicKey) -> Result<u8> {
        (0..MAX_PER_MEMBER as u8)
            .find(|&slot| self.slot(author, slot).is_none_or(|r| !r.live()))
            .ok_or_else(|| {
                anyhow::anyhow!("Você atingiu o limite de {MAX_PER_MEMBER} sons neste servidor.")
            })
    }
    pub fn next_revision(&self, author: PublicKey) -> Result<u64> {
        let last = self
            .records
            .values()
            .filter(|r| r.author == author)
            .map(|r| r.revision)
            .max()
            .unwrap_or(0);
        Ok(crate::identity::now().max(
            last.checked_add(1)
                .ok_or_else(|| anyhow::anyhow!("Revisão esgotada."))?,
        ))
    }
    pub fn insert(&mut self, record: Record) -> Result<bool> {
        self.merge(record, false)
    }
    /// Saturation is a local limit. A valid update missing capacity at
    /// this receiver must never interrupt voice or trigger a reconnect.
    pub fn receive(&mut self, record: Record) -> Result<bool> {
        self.merge(record, true)
    }
    fn merge(&mut self, record: Record, remote: bool) -> Result<bool> {
        let key = (record.author, record.key());
        let prev = self.records.get(&key);
        if let Some(old) = prev
            && old.revision >= record.revision
        {
            ensure!(
                old.revision > record.revision || old.signed == record.signed,
                "Conflicting sound revision"
            );
            return Ok(false);
        }
        if matches!(key.1, Key::Category(_)) && prev.is_none() {
            let mut count = 0;
            let mut own = 0;
            for (device, item) in self.records.keys() {
                if matches!(item, Key::Category(_)) {
                    count += 1;
                    own += usize::from(*device == record.author);
                }
            }
            if count >= MAX_CATEGORIES || own >= MAX_PER_MEMBER {
                ensure!(remote, "Limite de categorias atingido.");
                return Ok(false);
            }
        }
        if record.live()
            && !prev.is_some_and(|r| r.live())
            && self.records.values().filter(|r| r.live()).count() >= MAX_ENTRIES
        {
            ensure!(remote, "Biblioteca de sons cheia.");
            return Ok(false);
        }
        self.records.insert(key, Arc::new(record));
        self.epoch = self.epoch.wrapping_add(1);
        Ok(true)
    }
    pub fn refresh(&mut self) {
        self.view = self.library(|_| true);
    }
    pub fn library(&self, visible: impl Fn(PublicKey) -> bool) -> Arc<Library> {
        let mut view = Library::default();
        let mut categories = BTreeSet::from(DEFAULT_CATEGORIES.map(str::to_lowercase));
        for r in self.records.values() {
            // A local hold can hide recordings and categories. It cannot
            // remove signed owner restrictions or erase the durable catalog.
            if !matches!(r.change, Change::Rules { .. }) && !visible(r.author) {
                continue;
            }
            match &r.change {
                Change::Rules { permissions } => view.permissions = *permissions,
                Change::Category { name } => {
                    *view.category_counts.entry(r.author).or_default() += 1;
                    if categories.insert(name.to_lowercase()) {
                        view.categories.push(name.clone());
                    }
                }
                Change::Slot {
                    slot,
                    sound: Some(t),
                } => {
                    let id = Id {
                        author: r.author,
                        slot: *slot,
                        revision: r.revision,
                    };
                    view.sounds.push(Sound {
                        id,
                        labels: t.labels.clone(),
                        frames: t.frames,
                        hash: t.hash,
                    });
                    if categories.insert(t.labels.category.to_lowercase()) {
                        view.categories.push(t.labels.category.clone());
                    }
                }
                _ => {}
            }
        }
        view.categories[DEFAULT_CATEGORIES.len()..].sort_by_cached_key(|s| s.to_lowercase());
        view.sounds
            .sort_by_key(|s| std::cmp::Reverse(s.id.revision));
        Arc::new(view)
    }
    pub fn snapshot(&self) -> Vec<(PublicKey, Signed)> {
        self.records
            .values()
            .map(|r| (r.author, r.signed.clone()))
            .collect()
    }
    pub fn restore(
        server: PublicKey,
        entries: Vec<(PublicKey, Signed)>,
        allowed: impl Fn(PublicKey) -> bool,
    ) -> Result<Self> {
        let mut catalog = Self::default();
        for (author, signed) in entries {
            if allowed(author) {
                catalog.insert(Record::open(server, author, signed)?)?;
            }
        }
        catalog.refresh();
        Ok(catalog)
    }
}
