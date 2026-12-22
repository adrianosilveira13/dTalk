//! Opt-in, on-demand chat files. Only a short descriptor is part of chat.
//! The bytes remain with the original author until the reader requests them.
use crate::{
    PublicKey,
    identity::{bytes, digest, encode, random_id},
};
use anyhow::{Context, Result, ensure};
use room_model::Id;
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

pub const MAX_SIZE: usize = 10 * 1024 * 1024;
pub(crate) const CHUNK: usize = 48 * 1024;
pub const MAX_NAME: usize = 120;
const INVALID: &str = "Arquivo inválido ou maior que 10 MiB.";

/// No filesystem paths, special Windows names, hidden file prefixes,
/// alternate streams, bidi overrides or inline formatting delimiters.
pub fn valid_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !stem.is_empty()
        && !matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !((stem.starts_with("LPT") || stem.starts_with("COM"))
            && stem.chars().count() == 4
            && stem.chars().last().is_some_and(char::is_numeric))
        && name.trim() == name
        && !name.ends_with('.')
        && name.len() <= MAX_NAME
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || " -_().,+@[]".contains(c))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub name: String,
    pub size: usize,
    pub spoiler: bool,
    token: u64,
    digest: [u8; 32],
}

impl Info {
    /// Keep the final extension, including its dot, outside the editable name.
    pub fn name_parts(&self) -> (&str, &str) {
        self.name
            .split_at(self.name.rfind('.').unwrap_or(self.name.len()))
    }
    /// File names are metadata, even when they contain an @ sign.
    pub fn mentions(text: &str, name: &str, user: Id) -> bool {
        if !text.contains('@') {
            return false;
        }
        let body = Self::parse(text).map_or(text, |(caption, _)| caption);
        room_model::reference::mentions(body, name, user)
    }
    /// The reference must close the message. A plain caption cannot turn
    /// a URL into a request or provide a destination on the filesystem.
    pub fn parse(text: &str) -> Option<(&str, Self)> {
        let (prefix, raw) = text.rsplit_once("\nmanga://file/")?;
        let (caption, title) = prefix.rsplit_once('\n').unwrap_or(("", prefix));
        let title = title.strip_prefix("📎 ")?;
        let hidden = title.strip_prefix("||").and_then(|s| s.strip_suffix("||"));
        let name = hidden.unwrap_or(title);
        if !valid_name(name) {
            return None;
        }
        let (token, rest) = raw.split_once('/')?;
        let (size, hash) = rest.split_once('/')?;
        if token.len() != 16 || !token.bytes().all(|b| b.is_ascii_hexdigit()) || hash.len() != 43 {
            return None;
        }
        let token = u64::from_str_radix(token, 16).ok()?;
        let size = size.parse().ok()?;
        if token == 0 || !(1..=MAX_SIZE).contains(&size) {
            return None;
        }
        let digest = bytes(hash).ok()?;
        let info = Self {
            name: name.into(),
            size,
            token,
            digest,
            spoiler: hidden.is_some(),
        };
        (info.message(caption) == text).then_some((caption, info))
    }
    pub fn message(&self, caption: &str) -> String {
        let mut text = caption.trim().to_owned();
        if !text.is_empty() {
            text.push('\n');
        }
        let guard = if self.spoiler { "||" } else { "" };
        text.push_str(&format!(
            "📎 {guard}{}{guard}\nmanga://file/{:016x}/{}/{}",
            self.name,
            self.token,
            self.size,
            encode(self.digest)
        ));
        text
    }
    pub fn token(&self) -> u64 {
        self.token
    }
    pub fn verify(&self, data: &[u8]) -> bool {
        data.len() == self.size && digest(data) == self.digest
    }
}

#[derive(Clone)]
pub struct File {
    info: Info,
    data: Arc<[u8]>,
}

impl File {
    pub fn new(name: String, data: Vec<u8>) -> Result<Self> {
        ensure!(
            valid_name(&name) && (1..=MAX_SIZE).contains(&data.len()),
            INVALID
        );
        let info = Info {
            name,
            size: data.len(),
            spoiler: false,
            token: random_id(),
            digest: digest(&data),
        };
        Ok(Self {
            info,
            data: data.into(),
        })
    }
    /// Reuse the verified bytes without reusing a transfer identifier
    /// across conversations. The new publication keeps its spoiler flag.
    pub fn forwarded(&self) -> Self {
        let mut file = self.clone();
        file.info.token = random_id();
        file
    }
    /// Retitle an unpublished draft without changing its type or bytes.
    pub fn rename_stem(&mut self, stem: &str) -> Result<()> {
        let suffix = self.info.name_parts().1;
        ensure!(
            stem.len() <= MAX_NAME
                && stem == stem.trim()
                && !stem.ends_with('.')
                && (!suffix.is_empty() || !stem.contains('.')),
            INVALID
        );
        let next = format!("{stem}{suffix}");
        ensure!(valid_name(&next), INVALID);
        self.info.name = next;
        Ok(())
    }
    pub fn set_spoiler(&mut self, on: bool) {
        self.info.spoiler = on;
    }
    pub fn info(&self) -> &Info {
        &self.info
    }
    pub fn data(&self) -> &[u8] {
        &self.data
    }
    /// Check bytes retrieved from a peer or a local protected copy.
    pub fn received(info: Info, data: Vec<u8>) -> Result<Self> {
        ensure!(
            valid_name(&info.name) && (1..=MAX_SIZE).contains(&info.size) && info.verify(&data),
            "O arquivo recebido não corresponde à mensagem."
        );
        Ok(Self {
            info,
            data: data.into(),
        })
    }
}

pub use crate::ChatTarget as Destination;
pub enum Request {
    Publish {
        to: Destination,
        caption: String,
        file: File,
    },
    /// Private transfers use room zero. A group request must include the
    /// exact group identifier in addition to the author's full device key.
    Download {
        group: Option<crate::GroupId>,
        room: Id,
        author: PublicKey,
        message: u64,
    },
    /// Erase all private group queues on this device, including hidden groups.
    ForgetAllGroups,
    /// Stop serving this group copy. No removal goes to other participants.
    ForgetGroup {
        group: crate::GroupId,
        message: Option<u64>,
    },
    Forget {
        peer: PublicKey,
        message: Option<u64>,
    },
}
pub enum Response {
    Published(u64),
    Downloaded(File),
    Forgotten,
}

#[derive(Default, Clone)]
pub struct Progress {
    received: Arc<AtomicUsize>,
    cancelled: Arc<AtomicBool>,
}
impl Progress {
    pub fn received(&self) -> usize {
        self.received.load(Ordering::Relaxed)
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed)
    }
    pub(crate) fn advance(&self, offset: usize) {
        self.received.store(offset, Ordering::Relaxed)
    }
    pub(crate) fn stopped(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }
}

pub struct Transfer {
    pub result: crossbeam_channel::Receiver<Result<Response>>,
    pub progress: Progress,
}
impl Drop for Transfer {
    fn drop(&mut self) {
        self.progress.cancel()
    }
}

impl crate::Controller {
    pub fn attachment(&self, action: Request) -> Result<Transfer> {
        let (reply, result) = crossbeam_channel::bounded(1);
        let progress = Progress::default();
        self.request(crate::Command::Attachment(action, progress.clone(), reply))
            .context("Não foi possível iniciar o envio ou download.")?;
        Ok(Transfer { result, progress })
    }
}

// An absent group denotes a channel or a pair. Reject null instead of
// falling back to a different conversation when the field is malformed.
fn explicit_group<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Frame {
    Get {
        #[serde(
            default,
            deserialize_with = "explicit_group",
            skip_serializing_if = "Option::is_none"
        )]
        group: Option<String>,
        room: Id,
        message: u64,
        request: u64,
    },
    Data {
        request: u64,
        offset: u32,
        data: String,
    },
    Cancel {
        request: u64,
    },
    Missing {
        request: u64,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_draft_title_never_changes_the_extension_or_weakens_validation() -> Result<()> {
        let mut image = File::new("Café.2.PNG".into(), vec![1, 2, 3])?;
        image.set_spoiler(true);
        let before = image.clone();
        assert_eq!(image.info().name_parts(), ("Café.2", ".PNG"));
        for bad in [
            "",
            " ",
            "file.",
            " a",
            "CON",
            "../abc",
            "test\\123",
            "img*",
            "name\n",
            "invoice\u{202e}exe",
            &"é".repeat(59),
        ] {
            assert!(image.rename_stem(bad).is_err());
            assert_eq!(image.info(), before.info());
        }
        image.rename_stem("Água 月")?;
        assert_eq!(image.info().name, "Água 月.PNG");
        assert_eq!(image.info().token(), before.info().token());
        assert!(image.info().spoiler && image.info().verify(before.data()));
        assert!(Arc::ptr_eq(&image.data, &before.data));
        assert_eq!(
            Info::parse(&image.info().message("")).unwrap().1,
            *image.info()
        );
        let mut plain = File::new("README".into(), vec![1])?;
        assert!(plain.rename_stem("program.exe").is_err());
        plain.rename_stem("Instruções")?;
        assert_eq!(plain.info().name_parts(), ("Instruções", ""));
        Ok(())
    }
    #[test]
    fn descriptors_are_canonical_bounded_and_checked_against_the_bytes() -> Result<()> {
        let mut file = File::new("Café 夢 (2).png".into(), vec![42; 72])?;
        file.set_spoiler(true);
        let text = file.info.message("um plano");
        let (caption, info) = Info::parse(&text).unwrap();
        assert_eq!(caption, "um plano");
        assert_eq!(&info, file.info());
        assert!(text.contains("||Café 夢 (2).png||"));
        assert!(info.verify(file.data()));
        let other = file.forwarded();
        assert_ne!(other.info().token(), info.token());
        assert!(other.info().spoiler);
        assert!(other.info().verify(file.data()));
        assert!(Arc::ptr_eq(&file.data, &other.data));
        assert!(!info.verify(&[41; 72]));
        for invalid in [
            text.replace("/72/", "/0/"),
            text.replace("/72/", "/072/"),
            text.replace("/72/", "/10485761/"),
            text.replace(".png", "/etc"),
            text.clone() + "\nmore",
        ] {
            assert!(Info::parse(&invalid).is_none())
        }
        assert!(File::new("empty".into(), vec![]).is_err());
        Ok(())
    }
    #[test]
    fn mentions_only_count_in_the_caption() -> Result<()> {
        let mut f = File::new("foto @Alex.png".to_string(), vec![1, 2, 3])?;
        for spoiler in [false, true] {
            f.set_spoiler(spoiler);
            assert!(!Info::mentions(&f.info().message("Foto"), "Alex", 7));
            assert!(Info::mentions(&f.info().message("Oi, @Alex."), "Alex", 7));
        }
        Ok(())
    }

    #[test]
    fn file_labels_cannot_encode_paths_devices_or_disguised_extensions() {
        for name in [
            "",
            "/tmp/a",
            "../a",
            "a\\b",
            ".desktop",
            "a.",
            "a:stream",
            "COM1.txt",
            "con",
            "NUL.jpg",
            "a\nb",
            "a\u{202e}gnp.exe",
            "||a||",
            "á\u{200d}b",
        ] {
            assert!(!valid_name(name), "{name}")
        }
        assert!(valid_name("arquivo-1.2 final.pdf"));
    }
}
