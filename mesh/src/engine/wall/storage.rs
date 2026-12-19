//! Validate compressed files and commit the private index off the media loop.
//! A single writer owns the storage handle. At most one change is in flight.
use super::*;
use crate::wall::Store;
use crossbeam_channel::{Receiver, Sender, bounded};
use std::thread::{Builder, JoinHandle};

pub(super) struct Work {
    pub next: Gallery,
    pub received: Option<(Artwork, Vec<u8>)>,
}

enum Task {
    Open,
    Commit(Box<Work>),
}

pub(super) struct Disk {
    work: Option<Sender<Task>>,
    // None rejects only the source of a malformed transfer. Storage errors
    // apply to every source and require a separate retry policy.
    pub result: Receiver<Result<Option<Gallery>>>,
    thread: Option<JoinHandle<()>>,
}

impl Disk {
    pub fn new(
        server: PublicKey,
        me: PublicKey,
        mut store: Option<Box<dyn Store>>,
    ) -> Result<Self> {
        let (work, receiver) = bounded::<Task>(1);
        work.try_send(Task::Open)
            .expect("empty gallery worker queue");
        let (send, result) = bounded(1);
        let thread = Builder::new().name("manga-gallery".into()).spawn(move || {
            for task in receiver {
                let update = (|| {
                    let Task::Commit(work) = task else {
                        return match &mut store {
                            Some(storage) => storage
                                .load(server)
                                .and_then(|data| Gallery::restore(server, me, data)),
                            None => Ok(Gallery::empty(server)),
                        }
                        .map(Some);
                    };
                    let Work { mut next, received } = *work;
                    if let Some((expected, data)) = received {
                        let Ok(picture) = Picture::from_jpeg(data.into()) else {
                            return Ok(None);
                        };
                        if picture.description() != &expected {
                            return Ok(None);
                        }
                        next.insert(picture)?;
                    }
                    if let Some(s) = &mut store {
                        s.save(server, &next.snapshot(me)?)?;
                    }
                    Ok(Some(next))
                })();
                if send.send(update).is_err() {
                    break;
                }
            }
        })?;
        Ok(Self {
            work: Some(work),
            result,
            thread: Some(thread),
        })
    }

    pub fn reopen(&self) -> bool {
        self.work.as_ref().unwrap().try_send(Task::Open).is_ok()
    }

    pub fn save(&self, work: Work) -> Result<()> {
        ensure!(
            self.work
                .as_ref()
                .unwrap()
                .try_send(Task::Commit(Box::new(work)))
                .is_ok(),
            "Não foi possível gravar os fundos."
        );
        Ok(())
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        self.work.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wall::Snapshot;

    struct Locked(bool);
    impl Store for Locked {
        fn load(&mut self, _: PublicKey) -> Result<Snapshot> {
            ensure!(!std::mem::take(&mut self.0), "vault temporarily locked");
            Ok(Snapshot::default())
        }
        fn save(&mut self, _: PublicKey, _: &Snapshot) -> Result<()> {
            anyhow::bail!("must not save invalid bytes")
        }
    }

    #[test]
    fn locked_vault_can_reopen_and_bad_transfers_do_not_commit() -> Result<()> {
        let server = iroh::SecretKey::generate().public();
        let me = iroh::SecretKey::generate().public();
        let worker = Disk::new(server, me, Some(Box::new(Locked(true))))?;
        let timeout = Duration::from_secs(2);
        assert!(worker.result.recv_timeout(timeout)?.is_err());
        assert!(worker.reopen());
        let next = worker.result.recv_timeout(timeout)??.unwrap();
        worker.save(Work {
            next,
            received: Some((
                Artwork {
                    hash: encode([5u8; 32]),
                    size: 2,
                },
                vec![1, 2],
            )),
        })?;
        assert!(worker.result.recv_timeout(timeout)??.is_none());
        Ok(())
    }
}
