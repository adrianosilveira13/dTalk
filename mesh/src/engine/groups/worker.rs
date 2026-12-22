//! Authenticate and replace group logs off the audio and network paths.
//! A failed write must leave both the previous state and the draft intact.
use super::*;
use crate::{
    GroupLog, GroupStore,
    attachment::{File, Response},
    group::mail::{Applied, Body, Frame, INVALID, STORAGE},
};
use crossbeam_channel::{Receiver, Sender, bounded};
use std::thread::JoinHandle;
use zeroize::Zeroizing;

type FileReply = Sender<Result<Response>>;
pub(in crate::engine) enum Reply {
    Text(Sender<Result<()>>),
    File(u64, Box<File>, FileReply),
    Action,
    Remote,
}

pub(super) enum Request {
    Local(Whisper, room_model::Profile),
    Receive(PublicKey, Frame),
}

pub(super) enum Job {
    Apply {
        group: PrivateGroup,
        request: Request,
        reply: Reply,
    },
    Forget {
        group: Option<GroupId>,
        message: Option<u64>,
        reply: FileReply,
    },
}

pub(in crate::engine) enum Commit {
    Loaded(Arc<GroupLog>),
    Forgotten {
        group: Option<GroupId>,
        message: Option<u64>,
        log: Option<Arc<GroupLog>>,
        reply: FileReply,
    },
    EraseFailed {
        removed: Vec<GroupId>,
        reply: FileReply,
        error: anyhow::Error,
    },
    Failed(Reply, anyhow::Error),
    Ready {
        log: Arc<GroupLog>,
        result: Box<Applied>,
        from: Option<PublicKey>,
        reply: Reply,
    },
}

pub(in crate::engine) struct Delivery {
    requests: Option<Sender<Job>>,
    pub(in crate::engine) commits: Receiver<Commit>,
    worker: Option<JoinHandle<()>>,
}

impl Drop for Delivery {
    fn drop(&mut self) {
        self.requests.take();
        self.commits = crossbeam_channel::never();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Delivery {
    pub(in crate::engine) fn start(
        store: Option<Box<dyn GroupStore>>,
        server: PublicKey,
        key: SecretKey,
    ) -> Result<Self> {
        let (tx, rx) = bounded::<Job>(128);
        let (done, commits) = bounded(64);
        let worker = std::thread::Builder::new()
            .name("group-mail".into())
            .spawn(move || {
                let mut writer = Writer {
                    store,
                    server,
                    key,
                    logs: Default::default(),
                    unreadable: Default::default(),
                };
                if let Err(e) = writer.restore(&done) {
                    let _ = done.send(Commit::Failed(Reply::Action, e));
                    return;
                }
                let mut warned = false;
                for job in rx {
                    let result = match job {
                        Job::Forget {
                            group,
                            message,
                            reply,
                        } => {
                            let mut removed = Vec::new();
                            match writer.forget(group, message, &mut removed) {
                                Ok(log) => Commit::Forgotten {
                                    group,
                                    message,
                                    log,
                                    reply,
                                },
                                Err(error) => Commit::EraseFailed {
                                    removed,
                                    reply,
                                    error,
                                },
                            }
                        }
                        Job::Apply {
                            group,
                            request,
                            reply,
                        } => match writer.apply(group, request) {
                            Ok((log, result, from)) => {
                                if result.changed {
                                    warned = false;
                                }
                                Commit::Ready {
                                    log,
                                    result: Box::new(result),
                                    from,
                                    reply,
                                }
                            }
                            // Reject bad frames silently. A local disk failure is actionable,
                            // but retries should not produce a stream of identical warnings.
                            Err(e) if matches!(reply, Reply::Remote) => {
                                if warned || e.to_string() != STORAGE {
                                    continue;
                                }
                                warned = true;
                                Commit::Failed(Reply::Action, e)
                            }
                            Err(e) => Commit::Failed(reply, e),
                        },
                    };
                    let _ = done.send(result);
                }
            })?;
        Ok(Self {
            requests: Some(tx),
            commits,
            worker: Some(worker),
        })
    }

    pub(super) fn enqueue(&self, job: Job) -> Result<()> {
        self.requests
            .as_ref()
            .context(STORAGE)?
            .try_send(job)
            .map_err(|_| anyhow::anyhow!(STORAGE))
    }
}

struct Writer {
    store: Option<Box<dyn GroupStore>>,
    server: PublicKey,
    key: SecretKey,
    logs: HashMap<GroupId, Arc<GroupLog>>,
    unreadable: HashSet<GroupId>,
}

type Outcome = (Arc<GroupLog>, Applied, Option<PublicKey>);

impl Writer {
    fn restore(&mut self, done: &Sender<Commit>) -> Result<()> {
        let Some(store) = &self.store else {
            return Ok(());
        };
        let (server, me) = (self.server, self.key.public());
        let ids = store
            .groups(server, me)
            .map_err(|_| anyhow::anyhow!(STORAGE))?;
        ensure!(ids.len() <= MAX_PRIVATE_GROUPS, STORAGE);
        for id in ids {
            let log = store
                .read(server, me, id)
                .and_then(|bytes| GroupLog::load(server, me, id, &Zeroizing::new(bytes)));
            if let Ok(log) = log {
                let log = Arc::new(log);
                self.logs.insert(id, log.clone());
                let _ = done.send(Commit::Loaded(log));
            } else {
                self.unreadable.insert(id);
                let _ = done.send(Commit::Failed(Reply::Action, anyhow::anyhow!(STORAGE)));
            }
        }
        Ok(())
    }

    fn apply(&mut self, group: PrivateGroup, request: Request) -> Result<Outcome> {
        let id = group.id();
        ensure!(!self.unreadable.contains(&id), STORAGE);
        ensure!(
            self.logs.contains_key(&id)
                || self.logs.len() + self.unreadable.len() < MAX_PRIVATE_GROUPS,
            "Grupo privado indisponível."
        );
        let mut log = self
            .logs
            .get(&id)
            .cloned()
            .unwrap_or_else(|| Arc::new(GroupLog::new(group)));
        let book = Arc::make_mut(&mut log);
        let (result, from) = match request {
            Request::Local(note, profile) => (publish(book, &self.key, note, &profile)?, None),
            Request::Receive(who, frame) => (book.receive(&self.key, who, frame)?, Some(who)),
        };
        if result.changed {
            self.persist(id, log.clone())?;
        }
        Ok((log, result, from))
    }

    fn persist(&mut self, id: GroupId, log: Arc<GroupLog>) -> Result<()> {
        if let Some(store) = &self.store {
            let bytes = Zeroizing::new(log.save()?);
            store
                .write(self.server, self.key.public(), id, &bytes)
                .map_err(|_| anyhow::anyhow!(STORAGE))?;
        }
        self.logs.insert(id, log);
        Ok(())
    }

    // Run erasure in the same ordered queue as restore, delivery and receipts.
    // Clearing all also covers blocked groups absent from the visible inbox.
    fn forget(
        &mut self,
        group: Option<GroupId>,
        message: Option<u64>,
        removed: &mut Vec<GroupId>,
    ) -> Result<Option<Arc<GroupLog>>> {
        if let Some(id) = message {
            let group = group.context(INVALID)?;
            ensure!(!self.unreadable.contains(&group), STORAGE);
            let Some(mut log) = self.logs.get(&group).cloned() else {
                return Ok(None);
            };
            Arc::make_mut(&mut log).forget(Some(id));
            self.persist(group, log.clone())?;
            return Ok(Some(log));
        }
        let mut ids = match group {
            Some(id) => vec![id],
            None => self
                .logs
                .keys()
                .chain(self.unreadable.iter())
                .copied()
                .collect(),
        };
        ids.sort_unstable();
        for id in ids {
            if let Some(store) = &self.store {
                store
                    .erase(self.server, self.key.public(), id)
                    .map_err(|_| anyhow::anyhow!(STORAGE))?;
            }
            self.logs.remove(&id);
            self.unreadable.remove(&id);
            removed.push(id);
        }
        Ok(None)
    }
}

fn publish(
    log: &mut GroupLog,
    key: &SecretKey,
    note: Whisper,
    profile: &room_model::Profile,
) -> Result<Applied> {
    let id = match &note {
        Whisper::Say { id, .. }
        | Whisper::Remove { id }
        | Whisper::Edit { id, .. }
        | Whisper::React { id, .. } => *id,
        Whisper::Typing => bail!(INVALID),
    };
    let group = log.group();
    let me = short_id(group.server(), key.public());
    let old: VecDeque<_> = log.message(id).into_iter().collect();
    let update = direct::validate(&note, me, profile, &old, true)?;
    let (time, body) = match update {
        DirectUpdate::Changed(m) if matches!(note, Whisper::React { .. }) => {
            let owner = *group
                .members()
                .iter()
                .find(|&&k| short_id(group.server(), k) == m.author)
                .context(INVALID)?;
            let icons = m
                .reactions
                .iter()
                .filter(|r| r.users.contains(&me))
                .map(|r| r.icon)
                .collect();
            (m.time, Body::Reactions { owner, icons })
        }
        DirectUpdate::Changed(m) | DirectUpdate::Message(m) => (
            m.time,
            Body::Message {
                profile: m.profile,
                text: m.text,
            },
        ),
        DirectUpdate::Removed(_) => (old.front().context(INVALID)?.time, Body::Remove),
        DirectUpdate::Typing => bail!(INVALID),
    };
    log.publish(key, id, time, body)
}
