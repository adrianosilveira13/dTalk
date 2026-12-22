//! Store-and-forward for a fixed private group. Only the author can replace
//! a post. A receipt covers the exact version that reached that device.
//! Transport peers never get to assert another device's delivery or profile.
mod auth;
use super::*;
use crate::{
    access::check_profile,
    history::clean_text,
    hub::PrivateFile,
    identity::{self, bytes, encode, short_id},
};
use anyhow::{Context, bail};
use auth::{Payload, Tag};
use iroh::SecretKey;
use room_model::{Chat, Profile, Reaction, emoji};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

pub(crate) const INVALID: &str = "Mensagem de grupo inválida.";
pub(crate) const STORAGE: &str = "Não foi possível salvar as entregas do grupo neste dispositivo.";
const LIMIT: usize = 1000;
const MAX_LETTER: usize = 12 * 1024;

/// Separate, account-protected storage. Records must be replaced atomically.
/// Implementations MUST authenticate reads for this server, device and group.
/// Received message tags have already been removed before storage.
/// They never enter the membership backup, discovery, diagnostics or relay.
pub trait GroupStore: Send + 'static {
    fn groups(&self, server: PublicKey, device: PublicKey) -> Result<Vec<GroupId>>;
    fn read(&self, server: PublicKey, device: PublicKey, group: GroupId) -> Result<Vec<u8>>;
    fn erase(&self, server: PublicKey, device: PublicKey, group: GroupId) -> Result<()>;
    fn write(
        &self,
        server: PublicKey,
        device: PublicKey,
        group: GroupId,
        bytes: &[u8],
    ) -> Result<()>;
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, tag = "kind", rename_all = "snake_case")]
pub(crate) enum Body {
    Message { profile: Profile, text: String },
    Remove,
    // A snapshot of this member's icons, never a replayable toggle.
    Reactions { owner: PublicKey, icons: Vec<u8> },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Letter {
    server: PublicKey,
    group: String,
    by: PublicKey,
    id: u64,
    time: u64,
    version: u64,
    body: Body,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Envelope {
    data: Arc<str>,
    tags: Vec<Option<Tag>>,
}

impl Envelope {
    fn decode(&self, group: &PrivateGroup) -> Result<Vec<u8>> {
        ensure!(
            self.tags.len() + 1 == group.members().len()
                && self.data.len() <= (MAX_LETTER * 4).div_ceil(3),
            INVALID
        );
        let raw = identity::decode(&self.data)?;
        ensure!(raw.len() <= MAX_LETTER, INVALID);
        Ok(raw)
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Receipt {
    by: PublicKey,
    tags: Vec<Tag>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, tag = "kind", rename_all = "snake_case")]
pub(crate) enum Frame {
    Deliver {
        message: Arc<Envelope>,
        receipts: Vec<Receipt>,
    },
    Confirm {
        token: String,
        receipts: Vec<Receipt>,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    members: Vec<PublicKey>,
    records: Vec<Frame>,
    forgotten: VecDeque<u64>,
}

pub(crate) type Token = [u8; 32];

#[derive(Clone)]
struct Record {
    token: Token,
    message: Arc<Envelope>,
    letter: Arc<Letter>,
    receipts: Vec<Receipt>,
}

impl Record {
    fn parse(
        group: &PrivateGroup,
        message: Arc<Envelope>,
        raw: &[u8],
        token: Token,
    ) -> Result<Self> {
        let letter: Letter = identity::private_json(raw, INVALID)?;
        ensure!(
            letter.server == group.server()
                && letter.group == encode(group.id())
                && group.contains(letter.by)
                && letter.id != 0
                && letter.time != 0
                && letter.version != 0,
            INVALID
        );
        match &letter.body {
            Body::Message { profile, text } => {
                check_profile(profile)?;
                ensure!(clean_text(text)? == *text, INVALID);
                ensure!(
                    letter.version == 1 || PrivateFile::parse(text, letter.id).is_none(),
                    INVALID
                );
            }
            Body::Remove => ensure!(letter.version > 1, INVALID),
            Body::Reactions { owner, icons } => {
                ensure!(
                    group.contains(*owner)
                        && icons.windows(2).all(|p| p[0] < p[1])
                        && icons
                            .iter()
                            .all(|&i| i < emoji::BASE_ICONS || emoji::extra_icon(i))
                        && icons.iter().filter(|&&i| emoji::extra_icon(i)).count()
                            <= emoji::EXTRA_PER_USER,
                    INVALID
                );
            }
        }
        Ok(Self {
            token,
            message,
            letter: Arc::new(letter),
            receipts: vec![],
        })
    }

    fn known(&self, who: PublicKey) -> bool {
        who == self.letter.by || self.receipts.iter().any(|r| r.by == who)
    }

    fn check_receipts(&self, group: &PrivateGroup, receipts: &[Receipt]) -> Result<()> {
        let mut senders = HashSet::new();
        ensure!(receipts.len() < group.members().len(), INVALID);
        for r in receipts {
            ensure!(
                r.tags.len() + 1 == group.members().len()
                    && group.contains(r.by)
                    && r.by != self.letter.by
                    && senders.insert(r.by),
                INVALID
            );
        }
        Ok(())
    }

    fn acknowledge(&mut self, group: &PrivateGroup, receipt: Receipt) -> Result<()> {
        let slot = auth::slot(group, self.letter.by, receipt.by)?;
        Arc::make_mut(&mut self.message).tags[slot] = None;
        // Keep all receipt tags. A returning member may still lack them.
        self.receipts.push(receipt);
        Ok(())
    }

    fn merge(
        &mut self,
        group: &PrivateGroup,
        key: &SecretKey,
        receipts: &[Receipt],
    ) -> Result<bool> {
        self.check_receipts(group, receipts)?;
        let before = self.receipts.len();
        for receipt in receipts {
            let previous = self.receipts.iter().find(|r| r.by == receipt.by);
            if receipt.by == key.public() {
                // A peer can echo our existing receipt, never originate it.
                ensure!(previous == Some(receipt), INVALID);
                continue;
            }
            let slot = auth::slot(group, receipt.by, key.public())?;
            Payload::Receipt(&self.token).check(group, key, receipt.by, receipt.tags[slot])?;
            if previous.is_none() {
                self.acknowledge(group, receipt.clone())?;
            }
        }
        Ok(self.receipts.len() != before)
    }

    fn full(&self, group: &PrivateGroup) -> bool {
        self.receipts.len() + 1 == group.members().len()
    }

    fn deliver(&self) -> Frame {
        Frame::Deliver {
            message: self.message.clone(),
            receipts: self.receipts.clone(),
        }
    }

    fn is_reaction(&self) -> bool {
        matches!(self.letter.body, Body::Reactions { .. })
    }
}

/// Read-only local state shared with the inbox. Receipts indicate delivery,
/// never that somebody read a message or downloaded an attachment.
#[derive(Clone)]
pub struct GroupLog {
    pub(crate) group: PrivateGroup,
    records: VecDeque<Arc<Record>>,
    roots: HashMap<u64, usize>,
    revision: u64,
    forgotten: VecDeque<u64>,
}

pub(crate) struct Applied {
    pub token: Token,
    pub changed: bool,
    pub answer: bool,
    /// A changed receipt must not generate a fresh notification.
    pub update: Option<(PublicKey, room_model::DirectUpdate)>,
}

impl GroupLog {
    pub(crate) fn new(group: PrivateGroup) -> Self {
        Self {
            group,
            records: Default::default(),
            roots: Default::default(),
            revision: 0,
            forgotten: Default::default(),
        }
    }

    pub fn group(&self) -> &PrivateGroup {
        &self.group
    }

    /// Changes only when message contents change, never for an acknowledgement.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn root(&self, id: u64) -> Option<&Record> {
        Some(&self.records[*self.roots.get(&id)?])
    }

    fn retain(&mut self, keep: impl Fn(&Record) -> bool) {
        self.records.retain(|r| keep(r));
        self.roots.clear();
        for (index, r) in self.records.iter().enumerate() {
            if !r.is_reaction() {
                self.roots.insert(r.letter.id, index);
            }
        }
    }

    pub fn delivery(&self, id: u64) -> Option<(usize, usize)> {
        let r = self.root(id)?;
        matches!(r.letter.body, Body::Message { .. })
            .then_some((r.receipts.len(), self.group.members().len() - 1))
    }

    pub fn removed(&self, id: u64) -> bool {
        self.forgotten.contains(&id)
            || self
                .root(id)
                .is_some_and(|r| matches!(r.letter.body, Body::Remove))
    }

    pub fn messages(&self) -> impl Iterator<Item = Chat> + '_ {
        // Histories can carry a separate reaction snapshot from every member.
        // Index them in one pass instead of rescanning the queue for each row.
        let mut actions: HashMap<u64, Vec<&Record>> = HashMap::new();
        for r in self.records.iter().filter(|r| r.is_reaction()) {
            actions.entry(r.letter.id).or_default().push(r);
        }
        self.records.iter().filter_map(move |r| {
            if r.is_reaction() {
                return None;
            }
            Self::chat(r, actions.remove(&r.letter.id).into_iter().flatten())
        })
    }

    pub(crate) fn message(&self, id: u64) -> Option<Chat> {
        Self::chat(
            self.root(id)?,
            self.records
                .iter()
                .filter(|r| r.letter.id == id)
                .map(AsRef::as_ref),
        )
    }

    fn chat<'a>(root: &Record, actions: impl Iterator<Item = &'a Record>) -> Option<Chat> {
        let l = &root.letter;
        let Body::Message { profile, text } = &l.body else {
            return None;
        };
        let mut reactions: Vec<Reaction> = vec![];
        for r in actions {
            let Body::Reactions { icons, .. } = &r.letter.body else {
                continue;
            };
            let by = short_id(l.server, r.letter.by);
            for &icon in icons {
                if let Some(reaction) = reactions.iter_mut().find(|r| r.icon == icon) {
                    reaction.users.push(by);
                    reaction.users.sort_unstable();
                } else {
                    reactions.push(Reaction {
                        icon,
                        users: vec![by],
                    });
                }
            }
        }
        reactions.sort_by_key(|r| r.icon);
        Some(Chat {
            id: l.id,
            time: l.time,
            author: short_id(l.server, l.by),
            profile: profile.clone(),
            text: text.clone(),
            edited: l.version > 1,
            pinned: false,
            reactions,
        })
    }

    // Preserve the position of completed records during a paged scan. A
    // confirmation arriving half way through a scan must not hide the next post.
    pub(crate) fn inventory(
        &self,
        to: PublicKey,
        receipts: bool,
    ) -> impl Iterator<Item = Option<Token>> + '_ {
        self.records
            .iter()
            .map(move |r| (!r.full(&self.group) && (receipts || !r.known(to))).then_some(r.token))
    }

    pub(crate) fn frame(&self, token: Token, to: PublicKey) -> Option<Frame> {
        let r = self.records.iter().find(|r| r.token == token)?;
        Some(if r.known(to) {
            Frame::Confirm {
                token: encode(r.token),
                receipts: r.receipts.clone(),
            }
        } else {
            r.deliver()
        })
    }

    fn version(&self, id: u64, by: PublicKey, reaction: bool) -> Result<u64> {
        self.records
            .iter()
            .find(|r| r.letter.id == id && r.letter.by == by && r.is_reaction() == reaction)
            .map_or(Some(1), |r| r.letter.version.checked_add(1))
            .context(INVALID)
    }

    pub(crate) fn publish(
        &mut self,
        key: &SecretKey,
        id: u64,
        time: u64,
        body: Body,
    ) -> Result<Applied> {
        let by = key.public();
        let letter = Letter {
            server: self.group.server(),
            group: encode(self.group.id()),
            by,
            id,
            time,
            version: self.version(id, by, matches!(body, Body::Reactions { .. }))?,
            body,
        };
        let raw = serde_json::to_vec(&letter)?;
        ensure!(raw.len() <= MAX_LETTER, INVALID);
        let message = Arc::new(Envelope {
            data: encode(&raw).into(),
            tags: Payload::Message(&raw)
                .issue(&self.group, key)?
                .into_iter()
                .map(Some)
                .collect(),
        });
        let record = Record::parse(&self.group, message, &raw, auth::token(&raw))?;
        self.accept(record)
    }

    fn existing(
        &mut self,
        key: &SecretKey,
        who: PublicKey,
        token: Token,
        receipts: Vec<Receipt>,
    ) -> Result<Applied> {
        let entry = self
            .records
            .iter_mut()
            .find(|r| r.token == token)
            .context(INVALID)?;
        let mut record = (**entry).clone();
        let changed = record.merge(&self.group, key, &receipts)?;
        ensure!(record.known(who), INVALID);
        let answer = record
            .receipts
            .iter()
            .any(|r| !receipts.iter().any(|other| other.by == r.by));
        if changed {
            *entry = Arc::new(record);
        }
        Ok(Applied {
            token,
            changed,
            answer,
            update: None,
        })
    }

    pub(crate) fn receive(
        &mut self,
        key: &SecretKey,
        who: PublicKey,
        frame: Frame,
    ) -> Result<Applied> {
        let me = key.public();
        ensure!(
            me != who && self.group.contains(me) && self.group.contains(who),
            INVALID
        );
        let (message, receipts) = match frame {
            Frame::Confirm { token, receipts } => {
                return self.existing(key, who, bytes(&token)?, receipts);
            }
            Frame::Deliver { message, receipts } => (message, receipts),
        };
        let raw = message.decode(&self.group)?;
        let token = auth::token(&raw);
        // On repeated deliveries the local tag might have been pruned.
        // The existing record is authoritative. Only accept new receipts.
        if self.records.iter().any(|r| r.token == token) {
            return self.existing(key, who, token, receipts);
        }
        let mut record = Record::parse(&self.group, message, &raw, token)?;
        let author = record.letter.by;
        ensure!(author != me, INVALID);
        let slot = auth::slot(&self.group, author, me)?;
        let tag = record.message.tags[slot].context(INVALID)?;
        Payload::Message(&raw).check(&self.group, key, author, tag)?;
        record.merge(&self.group, key, &receipts)?;
        ensure!(record.known(who), INVALID);
        let receipt = Receipt {
            by: me,
            tags: Payload::Receipt(&token).issue(&self.group, key)?,
        };
        record.acknowledge(&self.group, receipt)?;
        self.accept(record)
    }

    fn accept(&mut self, record: Record) -> Result<Applied> {
        use room_model::DirectUpdate;
        let token = record.token;
        let id = record.letter.id;
        let by = record.letter.by;
        let fresh = self.root(id).is_none();
        let removed = matches!(record.letter.body, Body::Remove);
        self.insert(record)?;
        let update = if removed {
            (!fresh).then_some(DirectUpdate::Removed(id))
        } else {
            let chat = self.message(id).context(INVALID)?;
            Some(if fresh {
                DirectUpdate::Message(chat)
            } else {
                DirectUpdate::Changed(chat)
            })
        };
        Ok(Applied {
            token,
            changed: true,
            answer: true,
            update: update.map(|u| (by, u)),
        })
    }

    fn insert(&mut self, record: Record) -> Result<()> {
        let l = &record.letter;
        let id = l.id;
        ensure!(!self.forgotten.contains(&id), INVALID);
        if let Body::Reactions { owner, .. } = &l.body {
            let root = self.root(id).context(INVALID)?;
            ensure!(
                root.letter.by == *owner
                    && root.letter.time == l.time
                    && matches!(root.letter.body, Body::Message { .. }),
                INVALID
            );
        }
        let prev = self.records.iter().position(|r| {
            r.letter.id == id
                && r.is_reaction() == record.is_reaction()
                && (!record.is_reaction() || r.letter.by == l.by)
        });
        if let Some(idx) = prev {
            let old = &self.records[idx].letter;
            ensure!(
                old.by == l.by
                    && old.time == l.time
                    && old.version < l.version
                    && !matches!(old.body, Body::Remove),
                INVALID
            );
            if let (Body::Message { text, profile }, Body::Message { profile: next, .. }) =
                (&old.body, &l.body)
            {
                ensure!(
                    profile == next && PrivateFile::parse(text, id).is_none(),
                    INVALID
                );
            }
            self.records[idx] = Arc::new(record);
        } else {
            if !record.is_reaction() && self.roots.len() >= LIMIT {
                // Never evict an undelivered post to admit a newer one.
                let pending: HashSet<_> = self
                    .records
                    .iter()
                    .filter(|e| !e.full(&self.group))
                    .map(|e| e.letter.id)
                    .collect();
                let Some(retired) = self
                    .records
                    .iter()
                    .find(|r| !r.is_reaction() && !pending.contains(&r.letter.id))
                else {
                    bail!("Há muitas mensagens pendentes neste grupo.");
                };
                self.forget(Some(retired.letter.id));
            }
            if !record.is_reaction() {
                self.roots.insert(id, self.records.len());
            }
            self.records.push_back(Arc::new(record));
        }
        if self
            .root(id)
            .is_some_and(|r| matches!(r.letter.body, Body::Remove))
        {
            self.retain(|r| r.letter.id != id || !r.is_reaction());
        }
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    pub(crate) fn forget(&mut self, message: Option<u64>) {
        for r in self
            .records
            .iter()
            .filter(|r| !r.is_reaction() && message.is_none_or(|id| r.letter.id == id))
        {
            self.forgotten.push_back(r.letter.id);
        }
        self.retain(|r| message.is_some_and(|id| r.letter.id != id));
        self.revision = self.revision.wrapping_add(1);
        while self.forgotten.len() > 2 * LIMIT {
            self.forgotten.pop_front();
        }
    }

    pub(crate) fn save(&self) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec(&Saved {
            members: self.group.members().to_vec(),
            records: self.records.iter().map(|r| r.deliver()).collect(),
            forgotten: self.forgotten.clone(),
        })?)
    }

    pub(crate) fn load(
        server: PublicKey,
        me: PublicKey,
        group_id: GroupId,
        data: &[u8],
    ) -> Result<Self> {
        let saved: Saved = identity::private_json(data, STORAGE)?;
        ensure!(
            saved
                .members
                .windows(2)
                .all(|pair| pair[0].as_bytes() < pair[1].as_bytes()),
            STORAGE
        );
        let group = PrivateGroup::new(server, saved.members)?;
        ensure!(
            group.id() == group_id
                && group.contains(me)
                && saved.records.len() <= (MAX_GROUP + 1) * LIMIT
                && saved.forgotten.len() <= 2 * LIMIT,
            STORAGE
        );
        let mut log = Self::new(group);
        let count = saved.records.len();
        ensure!(
            saved.forgotten.iter().all(|id| *id != 0)
                && saved.forgotten.iter().collect::<HashSet<_>>().len() == saved.forgotten.len(),
            STORAGE
        );
        log.forgotten = saved.forgotten;
        for frame in saved.records {
            let Frame::Deliver { message, receipts } = frame else {
                bail!(STORAGE)
            };
            // The store has authenticated the complete local snapshot.
            // A pruned message cannot be rechecked against a wire tag.
            let raw = message.decode(&log.group)?;
            let mut record = Record::parse(&log.group, message, &raw, auth::token(&raw))?;
            record.check_receipts(&log.group, &receipts)?;
            for receipt in &receipts {
                let pos = auth::slot(&log.group, record.letter.by, receipt.by)?;
                ensure!(record.message.tags[pos].is_none(), STORAGE);
            }
            record.receipts = receipts;
            ensure!(record.known(me), STORAGE);
            log.insert(record)?;
        }
        // Snapshots contain only the latest version of each record.
        // Refuse duplicates or an over-capacity history that evicted a row.
        ensure!(log.records.len() == count, STORAGE);
        Ok(log)
    }
}

#[cfg(test)]
mod tests;
