//! Per-server, opt-in file swarm. Local paths are confined to requests,
//! local views and the protected checkpoint. No UI or paths in wire frames.
mod disk;
mod protocol;
mod transfer;
mod tree;
mod worker;
use crate::PublicKey;
use anyhow::Result;
pub use disk::{Selection, free_space};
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
    pub slot: u8,
    pub revision: u64,
}

pub enum Request {
    Publish(Selection),
    CancelPublish,
    Download {
        id: Id,
        directory: PathBuf,
        seed: bool,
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
    pub name: String,
    pub size: u64,
    pub read: u64,
}

#[derive(Default, Clone, Debug)]
pub struct View {
    pub enabled: bool,
    pub files: Arc<[File]>,
    pub preparing: Option<Preparing>,
    pub error: Option<String>,
    pub connections: usize,
}

impl View {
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
