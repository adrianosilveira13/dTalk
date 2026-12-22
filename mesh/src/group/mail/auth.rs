//! Per-recipient group authentication. Only the two endpoints can check a
//! tag. The tag list can travel through other members without giving them
//! the recipient's authentication key. No derived secret enters a log.
use super::{INVALID, PrivateGroup, PublicKey, SecretKey, Token, bytes, encode};
use anyhow::{Context, Result, ensure};
use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(super) struct Tag([u8; 16]);

impl TryFrom<String> for Tag {
    type Error = anyhow::Error;
    fn try_from(s: String) -> Result<Self> {
        ensure!(s.len() == 22, INVALID);
        Ok(Self(bytes(&s)?))
    }
}

impl From<Tag> for String {
    fn from(tag: Tag) -> String {
        encode(tag.0)
    }
}

pub(super) enum Payload<'a> {
    Message(&'a [u8]),
    Receipt(&'a Token),
}

pub(super) fn token(raw: &[u8]) -> Token {
    Sha256::new()
        .chain_update(b"private-group-token\0")
        .chain_update(raw)
        .finalize()
        .into()
}

fn pair(me: &SecretKey, peer: PublicKey, group: &PrivateGroup) -> Result<Zeroizing<[u8; 32]>> {
    let device = me.public();
    ensure!(
        device != peer && group.contains(peer) && group.contains(device),
        INVALID
    );
    let scalar = Zeroizing::new(me.as_signing_key().to_scalar_bytes());
    let shared = Zeroizing::new(peer.as_verifying_key().to_montgomery().mul_clamped(*scalar));
    ensure!(
        shared.as_bytes().iter().fold(0u8, |acc, b| acc | b) != 0,
        INVALID
    );
    let (a, b) = if device.as_bytes() < peer.as_bytes() {
        (device, peer)
    } else {
        (peer, device)
    };
    let mut key = Zeroizing::new([0; 32]);
    Hkdf::<Sha256>::new(Some(b"dTalk/private-group/pair/1"), shared.as_bytes())
        .expand_multi_info(
            &[
                group.server().as_bytes(),
                &group.id(),
                a.as_bytes(),
                b.as_bytes(),
            ],
            key.as_mut(),
        )
        .ok()
        .context(INVALID)?;
    Ok(key)
}

/// The positions always follow the fixed, sorted membership minus the issuer.
/// Direction is bound in addition to the unordered pair and the payload kind.
pub(super) fn slot(group: &PrivateGroup, from: PublicKey, to: PublicKey) -> Result<usize> {
    ensure!(group.contains(from), INVALID);
    group
        .members()
        .iter()
        .filter(|&&k| k != from)
        .position(|&k| k == to)
        .context(INVALID)
}

impl Payload<'_> {
    fn mac(&self, key: &[u8; 32], from: PublicKey, to: PublicKey) -> Hmac<Sha256> {
        let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("fixed length HMAC key");
        mac.update(match self {
            Self::Message(_) => b"message\0",
            Self::Receipt(_) => b"receipt\0",
        });
        mac.update(from.as_bytes());
        mac.update(to.as_bytes());
        mac.update(match self {
            Self::Message(data) => data,
            Self::Receipt(token) => token.as_slice(),
        });
        mac
    }

    pub(super) fn issue(&self, group: &PrivateGroup, me: &SecretKey) -> Result<Vec<Tag>> {
        let from = me.public();
        group
            .members()
            .iter()
            .copied()
            .filter(|&to| to != from)
            .map(|to| {
                let key = pair(me, to, group)?;
                let mac = self.mac(&key, from, to).finalize().into_bytes();
                Ok(Tag(mac[..16].try_into().expect("SHA-256 length")))
            })
            .collect()
    }

    pub(super) fn check(
        &self,
        group: &PrivateGroup,
        me: &SecretKey,
        from: PublicKey,
        tag: Tag,
    ) -> Result<()> {
        let key = pair(me, from, group)?;
        self.mac(&key, from, me.public())
            .verify_truncated_left(&tag.0)
            .ok()
            .context(INVALID)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pair_and_direction_match_the_published_fixture() -> Result<()> {
        let [server, a, b, c] = [1, 2, 3, 4].map(|i| SecretKey::from_bytes(&[i; 32]));
        let group = PrivateGroup::new(server.public(), vec![a.public(), b.public(), c.public()])?;
        let expected: serde_json::Value =
            serde_json::from_str(include_str!("../../../tests/vectors.json"))?;
        let data = &expected["group_delivery"];
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(&group.id()), data["group"]);
        let ab = pair(&a, b.public(), &group)?;
        let ba = pair(&b, a.public(), &group)?;
        assert!(*ab == *ba);
        assert_eq!(hex(&*ab), data["pair_ab"]);
        let tag = Payload::Message(b"exemplo").issue(&group, &a)?[1];
        assert_eq!(hex(&tag.0), data["message_ab"]);
        let check = Payload::Message(b"exemplo")
            .mac(&ba, a.public(), b.public())
            .finalize()
            .into_bytes();
        assert_eq!(tag.0, check[..16]);
        let id = token(b"exemplo");
        assert_eq!(hex(&id), data["token"]);
        let receipt = Payload::Receipt(&id).issue(&group, &b)?[0];
        assert_eq!(hex(&receipt.0), data["receipt_ba"]);
        assert!(
            Payload::Receipt(&id)
                .check(&group, &b, a.public(), receipt)
                .is_err()
        );
        assert!(
            Payload::Message(&id)
                .check(&group, &a, b.public(), receipt)
                .is_err()
        );
        Ok(())
    }
}
