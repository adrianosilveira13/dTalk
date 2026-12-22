//! Off the voice and UI paths. Commands, inbound frames, pending uploads
//! and initial catalog exchanges are all bounded. The membership actor
//! rechecks the current grant and connection immediately before delivery.
mod commands;
mod packages;
mod selection;
use super::{
    protocol::{Metadata, Parts, Record},
    transfer::{Inflight, Rate, Upload},
    *,
};
use crate::{
    access::{Charter, MAX_DEVICES, Permit},
    identity::{Signed, bytes},
    security::Trust,
};
use anyhow::{Context, ensure};
use crossbeam_channel::{Receiver, Sender, bounded};
use iroh::SecretKey;
use packages::{Assembly, PreparingBatch, Stored};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

type Reply = Sender<Result<()>>;
pub(super) type Slot = (PublicKey, u64, u16);
impl Id {
    pub(super) fn slot(self) -> Slot {
        (self.author, self.slot, self.file)
    }
    pub(super) fn group(self) -> std::ops::RangeInclusive<Slot> {
        (self.author, self.slot, 0)..=(self.author, self.slot, u16::MAX)
    }
    fn status_slot(self) -> Slot {
        let n = package::COVERAGE as u16;
        let file = if self.file == 0 {
            0
        } else {
            1 + (self.file - 1) / n * n
        };
        (self.author, self.slot, file)
    }
}

pub(crate) struct Access {
    pub me: Permit,
    pub charter: Charter,
    pub trust: Trust,
    pub name: String,
    pub peers: BTreeMap<PublicKey, (u64, Permit)>,
    pub packages: BTreeSet<PublicKey>,
}
impl Access {
    /// A blocked participant hides their whole private conversation in
    /// the inbox. Suspend all its transfers until the conversation returns.
    pub(super) fn audience_active(&self, a: &Audience) -> bool {
        !a.members().iter().any(|k| self.trust.paused(*k))
    }
    pub(super) fn active(&self, i: &Item) -> bool {
        self.allowed(&i.author) && i.audience.as_ref().is_none_or(|a| self.audience_active(a))
    }
    pub(super) fn allowed(&self, p: &Permit) -> bool {
        self.charter.permits(&self.me)
            && self.charter.permits(p)
            && self.me.overlaps(p)
            && !self.trust.paused(p.device)
    }
}

#[derive(Default)]
struct Changes {
    access: Option<Access>,
    // Only local authors can remove their own live chat messages. Deduplicate
    // their withdrawals independently of optional frames and UI commands.
    withdrawals: BTreeSet<u64>,
}
type Update = Arc<Mutex<Changes>>;
type SharedView = Arc<Mutex<crate::View>>;
pub(crate) struct Delivery {
    pub to: PublicKey,
    pub link: u64,
    pub author: Permit,
    pub bytes: Arc<[u8]>,
    pub valid: Arc<AtomicBool>,
    // A slow link can retain at most three messages outside its pipe.
    _credit: Arc<()>,
}

enum Input {
    Frame(PublicKey, u64, Frame),
    Wake,
}

impl Delivery {
    pub(super) fn new(
        link: &Link,
        author: Permit,
        bytes: Arc<[u8]>,
        valid: Arc<AtomicBool>,
    ) -> Self {
        Self {
            to: link.permit.device,
            link: link.pipe,
            author,
            bytes,
            valid,
            _credit: link.credit.clone(),
        }
    }
}

pub(crate) struct Session {
    pub shares: Receiver<Share>,
    pub out: Receiver<Delivery>,
    input: Option<Sender<Input>>,
    commands: Option<Sender<(Request, Reply)>>,
    access: Update,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}
impl Session {
    pub fn start(
        store: Option<Box<dyn Store>>,
        access: Access,
        key: &SecretKey,
        proof: &Signed,
        view: SharedView,
    ) -> Self {
        let mut session = Self {
            out: crossbeam_channel::never(),
            shares: crossbeam_channel::never(),
            input: None,
            commands: None,
            access: Default::default(),
            stop: Default::default(),
            thread: None,
        };
        let Some(store) = store else { return session };
        let (tx, rx) = bounded(80);
        let (commands, actions) = bounded(16);
        let (out, frames) = bounded(48);
        let (share, shares) = bounded(1);
        let changes = session.access.clone();
        let stop = session.stop.clone();
        let key = key.clone();
        let proof = proof.clone();
        let visible = view.clone();
        let worker = thread::Builder::new()
            .name("manga-file-hub".into())
            .spawn(move || {
                let result = (|| -> Result<()> {
                    let mut w = Worker::new(store, access, key, proof, view, out, share)?;
                    w.run(rx, actions, changes, stop);
                    Ok(())
                })();
                if result.is_err() {
                    visible.lock().unwrap_or_else(|e| e.into_inner()).hub = Arc::new(View {
                        error: Some(STORE_ERROR.into()),
                        ..Default::default()
                    });
                }
            });
        if let Ok(task) = worker {
            session.thread = Some(task);
            session.input = Some(tx);
            session.commands = Some(commands);
            session.out = frames;
            session.shares = shares;
        }
        session
    }
    pub fn enabled(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
    pub fn update(&self, access: Access) {
        if let Some(input) = &self.input {
            self.access.lock().unwrap_or_else(|e| e.into_inner()).access = Some(access);
            let _ = input.try_send(Input::Wake);
        }
    }
    pub fn retract_file(&self, slot: u64) {
        if let Some(input) = &self.input
            && slot > u64::from(u8::MAX)
        {
            self.access
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .withdrawals
                .insert(slot);
            let _ = input.try_send(Input::Wake);
        }
    }
    pub fn receive(&self, from: PublicKey, link: u64, frame: Frame) {
        if let Some(input) = &self.input {
            // Lost optional data is retried by the piece timeout. Never
            // disconnect chat or a call due to a stalled local disk.
            let _ = input.try_send(Input::Frame(from, link, frame));
        }
    }
    pub fn command(&self, request: Request, reply: Reply) {
        if !self
            .commands
            .as_ref()
            .is_some_and(|tx| tx.try_send((request, reply.clone())).is_ok())
        {
            let _ = reply.try_send(Err(anyhow::anyhow!(BUSY)));
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.commands.take();
        self.input.take();
        if let Some(task) = self.thread.take() {
            let _ = task.join();
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Local {
    pub index: u64,
    pub source: Option<Selection>,
    pub part: Option<disk::Part>,
    pub ranges: Parts,
    pub seed: bool,
    pub paused: bool,
    #[serde(default)]
    pub priority: bool,
}
impl Local {
    pub fn index(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{:016x}.tree", self.index))
    }
    pub fn cleanup(&self, dir: &Path) {
        if let Some(part) = &self.part {
            let _ = part.discard();
        }
        let _ = fs::remove_file(self.index(dir));
    }
}

pub(super) struct Task<T = [u8; 32]> {
    pub stop: Arc<AtomicBool>,
    pub read: Arc<AtomicU64>,
    pub join: JoinHandle<Result<T>>,
}
impl<T: Send + 'static> Task<T> {
    pub fn spawn(
        f: impl FnOnce(&AtomicU64, &AtomicBool) -> Result<T> + Send + 'static,
    ) -> Result<Self> {
        let stop = Arc::<AtomicBool>::default();
        let read = Arc::<AtomicU64>::default();
        let (s, r) = (stop.clone(), read.clone());
        let join = thread::Builder::new()
            .name("manga-file-check".into())
            .spawn(move || f(&r, &s))?;
        Ok(Self { stop, read, join })
    }
    pub fn result(self) -> Result<T> {
        self.join.join().map_err(|_| anyhow::anyhow!(INVALID))?
    }
    pub fn cancel(self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.join.join();
    }
}
struct PreparingFile {
    local: Local,
    task: Task,
}

pub(super) struct Item {
    pub audience: Option<Audience>,
    pub record: Arc<Record>,
    pub manifest: Option<package::Manifest>,
    pub favorite: bool,
    pub author: Permit,
    pub id: Id,
    pub info: Option<Metadata>,
    pub root: [u8; 32],
    pub local: Option<Local>,
    pub error: Option<String>,
    pub rate: Rate,
    pub sent: u64,
    pub task: Option<Task>,
    pub valid: Arc<AtomicBool>,
    pub waiting: bool,
    pub resumed: bool,
    pub last_have: Option<Instant>,
}
impl Item {
    fn new(record: Record, server: PublicKey, local: Option<Local>) -> Result<Self> {
        let (author, listing) = record.read(server)?;
        let root = listing
            .file
            .as_ref()
            .map(|f| bytes(&f.root))
            .transpose()?
            .unwrap_or_default();
        let mut item = Self::make(
            Arc::new(record),
            author,
            listing.id,
            listing.file,
            root,
            local,
        );
        item.audience = listing.audience;
        Ok(item)
    }

    /// Apply the signed scope before sending any information, including
    /// coverage retractions and the pages of an already-started index.
    pub fn permits(&self, link: &Link) -> bool {
        self.audience
            .as_ref()
            .is_none_or(|a| link.packages && a.contains(link.permit.device))
    }
    fn make(
        record: Arc<Record>,
        author: Permit,
        id: Id,
        info: Option<Metadata>,
        root: [u8; 32],
        local: Option<Local>,
    ) -> Self {
        Self {
            record,
            author,
            id,
            info,
            audience: None,
            favorite: false,
            manifest: None,
            root,
            local,
            error: None,
            rate: Rate::default(),
            sent: 0,
            task: None,
            valid: Arc::new(AtomicBool::new(true)),
            waiting: false,
            resumed: false,
            last_have: None,
        }
    }
    pub fn status(&self) -> Option<Parts> {
        self.local.as_ref()?.seed.then(|| self.progress()).flatten()
    }
    pub fn progress(&self) -> Option<Parts> {
        let local = self.local.as_ref()?;
        let size = self.info.as_ref()?.size;
        if self.error.is_some() || local.paused || self.task.is_some() {
            return None;
        }
        if local.source.is_some() {
            Some(Parts::full(size))
        } else {
            (!local.ranges.finished(size)).then_some(local.ranges)
        }
    }
    pub fn invalidate(&mut self) {
        self.valid.store(false, Ordering::Release);
        self.valid = Arc::new(AtomicBool::new(true));
        if let Some(task) = self.task.take() {
            task.cancel();
        }
    }
}

pub(super) struct Link {
    pub pipe: u64,
    pub permit: Permit,
    pub available: BTreeMap<Id, Parts>,
    pub packages: bool,
    pub stream: Option<(Id, usize)>,
    pub indexed: BTreeMap<Slot, u64>,
    assembly: Option<Assembly>,
    queued: BTreeSet<Slot>,
    dirty: VecDeque<Slot>,
    pub known: BTreeMap<Slot, u64>,
    pub uploads: VecDeque<Upload>,
    pub priority: VecDeque<(Permit, Frame, Arc<AtomicBool>)>,
    pub credit: Arc<()>,
    pub slow: BTreeMap<Id, Instant>,
    pub last_sync: Instant,
    pub last_ad: Option<Instant>,
    pub last_get: u64,
    pub next_block: Instant,
}
impl Link {
    fn new(pipe: u64, permit: Permit, dirty: BTreeSet<Slot>) -> Self {
        Self {
            pipe,
            permit,
            available: Default::default(),
            packages: false,
            stream: None,
            indexed: Default::default(),
            assembly: None,
            dirty: dirty.iter().copied().collect(),
            queued: dirty,
            known: Default::default(),
            uploads: Default::default(),
            priority: Default::default(),
            credit: Default::default(),
            slow: Default::default(),
            last_sync: Instant::now(),
            last_ad: None,
            last_get: 0,
            next_block: Instant::now(),
        }
    }
    // Coalesce progress notices without allowing a frequently updated
    // slot at the start of the catalog to starve later publications.
    pub fn mark(&mut self, slot: Slot) {
        if self.queued.insert(slot) {
            self.dirty.push_back(slot);
        }
    }
    pub fn mark_coverage(&mut self, id: Id, count: u16) {
        for file in (1..=count).step_by(package::COVERAGE) {
            self.mark(Id { file, ..id }.slot());
        }
    }
    pub fn pending(&self) -> bool {
        self.stream.is_some() || !self.dirty.is_empty()
    }
    pub fn next_slot(&mut self) -> Option<Slot> {
        let slot = self.dirty.pop_front()?;
        self.queued.remove(&slot);
        Some(slot)
    }
    pub fn follow_with_status(&mut self, slot: Slot) {
        if self.queued.insert(slot) {
            self.dirty.push_front(slot);
        }
    }
    fn sync(&mut self, slots: impl Iterator<Item = Slot>) {
        for slot in slots {
            self.mark(slot);
        }
    }
    pub fn queue(&mut self, author: Permit, frame: Frame, valid: Arc<AtomicBool>) -> bool {
        if self.priority.len() >= 32 {
            return false;
        }
        self.priority.push_back((author, frame, valid));
        true
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    server: PublicKey,
    device: PublicKey,
    items: Vec<(Record, Option<Local>)>,
    #[serde(default)]
    packages: Vec<Stored>,
    // Reserve storage before the chat writer submits a card. Never restore
    // an unacknowledged send as an active source after a crash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    staged: Option<Stored>,
    #[serde(default)]
    favorites: Vec<Id>,
}

/// Delete the application's incomplete downloads when forgetting a server.
/// Only pass an authenticated local checkpoint from a stopped membership.
/// Every temporary file must still have its original local identity.
pub fn discard_partials(server: PublicKey, checkpoint: &[u8]) -> Result<()> {
    let state: Checkpoint = crate::identity::private_json(checkpoint, STORE_ERROR)?;
    ensure!(
        state.server == server && state.items.len() <= MAX_DEVICES * 256,
        STORE_ERROR
    );
    let mut failed = false;
    for local in state
        .items
        .into_iter()
        .map(|(_, l)| l)
        .chain(state.packages.into_iter().flat_map(|p| p.locals))
    {
        if let Some(part) = local.and_then(|l| l.part) {
            failed |= part.discard().is_err();
        }
    }
    ensure!(!failed, MISSING);
    Ok(())
}

pub(super) struct Worker {
    pub upload_rate: u64,
    pub access: Access,
    key: SecretKey,
    proof: Signed,
    store: Box<dyn Store>,
    pub dir: PathBuf,
    view: SharedView,
    pub items: BTreeMap<Slot, Item>,
    pub links: BTreeMap<PublicKey, Link>,
    pub incoming: BTreeMap<u64, Inflight>,
    pub out: Sender<Delivery>,
    pub dirty: bool,
    pub changed: bool,
    pub error: Option<String>,
    prepare: Option<PreparingFile>,
    batch: Option<PreparingBatch>,
    submitting: Option<packages::PendingShare>,
    private_error: Option<(Audience, String)>,
    share: Sender<Share>,
    last_save: Instant,
    last_refresh: Instant,
    pub serial: u64,
    pub cursor: usize,
}

impl Worker {
    fn new(
        store: Box<dyn Store>,
        access: Access,
        key: SecretKey,
        proof: Signed,
        view: SharedView,
        out: Sender<Delivery>,
        share: Sender<Share>,
    ) -> Result<Self> {
        let me = key.public();
        let server = access.me.server;
        let dir = disk::folder(&store.directory(server, me)?)?;
        let mut w = Self {
            // Keep headroom for encoding, bursts and control traffic in
            // the link's separate admission budget.
            upload_rate: store
                .upload_rate()
                .filter(|n| *n > 0)
                .unwrap_or(u64::MAX)
                .min(48 * 1024 * 1024),
            store,
            access,
            key,
            proof,
            view,
            dir,
            items: Default::default(),
            links: Default::default(),
            incoming: Default::default(),
            out,
            dirty: false,
            changed: true,
            error: None,
            prepare: None,
            batch: None,
            submitting: None,
            private_error: None,
            share,
            last_save: Instant::now(),
            last_refresh: Instant::now(),
            serial: 0,
            cursor: 0,
        };
        if let Some(data) = w.store.load(server, me)? {
            let state: Checkpoint = crate::identity::private_json(&data, STORE_ERROR)?;
            ensure!(
                state.device == me
                    && state.server == server
                    && state.items.len() <= MAX_DEVICES * 256,
                STORE_ERROR
            );
            for (record, local) in state.items {
                w.restore_item(Item::new(record, server, local)?)?;
            }
            if let Some(staged) = state.staged {
                for local in staged.locals.into_iter().flatten() {
                    // Only index files are created for a publication.
                    let _ = fs::remove_file(local.index(&w.dir));
                }
                w.dirty = true;
            }
            for saved in state.packages {
                w.restore_package(saved)?;
            }
            for id in state.favorites {
                if let Some(item) = w.items.get_mut(&id.slot()).filter(|it| it.id == id) {
                    item.favorite = true;
                }
            }
        }
        Ok(w)
    }
    fn restore_item(&mut self, mut item: Item) -> Result<()> {
        ensure!(
            item.audience
                .as_ref()
                .is_none_or(|a| a.contains(self.key.public())),
            STORE_ERROR
        );
        if let Some(local) = &mut item.local {
            let meta = item.info.as_ref().context(STORE_ERROR)?;
            ensure!(
                local.source.is_some() != local.part.is_some() && local.index != 0,
                STORE_ERROR
            );
            if let Some(source) = &local.source {
                ensure!(source.size == meta.size, STORE_ERROR);
                if source.read().is_err() || !local.index(&self.dir).is_file() {
                    local.seed = false;
                    item.error = Some(MISSING.into());
                }
            } else if let Some(part) = &local.part {
                ensure!(
                    !local.ranges.seed
                        && local.ranges.front <= pieces(meta.size)
                        && local.ranges.back <= pieces(meta.size) - local.ranges.front,
                    STORE_ERROR
                );
                if let Some(recovered) = part.recovered().filter(|f| f.size() == meta.size) {
                    local.source = Some(recovered);
                    local.part = None;
                    self.dirty = true;
                } else if part.file(false).is_err() || !local.index(&self.dir).is_file() {
                    item.error = Some(MISSING.into());
                    local.paused = true;
                }
            }
        }
        ensure!(
            self.items.insert(item.id.slot(), item).is_none(),
            STORE_ERROR
        );
        Ok(())
    }
    pub fn save(&mut self) -> Result<()> {
        self.last_save = Instant::now();
        let state = Checkpoint {
            server: self.access.me.server,
            device: self.key.public(),
            items: self
                .items
                .values()
                .filter(|it| it.id.file == 0 && it.manifest.is_none())
                .map(|it| ((*it.record).clone(), it.local.clone()))
                .collect(),
            packages: self.saved_packages(),
            staged: self
                .submitting
                .as_ref()
                .map(packages::PendingShare::checkpoint),
            favorites: self
                .items
                .values()
                .filter_map(|it| it.favorite.then_some(it.id))
                .collect(),
        };
        self.dirty = true;
        self.store
            .save(state.server, state.device, &serde_json::to_vec(&state)?)
            .context(STORE_ERROR)?;
        self.dirty = false;
        Ok(())
    }
    fn update(&mut self, access: Access) {
        self.links.retain(|k, link| {
            access
                .peers
                .get(k)
                .is_some_and(|(pipe, _)| *pipe == link.pipe)
        });
        self.incoming
            .retain(|_, d| self.links.get(&d.from).is_some_and(|l| l.pipe == d.pipe));
        for (&k, (pipe, permit)) in &access.peers {
            let headers = || self.items.keys().filter(|s| s.2 == 0).copied();
            let link = self
                .links
                .entry(k)
                .or_insert_with(|| Link::new(*pipe, permit.clone(), headers().collect()));
            if access.packages.contains(&k) && !link.packages {
                link.packages = true;
                link.sync(headers());
            }
        }
        let policy_changed = self.access.trust != access.trust
            || self.access.charter.revision != access.charter.revision;
        self.access = access;
        if policy_changed {
            let paused: Vec<_> = self
                .items
                .values()
                .filter(|i| !self.access.active(i))
                .map(|i| i.id)
                .collect();
            for id in paused {
                self.invalidate(id);
            }
            for link in self.links.values_mut() {
                link.sync(self.items.keys().filter(|s| s.2 == 0).copied());
            }
        }
        self.changed = true;
    }

    fn apply_changes(&mut self, changes: &Update) {
        let changes = std::mem::take(&mut *changes.lock().unwrap_or_else(|e| e.into_inner()));
        if let Some(access) = changes.access {
            self.update(access);
        }
        if !changes.withdrawals.is_empty() {
            self.finish_submission(false);
            for slot in changes.withdrawals {
                let id = Id {
                    author: self.key.public(),
                    slot,
                    revision: 1,
                    file: 0,
                };
                if self.publication(id).is_ok() && self.act(Request::Withdraw(id)).is_err() {
                    self.error = Some(STORE_ERROR.into());
                    self.changed = true;
                }
            }
        }
    }

    fn run(
        &mut self,
        rx: Receiver<Input>,
        actions: Receiver<(Request, Reply)>,
        changes: Update,
        stop: Arc<AtomicBool>,
    ) {
        self.refresh();
        let mut next = Instant::now();
        let mut check_sources = Instant::now();
        while !stop.load(Ordering::Acquire) {
            self.apply_changes(&changes);
            for (action, reply) in actions.try_iter().take(8) {
                // A deletion can race the chat writer's acknowledgement of
                // the original card. Resolve it before looking up its slot.
                self.finish_submission(false);
                self.error = None;
                let result = self.act(action);
                self.refresh();
                let _ = reply.try_send(result);
            }
            for input in rx.try_iter().take(16) {
                self.input(input);
            }
            if Instant::now() >= next {
                self.tasks();
                self.schedule();
                next = Instant::now() + Duration::from_millis(8);
            }
            let sending = self.flush();
            if check_sources.elapsed() >= Duration::from_secs(4) {
                self.check_sources();
                check_sources = Instant::now();
            }
            if self.dirty
                && self.last_save.elapsed() >= Duration::from_secs(2)
                && self.save().is_err()
            {
                self.error = Some(STORE_ERROR.into());
                self.changed = true;
            }
            if self.last_refresh.elapsed() >= Duration::from_millis(100)
                && (self.changed
                    || self.prepare.is_some()
                    || self.batch.is_some()
                    || !self.incoming.is_empty())
            {
                self.refresh();
            }
            if !sending {
                let wait = if self.links.values().any(|l| {
                    (!l.uploads.is_empty()
                        && l.next_block <= Instant::now() + Duration::from_millis(2))
                        || !l.priority.is_empty()
                }) {
                    1
                } else if self
                    .links
                    .values()
                    .any(|l| l.pending() || !l.uploads.is_empty())
                {
                    6
                } else if self.incoming.is_empty() && self.prepare.is_none() && self.batch.is_none()
                {
                    50
                } else {
                    5
                };
                if let Ok(input) = rx.recv_timeout(Duration::from_millis(wait)) {
                    self.input(input);
                }
            }
        }
        self.cancel_prepare();
        self.finish_submission(true);
        self.apply_changes(&changes);
        let disposable = self.store.disposable();
        for item in self.items.values_mut() {
            item.invalidate();
            if disposable && item.local.as_ref().is_some_and(|l| l.part.is_some()) {
                item.local.take().unwrap().cleanup(&self.dir);
                self.dirty = true;
            }
        }
        if self.dirty {
            let _ = self.save();
        }
    }
    fn input(&mut self, input: Input) {
        if let Input::Frame(from, pipe, frame) = input
            && self.links.get(&from).is_some_and(|l| l.pipe == pipe)
        {
            let _ = self.receive(from, frame);
        }
    }

    pub fn announce(&mut self, id: Id) {
        for link in self.links.values_mut() {
            link.mark(id.status_slot());
        }
        self.changed = true;
    }

    fn retire(&mut self, mut item: Item) {
        item.invalidate();
        self.cancel_requests(item.id);
        for link in self.links.values_mut() {
            link.available.remove(&item.id);
            if item.id.file == 0 {
                link.indexed.remove(&item.id.slot());
                link.known.remove(&item.id.slot());
                if link.stream.is_some_and(|(id, _)| id == item.id) {
                    link.stream = None;
                }
            }
            link.slow.remove(&item.id);
            link.uploads.retain(|u| u.id != item.id);
        }
        if let Some(l) = item.local {
            l.cleanup(&self.dir);
        }
    }
    pub fn invalidate(&mut self, id: Id) {
        if let Some(item) = self.items.get_mut(&id.slot())
            && item.id == id
        {
            item.invalidate();
        }
        self.cancel_requests(id);
        let allowed = self
            .items
            .get(&id.slot())
            .is_some_and(|it| self.access.active(it));
        for link in self.links.values_mut() {
            link.uploads.retain(|u| u.id != id);
            if allowed {
                // A queued announcement can have been invalidated before
                // entering the transport. Reintroduce the current record.
                link.known.remove(&id.slot());
            } else {
                link.available.remove(&id);
                link.slow.remove(&id);
            }
        }
    }

    fn receive(&mut self, from: PublicKey, frame: Frame) -> Result<()> {
        ensure!(
            !frame.needs_packages() || self.links[&from].packages,
            UNKNOWN
        );
        match frame {
            Frame::Package { permit, update } => {
                self.receive_header(from, Record { permit, update })?
            }
            Frame::Index { id, page, data } => self.receive_index(from, id, page, data)?,
            Frame::Coverage { id, parts } => self.receive_coverage(from, id, parts)?,
            Frame::Announce { permit, update } => {
                let record = Record { permit, update };
                let item = Item::new(record, self.access.me.server, None)?;
                let id = item.id;
                let slot = id.slot();
                ensure!(
                    self.access.active(&item)
                        && item
                            .audience
                            .as_ref()
                            .is_none_or(|a| a.contains(self.key.public()))
                        && item.permits(&self.links[&from])
                        && self.links[&from].permit.overlaps(&item.author),
                    UNKNOWN
                );
                if let Some(old) = self.items.get(&slot) {
                    ensure!(old.audience == item.audience, INVALID);
                    if old.id.revision > id.revision {
                        let link = self.links.get_mut(&from).unwrap();
                        link.known.remove(&slot);
                        link.mark(slot);
                        return Ok(());
                    }
                    if old.id.revision == id.revision {
                        ensure!(old.record.update == item.record.update, INVALID);
                        let link = self.links.get_mut(&from).unwrap();
                        link.known.insert(slot, id.revision);
                        link.mark(slot);
                        return Ok(());
                    }
                }
                self.replace_publication(vec![item], false)?;
                self.links
                    .get_mut(&from)
                    .unwrap()
                    .known
                    .insert(slot, id.revision);
            }
            Frame::Have { id, parts } => {
                let item = self
                    .items
                    .get(&id.slot())
                    .filter(|it| it.id == id && self.access.active(it))
                    .context(UNKNOWN)?;
                let size = item.info.as_ref().context(UNKNOWN)?.size;
                let link = self.links.get_mut(&from).unwrap();
                ensure!(link.permit.overlaps(&item.author), UNKNOWN);
                if let Some(parts) = parts {
                    ensure!(parts.valid(size), INVALID);
                    if link.available.insert(id, parts) != Some(parts) {
                        self.changed = true;
                    }
                } else {
                    self.changed |= link.available.remove(&id).is_some();
                    self.incoming.retain(|_, d| d.from != from || d.id != id);
                }
            }
            Frame::Get { id, request, piece } => self.request_piece(from, id, request, piece),
            Frame::Cancel { request } => self
                .links
                .get_mut(&from)
                .unwrap()
                .uploads
                .retain(|u| u.request != request),
            Frame::Reject { request } => self.reject(from, request),
            Frame::Data {
                request,
                offset,
                proof,
                data,
            } => self.data(from, request, offset, proof, data),
        }
        Ok(())
    }

    fn tasks(&mut self) {
        if self
            .prepare
            .as_ref()
            .is_some_and(|p| p.task.join.is_finished())
        {
            let p = self.prepare.take().unwrap();
            let result = p
                .task
                .result()
                .and_then(|root| self.publish(p.local.clone(), root));
            if let Err(err) = result {
                p.local.cleanup(&self.dir);
                self.error = Some(err.to_string());
            }
            self.changed = true;
        }
        self.finish_batch();
        self.finish_submission(false);
        self.check_finished();
    }

    fn check_sources(&mut self) {
        let mut lost = vec![];
        for item in self.items.values_mut() {
            if let Some(l) = &mut item.local
                && l.seed
                && let Some(source) = &l.source
                && (source.read().is_err() || !l.index(&self.dir).is_file())
            {
                l.seed = false;
                item.error = Some(MISSING.into());
                lost.push(item.id);
            }
        }
        for id in lost {
            self.invalidate(id);
            self.announce(id);
            self.dirty = true;
        }
        // Resend bounded availability snapshots to recover after a full
        // optional inbox, without a per-file heartbeat.
        for link in self.links.values_mut() {
            if !link.pending() && link.last_sync.elapsed() >= Duration::from_secs(60) {
                link.last_sync = Instant::now();
                link.sync(self.items.keys().filter(|s| s.2 == 0).copied());
                link.known.clear();
            }
        }
    }

    fn refresh(&mut self) {
        let device = self.key.public();
        let mut files = Vec::new();
        let mut private = BTreeMap::<Audience, Vec<File>>::new();
        for item in self.items.values() {
            let Some(file) = &item.info else {
                continue;
            };
            if !self.access.active(item) {
                continue;
            }
            let id = item.id;
            let size = file.size;
            let mut sources = Vec::with_capacity(self.links.len() + 1);
            let (mut front, mut back) = (0, 0);
            let mut add = |device, parts: Parts| {
                front = front.max(parts.front);
                back = back.max(parts.back);
                sources.push(Source {
                    device,
                    complete: parts.seed,
                    bytes: parts.bytes(size),
                });
            };
            let mut seeding = false;
            if let Some(state) = item.status() {
                seeding = state.seed;
                add(device, state);
            }
            for (key, link) in &self.links {
                if let Some(parts) = link.available.get(&id) {
                    add(*key, *parts);
                }
            }
            let available = front + back >= pieces(size);
            let download = item
                .local
                .as_ref()
                .filter(|_| id.author != device)
                .map(|local| {
                    let status = if local.source.is_some() {
                        Status::Complete
                    } else if item.error.is_some() {
                        Status::Failed
                    } else if local.paused {
                        Status::Paused
                    } else if item.task.is_some() || local.ranges.finished(size) {
                        Status::Verifying
                    } else if item.waiting {
                        Status::Waiting
                    } else {
                        Status::Downloading
                    };
                    let path = local.part.as_ref().map_or_else(
                        || local.source.as_ref().unwrap().path.clone(),
                        |p| p.target.clone(),
                    );
                    Transfer {
                        status,
                        received: if local.source.is_some() {
                            size
                        } else {
                            local.ranges.bytes(size)
                        },
                        priority: local.priority,
                        speed: if status == Status::Downloading {
                            item.rate.speed()
                        } else {
                            0
                        },
                        resumed: item.resumed,
                        seed_after: local.seed,
                        path,
                        error: item.error.clone(),
                    }
                });
            let output = if let Some(audience) = &item.audience {
                private.entry(audience.clone()).or_default()
            } else {
                &mut files
            };
            output.push(File {
                id,
                author_name: file.by.clone(),
                name: file.name.clone(),
                size,
                published_ms: file.when,
                sources,
                available,
                available_bytes: if available {
                    size
                } else {
                    Parts {
                        front,
                        back,
                        seed: false,
                    }
                    .bytes(size)
                },
                seeding,
                sent: item.sent,
                download,
                error: item.error.clone(),
            });
        }
        if let Some(audience) = self.batch.as_ref().and_then(|b| b.audience.clone()) {
            private.entry(audience).or_default();
        }
        if let Some(pending) = &self.submitting {
            private.entry(pending.audience.clone()).or_default();
        }
        if let Some((audience, _)) = &self.private_error {
            private.entry(audience.clone()).or_default();
        }
        let mut view = self.catalog(files, None);
        view.split(private, |files, audience| {
            self.catalog(files, Some(audience))
        });
        self.view.lock().unwrap_or_else(|e| e.into_inner()).hub = Arc::new(view);
        self.changed = false;
        self.last_refresh = Instant::now();
    }

    fn catalog(&self, mut files: Vec<File>, audience: Option<Audience>) -> View {
        files.sort_unstable_by_key(|f| {
            (
                std::cmp::Reverse((f.published_ms, f.id.publication())),
                f.id.file,
            )
        });
        let mut catalog = Vec::new();
        let mut start = 0;
        for members in files.chunk_by(|a, b| a.id.publication() == b.id.publication()) {
            let parent = &self.items[&members[0].id.publication().slot()];
            let details = parent.manifest.as_ref().map(|m| m.header.details.clone());
            catalog.push(Publication::collect(
                members,
                start,
                details,
                parent.favorite,
            ));
            start += members.len();
        }
        let preparing = self
            .prepare
            .as_ref()
            .filter(|_| audience.is_none())
            .map(|p| {
                let source = p.local.source.as_ref().unwrap();
                Preparing {
                    cancellable: true,
                    name: source.name().into(),
                    size: source.size,
                    read: p.task.read.load(Ordering::Relaxed),
                }
            });
        let relevant = |key: PublicKey| audience.as_ref().is_none_or(|a| a.contains(key));
        let package_peers: Arc<_> = self
            .links
            .values()
            .filter(|l| l.packages && relevant(l.permit.device))
            .map(|l| l.permit.device)
            .collect::<Arc<[_]>>();
        View {
            enabled: true,
            connections: self.links.keys().filter(|k| relevant(**k)).count(),
            files: files.into(),
            catalog: catalog.into(),
            package_connections: package_peers.len(),
            package_peers,
            preparing: preparing
                .or_else(|| {
                    self.batch
                        .as_ref()
                        .filter(|b| b.audience == audience)
                        .map(|b| b.progress())
                })
                .or_else(|| {
                    self.submitting
                        .as_ref()
                        .filter(|p| Some(&p.audience) == audience.as_ref())
                        .map(|p| p.progress.clone())
                }),
            error: self.error.clone().or_else(|| {
                self.private_error
                    .as_ref()
                    .filter(|(a, _)| Some(a) == audience.as_ref())
                    .map(|(_, e)| e.clone())
            }),
            conversations: Default::default(),
            audience,
        }
    }
}
