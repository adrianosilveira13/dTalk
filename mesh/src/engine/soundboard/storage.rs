//! Keep encrypted object IO, digest verification and packet validation off
//! the transport thread. Both command and result buffers are bounded.
use super::*;
use crossbeam_channel::{Receiver, Sender, bounded};
use std::thread::{Builder, JoinHandle};

type Inventory = Option<Vec<Hash>>;

pub(super) enum Work {
    Pin(Labels, Clip, Reply),
    Load(Id, [u8; 32], u64, Option<PublicKey>),
    Cache(Id, Clip, bool, Option<Reply>),
    Local(Hash, u32, Reply),
    Verify(Vec<Hash>),
    Retain(Arc<Library>, PublicKey),
}
pub(super) enum Done {
    Pinned(Labels, Clip, Reply, Result<()>),
    Loaded(Id, u64, Option<PublicKey>, Option<Clip>),
    Cached(Id, Hash, bool, Inventory, Option<Reply>),
    Inventory(Inventory),
    Verified(Vec<Hash>, Vec<Hash>),
    Missing(Hash),
    Error,
}

pub(super) struct Disk {
    send: Option<Sender<Work>>,
    done: Receiver<Done>,
    thread: Option<JoinHandle<()>>,
}

impl Disk {
    pub fn new(
        server: PublicKey,
        mut store: Option<Box<dyn crate::soundboard::Store>>,
    ) -> Result<Self> {
        let (send, tasks) = bounded(12);
        let (results, done) = bounded(16);
        let thread = Builder::new().name("peer-sounds".into()).spawn(move || {
            // Ephemeral clients also participate, with a hard ceiling on
            // disposable storage. Their own originals stay pinned.
            let mut ram = HashMap::<Hash, Clip>::new();
            let mut pinned = HashSet::new();
            let mut order = std::collections::VecDeque::new();
            for work in tasks {
                let result = match work {
                    Work::Pin(labels, clip, reply) => {
                        let saved = if let Some(s) = &mut store {
                            s.store(server, &clip, true)
                        } else {
                            pinned.insert(clip.sha256());
                            order.retain(|k| k != &clip.sha256());
                            ram.insert(clip.sha256(), clip.clone());
                            Ok(())
                        };
                        Done::Pinned(labels, clip, reply, saved)
                    }
                    Work::Cache(id, clip, original, reply) => {
                        let hash = clip.sha256();
                        if let Some(s) = &mut store {
                            let ok = s.store(server, &clip, original).is_ok();
                            let inventory = s.inventory(server).ok().flatten();
                            let saved = ok && inventory.as_ref().is_none_or(|h| h.contains(&hash));
                            Done::Cached(id, hash, saved, inventory, reply)
                        } else {
                            if original {
                                pinned.insert(hash);
                                order.retain(|k| k != &hash);
                                ram.insert(hash, clip);
                            } else if !pinned.contains(&hash) {
                                order.retain(|k| k != &hash);
                                order.push_back(hash);
                                ram.insert(hash, clip);
                            }
                            let mut used: usize = order.iter().map(|k| ram[k].bytes().len()).sum();
                            while used > 32 * 1024 * 1024 {
                                let Some(old) = order.pop_front() else { break };
                                if let Some(old) = ram.remove(&old) {
                                    used -= old.bytes().len();
                                }
                            }
                            Done::Cached(
                                id,
                                hash,
                                ram.contains_key(&hash),
                                Some(ram.keys().copied().collect()),
                                reply,
                            )
                        }
                    }
                    Work::Verify(hashes) => {
                        let ready = if let Some(s) = &mut store {
                            s.verify(server, &hashes).unwrap_or_default()
                        } else {
                            hashes
                                .iter()
                                .copied()
                                .filter(|h| ram.contains_key(h))
                                .collect()
                        };
                        Done::Verified(hashes, ready)
                    }
                    Work::Local(hash, frames, reply) => {
                        let clip = if let Some(s) = &mut store {
                            s.load(server, hash).ok().flatten()
                        } else {
                            ram.get(&hash).cloned()
                        }
                        .filter(|clip| clip.frames() == frames && clip.sha256() == hash);
                        let absent = clip.is_none();
                        let _ = reply.try_send(Ok(clip));
                        if !absent {
                            continue;
                        }
                        Done::Missing(hash)
                    }
                    Work::Load(id, hash, request, to) => {
                        let clip = if let Some(s) = &mut store {
                            s.load(server, hash).ok().flatten()
                        } else {
                            ram.get(&hash).cloned()
                        };
                        Done::Loaded(id, request, to, clip.filter(|c| c.sha256() == hash))
                    }
                    Work::Retain(library, me) => {
                        let own: Vec<_> = library
                            .sounds
                            .iter()
                            .filter(|t| t.id.author == me)
                            .map(|t| t.hash)
                            .collect();
                        if let Some(s) = &mut store {
                            let all: Vec<_> = library.sounds.iter().map(|t| t.hash).collect();
                            match s
                                .retain(server, &own, &all)
                                .and_then(|_| s.inventory(server))
                            {
                                Ok(hashes) => Done::Inventory(hashes),
                                Err(_) => Done::Error,
                            }
                        } else {
                            pinned.retain(|k| own.contains(k));
                            let all: HashSet<_> = library.sounds.iter().map(|s| s.hash).collect();
                            order.retain(|k| all.contains(k));
                            ram.retain(|k, _| pinned.contains(k) || order.contains(k));
                            Done::Inventory(Some(ram.keys().copied().collect()))
                        }
                    }
                };
                if results.send(result).is_err() {
                    break;
                }
            }
        })?;
        Ok(Self {
            send: Some(send),
            done,
            thread: Some(thread),
        })
    }
    pub fn push(&self, job: Work) -> Result<()> {
        ensure!(
            self.send.as_ref().unwrap().try_send(job).is_ok(),
            "Aguarde a biblioteca de sons e tente novamente."
        );
        Ok(())
    }
    pub fn next(&self) -> Option<Done> {
        self.done.try_recv().ok()
    }
}
impl Drop for Disk {
    fn drop(&mut self) {
        self.send.take();
        // Drain outstanding results so the writer cannot block on shutdown.
        for _ in &self.done {}
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
