//! Keep encrypted object IO, digest verification and packet validation off
//! the transport thread. Both command and result buffers are bounded.
use super::*;
use crossbeam_channel::{Receiver, Sender, bounded};
use std::thread::{Builder, JoinHandle};

pub(super) enum Work {
    Pin(Labels, Clip, Reply),
    Load(Id, [u8; 32], u64, Option<PublicKey>),
    Cache(Clip),
    Retain(Arc<Library>, PublicKey),
}
pub(super) enum Done {
    Pinned(Labels, Clip, Reply, Result<()>),
    Loaded(Id, u64, Option<PublicKey>, Option<Clip>),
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
            // Ephemeral SDK sessions only keep their own recordings.
            let mut ram = HashMap::new();
            for work in tasks {
                let result = match work {
                    Work::Pin(labels, clip, reply) => {
                        let saved = if let Some(s) = &mut store {
                            s.store(server, &clip, true)
                        } else {
                            ram.insert(clip.sha256(), clip.clone());
                            Ok(())
                        };
                        Done::Pinned(labels, clip, reply, saved)
                    }
                    Work::Cache(clip) => {
                        if let Some(s) = &mut store {
                            let _ = s.store(server, &clip, false);
                        }
                        continue;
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
                            if s.retain(server, &own, &all).is_ok() {
                                continue;
                            }
                            Done::Error
                        } else {
                            ram.retain(|k, _| own.contains(k));
                            continue;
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
