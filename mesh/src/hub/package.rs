//! Immutable per-file index. Text edits are signed separately from the
//! content revision so active transfers keep their byte ranges and identity.
use super::{disk, protocol::Record, *};
use crate::{
    access::Permit,
    identity::{Signed, bytes, digest, encode, private_json},
};
use anyhow::{Context, ensure};
use std::{collections::BTreeMap, ops::Range};

pub const MAX_FILES: usize = 4096;
pub(super) const MAX_INDEX: usize = 1024 * 1024;
pub(super) const MAX_HEADER: usize = 4096;
pub(super) const PAGE: usize = 48 * 1024;
pub(super) const COVERAGE: usize = 128;
pub(super) const DOMAIN: &str = "hub-package";
pub(super) const LIMIT: &str = "O pacote excede o limite de arquivos ou de nomes.";
pub(super) const INVALID_TEXT: &str = "Confira o título, a descrição e as tags.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Games,
    Video,
    Audio,
    Documents,
    #[default]
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Details {
    pub title: String,
    pub description: String,
    pub category: Category,
    /// Comma-separated, displayed and searched as individual labels.
    pub tags: String,
}

impl Details {
    pub fn valid(&self) -> bool {
        let clean = |s: &str, limit, multiline| {
            s.chars().count() <= limit
                && s.trim() == s
                && !s.chars().any(|c| {
                    (c.is_control() && !(multiline && c == '\n'))
                        || matches!(c, '\u{061c}' | '\u{200e}'..='\u{200f}' |
                             '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}' | '\u{feff}')
                })
        };
        !self.title.is_empty()
            && clean(&self.title, 80, false)
            && clean(&self.description, 300, true)
            && clean(&self.tags, 60, false)
    }
}

#[derive(Clone, Debug)]
pub struct Publication {
    pub id: Id,
    /// Legacy listings use their original filename and have no extra text.
    pub details: Option<Details>,
    pub title: String,
    pub author_name: String,
    pub published_ms: u64,
    pub favorite: bool,
    pub size: u64,
    pub available: usize,
    pub sources: Vec<Source>,
    pub(super) range: Range<usize>,
}

impl Publication {
    pub fn files<'a>(&self, view: &'a View) -> &'a [File] {
        view.files
            .get(self.range.clone())
            .filter(|slice| {
                slice
                    .first()
                    .is_some_and(|file| file.id.publication() == self.id)
            })
            .unwrap_or_default()
    }
    pub fn count(&self) -> usize {
        self.range.len()
    }
    pub fn seeds(&self) -> usize {
        self.sources.iter().filter(|s| s.complete).count()
    }
    pub fn peers(&self) -> usize {
        self.sources.len() - self.seeds()
    }
    pub fn complete(&self) -> bool {
        self.available == self.count()
    }
    pub(super) fn collect(
        files: &[File],
        start: usize,
        details: Option<Details>,
        favorite: bool,
    ) -> Self {
        let first = &files[0];
        let mut peers = BTreeMap::<PublicKey, (usize, u64)>::new();
        for f in files {
            for source in &f.sources {
                let (n, bytes) = peers.entry(source.device).or_default();
                *n += usize::from(source.complete);
                *bytes += source.bytes;
            }
        }
        let sources = peers
            .into_iter()
            .map(|(device, (n, bytes))| Source {
                device,
                complete: n == files.len(),
                bytes,
            })
            .collect();
        Self {
            id: first.id.publication(),
            title: details
                .as_ref()
                .map_or_else(|| first.name.clone(), |m| m.title.clone()),
            details,
            author_name: first.author_name.clone(),
            published_ms: first.published_ms,
            favorite,
            size: files.iter().map(|f| f.size).sum(),
            available: files.iter().filter(|f| f.available).count(),
            sources,
            range: start..start + files.len(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Header {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<Audience>,
    pub server: PublicKey,
    pub id: Id,
    pub edit: u64,
    pub details: Details,
    pub by: String,
    pub when: u64,
    pub count: u16,
    pub length: u32,
    pub digest: String,
    /// Preserve the last signed withdrawal when a package takes over a slot.
    /// Even v1-only peers that reconnect later can drop a stale listing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired: Option<Signed>,
}

impl Header {
    pub fn read(record: &Record, server: PublicKey) -> Result<(Permit, Self)> {
        let author = Permit::open(&record.permit, server)?;
        let header: Self = record.update.read(author.device, DOMAIN, MAX_HEADER)?;
        ensure!(
            header.server == server
                && header.id.author == author.device
                && header.id.revision != 0
                && header.id.file == 0
                && header.edit > 0
                && header.when > 0
                && header.details.valid()
                && room_model::clean_name(&header.by).as_ref() == Some(&header.by)
                && (1..=MAX_FILES).contains(&usize::from(header.count))
                && (1..=MAX_INDEX).contains(&(header.length as usize)),
            INVALID
        );
        Audience::validate_slot(header.audience.as_ref(), header.id, server)?;
        ensure!(
            !header.id.is_private() || (header.id.revision == 1 && header.retired.is_none()),
            INVALID
        );
        bytes::<32>(&header.digest)?;
        if let Some(update) = &header.retired {
            let (_, prior) = Record {
                permit: record.permit.clone(),
                update: update.clone(),
            }
            .read(server)?;
            ensure!(
                prior.file.is_none()
                    && prior.id.slot() == header.id.slot()
                    && prior.id.revision < header.id.revision,
                INVALID
            );
        }
        Ok((author, header))
    }
    pub fn same_content(&self, other: &Self) -> bool {
        self.id == other.id
            && self.audience == other.audience
            && self.server == other.server
            && self.count == other.count
            && self.digest == other.digest
            && self.length == other.length
            && self.when == other.when
            && self.by == other.by
            && self.retired == other.retired
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Member {
    pub path: String,
    pub size: u64,
    pub root: String,
}

pub(super) struct Manifest {
    pub header: Header,
    /// Original bytes. Relays never reconstruct signed data from parsed JSON.
    pub raw: Arc<[u8]>,
}

impl Manifest {
    pub fn read(header: Header, raw: Arc<[u8]>) -> Result<(Self, Vec<Member>)> {
        ensure!(
            raw.len() == header.length as usize && encode(digest(&raw)) == header.digest,
            INVALID
        );
        let members: Vec<Member> = private_json(&raw, INVALID)?;
        ensure!(members.len() == usize::from(header.count), INVALID);
        let mut paths = disk::Paths::default();
        let mut size = 0_u64;
        for f in &members {
            ensure!(paths.insert(&f.path), INVALID);
            bytes::<32>(&f.root)?;
            size = size.checked_add(f.size).context(INVALID)?;
        }
        Ok((Self { header, raw }, members))
    }
}
