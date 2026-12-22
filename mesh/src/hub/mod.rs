//! Per-server file swarm. Local paths are confined to requests,
//! local views and the protected checkpoint. No UI or paths in wire frames.
mod disk;
mod package;
mod private;
mod protocol;
pub use private::{Audience, PrivateFile};
pub(crate) use private::{PRIVATE_OFFLINE, Share};
mod transfer;
mod tree;
mod worker;
use crate::PublicKey;
use anyhow::Result;
pub use disk::{Batch, Entry, Selection, free_space};
pub use package::{Category, Details, MAX_FILES, Publication};
pub(crate) use protocol::Frame;
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Arc};
pub use worker::discard_partials;
pub(crate) use worker::{Access, Delivery, Session};

/// One directory per device per server. Checkpoints contain user-selected
/// paths and must be protected like the chat store. The tree directory only
/// contains public hashes. It must be private and excluded from backups.
pub trait Store: Send + 'static {
    /// Optional per-link pacing in bytes/s for receivers on slower networks.
    /// This affects upload bandwidth, never the size of the file.
    fn upload_rate(&self) -> Option<u64> {
        None
    }
    /// Opt out of resumable partials for short-lived profiles that
    /// disappear at shutdown. Finished files always belong to the user.
    fn disposable(&self) -> bool {
        false
    }
    fn directory(&self, server: PublicKey, device: PublicKey) -> Result<PathBuf>;
    fn load(&self, server: PublicKey, device: PublicKey) -> Result<Option<Vec<u8>>>;
    fn save(&mut self, server: PublicKey, device: PublicKey, data: &[u8]) -> Result<()>;
}

/// A reused slot never inherits an earlier publication's data or consent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Id {
    pub author: PublicKey,
    /// 0..=255 for server listings. Larger values are private message IDs.
    pub slot: u64,
    pub revision: u64,
    /// Zero for an announcement or a legacy file. Package members are 1-based.
    #[serde(
        default,
        skip_serializing_if = "is_zero",
        deserialize_with = "member_number"
    )]
    pub file: u16,
}

fn member_number<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<u16, D::Error> {
    let n = u16::deserialize(d)?;
    if (1..=MAX_FILES).contains(&usize::from(n)) {
        Ok(n)
    } else {
        Err(serde::de::Error::custom("Invalid package member"))
    }
}

fn is_zero(n: &u16) -> bool {
    *n == 0
}

impl Id {
    pub fn is_private(self) -> bool {
        self.slot > u64::from(u8::MAX)
    }
    pub fn publication(self) -> Self {
        Self { file: 0, ..self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupAction {
    Pause,
    Resume,
    Cancel,
    Seed(bool),
    Forget,
}

pub enum Request {
    /// Prepare in the background, then obtain acceptance from the direct or
    /// private group writer before exposing the index to its signed audience.
    PublishPrivate {
        audience: Audience,
        details: Details,
        entries: Vec<Entry>,
    },
    /// One atomic, signed publication. No local path is put on the wire.
    PublishBatch {
        details: Details,
        entries: Vec<Entry>,
    },
    Edit {
        id: Id,
        details: Details,
    },
    Favorite {
        id: Id,
        enabled: bool,
    },
    /// Replace an unfinished selection. Completed copies stay untouched.
    /// Existing members retain their original directory and verified parts.
    Choose {
        id: Id,
        files: Vec<Id>,
        directory: PathBuf,
    },
    Group {
        id: Id,
        action: GroupAction,
    },
    Priority {
        id: Id,
        enabled: bool,
    },
    Publish(Selection),
    CancelPublish,
    Download {
        id: Id,
        directory: PathBuf,
    },
    Pause(Id),
    Resume(Id),
    Cancel(Id),
    Seed {
        id: Id,
        enabled: bool,
    },
    Withdraw(Id),
    /// Forget a completed download without removing the user's file.
    Forget(Id),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Downloading,
    Waiting,
    Paused,
    Verifying,
    Complete,
    Failed,
}

#[derive(Clone, Debug)]
pub struct Transfer {
    pub status: Status,
    pub received: u64,
    pub speed: u64,
    pub resumed: bool,
    pub seed_after: bool,
    pub priority: bool,
    pub path: PathBuf,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub device: PublicKey,
    /// Only a peer offering the complete, verified file is a seed.
    pub complete: bool,
    pub bytes: u64,
}

#[derive(Clone, Debug)]
pub struct File {
    pub id: Id,
    pub author_name: String,
    pub name: String,
    pub size: u64,
    pub published_ms: u64,
    pub sources: Vec<Source>,
    /// All pieces are currently covered, even by complementary peers.
    pub available: bool,
    /// Union of verified byte ranges offered by all connected sources.
    pub available_bytes: u64,
    pub seeding: bool,
    pub sent: u64,
    pub download: Option<Transfer>,
    pub error: Option<String>,
}

impl File {
    pub fn seeds(&self) -> usize {
        self.sources.iter().filter(|s| s.complete).count()
    }
    pub fn peers(&self) -> usize {
        self.sources.len() - self.seeds()
    }
}

#[derive(Clone, Debug)]
pub struct Preparing {
    /// Once the private writer is committing its message, only withdrawal applies.
    pub cancellable: bool,
    pub name: String,
    pub size: u64,
    pub read: u64,
}

#[derive(Default, Clone, Debug)]
pub struct View {
    pub audience: Option<Audience>,
    conversations: std::collections::BTreeMap<Audience, Arc<View>>,
    pub enabled: bool,
    pub files: Arc<[File]>,
    pub catalog: Arc<[Publication]>,
    pub package_connections: usize,
    package_peers: Arc<[PublicKey]>,
    pub preparing: Option<Preparing>,
    pub error: Option<String>,
    pub connections: usize,
}

impl View {
    pub fn publication(&self, id: Id) -> Option<&Publication> {
        self.catalog.iter().find(|p| p.id == id.publication())
    }
    pub fn file(&self, id: Id) -> Option<&File> {
        self.files.iter().find(|file| file.id == id)
    }
}

// Logical piece sizes are independent of the protocol's maximum record.
// Only one piece per direction per download needs to be in memory.
const PIECE: u64 = 512 * 1024;
const BLOCK: usize = 64 * 1024;
const INVALID: &str = "Arquivo inválido ou alterado. Confira a cópia local.";
const MISSING: &str = "O arquivo foi movido, removido ou alterado.";
const STORE_ERROR: &str = "Não foi possível salvar o estado do hub neste dispositivo.";
const BUSY: &str = "O hub está ocupado. Tente novamente.";
const UNKNOWN: &str = "Este anúncio já não está disponível.";
const NO_SPACE: &str = "Espaço insuficiente. Troque a pasta para continuar.";
const EXISTS: &str = "Já existe um arquivo com esse nome. Outra cópia não será sobrescrita.";

fn pieces(size: u64) -> u64 {
    size.div_ceil(PIECE).max(1)
}

fn length(size: u64, piece: u64) -> usize {
    size.saturating_sub(piece.saturating_mul(PIECE)).min(PIECE) as usize
}
#[cfg(test)]
mod tests;
