//! Private packages use the same transfer worker, with a separate catalog for
//! each fixed set of devices. The signed membership is checked on both ends.
use super::*;
use crate::{ChatTarget, PrivateGroup};
use anyhow::{bail, ensure};
use crossbeam_channel::Sender;
use std::collections::BTreeMap;

pub(crate) const PRIVATE_OFFLINE: &str =
    "O contato precisa estar online com o Manga 2.4.0 ou mais recente.";
pub(super) const PRIVATE_FAILED: &str = "Não foi possível enviar os arquivos nesta conversa.";

/// The full sorted device keys, including the sender. Never authorize by a
/// display name, chat row, short ID, shared channel, or a guessed file ID.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(transparent)]
pub struct Audience(Arc<[PublicKey]>);

impl Audience {
    pub fn new(server: PublicKey, me: PublicKey, target: ChatTarget) -> Result<Self> {
        let mut keys = match target {
            ChatTarget::Direct(peer) => vec![me, peer],
            ChatTarget::Group(group) if group.server() == server => group.members().to_vec(),
            _ => bail!(PRIVATE_FAILED),
        };
        keys.sort_unstable_by_key(|k| *k.as_bytes());
        let audience = Self(keys.into());
        audience.check(server, me)?;
        Ok(audience)
    }

    pub fn members(&self) -> &[PublicKey] {
        &self.0
    }

    pub fn contains(&self, who: PublicKey) -> bool {
        self.0.contains(&who)
    }

    pub(crate) fn check(&self, server: PublicKey, me: PublicKey) -> Result<()> {
        ensure!(
            (2..=crate::MAX_GROUP).contains(&self.0.len())
                && self.0.windows(2).all(|w| w[0].as_bytes() < w[1].as_bytes())
                && self.contains(me),
            INVALID
        );
        if self.0.len() > 2 {
            PrivateGroup::new(server, self.0.to_vec())?;
        } else {
            ensure!(
                crate::short_id(server, self.0[0]) != crate::short_id(server, self.0[1]),
                INVALID
            );
        }
        Ok(())
    }

    pub(crate) fn validate_slot(scope: Option<&Self>, id: Id, server: PublicKey) -> Result<()> {
        ensure!(scope.is_some() == id.is_private(), INVALID);
        if let Some(audience) = scope {
            audience.check(server, id.author)?;
        }
        Ok(())
    }
}

pub(crate) struct Share {
    pub audience: Audience,
    pub slot: u64,
    pub text: String,
    pub result: Sender<Result<()>>,
}

/// A private chat carries only a small, non-fetching reference. Its author
/// and message number must match the signed package in the same conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateFile {
    pub title: String,
    pub slot: u64,
    pub count: u16,
    pub size: u64,
}

impl PrivateFile {
    pub fn parse(text: &str, message: u64) -> Option<Self> {
        let (title, raw) = text.strip_prefix("📎 ")?.split_once("\nmanga://pv/")?;
        let mut fields = raw.split('/');
        let slot = u64::from_str_radix(fields.next()?, 16).ok()?;
        let count = fields.next()?.parse().ok()?;
        let size = fields.next()?.parse().ok()?;
        if slot <= u64::from(u8::MAX)
            || slot != message
            || !(1..=MAX_FILES).contains(&usize::from(count))
            || !(Details {
                title: title.into(),
                ..Details::default()
            })
            .valid()
        {
            return None;
        }
        let file = Self {
            title: title.into(),
            slot,
            count,
            size,
        };
        (file.message() == text).then_some(file)
    }

    pub(super) fn message(&self) -> String {
        format!(
            "📎 {}\nmanga://pv/{:016x}/{}/{}",
            self.title, self.slot, self.count, self.size
        )
    }
}

impl View {
    /// Only this conversation's files, even when several private groups and
    /// the server catalog have simultaneous uploads and downloads.
    pub fn conversation(&self, audience: &Audience) -> Arc<Self> {
        self.conversations
            .get(audience)
            .cloned()
            .unwrap_or_else(|| {
                Arc::new(Self {
                    enabled: self.enabled,
                    audience: Some(audience.clone()),
                    package_connections: self
                        .package_peers
                        .iter()
                        .filter(|k| audience.contains(**k))
                        .count(),
                    error: self.error.clone(),
                    ..Default::default()
                })
            })
    }

    /// Keep the file controls reachable even after clearing local chat
    /// history or when a peer goes offline. Ignore passive remote listings.
    fn local_conversations(&self, me: PublicKey) -> impl Iterator<Item = &Audience> + '_ {
        self.conversations.iter().filter_map(move |(a, v)| {
            (a.contains(me)
                && (v.preparing.is_some()
                    || v.files
                        .iter()
                        .any(|f| f.id.author == me || f.download.is_some())))
            .then_some(a)
        })
    }

    pub fn local_pairs(&self, me: PublicKey) -> impl Iterator<Item = PublicKey> + '_ {
        self.local_conversations(me)
            .filter(|a| a.members().len() == 2)
            .filter_map(move |a| a.members().iter().copied().find(|k| *k != me))
    }

    pub fn local_groups(
        &self,
        server: PublicKey,
        me: PublicKey,
    ) -> impl Iterator<Item = PrivateGroup> + '_ {
        self.local_conversations(me)
            .filter(|a| a.members().len() >= 3)
            .filter_map(move |a| PrivateGroup::new(server, a.members().to_vec()).ok())
    }

    pub(super) fn split(
        &mut self,
        groups: BTreeMap<Audience, Vec<File>>,
        build: impl Fn(Vec<File>, Audience) -> View,
    ) {
        self.conversations = groups
            .into_iter()
            .map(|(a, files)| (a.clone(), Arc::new(build(files, a))))
            .collect();
    }
}
