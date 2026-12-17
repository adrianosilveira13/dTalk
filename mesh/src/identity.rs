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
    Ok(URL_SAFE_NO_PAD.decode(s)?)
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
    [b"p2p-room/1/".as_slice(), domain.as_bytes(), b"\0", raw].concat()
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
        Ok(serde_json::from_slice(&raw)?)
    }

    /// For self-describing documents where the key has to be extracted first.
    pub fn inspect<T: DeserializeOwned>(
        &self,
        domain: &str,
        max: usize,
        issuer: impl FnOnce(&T) -> PublicKey,
    ) -> Result<T> {
        let raw = self.unpack(max)?;
        let obj = serde_json::from_slice(&raw)?;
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
