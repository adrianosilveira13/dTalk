//! Exact-byte signatures. Never re-serialize a received document to verify it.
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use iroh::{PublicKey, SecretKey, Signature};
use room_model::Id;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub(crate) fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("OS random source");
    bytes
}

pub(crate) fn random_id() -> u64 {
    u64::from_be_bytes(random()).max(1)
}

pub(crate) fn encode(bytes: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub(crate) fn decode(s: &str) -> Result<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(s).ok().context("Invalid encoding")
}

/// Serde can include an untrusted field name or value in its diagnostic.
/// Drop that source, including its error chain, before a caller can show
/// or log a code, signed payload or private record.
pub(crate) fn private_json<T: DeserializeOwned>(raw: &[u8], message: &'static str) -> Result<T> {
    serde_json::from_slice(raw).ok().context(message)
}

pub(crate) fn bytes<const N: usize>(s: &str) -> Result<[u8; N]> {
    decode(s)?.try_into().ok().context("Invalid field length")
}

pub(crate) fn digest(bytes: impl AsRef<[u8]>) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// Short identifiers are for app display and in-memory lookup only.
/// The authority and all signed objects use 32-byte public keys.
pub fn short_id(server: PublicKey, member: PublicKey) -> Id {
    if member == server {
        return 1;
    }
    u32::from_be_bytes(digest(member.as_bytes())[..4].try_into().unwrap()).max(2)
}

fn input(domain: &str, raw: &[u8]) -> Vec<u8> {
    // A saved permit, directory, history, image or sound remains verifiable
    // without its author. V2 issues new invitations, routes and link proofs.
    let prefix = match domain {
        "invite" | "route" | "noise-xx" => b"p2p-room/2/",
        _ => b"p2p-room/1/",
    };
    [prefix.as_slice(), domain.as_bytes(), b"\0", raw].concat()
}

pub(crate) fn sign(key: &SecretKey, domain: &str, raw: &[u8]) -> [u8; 64] {
    key.sign(&input(domain, raw)).to_bytes()
}

pub(crate) fn verify(key: PublicKey, domain: &str, raw: &[u8], signature: &[u8; 64]) -> Result<()> {
    key.verify(&input(domain, raw), &Signature::from_bytes(signature))
        .map_err(|_| anyhow::anyhow!("Invalid signature"))
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Signed {
    pub data: String,
    pub sig: String,
}

impl Signed {
    /// A device that is offline cannot refresh a saved contact card. This
    /// permits only a previously stored v1 dial hint. Network cards and
    /// manual reconnection codes must pass the v2 verifier.
    pub fn read_old_local_route<T: DeserializeOwned>(&self, key: PublicKey) -> Result<T> {
        let raw = self.unpack(512)?;
        key.verify(
            &[b"p2p-room/1/route\0".as_slice(), &raw].concat(),
            &Signature::from_bytes(&bytes(&self.sig)?),
        )
        .map_err(|_| anyhow::anyhow!("Invalid saved address"))?;
        private_json(&raw, "Invalid saved address")
    }
    pub fn make(key: &SecretKey, domain: &str, value: &impl Serialize) -> Result<Self> {
        let raw = serde_json::to_vec(value)?;
        Ok(Self {
            data: encode(&raw),
            sig: encode(sign(key, domain, &raw)),
        })
    }

    pub fn read<T: DeserializeOwned>(&self, key: PublicKey, domain: &str, max: usize) -> Result<T> {
        let raw = self.unpack(max)?;
        verify(key, domain, &raw, &bytes(&self.sig)?)?;
        private_json(&raw, "Invalid signed document")
    }

    /// For self-describing documents where the key has to be extracted first.
    pub fn inspect<T: DeserializeOwned>(
        &self,
        domain: &str,
        max: usize,
        issuer: impl FnOnce(&T) -> PublicKey,
    ) -> Result<T> {
        let raw = self.unpack(max)?;
        let obj = private_json(&raw, "Invalid signed document")?;
        verify(issuer(&obj), domain, &raw, &bytes(&self.sig)?)?;
        Ok(obj)
    }

    fn unpack(&self, max: usize) -> Result<Vec<u8>> {
        ensure!(
            self.data.len() <= (max * 4).div_ceil(3) && self.sig.len() == 86,
            "Signature bounds"
        );
        let raw = decode(&self.data)?;
        ensure!(raw.len() <= max, "Document too large");
        Ok(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_private_fields_do_not_escape_in_debug_or_display_errors() -> Result<()> {
        let key = SecretKey::generate();
        let doc = Signed::make(&key, "chat", &"synthetic-private-field")?;
        let error = doc.read::<u64>(key.public(), "chat", 64).unwrap_err();
        assert_eq!(error.to_string(), "Invalid signed document");
        assert!(!format!("{error:?}").contains("synthetic-private-field"));
        assert_eq!(error.chain().count(), 1);
        Ok(())
    }

    #[test]
    fn signature_binds_bytes_key_and_purpose() -> Result<()> {
        let key = SecretKey::from_bytes(&[42; 32]);
        let mut doc = Signed::make(&key, "chat", &"Olá, 🦀")?;
        assert_eq!(doc.read::<String>(key.public(), "chat", 32)?, "Olá, 🦀");
        assert!(doc.read::<String>(key.public(), "chat", 4).is_err());
        assert!(doc.read::<String>(key.public(), "join", 32).is_err());
        assert!(
            doc.read::<String>(SecretKey::generate().public(), "chat", 32)
                .is_err()
        );
        doc.data = encode(" \"Olá, 🦀\"");
        assert!(doc.read::<String>(key.public(), "chat", 32).is_err());
        Ok(())
    }
}
