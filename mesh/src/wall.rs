//! Server-wide wallpaper gallery. Only the owner's signed catalog is public.
//! Private suggestions are exchanged directly with the owner and never appear
//! in the catalog, the list of advertised files or another member's journal.
use crate::identity::{Signed, bytes, digest, encode, now};
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, ImageDecoder, codecs::jpeg::JpegDecoder};
use iroh::{PublicKey, SecretKey};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    io::Cursor,
    sync::Arc,
};

mod archive;
#[cfg(test)]
mod tests;
pub(crate) use archive::Gallery;

pub const MAX_IMAGE: usize = 1024 * 1024;
pub const MAX_SIDE: u32 = 2560;
pub const MAX_APPROVED: usize = 24;
pub const MAX_PENDING: usize = 12;
pub const MAX_SLIDES: usize = 12;
pub const INTERVALS: [u16; 5] = [5, 10, 30, 60, 300];
// Existing catalog IDs and their order stay stable across desktop upgrades.
const DEFAULT_PRESET: &str = "vale";
pub const PRESETS: [&str; 4] = ["manga", "aurora", "farol", DEFAULT_PRESET];
pub(crate) const CHUNK: usize = 12 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Artwork {
    /// SHA-256 encoded as base64url without padding. Never a path or filename.
    pub hash: String,
    pub size: u32,
}

impl Artwork {
    pub(crate) fn check(&self) -> Result<()> {
        ensure!(
            self.hash.len() == 43
                && bytes::<32>(&self.hash).is_ok()
                && (1..=MAX_IMAGE).contains(&(self.size as usize)),
            "Identificador ou tamanho de fundo inválido."
        );
        Ok(())
    }
}

/// A compressed, validated JPEG. Decode it on a worker when needed for display.
#[derive(Clone)]
pub struct Picture {
    data: Arc<[u8]>,
    description: Artwork,
}

impl Picture {
    /// Submit only normalized, metadata-free background exports. Decoding
    /// happens on the file worker before publication or redistribution.
    pub fn from_jpeg(data: Arc<[u8]>) -> Result<Self> {
        ensure!(
            !data.is_empty() && data.len() <= MAX_IMAGE && data.ends_with(&[255, 217]),
            "O fundo precisa ser um JPEG de até 1 MiB."
        );
        let mut decoder = JpegDecoder::new(Cursor::new(&*data))?;
        let (w, h) = decoder.dimensions();
        ensure!(
            (1..=MAX_SIDE).contains(&w) && (1..=MAX_SIDE).contains(&h),
            "As dimensões do fundo são inválidas."
        );
        ensure!(
            decoder.exif_metadata()?.is_none(),
            "Remova os metadados do fundo."
        );
        DynamicImage::from_decoder(decoder).context("Imagem de fundo incompleta.")?;
        Ok(Self {
            description: Artwork {
                hash: encode(digest(&data)),
                size: data.len() as u32,
            },
            data,
        })
    }
    pub fn bytes(&self) -> &[u8] {
        &self.data
    }
    pub fn description(&self) -> &Artwork {
        &self.description
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Display {
    /// One entry for a still or 2–12 distinct entries in playback order.
    /// Each entry is an approved hash or one of the bundled presets.
    pub slides: Vec<String>,
    pub seconds: u16,
    /// Start of slide zero on the owner's Unix clock, in milliseconds.
    pub since: u64,
    pub shade: u8,
}

impl Display {
    pub fn position(&self, clock_ms: u64) -> (usize, u64) {
        let delay = u64::from(self.seconds).max(1) * 1000;
        let elapsed = clock_ms.saturating_sub(self.since);
        let index = elapsed / delay % self.slides.len().max(1) as u64;
        (index as usize, delay - elapsed % delay)
    }
    fn check(&self, images: &[Artwork]) -> Result<()> {
        ensure!(
            self.since != 0
                && self.shade <= 70
                && INTERVALS.contains(&self.seconds)
                && (1..=MAX_SLIDES).contains(&self.slides.len()),
            "Confira o intervalo e as imagens da apresentação."
        );
        for (i, hash) in self.slides.iter().enumerate() {
            ensure!(
                !self.slides[..i].contains(hash)
                    && (PRESETS.contains(&hash.as_str())
                        || images.iter().any(|img| &img.hash == hash)),
                "Use apenas fotos aprovadas e sem repetições."
            );
        }
        Ok(())
    }

    /// Preserve the current slide and phase when removing a different photo.
    /// Removing the active photo advances to its successor, never to a private
    /// selection on each device. Only an explicit release restores local mode.
    fn remove(&mut self, hash: &str, at: u64) {
        let Some(deleted) = self.slides.iter().position(|h| h == hash) else {
            return;
        };
        let (current, remaining) = self.position(at);
        self.slides.remove(deleted);
        if self.slides.is_empty() {
            self.slides.push(DEFAULT_PRESET.to_owned());
        }
        let next = (current - usize::from(deleted < current)) % self.slides.len();
        let step = u64::from(self.seconds) * 1000;
        let phase = if current == deleted {
            0
        } else {
            step - remaining
        };
        self.since = at.saturating_sub((next as u64) * step + phase).max(1);
    }
}

/// Private to the submitter and owner. This identity is deliberately not
/// included in the public gallery or P2P inventory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suggestion {
    pub author: PublicKey,
    pub serial: u64,
    pub image: Artwork,
}

#[derive(Clone, Default)]
pub struct View {
    pub ready: bool,
    pub revision: u64,
    pub images: Vec<Artwork>,
    pub display: Option<Display>,
    pub pending: Vec<Suggestion>,
    /// Private requests awaiting the owner's durable review summary. A
    /// submission removed before it was offered needs no acknowledgement.
    pub withdrawing: Vec<u64>,
    /// Highest submission or withdrawal processed by the owner.
    pub delivered: u64,
    pub(crate) pictures: HashMap<String, Picture>,
    // Only a direct owner link can calibrate presentation time. This
    // estimate is local to the session and never changes signed data.
    pub(crate) owner_offset_ms: i64,
}

impl View {
    pub fn picture(&self, hash: &str) -> Option<&Picture> {
        self.pictures.get(hash)
    }

    /// Active display, shared slide index and time to transition in ms.
    pub fn current(&self) -> Option<(&Display, usize, u64)> {
        let clock = now().saturating_add_signed(self.owner_offset_ms);
        self.display.as_ref().map(|display| {
            let (index, left) = display.position(clock);
            (display, index, left)
        })
    }
}

pub enum Request {
    /// A member submits privately. The owner adds files to the gallery.
    Submit(Vec<Picture>),
    /// Withdraw this device's own pending submission. This cannot revoke
    /// a public photo or modify another submitter's queue.
    Withdraw {
        serial: u64,
    },
    /// Approve or reject the exact proposal being viewed.
    Review {
        author: PublicKey,
        serial: u64,
        approve: bool,
    },
    Revoke(String),
    /// An empty sequence explicitly restores per-device settings.
    Show {
        slides: Vec<String>,
        seconds: u16,
        shade: u8,
    },
}

/// Encrypted by the host application, independently for each membership.
/// The manifest is opaque. Images are separate to allow object deduplication.
#[derive(Clone, Default)]
pub struct Snapshot {
    pub journal: Vec<u8>,
    pub images: Vec<Arc<[u8]>>,
}

pub trait Store: Send + 'static {
    fn load(&mut self, server: PublicKey) -> Result<Snapshot>;
    fn save(&mut self, server: PublicKey, snapshot: &Snapshot) -> Result<()>;
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Frame {
    Catalog {
        update: Signed,
    },
    Have {
        revision: u64,
        available: u32,
    },
    Propose {
        serial: u64,
        image: Artwork,
    },
    Withdraw {
        serial: u64,
    },
    Review {
        seen: u64,
        pending: Vec<u64>,
    },
    Get {
        request: u64,
        hash: String,
        serial: u64,
    },
    Chunk {
        request: u64,
        offset: u32,
        data: String,
    },
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Catalog {
    server: PublicKey,
    pub revision: u64,
    pub images: Vec<Artwork>,
    pub display: Option<Display>,
}

impl Catalog {
    fn validate(&self, server: PublicKey) -> Result<()> {
        ensure!(
            self.server == server && self.revision != 0 && self.images.len() <= MAX_APPROVED,
            "Catálogo de fundos inválido."
        );
        for (i, image) in self.images.iter().enumerate() {
            image.check()?;
            ensure!(
                !self.images[..i].iter().any(|b| b.hash == image.hash),
                "Imagem aprovada em duplicidade."
            );
        }
        if let Some(display) = &self.display {
            display.check(&self.images)?;
        }
        Ok(())
    }
    pub(crate) fn open(server: PublicKey, doc: &Signed) -> Result<Self> {
        let catalog: Self = doc.read(server, "wall-gallery", 8192)?;
        catalog.validate(server)?;
        Ok(catalog)
    }
}
