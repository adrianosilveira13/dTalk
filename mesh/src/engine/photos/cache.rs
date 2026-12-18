//! File IO cannot delay the packet loop. Coalesce reads and bound both
//! queues. A cache failure falls back to a direct request or memory only.
use crate::{Photo, PhotoCache, PublicKey, access::MAX_DEVICES};
use crossbeam_channel::{Receiver, Sender, bounded};
use std::{
    collections::HashSet,
    thread::{Builder, JoinHandle},
};

type Hash = [u8; 32];
enum Work {
    Read(Hash),
    Write(Photo),
}

pub(super) struct Cache {
    tx: Option<Sender<Work>>,
    rx: Receiver<(Hash, Option<Photo>)>,
    worker: Option<JoinHandle<()>>,
    reading: HashSet<Hash>,
}

impl Cache {
    pub fn new(mut disk: Box<dyn PhotoCache>, server: PublicKey) -> Option<Self> {
        let (tx, tasks) = bounded(MAX_DEVICES);
        let (results, rx) = bounded(MAX_DEVICES);
        let worker = Builder::new()
            .name("peer-photos".into())
            .spawn(move || {
                for task in tasks {
                    match task {
                        Work::Read(hash) => {
                            let hit = disk
                                .load(server, hash)
                                .ok()
                                .flatten()
                                .filter(|p| p.sha256() == hash);
                            // At most one outstanding result per key in reading.
                            let _ = results.try_send((hash, hit));
                        }
                        Work::Write(photo) => {
                            let _ = disk.store(server, &photo);
                        }
                    }
                }
            })
            .ok()?;
        Some(Self {
            tx: Some(tx),
            rx,
            worker: Some(worker),
            reading: HashSet::new(),
        })
    }

    pub fn read(&mut self, key: Hash) {
        if self.reading.len() < MAX_DEVICES
            && !self.reading.contains(&key)
            && self.tx.as_ref().unwrap().try_send(Work::Read(key)).is_ok()
        {
            self.reading.insert(key);
        }
    }

    pub fn busy(&self, key: &Hash) -> bool {
        self.reading.contains(key) && !self.worker.as_ref().unwrap().is_finished()
    }

    pub fn store(&self, photo: Photo) {
        let _ = self.tx.as_ref().unwrap().try_send(Work::Write(photo));
    }

    pub fn next(&mut self) -> Option<(Hash, Option<Photo>)> {
        let (key, image) = self.rx.try_recv().ok()?;
        self.reading.remove(&key);
        Some((key, image))
    }
}

impl Drop for Cache {
    fn drop(&mut self) {
        // Finish file writes before the membership lock is released.
        self.tx.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
