//! The owner's signature, never a temporary coordinator, grants membership.
//! A single signed index commits to all channels, including private descriptors
//! that are delivered separately and only to their intended recipients.
use crate::{
    Policy,
    identity::{Signed, digest, encode, random_id},
};
use anyhow::{Context, Result, ensure};
use iroh::{PublicKey, SecretKey};
use room_model::{AVATARS, ICONS, Id, Kind, MAX_ROOMS, Profile, clean_name};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const MAX_DEVICES: usize = 96;
pub const MAX_BANS: usize = 256;

pub(crate) fn check_profile(p: &Profile) -> Result<()> {
    ensure!(
        p.avatar < AVATARS && clean_name(&p.name).as_ref() == Some(&p.name),
        "Nome ou avatar inválido."
    );
    Ok(())
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Channel {
    pub id: Id,
    pub name: String,
    pub icon: u8,
    pub kind: Kind,
    /// Replacing this random generation invalidates all older chat history.
    pub generation: u64,
}

impl Channel {
    pub fn new(name: impl Into<String>, kind: Kind, icon: u8) -> Self {
        Self {
            id: (random_id() as u32).max(1),
            name: name.into(),
            icon,
            kind,
            generation: random_id(),
        }
    }
    fn check(&self) -> Result<()> {
        ensure!(
            self.id > 0
                && self.generation > 0
                && (self.icon as usize) < ICONS
                && clean_name(&self.name).as_ref() == Some(&self.name),
            "Confira o canal e o ícone."
        );
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Permit {
    pub server: PublicKey,
    pub device: PublicKey,
    /// 0 for all channels, otherwise an individual channel ID.
    pub scope: Id,
}

impl Permit {
    pub fn issue(key: &SecretKey, device: PublicKey, scope: Id) -> Result<Signed> {
        Signed::make(
            key,
            "permit",
            &Self {
                server: key.public(),
                device,
                scope,
            },
        )
    }

    pub fn open(doc: &Signed, server: PublicKey) -> Result<Self> {
        let p: Self = doc.read(server, "permit", 512)?;
        ensure!(
            p.server == server && (p.scope == 0 || p.device != server),
            "Wrong authority"
        );
        Ok(p)
    }

    pub fn allows(&self, room: Id) -> bool {
        room != 0 && (self.scope == 0 || self.scope == room)
    }

    pub fn overlaps(&self, peer: &Self) -> bool {
        self.server == peer.server
            && (self.scope == 0 || peer.scope == 0 || self.scope == peer.scope)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChannelRef {
    pub id: Id,
    hash: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Charter {
    pub server: PublicKey,
    pub revision: u64,
    pub name: String,
    pub icon: u8,
    pub policy: Policy,
    pub channels: Vec<ChannelRef>,
    pub banned: Vec<PublicKey>,
}

impl Charter {
    pub fn check(&self, server: PublicKey, policy: Policy) -> Result<()> {
        let mut seen = HashSet::new();
        ensure!(
            self.server == server && self.policy == policy && self.revision > 0,
            "Wrong server or policy"
        );
        ensure!(
            clean_name(&self.name).as_ref() == Some(&self.name) && (self.icon as usize) < ICONS,
            "Nome ou ícone inválido."
        );
        ensure!(
            (1..=MAX_ROOMS).contains(&self.channels.len())
                && self
                    .channels
                    .iter()
                    .all(|r| r.id != 0 && seen.insert(r.id) && r.hash.len() == 43),
            "Canais inválidos."
        );
        ensure!(
            self.banned.len() <= MAX_BANS
                && !self.banned.contains(&server)
                && self.banned.iter().collect::<HashSet<_>>().len() == self.banned.len(),
            "Limite de bloqueios."
        );
        Ok(())
    }
    pub fn permits(&self, p: &Permit) -> bool {
        self.server == p.server
            && !self.banned.contains(&p.device)
            && (p.scope == 0 || self.channels.iter().any(|r| r.id == p.scope))
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Catalog {
    pub seal: Signed,
    /// Exact UTF-8 encodings. The signed charter binds their digests.
    pub entries: Vec<String>,
}

// Keep the original signed charter byte-compatible with older clients. A
// negotiated image is valid only for this exact owner-signed revision.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ServerPicture {
    charter_signature: String,
    image: room_model::ServerImage,
}

#[derive(Clone)]
pub(crate) struct Directory {
    pub charter: Charter,
    pub channels: Vec<Channel>,
    seal: Signed,
    raw: BTreeMap<Id, String>,
}

impl Directory {
    pub fn sign_image(&self, key: &SecretKey, image: room_model::ServerImage) -> Result<Signed> {
        ensure!(
            key.public() == self.charter.server,
            "Only the server owner can sign an image"
        );
        Signed::make(
            key,
            "server-image",
            &ServerPicture {
                charter_signature: self.seal.sig.clone(),
                image,
            },
        )
    }

    pub fn read_image(&self, proof: &Signed) -> Result<room_model::ServerImage> {
        let picture: ServerPicture = proof.read(self.charter.server, "server-image", 13 * 1024)?;
        ensure!(
            picture.charter_signature == self.seal.sig,
            "Server image does not match this directory"
        );
        Ok(picture.image)
    }

    pub fn create(
        key: &SecretKey,
        name: String,
        icon: u8,
        policy: Policy,
        channels: Vec<Channel>,
    ) -> Result<Self> {
        let charter = Charter {
            server: key.public(),
            name,
            icon,
            policy,
            revision: 0,
            channels: vec![],
            banned: vec![],
        };
        Self::publish(key, charter, channels)
    }
    pub fn publish(key: &SecretKey, mut charter: Charter, channels: Vec<Channel>) -> Result<Self> {
        ensure!(
            key.public() == charter.server,
            "Somente o proprietário pode alterar o servidor."
        );
        charter.revision = charter
            .revision
            .checked_add(1)
            .context("Version overflow")?;
        let mut raw = BTreeMap::new();
        charter.channels.clear();
        for channel in &channels {
            channel.check()?;
            let entry = serde_json::to_string(channel)?;
            charter.channels.push(ChannelRef {
                id: channel.id,
                hash: encode(digest(&entry)),
            });
            raw.insert(channel.id, entry);
        }
        charter.check(key.public(), charter.policy)?;
        let seal = Signed::make(key, "charter", &charter)?;
        Ok(Self {
            charter,
            channels,
            seal,
            raw,
        })
    }
    pub fn export(&self, peer: &Permit) -> Catalog {
        Catalog {
            seal: self.seal.clone(),
            entries: self
                .raw
                .iter()
                .filter(|(id, _)| peer.server == self.charter.server && peer.allows(**id))
                .map(|(_, entry)| entry.clone())
                .collect(),
        }
    }
    /// Partial updates are legitimate when a scoped peer has a newer index.
    /// Reuse unchanged descriptors, hide missing ones until a full member syncs.
    pub fn import(
        catalog: Catalog,
        me: &Permit,
        policy: Policy,
        old: Option<&Self>,
    ) -> Result<Self> {
        let charter: Charter = catalog.seal.read(me.server, "charter", 32768)?;
        charter.check(me.server, policy)?;
        ensure!(catalog.entries.len() <= MAX_ROOMS, "Too many channels");
        if let Some(previous) = old {
            // A removed key has no way back through a stale permit. Re-entry
            // requires a new device and a fresh grant from the owner.
            ensure!(
                previous
                    .charter
                    .banned
                    .iter()
                    .all(|k| charter.banned.contains(k)),
                "Removed device cannot be reinstated"
            );
            ensure!(
                previous.charter.revision < charter.revision
                    || (previous.charter.revision == charter.revision
                        && previous.seal == catalog.seal),
                "Stale or conflicting directory"
            );
        }
        let mut raw = BTreeMap::new();
        let mut decoded = BTreeMap::new();
        for entry in catalog.entries {
            ensure!(entry.len() <= 512, "Channel too large");
            let channel: Channel =
                crate::identity::private_json(entry.as_bytes(), "Canais inválidos.")?;
            channel.check()?;
            ensure!(
                me.allows(channel.id)
                    && charter
                        .channels
                        .iter()
                        .any(|r| r.id == channel.id && r.hash == encode(digest(&entry))),
                "Invalid channel descriptor"
            );
            ensure!(raw.insert(channel.id, entry).is_none(), "Duplicate channel");
            decoded.insert(channel.id, channel);
        }
        let mut channels = Vec::new();
        for r in &charter.channels {
            if let Some(channel) = decoded.remove(&r.id) {
                channels.push(channel);
            } else if me.allows(r.id)
                && let Some(entry) = old.and_then(|d| d.raw.get(&r.id))
                && encode(digest(entry)) == r.hash
            {
                raw.insert(r.id, entry.clone());
                channels.push(crate::identity::private_json(
                    entry.as_bytes(),
                    "Canais inválidos.",
                )?);
            }
        }
        Ok(Self {
            charter,
            channels,
            seal: catalog.seal,
            raw,
        })
    }
    pub fn channel(&self, id: Id) -> Option<&Channel> {
        self.channels.iter().find(|r| r.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn server_picture_is_bound_to_its_exact_signed_directory() -> Result<()> {
        use room_model::ServerImage;
        let owner = SecretKey::generate();
        let guest = SecretKey::generate();
        let directory = Directory::create(
            &owner,
            "Arcade".into(),
            2,
            Policy::Isolated,
            vec![Channel::new("Channel", Kind::Text, 0)],
        )?;
        let pixels = [17; ServerImage::SIDE * ServerImage::SIDE * 4];
        let image = ServerImage::from_rgba(&pixels).unwrap();
        assert!(ServerImage::from_rgba(&pixels[1..]).is_none());
        assert!(serde_json::from_str::<ServerImage>("\"not-a-photo\"").is_err());
        let proof = directory.sign_image(&owner, image.clone())?;
        assert_eq!(directory.read_image(&proof)?, image);
        assert!(directory.sign_image(&guest, image.clone()).is_err());
        let forged = Signed::make(
            &guest,
            "server-image",
            &ServerPicture {
                charter_signature: directory.seal.sig.clone(),
                image,
            },
        )?;
        assert!(directory.read_image(&forged).is_err());
        let next = Directory::publish(
            &owner,
            directory.charter.clone(),
            directory.channels.clone(),
        )?;
        assert!(next.read_image(&proof).is_err());
        let other = Directory::create(
            &guest,
            "Arcade".into(),
            2,
            Policy::Isolated,
            directory.channels,
        )?;
        assert!(other.read_image(&proof).is_err());
        Ok(())
    }

    #[test]
    fn only_owner_can_issue_scope_and_private_descriptors() -> Result<()> {
        let key = SecretKey::generate();
        let guest = SecretKey::generate();
        let one = Channel::new("geral", Kind::Text, 0);
        let hidden = Channel::new("só da equipe", Kind::Voice, 0);
        let d = Directory::create(
            &key,
            "Amigos".into(),
            0,
            Policy::Hybrid,
            vec![one.clone(), hidden.clone()],
        )?;
        let cert = Permit::issue(&key, guest.public(), one.id)?;
        let m = Permit::open(&cert, key.public())?;
        assert!(Permit::open(&cert, SecretKey::generate().public()).is_err());
        assert!(Permit::open(&Permit::issue(&guest, guest.public(), 0)?, key.public()).is_err());
        let subset = d.export(&m);
        assert!(!serde_json::to_string(&subset)?.contains(&hidden.name));
        assert_eq!(
            Directory::import(subset.clone(), &m, Policy::Hybrid, None)?
                .channels
                .len(),
            1
        );
        let mut altered = subset;
        altered.entries[0] = altered.entries[0].replace("geral", "trapaça");
        assert!(Directory::import(altered, &m, Policy::Hybrid, None).is_err());
        assert!(Directory::publish(&guest, d.charter.clone(), d.channels.clone()).is_err());
        let mut charter = d.charter.clone();
        charter.banned.push(m.device);
        let next = Directory::publish(&key, charter, d.channels.clone())?;
        assert!(!next.charter.permits(&m));
        assert!(Directory::import(d.export(&m), &m, Policy::Hybrid, Some(&next)).is_err());
        assert!(Directory::import(d.export(&m), &m, Policy::Isolated, None).is_err());
        Ok(())
    }
}
