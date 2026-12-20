//! Per-server decisions about *device keys*. Labels, small display IDs, host
//! names and network addresses are never inputs to a verification decision.
use crate::{Choices, PublicKey, access::MAX_DEVICES, contacts::Contacts};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    sync::Arc,
};

/// A symmetric, server-specific fingerprint for comparison out of band.
/// Compare all eight groups on both devices. This contains no bearer secret.
pub fn verification_code(server: PublicKey, a: PublicKey, b: PublicKey) -> String {
    let (a, b) = if a < b { (a, b) } else { (b, a) };
    let digest = Sha256::new()
        .chain_update(b"p2p-room/2/verification\0")
        .chain_update(server.as_bytes())
        .chain_update(a.as_bytes())
        .chain_update(b.as_bytes())
        .finalize();
    let mut code = String::with_capacity(71);
    for (i, byte) in digest.iter().enumerate() {
        if i != 0 && i % 4 == 0 {
            code.push(' ');
        }
        write!(&mut code, "{byte:02X}").expect("write to string");
    }
    code
}

/// State of a device requiring a relay. Hybrid peers still report the actual
/// selected path on each individual LinkInfo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RelayStatus {
    #[default]
    NotRequired,
    Connecting,
    Connected,
    Unavailable,
}

/// The user selected an existing contact and supplied another device's
/// authenticated reconnection card. The second key needs explicit review.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdentityChange {
    pub expected: PublicKey,
    pub presented: PublicKey,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SecurityView {
    pub relay: RelayStatus,
    /// Authenticated contact cards eligible for manual verification or a
    /// targeted reconnection. A forwarded author grant alone is insufficient.
    pub confirmable: Arc<[PublicKey]>,
    /// Extra human confirmation, in addition to mandatory protocol checks.
    pub verified: Arc<[PublicKey]>,
    /// Explicit local vetoes, independent from the server owner's bans.
    pub blocked: Arc<[PublicKey]>,
    /// Pending manual checks. Presented keys are also paused.
    pub changes: Arc<[IdentityChange]>,
    /// Known devices for which the latest protected handshake failed.
    pub failed: Arc<[PublicKey]>,
}
impl SecurityView {
    pub(crate) fn starting(choices: Choices) -> Self {
        Self {
            relay: if choices.relay_only {
                RelayStatus::Connecting
            } else {
                RelayStatus::NotRequired
            },
            ..Self::default()
        }
    }

    /// A local decision to refuse a device until the user acts.
    pub fn paused(&self, device: PublicKey) -> bool {
        self.blocked.contains(&device) || self.changes.iter().any(|c| c.presented == device)
    }
}

/// Encrypted local snapshot only. No network message can set these fields.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Trust {
    pub verified: BTreeSet<PublicKey>,
    pub blocked: BTreeSet<PublicKey>,
    pub changes: BTreeMap<PublicKey, PublicKey>,
}
impl Trust {
    pub fn paused(&self, device: PublicKey) -> bool {
        self.blocked.contains(&device) || self.changes.contains_key(&device)
    }

    pub fn validate(&self, contacts: &Contacts, me: PublicKey) -> Result<()> {
        ensure!(
            self.verified.len() <= MAX_DEVICES
                && self.blocked.len() <= MAX_DEVICES
                && self.changes.len() <= MAX_DEVICES
                && self
                    .verified
                    .iter()
                    .all(|key| contacts.items.contains_key(key) && !self.paused(*key))
                && !self.blocked.contains(&me)
                && self.changes.iter().all(|(presented, expected)| {
                    presented != expected && contacts.items.contains_key(presented)
                }),
            "As decisões de segurança salvas são inconsistentes."
        );
        Ok(())
    }

    pub fn retain(&mut self, contacts: &Contacts) {
        self.verified.retain(|k| contacts.items.contains_key(k));
        // A blocked key may be known only through a signed offline sound or
        // the owner's roster. Never lift a veto just because a contact vanishes.
        // Revocation of the old key must never release the new one.
        self.changes.retain(|k, _| contacts.items.contains_key(k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::SecretKey;

    #[test]
    fn both_parties_compare_the_same_complete_server_bound_fingerprint() {
        let keys = [1, 2, 3, 4].map(|n| SecretKey::from_bytes(&[n; 32]).public());
        let [server, a, b, other] = keys;
        let code = verification_code(server, a, b);
        assert_eq!(code.len(), 71);
        assert_eq!(code.split(' ').count(), 8);
        assert_eq!(code, verification_code(server, b, a));
        assert_ne!(code, verification_code(other, a, b));
        assert_ne!(code, verification_code(server, a, other));
    }
}
