//! A sender rotates its content key at every distribution change. A helper
//! without the key can verify origin and freshness, but cannot open frames.
use crate::{
    flv,
    identity::{now, random, random_id, sign, verify},
};
use anyhow::{Context, Result, ensure};
use chacha20poly1305::{AeadInOut, ChaCha20Poly1305, KeyInit, Nonce};
use iroh::{PublicKey, SecretKey};
use room_model::{Id, Video};
use std::sync::Arc;
use zeroize::Zeroize;

const HEADER: usize = 37;
const SIGNATURE: usize = 64;
const MIN_SIZE: usize = HEADER + 5 + 20 + 16 + SIGNATURE;

pub(crate) struct Source {
    pub epoch: u64,
    pub secret: [u8; 32],
    next: u64,
}

impl Drop for Source {
    fn drop(&mut self) {
        self.secret.zeroize();
    }
}

fn nonce(seq: u64) -> Nonce {
    let mut bytes = [0u8; 12];
    bytes[4..].copy_from_slice(&seq.to_be_bytes());
    bytes.into()
}

fn fingerprint(server: PublicKey, packet: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::new()
        .chain_update(server.as_bytes())
        .chain_update(packet)
        .finalize()
        .into()
}

impl Source {
    pub fn new() -> Self {
        Self {
            epoch: random_id(),
            secret: random(),
            next: 1,
        }
    }
    /// The sequence belongs to the stream, even across fresh keys.
    pub fn next_seq(&self) -> u64 {
        self.next
    }
    pub fn rotate(&self) -> Self {
        Self {
            next: self.next,
            ..Self::new()
        }
    }
    pub fn seal(
        &mut self,
        server: PublicKey,
        key: &SecretKey,
        room: Id,
        v: &Video,
    ) -> Result<Arc<[u8]>> {
        ensure!(v.stream != 0 && flv::valid(v), "Quadro de vídeo inválido.");
        let seq = self.next;
        self.next = seq.checked_add(1).context("End of epoch")?;
        let mut out = Vec::with_capacity(HEADER + v.init.len() + v.frame.len() + 85);
        out.push(2);
        out.extend(room.to_be_bytes());
        out.extend(v.stream.to_be_bytes());
        out.extend(self.epoch.to_be_bytes());
        out.extend(seq.to_be_bytes());
        out.extend(now().to_be_bytes());
        let mut data = Vec::with_capacity(v.frame.len() + v.init.len() + 21);
        data.push(u8::from(v.key));
        data.extend((v.init.len() as u32).to_be_bytes());
        data.extend_from_slice(&v.init);
        data.extend_from_slice(&v.frame);
        ChaCha20Poly1305::new((&self.secret).into())
            .encrypt_in_place(&nonce(seq), &out, &mut data)
            .map_err(|_| anyhow::anyhow!("Video encryption failed"))?;
        out.extend(data);
        out.extend(sign(key, "video", &fingerprint(server, &out)));
        Ok(out.into())
    }
}

pub(crate) struct Frame<'a> {
    pub room: Id,
    pub stream: u64,
    pub epoch: u64,
    pub seq: u64,
    pub sent: u64,
    signed: &'a [u8],
    signature: &'a [u8; 64],
}

impl<'a> Frame<'a> {
    pub fn parse(raw: &'a [u8]) -> Result<Self> {
        ensure!(
            (MIN_SIZE..=flv::MAX_PACKET + 192).contains(&raw.len()) && raw[0] == 2,
            "Bad frame length"
        );
        let (signed, sig) = raw.split_at(raw.len() - SIGNATURE);
        Ok(Self {
            room: u32::from_be_bytes(raw[1..5].try_into()?),
            stream: u64::from_be_bytes(raw[5..13].try_into()?),
            epoch: u64::from_be_bytes(raw[13..21].try_into()?),
            seq: u64::from_be_bytes(raw[21..29].try_into()?),
            sent: u64::from_be_bytes(raw[29..37].try_into()?),
            signed,
            signature: sig.try_into()?,
        })
    }
    pub fn authenticate(&self, server: PublicKey, sender: PublicKey) -> Result<()> {
        verify(
            sender,
            "video",
            &fingerprint(server, self.signed),
            self.signature,
        )
    }
    pub fn open(&self, secret: &[u8; 32]) -> Result<Video> {
        let (aad, ciphertext) = self.signed.split_at(HEADER);
        let mut data = ciphertext.to_vec();
        ChaCha20Poly1305::new(secret.into())
            .decrypt_in_place(&nonce(self.seq), aad, &mut data)
            .map_err(|_| anyhow::anyhow!("Invalid video tag"))?;
        let len = u32::from_be_bytes(data[1..5].try_into()?) as usize;
        ensure!(
            data[0] <= 1 && len <= flv::MAX_INIT && len + 5 < data.len(),
            "Bad video header"
        );
        let v = Video {
            stream: self.stream,
            key: data[0] == 1,
            init: data[5..5 + len].into(),
            frame: data[5 + len..].into(),
        };
        ensure!(flv::valid(&v), "Invalid video");
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_helper_can_verify_but_not_open_or_replace_media() -> Result<()> {
        let issuer = SecretKey::generate();
        let owner = SecretKey::generate().public();
        let mut source = Source::new();
        let original = Video {
            stream: 428,
            key: false,
            init: Arc::from([]),
            frame: Arc::from([9, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 39, 1, 0, 0, 0, 0, 0, 0, 16]),
        };
        let mut bytes = source.seal(owner, &issuer, 7, &original)?.to_vec();
        let mut fresh = source.rotate();
        assert_ne!(fresh.secret, source.secret);
        let next = fresh.seal(owner, &issuer, 7, &original)?;
        assert_eq!(Frame::parse(&next)?.seq, 2);
        let packet = Frame::parse(&bytes)?;
        packet.authenticate(owner, issuer.public())?;
        assert!(
            packet
                .authenticate(issuer.public(), issuer.public())
                .is_err()
        );
        let decoded = packet.open(&source.secret)?;
        assert_eq!(decoded.frame, original.frame);
        assert!(packet.open(&Source::new().secret).is_err());
        bytes[HEADER + 12] ^= 1;
        assert!(
            Frame::parse(&bytes)?
                .authenticate(owner, issuer.public())
                .is_err()
        );
        assert!(Frame::parse(&bytes[..50]).is_err());
        Ok(())
    }
}
