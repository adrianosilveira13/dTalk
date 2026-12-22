use super::{Audience, BLOCK, Id, PIECE, disk, package, pieces, tree};
use crate::{
    PublicKey,
    access::Permit,
    identity::{Signed, bytes},
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

const DOMAIN: &str = "hub-file";
const MAX_DOCUMENT: usize = 2048;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Metadata {
    pub name: String,
    pub size: u64,
    pub by: String,
    pub when: u64,
    pub root: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Listing {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<Audience>,
    pub server: PublicKey,
    pub id: Id,
    /// A higher, signed revision without a file withdraws the slot.
    pub file: Option<Metadata>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    pub permit: Signed,
    pub update: Signed,
}

impl Record {
    pub fn sign(key: &iroh::SecretKey, permit: Signed, listing: &Listing) -> Result<Self> {
        Ok(Self {
            permit,
            update: Signed::make(key, DOMAIN, listing)?,
        })
    }
    pub fn read(&self, server: PublicKey) -> Result<(Permit, Listing)> {
        let author = Permit::open(&self.permit, server)?;
        let listing: Listing = self.update.read(author.device, DOMAIN, MAX_DOCUMENT)?;
        ensure!(
            listing.server == server
                && listing.id.author == author.device
                && listing.id.revision != 0
                && listing.id.file == 0,
            "Invalid file authority"
        );
        Audience::validate_slot(listing.audience.as_ref(), listing.id, server)?;
        ensure!(
            !listing.id.is_private() || (listing.file.is_none() && listing.id.revision == 2),
            "Invalid private withdrawal"
        );
        if let Some(ref file) = listing.file {
            ensure!(
                disk::valid_name(&file.name)
                    && room_model::clean_name(&file.by).as_ref() == Some(&file.by)
                    && file.when > 0
                    && file.root.len() == 43,
                "Invalid file metadata"
            );
            bytes::<32>(&file.root)?;
        }
        Ok((author, listing))
    }
}

// A downloader closes the gap from both ends. The prefix and suffix are
// counts of contiguous, verified pieces. Combining them across peers tells
// a requester if the entire file is currently obtainable without a seed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Parts {
    pub front: u64,
    pub back: u64,
    pub seed: bool,
}

impl Parts {
    pub fn full(size: u64) -> Self {
        Self {
            front: pieces(size),
            back: 0,
            seed: true,
        }
    }
    pub fn valid(self, size: u64) -> bool {
        let count = pieces(size);
        if self.seed {
            self == Self::full(size)
        } else {
            self.front < count && self.back < count - self.front
        }
    }
    pub fn finished(self, size: u64) -> bool {
        self.front + self.back == pieces(size)
    }
    pub fn has(self, i: u64, size: u64) -> bool {
        i < pieces(size) && (i < self.front || i >= pieces(size) - self.back)
    }
    pub fn bytes(self, size: u64) -> u64 {
        let first = self.front.saturating_mul(PIECE).min(size);
        let last = size.saturating_sub((pieces(size) - self.back).saturating_mul(PIECE));
        first + last
    }
}

/// Only this closed enum can pass through the optional hub operation.
/// A request is scoped to a live authenticated link, never a file path.
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Frame {
    Announce {
        permit: Signed,
        update: Signed,
    },
    Package {
        permit: Signed,
        update: Signed,
    },
    Index {
        id: Id,
        page: u16,
        data: String,
    },
    Coverage {
        id: Id,
        parts: Vec<Option<Parts>>,
    },
    Have {
        id: Id,
        parts: Option<Parts>,
    },
    Get {
        id: Id,
        request: u64,
        piece: u64,
    },
    Cancel {
        request: u64,
    },
    Reject {
        request: u64,
    },
    Data {
        request: u64,
        offset: u32,
        proof: Option<String>,
        data: String,
    },
}

impl Frame {
    pub fn needs_packages(&self) -> bool {
        matches!(
            self,
            Self::Package { .. } | Self::Index { .. } | Self::Coverage { .. }
        ) || matches!(self, Self::Get { id, .. } if id.file != 0 || id.is_private())
    }
    pub fn valid(&self) -> bool {
        let bounded =
            |s: &Signed, n: usize| s.data.len() <= (n * 4).div_ceil(3) && s.sig.len() == 86;
        match self {
            Self::Announce { permit, update } => {
                bounded(permit, 512) && bounded(update, MAX_DOCUMENT)
            }
            Self::Package { permit, update } => {
                bounded(permit, 512) && bounded(update, package::MAX_HEADER)
            }
            Self::Index { id, page, data } => {
                id.file == 0
                    && (!id.is_private() || id.revision == 1)
                    && id.revision != 0
                    && usize::from(*page) < package::MAX_INDEX.div_ceil(package::PAGE)
                    && !data.is_empty()
                    && data.len() <= (package::PAGE * 4).div_ceil(3)
            }
            Self::Coverage { id, parts } => {
                id.file != 0
                    && (!id.is_private() || id.revision == 1)
                    && id.revision != 0
                    && !parts.is_empty()
                    && parts.len() <= package::COVERAGE
                    && usize::from(id.file) + parts.len() <= package::MAX_FILES + 1
            }
            Self::Have { id, .. } => !id.is_private() && id.revision != 0 && id.file == 0,
            Self::Get { id, request, .. } => {
                id.revision != 0
                    && (!id.is_private() || (id.revision == 1 && id.file != 0))
                    && *request != 0
                    && usize::from(id.file) <= package::MAX_FILES
            }
            Self::Cancel { request } | Self::Reject { request } => *request != 0,
            Self::Data {
                request,
                offset,
                proof,
                data,
            } => {
                *request != 0
                    && u64::from(*offset) < PIECE
                    && (*offset as usize).is_multiple_of(BLOCK)
                    && proof.is_some() == (*offset == 0)
                    && proof
                        .as_ref()
                        .is_none_or(|p| p.len() <= (tree::MAX_PROOF * 4).div_ceil(3))
                    && data.len() <= (BLOCK * 4).div_ceil(3)
            }
        }
    }
}
