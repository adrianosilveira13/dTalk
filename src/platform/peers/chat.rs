//! Local-only history. The group delivery worker has its own sealed records
//! and cannot access drafts, bookmarks or saved attachments. Neither store
//! belongs to a membership snapshot, recovery export or recording.
pub mod album;
mod retained;
use super::{LocalVault, PublicKey, decode_record, open, protect, replace};
use crate::platform::protection::{bounded, directory, present, remove_snapshot};
use anyhow::{Result, ensure};
use moxim::core::{Chat, Id, MAX_TEXT};
use parking_lot::Mutex;
use peer_rooms::{GroupId, MAX_PRIVATE_GROUPS, PrivateGroup};
use retained::Write;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    path::PathBuf,
    sync::Arc,
    thread::JoinHandle,
};
use zeroize::Zeroizing;

pub const LIMIT: usize = 1000;
const MAX_BYTES: u64 = 20 * 1024 * 1024;
const INVALID: &str = "Não foi possível abrir o histórico local. A cópia anterior foi preservada.";

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Conversation {
    Pair(PublicKey),
    Group(GroupId),
    Channel(Id),
}

/// Only explicit, per-conversation opt-in. A draft names a local text field,
/// never a pending send or a source path on this computer.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub topic: Option<u64>,
    pub text: String,
    pub reply: Option<(u64, bool)>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Record {
    pub messages: Vec<Chat>,
    pub remember_drafts: bool,
    pub drafts: Vec<Draft>,
    pub participants: Vec<[u8; 32]>,
    pub group_name: String,
    #[serde(skip)]
    pub kept: Vec<u64>,
    pub saved: Vec<u64>,
    pub pinned: Vec<u64>,
    pub reminders: Vec<(u64, u64)>,
    pub pending: Vec<(u64, Option<u64>)>,
    pub manual_unread: bool,
    pub favorite: bool,
    pub hidden: bool,
    pub muted: bool,
    pub mute_until: u64,
    pub muted_topics: Vec<u64>,
    pub mentions_only: bool,
    pub channel_sound: bool,
}

impl Record {
    fn empty(&self) -> bool {
        self.messages.is_empty()
            && !self.remember_drafts
            && self.drafts.is_empty()
            && self.group_name.is_empty()
            && self.pinned.is_empty()
            && self.saved.is_empty()
            && self.reminders.is_empty()
            && self.pending.is_empty()
            && !self.favorite
            && !self.hidden
            && !self.muted
            && self.muted_topics.is_empty()
            && !self.mentions_only
            && !self.channel_sound
    }
    fn check(&self, scope: &Scope, target: Conversation) -> Result<()> {
        ensure!(
            self.messages.len() <= LIMIT
                && self.muted_topics.len() <= LIMIT
                && !self.muted_topics.contains(&0)
                && (self.muted || self.mute_until == 0)
                && self.saved.len() <= LIMIT
                && self.pinned.len() <= LIMIT
                && self.reminders.len() <= LIMIT
                && self.pending.len() <= LIMIT
                && self
                    .pending
                    .iter()
                    .all(|(id, root)| *id != 0 && root != &Some(0))
                && (!self.manual_unread || !self.pending.is_empty()),
            INVALID
        );
        let mut slots = std::collections::HashSet::new();
        ensure!(
            (self.remember_drafts || self.drafts.is_empty())
                && self.drafts.len() <= LIMIT + 1
                && self.drafts.iter().all(|d| {
                    slots.insert(d.topic)
                        && d.topic != Some(0)
                        && !d.reply.is_some_and(|(id, _)| id == 0)
                        && !d.text.trim().is_empty()
                        && d.text.chars().count() <= MAX_TEXT + 1
                }),
            INVALID
        );
        if !self.group_name.is_empty() {
            ensure!(
                matches!(target, Conversation::Group(_))
                    && moxim::core::clean_name(&self.group_name).as_deref()
                        == Some(&self.group_name),
                INVALID
            );
        }
        let authors = match target {
            Conversation::Channel(_) => {
                ensure!(
                    self.messages.is_empty() && self.participants.is_empty() && !self.hidden,
                    INVALID
                );
                return Ok(());
            }
            Conversation::Pair(peer) => {
                ensure!(
                    peer != scope.device && self.participants.is_empty(),
                    INVALID
                );
                let me = peer_rooms::short_id(scope.server, scope.device);
                let other = peer_rooms::short_id(scope.server, peer);
                ensure!(me != other, INVALID);
                vec![me, other]
            }
            Conversation::Group(id) => {
                let group = PrivateGroup::from_keys(scope.server, &self.participants)?;
                ensure!(group.contains(scope.device) && group.id() == id, INVALID);
                group
                    .members()
                    .iter()
                    .map(|&k| peer_rooms::short_id(scope.server, k))
                    .collect()
            }
        };
        for row in &self.messages {
            ensure!(
                row.id != 0
                    && authors.contains(&row.author)
                    && !row.text.trim().is_empty()
                    && row.text.chars().count() <= MAX_TEXT
                    && row.text.lines().count() <= 16
                    && !row.pinned
                    && row.reactions.len()
                        <= 6 + authors.len() * moxim::core::emoji::EXTRA_PER_USER
                    && row
                        .reactions
                        .iter()
                        .all(|r| usize::from(r.icon) < moxim::core::emoji::EMOJI.len()
                            && r.users.len() <= authors.len()
                            && r.users.iter().all(|u| authors.contains(u))),
                INVALID
            );
        }
        Ok(())
    }
}

#[derive(Clone)]
struct Scope {
    root: PathBuf,
    server: PublicKey,
    device: PublicKey,
}

fn prefix(server: PublicKey) -> String {
    format!("{}-", blake3::hash(server.as_bytes()).to_hex())
}

impl Scope {
    fn purpose(&self, target: Conversation) -> Vec<u8> {
        let mut purpose = [
            b"Manga/chat/local/1/".as_slice(),
            self.server.as_bytes(),
            self.device.as_bytes(),
        ]
        .concat();
        match target {
            Conversation::Pair(peer) => purpose.extend_from_slice(peer.as_bytes()),
            Conversation::Group(id) => {
                purpose.extend_from_slice(b"group/");
                purpose.extend_from_slice(&id);
            }
            Conversation::Channel(id) => purpose.extend_from_slice(&id.to_be_bytes()),
        }
        purpose
    }

    fn device_prefix(&self) -> String {
        format!(
            "{}{}-",
            prefix(self.server),
            blake3::hash(self.device.as_bytes()).to_hex()
        )
    }
    fn path(&self, target: Conversation) -> PathBuf {
        let (kind, hash) = match target {
            Conversation::Pair(_) => ("p", blake3::hash(&self.purpose(target))),
            Conversation::Channel(_) => ("c", blake3::hash(&self.purpose(target))),
            Conversation::Group(id) => ("g", blake3::Hash::from_bytes(id)),
        };
        self.root.join(format!(
            "{}{kind}-{}.mgc",
            self.device_prefix(),
            hash.to_hex()
        ))
    }
    fn groups(&self) -> Result<Vec<GroupId>> {
        self.group_ids("g")
    }
    fn group_ids(&self, kind: &str) -> Result<Vec<GroupId>> {
        if !present(&self.root)? {
            return Ok(vec![]);
        }
        directory(&self.root, false)?;
        let stem = format!("{}{kind}-", self.device_prefix());
        let mut ids = vec![];
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if let Some(hex) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.strip_prefix(&stem))
                .and_then(|s| s.strip_suffix(".mgc"))
                && let Ok(hash) = blake3::Hash::from_hex(hex)
            {
                ids.push(*hash.as_bytes());
                if ids.len() >= MAX_PRIVATE_GROUPS {
                    break;
                }
            }
        }
        Ok(ids)
    }
    fn load(&self, target: Conversation) -> Result<Record> {
        if !present(&self.root)? {
            return Ok(Record::default());
        }
        directory(&self.root, false)?;
        let path = self.path(target);
        if !present(&path)? {
            return Ok(Record::default());
        }
        let clear = open(&bounded(&path, MAX_BYTES)?, &self.purpose(target))
            .map_err(|_| anyhow::anyhow!(INVALID))?;
        let record: Record = decode_record(&clear, INVALID)?;
        record.check(self, target)?;
        Ok(record)
    }

    fn erase(&self, target: Conversation) -> Result<()> {
        if !present(&self.root)? {
            return Ok(());
        }
        directory(&self.root, false)?;
        self.erase_files(target)?;
        let path = self.path(target);
        if present(&path)? {
            remove_snapshot(&path)?;
        }
        Ok(())
    }

    fn store(&self, target: Conversation, record: &Record) -> Result<()> {
        record.check(self, target)?;
        // An unavailable key, incorrect purpose or truncated record must
        // never be mistaken for an empty thread.
        let old = self.load(target)?;
        self.prune_files(target, &old, record)?;
        if record.empty() {
            return self.erase(target);
        }
        let bytes = Zeroizing::new(serde_json::to_vec(record)?);
        let sealed = protect(&bytes, &self.purpose(target))?;
        ensure!(sealed.len() as u64 <= MAX_BYTES, INVALID);
        replace(&self.path(target), &sealed)
    }
}

// Distinct name and protection purpose even when the server, device and
// participants are identical. Local erasure goes through the delivery worker
// so it can stop forwarding and retain only the IDs of forgotten messages.
impl Scope {
    fn delivery(&self, group: GroupId) -> (PathBuf, Vec<u8>) {
        let path = self.root.join(format!(
            "{}q-{}.mgc",
            self.device_prefix(),
            blake3::Hash::from_bytes(group).to_hex()
        ));
        let mut purpose = self.purpose(Conversation::Group(group));
        purpose.extend_from_slice(b"/delivery/1");
        (path, purpose)
    }
}
impl LocalVault {
    fn chat_scope(&self, server: PublicKey, device: PublicKey) -> Scope {
        Scope {
            root: self.0.join("Conversas"),
            server,
            device,
        }
    }
}
impl peer_rooms::GroupStore for LocalVault {
    fn groups(&self, server: PublicKey, device: PublicKey) -> Result<Vec<GroupId>> {
        self.chat_scope(server, device).group_ids("q")
    }
    fn read(&self, server: PublicKey, device: PublicKey, group: GroupId) -> Result<Vec<u8>> {
        let scope = self.chat_scope(server, device);
        directory(&scope.root, false)?;
        let (path, purpose) = scope.delivery(group);
        Ok(open(&bounded(&path, 2 * MAX_BYTES)?, &purpose)?.to_vec())
    }
    fn erase(&self, server: PublicKey, device: PublicKey, group: GroupId) -> Result<()> {
        let scope = self.chat_scope(server, device);
        if !present(&scope.root)? {
            return Ok(());
        }
        directory(&scope.root, false)?;
        let path = scope.delivery(group).0;
        if present(&path)? {
            remove_snapshot(&path)?;
        }
        Ok(())
    }
    fn write(
        &self,
        server: PublicKey,
        device: PublicKey,
        group: GroupId,
        bytes: &[u8],
    ) -> Result<()> {
        let scope = self.chat_scope(server, device);
        directory(&scope.root, true)?;
        let (path, purpose) = scope.delivery(group);
        let sealed = protect(bytes, &purpose)?;
        ensure!(sealed.len() as u64 <= 2 * MAX_BYTES, INVALID);
        replace(&path, &sealed)
    }
}

fn clear_records(root: &std::path::Path, server: PublicKey, selected: Option<&str>) -> Result<()> {
    if !present(root)? {
        return Ok(());
    }
    directory(root, false)?;
    let prefix = prefix(server);
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if selected.is_some_and(|stem| !name.starts_with(stem)) {
            continue;
        }
        if selected.is_none()
            && name
                .strip_prefix(&prefix)
                .and_then(|s| s.strip_suffix("-stickers.mgs"))
                .is_some_and(|hash| hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()))
        {
            remove_snapshot(&entry.path())?;
            continue;
        }
        let media = retained::name_parts(name);
        let Some(rest) = media
            .map(|(stem, _)| stem)
            .or_else(|| name.strip_suffix(".mgc"))
            .and_then(|s| s.strip_prefix(&prefix))
        else {
            continue;
        };
        let mut parts = rest.split('-');
        let hash = |s: &str| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit());
        if parts.next().is_some_and(hash)
            && match parts.next() {
                Some("p" | "g") => true,
                Some("c" | "q") => selected.is_none() && media.is_none(),
                _ => false,
            }
            && parts.next().is_some_and(hash)
            && parts.next().is_none()
        {
            remove_snapshot(&entry.path())?;
        }
    }
    Ok(())
}
impl LocalVault {
    pub(super) fn forget_chat(&self, server: PublicKey) -> Result<()> {
        clear_records(&self.0.join("Conversas"), server, None)
    }
}

type Pending = Arc<Mutex<VecDeque<(Conversation, Write)>>>;

/// A single writer per open server. Bursts coalesce to the newest copy of
/// each conversation. Shutdown and explicit deletion wait for pending writes.
pub struct Archive {
    scope: Scope,
    pending: Pending,
    worker: Option<JoinHandle<bool>>,
}

impl Archive {
    pub fn new(root: &LocalVault, server: PublicKey, device: PublicKey) -> Self {
        Self {
            scope: root.chat_scope(server, device),
            pending: Default::default(),
            worker: None,
        }
    }
    #[cfg(test)]
    pub fn load(&self, target: Conversation) -> Result<Record> {
        self.scope.load(target)
    }
    pub fn groups(&self) -> Result<Vec<GroupId>> {
        self.scope.groups()
    }
    pub fn loader(&self) -> impl Fn(Conversation) -> Result<Record> + Send + 'static + use<> {
        let scope = self.scope.clone();
        move |t| scope.load_with_files(t)
    }
    pub fn erase(&mut self, target: Conversation) -> Result<()> {
        self.pending.lock().retain(|(t, _)| *t != target);
        self.flush();
        self.scope.erase(target)
    }
    pub fn erase_private(&mut self) -> Result<()> {
        self.pending
            .lock()
            .retain(|(target, _)| matches!(target, Conversation::Channel(_)));
        self.flush();
        clear_records(
            &self.scope.root,
            self.scope.server,
            Some(&self.scope.device_prefix()),
        )
    }
    pub fn queue(&mut self, target: Conversation, record: Record) {
        let mut queue = self.pending.lock();
        // File requests depend on the preceding snapshot. Coalesce only
        // history writes that cannot cross a request for this conversation.
        if let Some((_, Write::History(last))) =
            queue.iter_mut().rev().find(|(key, _)| *key == target)
        {
            *last = record;
        } else {
            queue.push_back((target, Write::History(record)));
        }
        drop(queue);
        if self.worker.is_none() {
            self.start()
        }
    }
    fn start(&mut self) {
        let pending = self.pending.clone();
        let scope = self.scope.clone();
        self.worker = Some(std::thread::spawn(move || {
            let mut ok = true;
            loop {
                let batch = std::mem::take(&mut *pending.lock());
                if batch.is_empty() {
                    break;
                }
                for (target, request) in batch {
                    match request {
                        Write::History(record) => ok &= scope.store(target, &record).is_ok(),
                        Write::File(id, file, reply) => {
                            let _ = reply.send(scope.write_file(target, id, file.as_ref()));
                        }
                    }
                }
            }
            ok
        }));
    }
    fn join(&mut self) -> bool {
        self.worker.take().is_none_or(|w| w.join().unwrap_or(false))
    }
    pub fn poll(&mut self) -> bool {
        if self.worker.as_ref().is_some_and(|w| !w.is_finished()) {
            return true;
        }
        let ok = self.join();
        if !self.pending.lock().is_empty() {
            self.start()
        }
        ok
    }
    fn flush(&mut self) {
        self.join();
        if !self.pending.lock().is_empty() {
            self.start();
            self.join();
        }
    }
}

impl Drop for Archive {
    fn drop(&mut self) {
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peer_rooms::{
        Channel, Device, Policy,
        model::{Kind, Profile},
    };

    pub(super) fn key() -> PublicKey {
        Device::create(
            "Test".into(),
            0,
            Policy::Isolated,
            vec![Channel::new("Text", Kind::Text, 0)],
            Profile {
                name: "Test".into(),
                avatar: 0,
            },
        )
        .unwrap()
        .public_key()
    }
    fn row(scope: &Scope, n: u64) -> Chat {
        Chat {
            id: n,
            author: peer_rooms::short_id(scope.server, scope.device),
            profile: Profile {
                name: "Alex".into(),
                avatar: 0,
            },
            time: n,
            text: "private-fixture-unique".into(),
            edited: false,
            reactions: vec![],
            pinned: false,
        }
    }
    #[test]
    fn group_delivery_is_sealed_scoped_and_erased_independently_of_display_history() -> Result<()> {
        use peer_rooms::GroupStore;
        let root =
            std::env::temp_dir().join(format!("manga-delivery-{}", moxim::core::random_id()));
        let vault = LocalVault(root.clone());
        let (server, device, other) = (key(), key(), key());
        let first = PrivateGroup::new(server, vec![device, other, key()])?.id();
        let second = PrivateGroup::new(server, vec![device, other, key()])?.id();
        let scope = vault.chat_scope(server, device);
        let text = b"pending-group-sample-491";
        vault.write(server, device, first, text)?;
        vault.write(other, device, second, text)?;
        assert_eq!(vault.groups(server, device)?, [first]);
        assert!(scope.groups()?.is_empty());
        let stored = fs::read(scope.delivery(first).0)?;
        assert!(!stored.windows(text.len()).any(|w| w == text));
        let mut damaged = stored.clone();
        damaged[stored.len() / 2] ^= 1;
        fs::write(scope.delivery(first).0, damaged)?;
        assert!(vault.read(server, device, first).is_err());
        fs::write(scope.delivery(first).0, &stored)?;
        assert_eq!(vault.read(server, device, first)?, text);
        for (s, d, g) in [
            (server, device, second),
            (other, device, first),
            (server, other, first),
        ] {
            let path = vault.chat_scope(s, d).delivery(g).0;
            fs::write(&path, &stored)?;
            assert!(vault.read(s, d, g).is_err());
            vault.erase(s, d, g)?;
        }
        let history = Conversation::Group(first);
        fs::write(scope.path(history), stored)?;
        assert!(scope.load(history).is_err());
        scope.erase(history)?;
        assert_eq!(vault.read(server, device, first)?, text);
        vault.erase(server, device, first)?;
        vault.erase(server, device, first)?;
        assert!(vault.groups(server, device)?.is_empty());
        vault.write(server, device, first, text)?;
        vault.forget_chat(server)?;
        assert!(vault.groups(server, device)?.is_empty());
        assert_eq!(vault.read(other, device, second)?, text);
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn drafts_require_opt_in_and_do_not_share_a_scope_with_other_people_or_rooms() -> Result<()> {
        let root = std::env::temp_dir().join(format!("manga-draft-{}", moxim::core::random_id()));
        let vault = LocalVault(root.clone());
        let (server, device, peer) = (key(), key(), key());
        let mut archive = Archive::new(&vault, server, device);
        let chat = Conversation::Pair(peer);
        let text = "private-unsent-fixture-6522";
        let mut record = Record {
            drafts: vec![
                Draft {
                    topic: None,
                    text: text.to_string(),
                    reply: Some((11, false)),
                },
                Draft {
                    topic: Some(11),
                    text: "nested text".into(),
                    reply: Some((15, true)),
                },
            ],
            ..Record::default()
        };
        assert!(record.check(&archive.scope, chat).is_err());
        record.remember_drafts = true;
        archive.queue(chat, record.clone());
        archive.flush();
        let stored = archive.load(chat)?;
        assert_eq!(stored.drafts, record.drafts);
        assert!(stored.messages.is_empty());
        let raw = fs::read(archive.scope.path(chat))?;
        assert!(!raw.windows(text.len()).any(|w| w == text.as_bytes()));
        assert!(archive.load(Conversation::Channel(11))?.drafts.is_empty());
        assert!(archive.load(Conversation::Pair(key()))?.drafts.is_empty());
        let other = Archive::new(&vault, server, key());
        assert!(other.load(chat)?.drafts.is_empty());
        record.drafts[1].topic = None;
        assert!(record.check(&archive.scope, chat).is_err());
        record.drafts[1].topic = Some(0);
        assert!(record.check(&archive.scope, chat).is_err());
        archive.queue(chat, Record::default());
        archive.flush();
        assert!(!archive.scope.path(chat).exists());
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn retained_files_are_opt_in_bound_and_erased_with_the_message() -> Result<()> {
        use peer_rooms::attachment::File;
        let root =
            std::env::temp_dir().join(format!("manga-retained-{}", moxim::core::random_id()));
        let vault = LocalVault(root.clone());
        let (server, device, a, b) = (key(), key(), key(), key());
        let mut archive = Archive::new(&vault, server, device);
        let first = Conversation::Pair(a);
        let second = Conversation::Pair(b);
        let file = File::new(
            "Notes.txt".into(),
            b"retained-fixture-private-221".repeat(300),
        )?;
        let attachment = |n| {
            let mut m = row(&archive.scope, n);
            m.text = file.info().message("Hello");
            m
        };
        let record = Record {
            messages: vec![attachment(1), attachment(2), row(&archive.scope, 3)],
            ..Default::default()
        };
        archive.queue(first, record.clone());
        archive.queue(second, record.clone());
        let kept = archive.keep(first, 1, Some(file.clone()));
        let rejected = archive.keep(first, 3, Some(file.clone()));
        let public = archive.keep(Conversation::Channel(4), 1, Some(file.clone()));
        archive.flush();
        kept.recv()??;
        assert!(rejected.recv()?.is_err() && public.recv()?.is_err());
        let path = archive.scope.attachment_path(first, 1);
        let encrypted = fs::read(&path)?;
        assert!(!encrypted.windows(16).any(|s| s == &file.data()[..16]));
        let copy = archive.attachment(first, 1, file.info().clone())()?;
        assert_eq!(copy.data(), file.data());
        assert_eq!(archive.loader()(first)?.kept, [1]);
        assert!(archive.loader()(second)?.kept.is_empty());
        for (t, id) in [(first, 2), (second, 1)] {
            let wrong = archive.scope.attachment_path(t, id);
            fs::write(&wrong, &encrypted)?;
            assert!(archive.attachment(t, id, file.info().clone())().is_err());
            fs::remove_file(wrong)?;
        }
        let mut edited = record.clone();
        edited.messages[0].text = file.info().message("New caption");
        archive.queue(first, edited.clone());
        archive.flush();
        assert!(path.exists());
        edited.messages.remove(0);
        archive.queue(first, edited);
        archive.flush();
        assert!(!path.exists());
        archive.queue(first, record.clone());
        let kept = archive.keep(first, 1, Some(file.clone()));
        let removed = archive.keep(first, 1, None);
        archive.flush();
        kept.recv()??;
        removed.recv()??;
        assert!(!path.exists());

        // A queued file cannot reappear after clearing the whole conversation.
        let _keep = archive.keep(first, 2, Some(file.clone()));
        archive.erase(first)?;
        assert!(!archive.scope.attachment_path(first, 2).exists());
        archive.queue(first, record);
        let kept = archive.keep(first, 1, Some(file));
        archive.flush();
        kept.recv()??;
        assert!(path.exists());
        let unrelated = archive.scope.root.join("family.mga");
        fs::write(&unrelated, b"other")?;
        archive.erase_private()?;
        assert!(!path.exists() && unrelated.exists());
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn group_copies_require_the_exact_membership_and_are_erased_with_private_threads() -> Result<()>
    {
        let root = std::env::temp_dir().join(format!("manga-groups-{}", moxim::core::random_id()));
        let vault = LocalVault(root.clone());
        let (server, device, a, b, c) = (key(), key(), key(), key(), key());
        let mut archive = Archive::new(&vault, server, device);
        let group = PrivateGroup::new(server, vec![a, b, device])?;
        let target = Conversation::Group(group.id());
        let record = Record {
            messages: vec![row(&archive.scope, 3)],
            participants: group.keys(),
            group_name: "Uma mesa 🎲".into(),
            ..Default::default()
        };
        archive.scope.store(target, &record)?;
        assert_eq!(archive.groups()?, [group.id()]);
        assert_eq!(archive.load(target)?.participants, group.keys());
        assert_eq!(archive.load(target)?.group_name, record.group_name);
        let mut invalid = record.clone();
        invalid.group_name = "bad\nname".into();
        assert!(invalid.check(&archive.scope, target).is_err());
        assert!(
            Record {
                group_name: "secret".into(),
                ..Default::default()
            }
            .check(&archive.scope, Conversation::Channel(2))
            .is_err()
        );
        let wrong = PrivateGroup::new(server, vec![a, c, device])?;
        assert!(
            archive
                .scope
                .store(Conversation::Group(wrong.id()), &record)
                .is_err()
        );
        assert!(archive.scope.store(Conversation::Pair(a), &record).is_err());
        let unrelated = Archive::new(&vault, server, c);
        assert!(unrelated.groups()?.is_empty());
        assert!(unrelated.scope.store(target, &record).is_err());
        archive.erase_private()?;
        assert!(archive.groups()?.is_empty());
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn clearing_private_copies_does_not_touch_other_scopes() -> Result<()> {
        let root = std::env::temp_dir().join(format!("manga-clear-{}", moxim::core::random_id()));
        let vault = LocalVault(root.clone());
        let (server, device, a, b) = (key(), key(), key(), key());
        let mut archive = Archive::new(&vault, server, device);
        let other = Archive::new(&vault, server, key());
        let record = |s: &Scope| Record {
            messages: vec![row(s, 1)],
            ..Default::default()
        };
        let first = Conversation::Pair(a);
        let second = Conversation::Pair(b);
        let channel = Conversation::Channel(1);
        archive.scope.store(first, &record(&archive.scope))?;
        other.scope.store(first, &record(&other.scope))?;
        archive.queue(
            channel,
            Record {
                saved: vec![8],
                ..Default::default()
            },
        );
        archive.queue(second, record(&archive.scope));
        let stray = archive
            .scope
            .root
            .join(format!("{}mine.mgc", archive.scope.device_prefix()));
        fs::write(&stray, b"user file")?;
        archive.erase_private()?;
        for t in [first, second] {
            assert!(archive.load(t)?.empty());
        }
        assert_eq!(other.load(first)?.messages.len(), 1);
        assert_eq!(archive.load(channel)?.saved, [8]);
        assert_eq!(fs::read(&stray)?, b"user file");
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn private_records_are_bound_to_server_local_device_and_recipient() -> Result<()> {
        let root = std::env::temp_dir().join(format!("manga-dm-{}", moxim::core::random_id()));
        let vault = LocalVault(root.clone());
        let (server, device, a, b) = (key(), key(), key(), key());
        let mut archive = Archive::new(&vault, server, device);
        let target = Conversation::Pair(a);
        let mut record = Record::default();
        for n in 1..=30 {
            record.messages.push(row(&archive.scope, n));
            archive.queue(target, record.clone());
        }
        drop(archive);
        let mut reopened = Archive::new(&vault, server, device);
        let scope = &reopened.scope;
        assert_eq!(scope.load(target)?.messages.len(), 30);
        let bytes = fs::read(scope.path(target))?;
        assert!(!bytes.windows(7).any(|w| w == b"private"));
        assert!(scope.store(Conversation::Channel(1), &record).is_err());
        for (s, d, t) in [(server, device, b), (key(), device, a), (server, key(), a)] {
            let other = Archive::new(&vault, s, d);
            let id = Conversation::Pair(t);
            assert!(other.load(id)?.messages.is_empty());
            let path = other.scope.path(id);
            fs::write(&path, &bytes)?;
            assert!(other.load(id).is_err());
            assert!(other.scope.store(id, &Record::default()).is_err());
            assert_eq!(fs::read(path)?, bytes);
        }
        reopened.queue(target, record.clone());
        reopened.erase(target)?;
        assert!(reopened.load(target)?.messages.is_empty());
        reopened.scope.store(target, &record)?;
        vault.forget_chat(server)?;
        assert!(reopened.load(target)?.messages.is_empty());
        assert_eq!(fs::read_dir(&reopened.scope.root)?.count(), 1);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
