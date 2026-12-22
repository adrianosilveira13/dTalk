use super::{
    worker::{Delivery, Item, Link, Task, Worker},
    *,
};
use crate::{
    access::Permit,
    identity::{decode, encode, random_id},
    wire::Op,
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::VecDeque,
    io::{Read, Seek, SeekFrom, Write},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const MAX_INCOMING: usize = 16;
const MAX_UPLOADING: usize = 8;
const TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Default)]
pub(super) struct Rate {
    samples: VecDeque<(Instant, u64)>,
}
impl Rate {
    fn record(&mut self, start: Instant, size: usize) {
        if self.samples.is_empty() {
            self.samples.push_back((start, 0));
        }
        self.samples.push_back((Instant::now(), size as u64));
        while self.samples.len() > 2 && self.samples[1].0.elapsed() > Duration::from_secs(3) {
            self.samples.pop_front();
        }
    }
    pub fn speed(&self) -> u64 {
        let Some((start, _)) = self.samples.front() else {
            return 0;
        };
        let total = self.samples.iter().skip(1).map(|(_, n)| *n).sum::<u64>();
        (total as f64 / start.elapsed().as_secs_f64().max(0.05)) as u64
    }
}

pub(super) struct Inflight {
    pub from: PublicKey,
    pub pipe: u64,
    pub id: Id,
    piece: u64,
    back: bool,
    data: Vec<u8>,
    proof: Vec<u8>,
    start: Instant,
    last: Instant,
}
pub(super) struct Upload {
    pub id: Id,
    pub request: u64,
    piece: u64,
    offset: usize,
    data: Option<Vec<u8>>,
    proof: Option<String>,
}

fn message(
    link: &mut Link,
    author: Permit,
    frame: Frame,
    valid: Arc<AtomicBool>,
) -> Result<Delivery> {
    let bytes = Op::Hub { frame }.pack()?;
    Ok(Delivery::new(link, author, bytes, valid))
}

impl Worker {
    fn priority(&mut self, peer: PublicKey, frame: Frame) {
        if let Some(link) = self.links.get_mut(&peer) {
            link.queue(
                self.access.me.clone(),
                frame,
                Arc::new(AtomicBool::new(true)),
            );
        }
    }

    pub fn cancel_requests(&mut self, id: Id) {
        let stop: Vec<_> = self
            .incoming
            .iter()
            .filter(|(_, d)| d.id == id)
            .map(|(&n, d)| (n, d.from))
            .collect();
        for (request, key) in stop {
            self.incoming.remove(&request);
            self.priority(key, Frame::Cancel { request });
        }
    }
    pub fn reject(&mut self, from: PublicKey, request: u64) {
        if self.incoming.get(&request).is_some_and(|d| d.from == from) {
            let d = self.incoming.remove(&request).unwrap();
            self.links
                .get_mut(&from)
                .unwrap()
                .slow
                .insert(d.id, Instant::now());
        }
    }

    pub fn request_piece(&mut self, from: PublicKey, id: Id, request: u64, piece: u64) {
        let link = self.links.get_mut(&from).unwrap();
        if link.uploads.len() < MAX_UPLOADING
            && !link.uploads.iter().any(|u| u.request == request)
            && self.items.get(&id.slot()).is_some_and(|item| {
                item.id == id
                    && self.access.active(item)
                    && item.permits(link)
                    && link.permit.overlaps(&item.author)
                    && item
                        .status()
                        .is_some_and(|s| s.has(piece, item.info.as_ref().unwrap().size))
            })
        {
            link.uploads.push_back(Upload {
                id,
                request,
                piece,
                offset: 0,
                data: None,
                proof: None,
            });
        } else {
            self.priority(from, Frame::Reject { request });
        }
    }

    fn fail(&mut self, id: Id, message: &str) {
        self.invalidate(id);
        let item = self.items.get_mut(&id.slot()).unwrap();
        item.error = Some(message.into());
        if let Some(l) = &mut item.local {
            if l.part.is_some() {
                l.paused = true;
            } else {
                l.seed = false;
            }
        }
        self.announce(id);
        self.dirty = true;
    }

    pub fn data(
        &mut self,
        from: PublicKey,
        request: u64,
        offset: u32,
        proof: Option<String>,
        data: String,
    ) {
        let Some(d) = self.incoming.get_mut(&request).filter(|d| d.from == from) else {
            return;
        };
        let Some(item) = self
            .items
            .get(&d.id.slot())
            .filter(|it| it.id == d.id && self.access.active(it))
        else {
            return;
        };
        let Some(meta) = &item.info else { return };
        let size = meta.size;
        let need = length(size, d.piece);
        let valid = (|| -> Result<()> {
            ensure!(
                d.data.len() == offset as usize && d.data.len() <= need,
                INVALID
            );
            if let Some(witness) = proof {
                d.proof = decode(&witness)?;
            }
            let block = decode(&data)?;
            ensure!(block.len() == BLOCK.min(need - d.data.len()), INVALID);
            d.data.extend(block);
            d.last = Instant::now();
            if d.data.len() == need {
                tree::check(item.root, size, d.piece, &d.data, &d.proof, None)?;
            }
            Ok(())
        })();
        if valid.is_err() {
            self.reject(from, request);
            self.priority(from, Frame::Cancel { request });
            return;
        }
        if d.data.len() != need {
            return;
        }
        let d = self.incoming.remove(&request).unwrap();
        let id = d.id;
        let result = (|| -> Result<()> {
            let item = self.items.get_mut(&id.slot()).context(UNKNOWN)?;
            let local = item.local.as_mut().context(UNKNOWN)?;
            let part = local.part.as_ref().context(UNKNOWN)?;
            ensure!(
                !local.paused
                    && !local.ranges.finished(size)
                    && d.piece
                        == if d.back {
                            pieces(size) - 1 - local.ranges.back
                        } else {
                            local.ranges.front
                        },
                INVALID
            );
            let mut index = disk::open(&local.index(&self.dir), true)?;
            tree::check(
                item.root,
                size,
                d.piece,
                &d.data,
                &d.proof,
                Some(&mut index),
            )?;
            let mut file = part.file(true)?;
            file.seek(SeekFrom::Start(d.piece * PIECE))?;
            file.write_all(&d.data)?;
            if d.back {
                local.ranges.back += 1;
            } else {
                local.ranges.front += 1;
            }
            item.rate.record(d.start, need);
            self.changed = true;
            self.dirty = true;
            if local.ranges.finished(size) {
                index.sync_all()?;
                file.sync_all()?;
                item.last_have = None;
                self.announce(id);
            } else if item
                .last_have
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(200))
            {
                item.last_have = Some(Instant::now());
                self.announce(id);
            }
            Ok(())
        })();
        if let Err(e) = result {
            let message = match e.downcast_ref::<std::io::Error>().map(|e| e.kind()) {
                Some(std::io::ErrorKind::StorageFull) => NO_SPACE,
                _ => "Não foi possível gravar o download. Confira a pasta e retome.",
            };
            self.fail(id, message);
        }
    }

    /// A connection may supply either end of the missing interval. Prefer
    /// already-verified parts at other downloaders, retaining full seeds
    /// for gaps. Reserve distinct pieces across the two live requests.
    pub fn schedule(&mut self) {
        let timed_out: Vec<_> = self
            .incoming
            .iter()
            .filter(|(_, d)| d.last.elapsed() >= TIMEOUT)
            .map(|(&r, d)| (r, d.from))
            .collect();
        for (request, from) in timed_out {
            self.reject(from, request);
            self.priority(from, Frame::Cancel { request });
        }
        let mut active: Vec<_> = self
            .items
            .values()
            .filter(|i| {
                i.local.as_ref().is_some_and(|l| l.part.is_some())
                    && i.progress().is_some()
                    && self.access.active(i)
            })
            .map(|i| i.id)
            .collect();
        if active.is_empty() {
            return;
        }
        let count = active.len();
        self.cursor = (self.cursor + 1) % count;
        active.rotate_left(self.cursor);
        // Give the flagged file first use of the next available provider.
        // A missing source never holds up unrelated files.
        active.sort_by_key(|id| !self.items[&id.slot()].local.as_ref().unwrap().priority);
        let mut preferred = std::collections::BTreeSet::new();
        for id in active {
            let item = self.items.get(&id.slot()).unwrap();
            let parts = item.progress().unwrap();
            let size = item.info.as_ref().unwrap().size;
            let mut got = false;
            let parity = self.access.me.device.as_bytes()[0] & 1 != 0;
            for back in [parity, !parity] {
                let piece = if back {
                    pieces(size) - 1 - parts.back
                } else {
                    parts.front
                };
                if self
                    .incoming
                    .values()
                    .any(|d| d.id == id && d.piece == piece)
                {
                    got = true;
                    continue;
                }
                let provider = self
                    .links
                    .iter()
                    .filter(|(k, l)| {
                        l.available.get(&id).is_some_and(|p| p.has(piece, size))
                            && item.permits(l)
                            && l.permit.overlaps(&item.author)
                            && l.slow
                                .get(&id)
                                .is_none_or(|at| at.elapsed() > Duration::from_secs(2))
                            && self.incoming.values().filter(|d| d.from == **k).count()
                                < MAX_UPLOADING
                    })
                    .min_by_key(|(k, l)| {
                        (
                            l.available[&id].seed,
                            self.incoming.values().filter(|d| d.from == **k).count(),
                            l.last_get,
                        )
                    })
                    .map(|(k, _)| *k);
                let Some(from) = provider else {
                    // A busy peer is not the same as a missing source.
                    got |= self
                        .links
                        .values()
                        .any(|l| l.available.get(&id).is_some_and(|p| p.has(piece, size)));
                    continue;
                };
                got = true;
                if self.incoming.len() >= MAX_INCOMING || preferred.contains(&id.publication()) {
                    continue;
                }
                let link = self.links.get_mut(&from).unwrap();
                let request = random_id();
                if self.incoming.contains_key(&request)
                    || !link.queue(
                        item.author.clone(),
                        Frame::Get { id, request, piece },
                        item.valid.clone(),
                    )
                {
                    continue;
                }
                self.serial = self.serial.wrapping_add(1);
                link.last_get = self.serial;
                let now = Instant::now();
                self.incoming.insert(
                    request,
                    Inflight {
                        from,
                        pipe: link.pipe,
                        id,
                        piece,
                        back,
                        data: Vec::new(),
                        proof: Vec::new(),
                        start: now,
                        last: now,
                    },
                );
            }
            if item.local.as_ref().unwrap().priority && self.incoming.values().any(|d| d.id == id) {
                preferred.insert(id.publication());
            }
            let item = self.items.get_mut(&id.slot()).unwrap();
            if item.waiting == got {
                item.waiting = !got;
                item.resumed = got;
                item.rate = Rate::default();
                self.changed = true;
            }
            if item
                .last_have
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(250))
            {
                item.last_have = None;
                self.announce(id);
            }
        }
    }

    fn next(&mut self, from: PublicKey) -> Result<Option<Delivery>> {
        let link = self.links.get_mut(&from).unwrap();
        if Arc::strong_count(&link.credit) >= 4 {
            return Ok(None);
        }
        while let Some((author, frame, valid)) = link.priority.pop_front() {
            if valid.load(Ordering::Acquire)
                && self.access.allowed(&author)
                && author.overlaps(&link.permit)
            {
                return message(link, author, frame, valid).map(Some);
            }
        }
        if link.pending()
            && link
                .last_ad
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(12))
        {
            if let Some((id, start)) = link.stream.take()
                && link.packages
                && let Some(item) = self.items.get(&id.slot()).filter(|i| i.id == id)
                && self.access.active(item)
                && item.permits(link)
                && item.author.overlaps(&link.permit)
                && let Some(manifest) = &item.manifest
                && start < manifest.raw.len()
            {
                let end = (start + package::PAGE).min(manifest.raw.len());
                let frame = Frame::Index {
                    id,
                    page: (start / package::PAGE) as u16,
                    data: encode(&manifest.raw[start..end]),
                };
                if end < manifest.raw.len() {
                    link.stream = Some((id, end));
                }
                link.last_ad = Some(Instant::now());
                return message(link, item.author.clone(), frame, item.valid.clone()).map(Some);
            }
            while let Some(slot) = link.next_slot() {
                let Some(item) = self.items.get(&slot) else {
                    continue;
                };
                let id = item.id;
                if !item.permits(link) {
                    continue;
                }
                let allowed = self.access.active(item) && item.author.overlaps(&link.permit);
                if !link.packages && (id.file != 0 || item.manifest.is_some()) {
                    if allowed
                        && let Some(update) = item
                            .manifest
                            .as_ref()
                            .and_then(|m| m.header.retired.as_ref())
                        && link.known.insert(slot, id.revision) != Some(id.revision)
                    {
                        link.last_ad = Some(Instant::now());
                        let frame = Frame::Announce {
                            permit: item.record.permit.clone(),
                            update: update.clone(),
                        };
                        return message(link, item.author.clone(), frame, item.valid.clone())
                            .map(Some);
                    }
                    continue;
                }
                if id.file != 0 {
                    let parent = &self.items[&id.publication().slot()];
                    let count = parent.manifest.as_ref().unwrap().header.count;
                    let end = (id.file + package::COVERAGE as u16 - 1).min(count);
                    let parts = (id.file..=end)
                        .map(|file| {
                            let slot = Id { file, ..id }.slot();
                            if allowed {
                                self.items[&slot].status()
                            } else {
                                None
                            }
                        })
                        .collect();
                    let frame = Frame::Coverage { id, parts };
                    let author = if allowed {
                        item.author.clone()
                    } else {
                        self.access.me.clone()
                    };
                    link.last_ad = Some(Instant::now());
                    return message(link, author, frame, parent.valid.clone()).map(Some);
                }
                if !allowed {
                    // A locally blocked author can have other connected
                    // seeders. Revoke our previous offer on those links.
                    if link.known.remove(&slot) == Some(id.revision) {
                        if let Some(manifest) = &item.manifest {
                            link.mark_coverage(id, manifest.header.count);
                        } else if item.info.is_some() {
                            link.last_ad = Some(Instant::now());
                            return message(
                                link,
                                self.access.me.clone(),
                                Frame::Have { id, parts: None },
                                Arc::new(AtomicBool::new(true)),
                            )
                            .map(Some);
                        }
                    }
                    continue;
                }
                let frame = if let Some(manifest) = &item.manifest {
                    link.mark_coverage(id, manifest.header.count);
                    if link.known.insert(slot, id.revision) == Some(id.revision) {
                        continue;
                    }
                    if link.indexed.get(&slot) != Some(&id.revision) {
                        link.stream = Some((id, 0));
                    }
                    Frame::Package {
                        permit: item.record.permit.clone(),
                        update: item.record.update.clone(),
                    }
                } else if link.known.get(&slot) != Some(&id.revision) {
                    link.known.insert(slot, id.revision);
                    if item.info.is_some() {
                        link.follow_with_status(slot);
                    }
                    Frame::Announce {
                        permit: item.record.permit.clone(),
                        update: item.record.update.clone(),
                    }
                } else if item.info.is_some() {
                    Frame::Have {
                        id,
                        parts: item.status(),
                    }
                } else {
                    continue;
                };
                link.last_ad = Some(Instant::now());
                return message(link, item.author.clone(), frame, item.valid.clone()).map(Some);
            }
        }
        if Instant::now() < link.next_block {
            return Ok(None);
        }
        let Some(mut u) = link.uploads.pop_front() else {
            return Ok(None);
        };
        let Some(item) = self.items.get_mut(&u.id.slot()).filter(|it| {
            it.id == u.id
                && self.access.active(it)
                && it.permits(link)
                && link.permit.overlaps(&it.author)
                && it
                    .status()
                    .is_some_and(|p| p.has(u.piece, it.info.as_ref().unwrap().size))
        }) else {
            return Ok(None);
        };
        if u.data.is_none()
            && let Err(e) = u.load(item, &self.dir)
        {
            self.priority(from, Frame::Reject { request: u.request });
            self.fail(
                u.id,
                if e.downcast_ref::<std::io::Error>().is_some() {
                    MISSING
                } else {
                    INVALID
                },
            );
            return Ok(None);
        }
        let data = u.data.as_ref().unwrap();
        let end = (u.offset + BLOCK).min(data.len());
        let frame = Frame::Data {
            request: u.request,
            offset: u.offset as u32,
            proof: u.proof.take(),
            data: encode(&data[u.offset..end]),
        };
        // Allow a short burst after waiting for disk or pipe capacity,
        // then pace the combined uploads for this connection.
        let burst = Duration::from_millis(20);
        let now = Instant::now();
        let cost = Duration::from_secs_f64((end - u.offset) as f64 / self.upload_rate as f64);
        link.next_block = link.next_block.max(now.checked_sub(burst).unwrap_or(now)) + cost;
        item.sent = item.sent.saturating_add((end - u.offset) as u64);
        self.changed = true;
        u.offset = end;
        if end < data.len() {
            link.uploads.push_front(u);
        }
        message(link, item.author.clone(), frame, item.valid.clone()).map(Some)
    }
    pub fn flush(&mut self) -> bool {
        let mut sent = false;
        for key in self.links.keys().copied().collect::<Vec<_>>() {
            if self.out.is_full() {
                break;
            }
            if let Ok(Some(packet)) = self.next(key)
                && self.out.try_send(packet).is_ok()
            {
                sent = true;
            }
        }
        sent
    }

    pub fn check_finished(&mut self) {
        let mut checking = self.items.values().filter(|i| i.task.is_some()).count();
        let pending: Vec<_> = self
            .items
            .values()
            .filter(|i| {
                i.local.as_ref().is_some_and(|l| {
                    !l.paused
                        && l.part.is_some()
                        && l.ranges.finished(i.info.as_ref().unwrap().size)
                }) && self.access.active(i)
            })
            .map(|i| i.id)
            .collect();
        for id in pending {
            let item = self.items.get_mut(&id.slot()).unwrap();
            let local = item.local.as_mut().unwrap();
            let Some(part) = &mut local.part else {
                continue;
            };
            if let Some(task) = &item.task {
                if !task.join.is_finished() {
                    continue;
                }
                let task = item.task.take().unwrap();
                checking -= 1;
                if task.result().is_err() {
                    self.fail(id, INVALID);
                    continue;
                }
                match part.finish() {
                    Ok(file) => {
                        local.source = Some(file);
                        local.part = None;
                        local.priority = false;
                        item.error = None;
                        self.dirty = true;
                        // Package completion uses the periodic checkpoint. A
                        // rename before shutdown is recovered by file identity.
                        if id.file == 0 && self.save().is_err() {
                            self.error = Some(STORE_ERROR.into());
                        }
                        self.announce(id);
                    }
                    Err(e) => self.fail(id, &e.to_string()),
                }
            } else if checking < 2 {
                let root = item.root;
                let size = item.info.as_ref().unwrap().size;
                let part = part.clone();
                match Task::spawn(move |_, stop| {
                    tree::verify(part.file(false)?, size, root, stop)?;
                    Ok(root)
                }) {
                    Ok(task) => {
                        item.task = Some(task);
                        checking += 1;
                        self.changed = true;
                    }
                    Err(_) => self.fail(id, BUSY),
                }
            }
        }
    }
}

impl Upload {
    fn load(&mut self, item: &Item, dir: &std::path::Path) -> Result<()> {
        let local = item.local.as_ref().context(MISSING)?;
        let size = item.info.as_ref().unwrap().size;
        let mut file = match &local.source {
            Some(s) => s.read()?,
            None => local.part.as_ref().context(MISSING)?.file(false)?,
        };
        file.seek(SeekFrom::Start(self.piece * PIECE))?;
        let mut data = vec![0; length(size, self.piece)];
        file.read_exact(&mut data)?;
        let proof = tree::proof(&mut disk::open(&local.index(dir), false)?, size, self.piece)?;
        // No changed bytes are ever sent, even if a file was replaced with
        // the same length and last modification time.
        tree::check(item.root, size, self.piece, &data, &proof, None)?;
        self.data = Some(data);
        self.proof = Some(encode(proof));
        Ok(())
    }
}
