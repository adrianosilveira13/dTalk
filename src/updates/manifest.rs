//! Only the desktop client reads this channel. No room message can change its trust root.
use super::UpdateIssue;
use anyhow::{Context, Result, ensure};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};

const DOMAIN: &[u8] = b"dTalk desktop update v1\0";
#[cfg(target_os = "linux")]
pub(super) const TARGET: &str = "linux-x86_64";
#[cfg(target_os = "macos")]
pub(super) const TARGET: &str = "macos-aarch64";
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(super) const TARGET: &str = "windows-x86_64";
pub(super) const MAX_INDEX: u64 = 16 * 1024;
pub(super) const MAX_INSTALLER: u64 = 256 * 1024 * 1024;
const MAX_VALIDITY: u64 = 90 * 86400;
const CLOCK_SKEW: u64 = 300;

#[derive(Clone)]
pub struct Channel {
    pub(super) repository: String,
    product: String,
    key: VerifyingKey,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    product: String,
    repository: String,
    public_key: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Envelope {
    pub(super) signed: String,
    pub(super) signature: String,
}

#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Release {
    pub(super) schema: u32,
    pub(super) product: String,
    pub(super) repository: String,
    pub(super) channel: String,
    pub(super) target: String,
    pub(super) version: String,
    pub(super) published: u64,
    pub(super) expires: u64,
    pub(super) size: u64,
    pub(super) sha256: String,
}

pub(super) fn version(s: &str) -> Result<[u16; 3]> {
    let mut parts = s.split('.');
    let mut v = [0; 3];
    for field in &mut v {
        let text = parts.next().context("Expected a numeric release version")?;
        *field = text.parse()?;
        ensure!(field.to_string() == text, "Noncanonical version");
    }
    ensure!(parts.next().is_none(), "Unexpected version suffix");
    Ok(v)
}

fn token(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub(super) fn decode<const N: usize>(text: &str) -> Result<[u8; N]> {
    ensure!(
        text.len() == N * 2
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "Expected lowercase hex"
    );
    let mut bytes = [0; N];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16)?;
    }
    Ok(bytes)
}

impl Channel {
    /// Source builds without a configured release key cannot contact GitHub or install updates.
    pub fn embedded() -> Result<Option<Self>> {
        Self::parse(include_str!("../../installer/update-channel.json"))
    }

    pub(super) fn parse(json: &str) -> Result<Option<Self>> {
        let config: Config = serde_json::from_str(json)?;
        let (owner, repo) = config
            .repository
            .split_once('/')
            .context("Missing repository owner")?;
        ensure!(
            token(owner) && token(repo) && token(&config.product),
            "Invalid channel identity"
        );
        let Some(key) = config.public_key else {
            return Ok(None);
        };
        let key = VerifyingKey::from_bytes(&decode(&key)?)?;
        ensure!(!key.is_weak(), "Invalid release verification key");
        Ok(Some(Self {
            product: config.product,
            repository: config.repository,
            key,
        }))
    }

    /// A Windows install can still have a verified.json written before 1.20.0.
    /// The retired key can only authenticate local history strictly below the
    /// installed version. It can never authorize a download or an installation.
    pub(super) fn history(&self, input: &[u8], installed: &str) -> Result<Release> {
        let result = self.authenticate(input);
        if !cfg!(windows)
            || result.is_ok()
            || self.repository != "adrianosilveira13/dTalk-releases"
            || self.product != "io.github.adrianosilveira13.dtalk.windows-reference"
            || version(installed)? < [1, 20, 0]
        {
            return result;
        }
        const RETIRED: &str = "d9d8f749563f3c603f6dc97d30bb281124b2f31ef12d2dd44f5c8233c7525486";
        let legacy = Self {
            key: VerifyingKey::from_bytes(&decode(RETIRED)?)?,
            ..self.clone()
        };
        let past = legacy.authenticate(input)?;
        ensure!(
            ([1, 4, 0]..[1, 20, 0]).contains(&version(&past.version)?),
            "Outside the previous Windows release series"
        );
        Ok(past)
    }

    pub(super) fn authenticate(&self, input: &[u8]) -> Result<Release> {
        ensure!(input.len() as u64 <= MAX_INDEX, "Manifest too large");
        let envelope: Envelope = serde_json::from_slice(input)?;
        let signature = Signature::from_bytes(&decode(&envelope.signature)?);
        self.key
            .verify_strict(&[DOMAIN, envelope.signed.as_bytes()].concat(), &signature)
            .context("Invalid release signature")?;
        let r: Release = serde_json::from_str(&envelope.signed)?;
        ensure!(
            r.schema == 1
                && r.product == self.product
                && r.repository == self.repository
                && r.target == TARGET
                && r.channel == "stable",
            "Wrong update channel"
        );
        version(&r.version)?;
        decode::<32>(&r.sha256)?;
        ensure!(
            (1..=MAX_INSTALLER).contains(&r.size),
            "Invalid installer size"
        );
        ensure!(
            r.expires > r.published && r.expires - r.published <= MAX_VALIDITY,
            "Invalid release lifetime"
        );
        Ok(r)
    }
}

impl Release {
    /// Expired signed records still establish a version floor, but cannot authorize a new install.
    pub(super) fn check(&self, current: &str, previous: Option<&Self>, now: u64) -> Result<bool> {
        ensure!(
            self.published <= now.saturating_add(CLOCK_SKEW) && now < self.expires,
            UpdateIssue::Validity
        );
        let next = version(&self.version)?;
        let current = version(current)?;
        ensure!(next >= current, UpdateIssue::Version);
        if let Some(old) = previous {
            ensure!(next >= version(&old.version)?, UpdateIssue::Version);
            if self.version == old.version {
                ensure!(
                    self.sha256 == old.sha256
                        && self.size == old.size
                        && self.published >= old.published
                        && self.expires >= old.expires,
                    UpdateIssue::Version
                );
            }
        }
        Ok(next > current)
    }

    pub(super) fn asset(&self) -> String {
        if cfg!(target_os = "macos") {
            format!("Manga-macOS-{}-arm64.zip", self.version)
        } else if cfg!(target_os = "linux") {
            format!("Manga-Linux-{}-x86_64.tar.gz", self.version)
        } else {
            format!("Manga-Setup-{}-x64.exe", self.version)
        }
    }
}
