//! Device-local secret state. Applications must encrypt the snapshot at rest.
//! Never send the snapshot (including the signing seed) across the network.
use crate::{
    Channel, Choices, Invitation, LocalAddress, Policy, RelaySet, Vault,
    access::{Catalog, Directory, MAX_DEVICES, Permit, check_profile},
    contacts::{Card, Contacts},
    history::{Event, Feed, MAX_EVENTS, MAX_EXTRAS},
    identity::{Signed, encode},
    invite::Tickets,
};
use anyhow::{Context, Result, ensure};
use iroh::{PublicKey, SecretKey};
use room_model::{Id, MAX_ROOMS, Profile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use zeroize::{Zeroize, Zeroizing};

pub const MAX_SNAPSHOT: usize = 96 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
pub struct Summary {
    pub server: PublicKey,
    pub name: String,
    /// Cache of the owner's signed icon for closed servers. Legacy index
    /// entries and invitations show the default until a charter is verified.
    #[serde(default)]
    pub icon: u8,
    /// Closed-server display cache. Restore derives this from a signed record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<room_model::ServerImage>,
    pub policy: Policy,
    pub owner: bool,
    pub scope: Id,
    pub profile: Profile,
    pub choices: Choices,
    pub local: LocalAddress,
    /// Local binding to a trusted relay map. Never sent to other clients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
}

impl Summary {
    // Membership is authenticated on creation, join and restore. The public
    // server key, never a mutable profile or the call coordinator, owns it.
    pub(crate) fn owned_by(&self, device: PublicKey) -> bool {
        self.owner && self.server == device
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct SavedProfile {
    pub scope: Id,
    pub profile: Profile,
}

#[derive(Clone)]
pub(crate) struct Membership {
    pub me: Permit,
    pub trust: crate::security::Trust,
    pub proof: Signed,
    pub directory: Directory,
    pub server_image: Option<std::sync::Arc<Signed>>,
    pub contacts: Contacts,
    pub aliases: BTreeMap<PublicKey, String>,
    pub profiles: BTreeMap<PublicKey, SavedProfile>,
    pub photos: BTreeMap<PublicKey, crate::photo::Record>,
    pub board: crate::soundboard::Catalog,
    /// Owner-signed permissions for authors we learned about without their
    /// endpoint. These never enter discovery, dialing, presence or chat.
    pub board_grants: BTreeMap<PublicKey, (Permit, Signed)>,
    pub tickets: Tickets,
    pub feeds: BTreeMap<Id, Feed>,
    pub serial: u64,
}

impl Membership {
    pub fn remember_profile(&mut self, device: PublicKey, scope: Id, profile: &Profile) -> bool {
        if self
            .profiles
            .get(&device)
            .is_some_and(|p| p.scope == scope && p.profile == *profile)
        {
            return false;
        }
        self.profiles.insert(
            device,
            SavedProfile {
                scope,
                profile: profile.clone(),
            },
        );
        true
    }

    pub fn visible(&self, device: PublicKey, scope: Id) -> bool {
        visible(&self.me, &self.directory, device, scope)
    }

    pub fn sound_author(&self, author: PublicKey) -> Option<(&Permit, &Signed)> {
        self.contacts
            .items
            .get(&author)
            .map(|c| (&c.permit, &c.card.proof))
            .or_else(|| self.board_grants.get(&author).map(|(p, s)| (p, s)))
    }

    /// Apply a signed catalog to a private snapshot before any public effects.
    pub fn install(&mut self, new: Directory) {
        self.feeds.retain(|id, feed| {
            feed.purge(&new.charter.banned);
            new.channel(*id).is_some_and(|c| {
                self.directory
                    .channel(*id)
                    .is_some_and(|v| v.generation == c.generation)
            })
        });
        self.directory = new;
        let d = &self.directory;
        self.contacts
            .items
            .retain(|_, c| d.charter.permits(&c.permit));
        self.trust.retain(&self.contacts);
        self.profiles
            .retain(|&k, p| visible(&self.me, d, k, p.scope));
        self.photos
            .retain(|k, _| *k == self.me.device || self.contacts.items.contains_key(k));
        self.board_grants.retain(|_, (p, _)| d.charter.permits(p));
        let n = self.board.records.len();
        self.board.records.retain(|(k, _), _| {
            *k == self.me.device
                || self.contacts.items.contains_key(k)
                || self.board_grants.contains_key(k)
        });
        if n != self.board.records.len() {
            self.board.epoch += 1;
            self.board.refresh();
        }
        self.aliases
            .retain(|k, _| self.contacts.items.contains_key(k));
    }

    pub fn fresh(me: Permit, proof: Signed, directory: Directory) -> Self {
        Self {
            me,
            trust: Default::default(),
            proof,
            directory,
            server_image: None,
            contacts: Contacts::default(),
            aliases: Default::default(),
            profiles: Default::default(),
            photos: Default::default(),
            board: Default::default(),
            board_grants: Default::default(),
            tickets: Tickets::default(),
            feeds: BTreeMap::new(),
            serial: 0,
        }
    }
}

fn visible(me: &Permit, directory: &Directory, device: PublicKey, scope: Id) -> bool {
    let permit = Permit {
        device,
        server: me.server,
        scope,
    };
    device != me.device && me.overlaps(&permit) && directory.charter.permits(&permit)
}

#[derive(Serialize, Deserialize)]
#[serde(transparent)]
struct Seed(String);

impl Seed {
    fn read(&self) -> Result<SecretKey> {
        use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
        let mut data = Zeroizing::new([0; 32]);
        let count = URL_SAFE_NO_PAD.decode_slice(&self.0, &mut *data)?;
        ensure!(count == 32, "Invalid private key size");
        Ok(SecretKey::from_bytes(&data))
    }
    fn export(key: &SecretKey) -> Self {
        let data = Zeroizing::new(key.to_bytes());
        Self(encode(data.as_slice()))
    }
}
impl Drop for Seed {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    format: u8,
    #[serde(default)]
    trust: Option<crate::security::Trust>,
    summary: Summary,
    serial: u64,
    proof: Signed,
    catalog: Catalog,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    server_image: Option<std::sync::Arc<Signed>>,
    contacts: Vec<Card>,
    #[serde(default)]
    aliases: BTreeMap<PublicKey, String>,
    #[serde(default)]
    profiles: BTreeMap<PublicKey, SavedProfile>,
    // Keep the signed removal even after the cache has been emptied.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    photos: BTreeMap<PublicKey, Signed>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    board: Vec<(PublicKey, Signed)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    board_grants: Vec<Signed>,
    tickets: Tickets,
    history: BTreeMap<Id, Vec<Event>>,
    // Separate collection so clients with only the original six reactions
    // continue to read the base snapshot and all its original votes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    feedback: BTreeMap<Id, Vec<Event>>,
    // Write the seed last to limit copies during growth of the JSON buffer.
    seed: Seed,
}

pub(crate) enum Entry {
    Known(Box<Membership>),
    New(Invitation),
}

pub struct Device {
    pub(crate) relays: RelaySet,
    pub(crate) info: Summary,
    pub(crate) key: SecretKey,
    pub(crate) entry: Entry,
}

impl Device {
    /// Create on the process default network. For independent networks use
    /// [RelaySet::create].
    pub fn create(
        name: String,
        icon: u8,
        policy: Policy,
        channels: Vec<Channel>,
        profile: Profile,
    ) -> Result<Self> {
        RelaySet::installed(policy).create(name, icon, policy, channels, profile)
    }
    pub fn join(invitation: Invitation, profile: Profile) -> Result<Self> {
        RelaySet::installed(invitation.policy()).join(invitation, profile)
    }
    pub fn restore(data: &[u8]) -> Result<Self> {
        let stored = Snapshot::read(data)?;
        RelaySet::installed(stored.summary.policy).restore_snapshot(stored)
    }
}

impl RelaySet {
    /// Creation is local. No network starts until explicitly attached.
    pub fn create(
        &self,
        name: String,
        icon: u8,
        policy: Policy,
        channels: Vec<Channel>,
        profile: Profile,
    ) -> Result<Device> {
        check_profile(&profile)?;
        let key = SecretKey::generate();
        let server = key.public();
        let directory = Directory::create(&key, name.clone(), icon, policy, channels)?;
        let proof = Permit::issue(&key, server, 0)?;
        let membership = Membership::fresh(Permit::open(&proof, server)?, proof, directory);
        let info = Summary {
            server,
            name,
            icon: membership.directory.charter.icon,
            photo: None,
            policy,
            owner: true,
            network: self.network(policy),
            scope: 0,
            profile,
            choices: Choices::default().effective(policy),
            local: LocalAddress::default(),
        };
        Ok(Device {
            relays: self.clone(),
            info,
            key,
            entry: Entry::Known(Box::new(membership)),
        })
    }
    pub fn join(&self, invitation: Invitation, profile: Profile) -> Result<Device> {
        check_profile(&profile)?;
        let policy = invitation.policy();
        invitation.route().validate(policy, None, self)?;
        let info = Summary {
            server: invitation.server(),
            name: invitation.name().into(),
            icon: 0,
            photo: None,
            policy,
            owner: false,
            network: self.network(policy),
            scope: invitation.scope(),
            profile,
            choices: Choices::default().effective(policy),
            local: LocalAddress::default(),
        };
        Ok(Device {
            relays: self.clone(),
            info,
            key: SecretKey::generate(),
            entry: Entry::New(invitation),
        })
    }
}
impl Device {
    pub fn summary(&self) -> &Summary {
        &self.info
    }
    pub fn public_key(&self) -> PublicKey {
        self.key.public()
    }

    /// Persist an explicit change of route before opening any sockets.
    /// Load the saved device under the same exclusive lock used for launch.
    /// On a failed write the old setting remains in this object. The vault
    /// must implement atomic replacement as for any membership checkpoint.
    pub fn set_relay_only(&mut self, enabled: bool, vault: &mut dyn Vault) -> Result<()> {
        ensure!(
            self.info.policy != Policy::Isolated,
            "Um servidor de rede local exige uma conexão direta."
        );
        let Entry::Known(membership) = &self.entry else {
            anyhow::bail!("Conclua a entrada antes de gravar a preferência de rede.");
        };
        if self.info.choices.relay_only != enabled {
            let mut next = self.info.clone();
            next.choices.relay_only = enabled;
            persist(vault, &next, &self.key, membership)
                .context("Não foi possível salvar a preferência de rede.")?;
            self.info = next;
        }
        Ok(())
    }

    pub fn configure(
        mut self,
        profile: Profile,
        local: LocalAddress,
        mut choices: Choices,
    ) -> Result<Self> {
        check_profile(&profile)?;
        if self.info.choices.relay_only && !choices.relay_only {
            ensure!(
                !choices.internet,
                "A conexão direta exige confirmação explícita nas preferências de rede."
            );
            choices.relay_only = true;
        }
        if self.info.policy == Policy::Isolated {
            ensure!(
                !choices.relay_only,
                "Somente relay não permite conexões da rede local."
            );
            local.check()?;
            if let Entry::New(invite) = &self.entry {
                invite
                    .route()
                    .validate(self.info.policy, Some(local), &self.relays)?;
            }
        }
        self.info.profile = profile;
        self.info.local = local;
        self.info.choices = choices.effective(self.info.policy);
        Ok(self)
    }
}
impl RelaySet {
    /// Restore only if the saved network matches this relay set.
    pub fn restore(&self, data: &[u8]) -> Result<Device> {
        self.restore_snapshot(Snapshot::read(data)?)
    }
}

impl Snapshot {
    fn read(data: &[u8]) -> Result<Self> {
        ensure!(
            data.len() <= MAX_SNAPSHOT,
            "Arquivo do servidor muito grande."
        );
        let stored: Snapshot = crate::identity::private_json(data, "Perfil inconsistente.")?;
        ensure!(matches!(stored.format, 1 | 2), "Versão incompatível.");
        Ok(stored)
    }
}

impl RelaySet {
    fn restore_snapshot(&self, stored: Snapshot) -> Result<Device> {
        let mut info = stored.summary;
        ensure!(
            !(info.policy == Policy::Isolated && info.choices.relay_only),
            "Preferência de rede incompatível com o servidor."
        );
        ensure!(
            info.network == self.network(info.policy),
            "Abra este servidor com a rede de retransmissão original."
        );
        let key = stored.seed.read()?;
        let me = Permit::open(&stored.proof, info.server)?;
        ensure!(
            me.device == key.public()
                && info.owner == (me.device == me.server)
                && me.scope == info.scope,
            "Perfil inconsistente."
        );
        check_profile(&info.profile)?;
        info.local.check()?;
        let directory = Directory::import(stored.catalog, &me, info.policy, None)?;
        ensure!(
            directory.charter.permits(&me) && directory.charter.name == info.name,
            "Este acesso foi revogado."
        );
        // The index is only a display cache. A recovered legacy or stale
        // summary must always derive the icon from the authenticated charter.
        info.icon = directory.charter.icon;
        info.photo = stored
            .server_image
            .as_deref()
            .map(|proof| directory.read_image(proof))
            .transpose()?;
        ensure!(
            stored.history.len() <= MAX_ROOMS
                && stored.feedback.len() <= MAX_ROOMS
                && stored.contacts.len() <= MAX_DEVICES,
            "Snapshot limits exceeded"
        );
        let mut contacts = Contacts::default();
        for card in stored.contacts {
            let c = card.stored(info.server, info.policy, self)?;
            contacts.remember(&me, &directory.charter, c)?;
        }
        let trust = match (stored.format, stored.trust) {
            (1, None) => crate::security::Trust::default(),
            (2, Some(trust)) => trust,
            _ => anyhow::bail!("Faltam as decisões de segurança desta identidade."),
        };
        trust.validate(&contacts, me.device)?;
        let mut feeds = BTreeMap::new();
        for (id, events) in stored.history {
            ensure!(events.len() <= MAX_EVENTS, "History too large");
            let room = directory.channel(id).context("Wrong channel")?;
            let mut feed = Feed::default();
            for event in events {
                feed.merge(event, room, &directory.charter)?;
            }
            feeds.insert(id, feed);
        }
        for (id, events) in stored.feedback {
            ensure!(events.len() <= MAX_EXTRAS, "Too many reactions");
            let room = directory.channel(id).context("Wrong channel")?;
            let feed = feeds.entry(id).or_default();
            for event in events {
                feed.merge_visible(event, room, &directory.charter, true, |_| true)?;
            }
        }
        let mut profiles: BTreeMap<_, _> = stored
            .profiles
            .into_iter()
            .filter(|(k, p)| {
                visible(&me, &directory, *k, p.scope)
                    && check_profile(&p.profile).is_ok()
                    && contacts
                        .items
                        .get(k)
                        .is_none_or(|c| c.permit.scope == p.scope)
                    && (!info.owner || contacts.items.contains_key(k))
            })
            .take(MAX_DEVICES)
            .collect();
        // Guest snapshots before 1.15 have no offline names. Recover only
        // validated public posts for contacts that still have access. Never
        // copy these historical labels to an owner's outgoing directory.
        if !info.owner {
            for (&key, contact) in &contacts.items {
                if !profiles.contains_key(&key)
                    && let Some((_, profile)) = feeds
                        .values()
                        .filter_map(|f| f.latest_profile(key))
                        .max_by_key(|(created, _)| *created)
                {
                    profiles.insert(
                        key,
                        SavedProfile {
                            scope: contact.permit.scope,
                            profile: profile.clone(),
                        },
                    );
                }
            }
        }
        ensure!(
            stored.photos.len() <= MAX_DEVICES + 1,
            "Too many profile photos"
        );
        let mut photos = BTreeMap::new();
        for (device, signed) in stored.photos {
            if device == me.device || contacts.items.contains_key(&device) {
                photos.insert(
                    device,
                    crate::photo::Record::open(me.server, device, signed)?,
                );
            }
        }
        ensure!(
            stored.board_grants.len() <= MAX_DEVICES,
            "Too many sound authors"
        );
        let mut board_grants = BTreeMap::new();
        for proof in stored.board_grants {
            let p = Permit::open(&proof, me.server)?;
            if visible(&me, &directory, p.device, p.scope)
                && !contacts.items.contains_key(&p.device)
            {
                contacts.check(&me, &p)?;
                board_grants.insert(p.device, (p, proof));
            }
        }
        let board = crate::soundboard::Catalog::restore(me.server, stored.board, |device| {
            device == me.device
                || contacts.items.contains_key(&device)
                || board_grants.contains_key(&device)
        })?;
        let mut tickets = stored.tickets;
        if stored.format == 1 {
            // Old bearer material must never be accepted on a protected v2 link.
            tickets.revoke(0);
        }
        let membership = Membership {
            trust,
            board,
            board_grants,
            profiles,
            photos,
            me,
            proof: stored.proof,
            directory,
            server_image: stored.server_image,
            aliases: stored
                .aliases
                .into_iter()
                .filter(|(key, name)| {
                    info.owner
                        && contacts.items.contains_key(key)
                        && room_model::clean_name(name).as_ref() == Some(name)
                })
                .collect(),
            contacts,
            tickets,
            feeds,
            serial: stored.serial,
        };
        Ok(Device {
            relays: self.clone(),
            info,
            key,
            entry: Entry::Known(Box::new(membership)),
        })
    }
}
impl Device {
    /// A sensitive, portable backup. Only hand these bytes to a private vault.
    pub fn snapshot(&self) -> Result<Vec<u8>> {
        let Entry::Known(m) = &self.entry else {
            anyhow::bail!("O proprietário ainda não confirmou o convite.")
        };
        snapshot(&self.info, &self.key, m)
    }
}

pub(crate) fn persist(
    vault: &mut dyn Vault,
    info: &Summary,
    key: &SecretKey,
    m: &Membership,
) -> Result<()> {
    let data = Zeroizing::new(snapshot(info, key, m)?);
    vault.store(info, &data)
}

fn snapshot(info: &Summary, key: &SecretKey, m: &Membership) -> Result<Vec<u8>> {
    let stored = Snapshot {
        // Clients without the local trust gate must refuse a v2 snapshot.
        format: 2,
        trust: Some(m.trust.clone()),
        seed: Seed::export(key),
        // Only the encrypted quick index needs the display cache. Restore the
        // thumbnail in a full snapshot from its owner-signed record alone.
        summary: Summary {
            photo: None,
            ..info.clone()
        },
        server_image: m.server_image.clone(),
        serial: m.serial,
        aliases: m.aliases.clone(),
        profiles: m.profiles.clone(),
        board: m.board.snapshot(),
        board_grants: m
            .board_grants
            .values()
            .map(|(_, proof)| proof.clone())
            .collect(),
        photos: m
            .photos
            .iter()
            .map(|(key, record)| (*key, record.signed.clone()))
            .collect(),
        proof: m.proof.clone(),
        catalog: m.directory.export(&m.me),
        tickets: m.tickets.clone(),
        contacts: m.contacts.items.values().map(|c| c.card.clone()).collect(),
        feedback: m
            .feeds
            .iter()
            .map(|(&id, f)| (id, f.extras()))
            .filter(|(_, events)| !events.is_empty())
            .collect(),
        history: m
            .feeds
            .iter()
            .map(|(&id, f)| (id, f.missing(&[])))
            .collect(),
    };
    let data = serde_json::to_vec(&stored)?;
    ensure!(
        data.len() <= MAX_SNAPSHOT,
        "Arquivo do servidor muito grande."
    );
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use room_model::Kind;
    #[test]
    #[ignore = "measures snapshot cost for 4800 synthetic messages"]
    fn full_history_snapshot_roundtrip() -> Result<()> {
        use room_model::{DirectAction, MAX_CHAT};
        use std::time::Instant;
        let rooms = (0..MAX_ROOMS)
            .map(|i| Channel::new(format!("test-{i}"), Kind::Text, 0))
            .collect::<Vec<_>>();
        let mut device = Device::create(
            "Tests".into(),
            0,
            Policy::Isolated,
            rooms.clone(),
            Profile {
                name: "Sam".into(),
                avatar: 1,
            },
        )?;
        let Entry::Known(m) = &mut device.entry else {
            unreachable!()
        };
        for room in &rooms {
            let feed = m.feeds.entry(room.id).or_default();
            for i in 0..MAX_CHAT {
                let post = feed.make(
                    &device.key,
                    &m.proof,
                    room,
                    device.info.server,
                    &device.info.profile,
                    DirectAction::Say {
                        text: format!("test-{i}-{}", "ab".repeat(100)),
                    },
                )?;
                assert!(feed.merge(post, room, &m.directory.charter)?);
            }
        }
        let mut samples = (0..11)
            .map(|_| {
                let now = Instant::now();
                let copy = std::hint::black_box(m.clone());
                let elapsed = now.elapsed();
                drop(copy);
                elapsed
            })
            .collect::<Vec<_>>();
        samples.sort_unstable();
        let start = Instant::now();
        let data = device.snapshot()?;
        let write = start.elapsed();
        let start = Instant::now();
        let restored = Device::restore(&data)?;
        let read = start.elapsed();
        eprintln!(
            "{} posts, {} bytes, clone median {:?}, serialize {:?}, validate {:?}",
            MAX_CHAT * MAX_ROOMS,
            data.len(),
            samples[5],
            write,
            read
        );
        assert_eq!(restored.snapshot()?, data);
        Ok(())
    }

    #[test]
    fn every_server_has_a_separate_device_key_and_private_backup() -> Result<()> {
        let make = || {
            Device::create(
                "Minha turma".into(),
                2,
                Policy::Isolated,
                vec![Channel::new("canal", Kind::Text, 3)],
                Profile {
                    name: "Alex".into(),
                    avatar: 1,
                },
            )
        };
        let first = make()?;
        let other = make()?;
        assert_ne!(first.public_key(), other.public_key());
        let serialized = first.snapshot()?;
        let resumed = Device::restore(&serialized)?;
        assert_eq!(resumed.public_key(), first.public_key());
        assert!(!resumed.summary().choices.internet);
        let mut changed: Snapshot = serde_json::from_slice(&serialized)?;
        changed.seed = Seed::export(&other.key);
        assert!(Device::restore(&serde_json::to_vec(&changed)?).is_err());
        Ok(())
    }
}
