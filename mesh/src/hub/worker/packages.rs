//! A slot holds either one v1 file, a withdrawal, or one package header
//! followed by its numbered files. The transfer worker only sees files.
use super::*;
use crate::{
    hub::package::{self, Header, Manifest, Member},
    identity::{decode, digest, encode, now, random_id},
};

/// In addition to the per-publisher slot limit, bound expanded paths and
/// signed index bytes for the whole server, including incomplete indexes.
const MAX_MEMBERS: usize = 32_768;
const MAX_CATALOG: usize = 16 * 1024 * 1024;
const MAX_ASSEMBLY: usize = 8 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stored {
    record: Record,
    data: String,
    pub(super) locals: Vec<Option<Local>>,
}

impl Stored {
    fn capture<'a>(parent: &Item, files: impl Iterator<Item = &'a Item>) -> Self {
        let manifest = parent.manifest.as_ref().expect("package header");
        Self {
            record: (*parent.record).clone(),
            data: encode(&manifest.raw),
            locals: files.map(|item| item.local.clone()).collect(),
        }
    }
}

pub(super) struct Assembly {
    record: Record,
    header: Header,
    raw: Vec<u8>,
    started: Instant,
}

pub(super) struct PendingShare {
    pub(super) audience: Audience,
    pub(super) progress: Preparing,
    items: Vec<Item>,
    ack: Receiver<Result<()>>,
}

impl PendingShare {
    pub(super) fn checkpoint(&self) -> Stored {
        Stored::capture(&self.items[0], self.items.iter().skip(1))
    }
}

pub(super) struct PreparingBatch {
    pub(super) audience: Option<Audience>,
    details: Details,
    size: u64,
    entries: Vec<(String, Local)>,
    task: Task<Vec<[u8; 32]>>,
}

impl PreparingBatch {
    pub(super) fn progress(&self) -> Preparing {
        Preparing {
            cancellable: true,
            name: self.details.title.clone(),
            size: self.size,
            read: self.task.read.load(Ordering::Relaxed),
        }
    }
    pub(super) fn cancel(self, dir: &Path) {
        self.task.cancel();
        for (_, local) in self.entries {
            local.cleanup(dir);
        }
    }
}

impl Worker {
    pub(super) fn next_id(&self) -> Result<Id> {
        let author = self.key.public();
        let slot = (0..=u64::from(u8::MAX))
            .find(|slot| {
                self.items.get(&(author, *slot, 0)).is_none_or(|i| {
                    i.info.is_none() && i.manifest.is_none() && i.id.revision < u64::MAX
                })
            })
            .context("Retire uma publicação antiga antes de publicar outro arquivo.")?;
        let revision = self
            .items
            .get(&(author, slot, 0))
            .map_or(1, |i| i.id.revision + 1)
            .max(now());
        Ok(Id {
            author,
            slot,
            revision,
            file: 0,
        })
    }

    fn check_conversation(&self, audience: &Audience) -> Result<()> {
        let me = self.key.public();
        audience.check(self.access.me.server, me)?;
        // Group cards use the private message queue. The membership actor
        // rechecks every offline recipient's signed grant before committing.
        ensure!(
            self.access.audience_active(audience),
            private::PRIVATE_FAILED
        );
        ensure!(
            audience.members().len() > 2
                || audience
                    .members()
                    .iter()
                    .all(|k| *k == me || self.links.get(k).is_some_and(|l| l.packages)),
            private::PRIVATE_OFFLINE
        );
        Ok(())
    }

    pub(super) fn start_batch(
        &mut self,
        audience: Option<Audience>,
        details: Details,
        entries: Vec<Entry>,
    ) -> Result<()> {
        ensure!(
            self.batch.is_none() && self.prepare.is_none() && self.submitting.is_none(),
            "Aguarde a preparação do arquivo anterior."
        );
        ensure!(details.valid(), package::INVALID_TEXT);
        ensure!((1..=MAX_FILES).contains(&entries.len()), package::LIMIT);
        if let Some(a) = &audience {
            if self
                .private_error
                .as_ref()
                .is_some_and(|(failed, _)| failed == a)
            {
                self.private_error = None;
            }
            self.check_conversation(a)?;
        } else {
            self.next_id()?;
        }
        let mut size = 0_u64;
        let mut names = disk::Paths::default();
        let mut selections = Vec::with_capacity(entries.len());
        let mut jobs = Vec::with_capacity(entries.len());
        let mut indices = BTreeSet::new();
        let mut length = 1;
        for entry in entries {
            let source = entry.source;
            ensure!(
                names.insert(&entry.path)
                    && entry.path.rsplit('/').next() == Some(source.name())
                    && !source.path.starts_with(&self.dir),
                INVALID
            );
            size = size.checked_add(source.size).context(INVALID)?;
            length += 1 + serde_json::to_vec(&Member {
                path: entry.path.clone(),
                size: source.size,
                root: encode([0; 32]),
            })?
            .len();
            ensure!(length <= package::MAX_INDEX, package::LIMIT);
            let local = Local {
                index: random_id(),
                source: Some(source.clone()),
                part: None,
                ranges: Parts::default(),
                seed: true,
                paused: false,
                priority: false,
            };
            let index = local.index(&self.dir);
            ensure!(
                !index.try_exists()? && indices.insert(local.index),
                STORE_ERROR
            );
            jobs.push((source, index));
            selections.push((entry.path, local));
        }
        let task = Task::spawn(move |read, stop| {
            let mut roots = Vec::with_capacity(jobs.len());
            for (source, index) in &jobs {
                ensure!(!stop.load(Ordering::Acquire), INVALID);
                let root = tree::build(source.read()?, index, source.size, read, stop)?;
                source.read()?;
                roots.push(root);
            }
            Ok(roots)
        })?;
        self.batch = Some(PreparingBatch {
            audience,
            details,
            size,
            entries: selections,
            task,
        });
        Ok(())
    }

    pub(super) fn finish_batch(&mut self) {
        if !self
            .batch
            .as_ref()
            .is_some_and(|b| b.task.join.is_finished())
        {
            return;
        }
        let PreparingBatch {
            audience,
            size,
            details,
            entries,
            task,
        } = self.batch.take().unwrap();
        let result = (|| -> Result<()> {
            let roots = task.result()?;
            let mut members = Vec::with_capacity(entries.len());
            for ((path, local), root) in entries.iter().zip(roots) {
                let file = local.source.as_ref().context(INVALID)?;
                file.read()?;
                members.push(Member {
                    path: path.clone(),
                    size: file.size,
                    root: encode(root),
                });
            }
            let raw = serde_json::to_vec(&members)?;
            let id = if let Some(audience) = &audience {
                self.check_conversation(audience)?;
                let id = Id {
                    author: self.key.public(),
                    slot: random_id(),
                    revision: 1,
                    file: 0,
                };
                ensure!(
                    id.is_private() && !self.items.contains_key(&id.slot()),
                    BUSY
                );
                id
            } else {
                self.next_id()?
            };
            let header = Header {
                audience: audience.clone(),
                server: self.access.me.server,
                id,
                retired: self.items.get(&id.slot()).map(|i| i.record.update.clone()),
                edit: 1,
                details,
                by: self.access.name.clone(),
                when: now(),
                count: members.len() as u16,
                length: raw.len() as u32,
                digest: encode(digest(&raw)),
            };
            let record = self.sign_header(&header)?;
            let locals = entries
                .iter()
                .map(|(_, local)| Some(local.clone()))
                .collect();
            let items = self.expand(record, raw.into(), locals)?;
            if let Some(audience) = &audience {
                self.check_budget(&items[0])?;
                let text = PrivateFile {
                    slot: id.slot,
                    title: header.details.title.clone(),
                    count: header.count,
                    size,
                }
                .message();
                let (result, ack) = bounded(1);
                let share = Share {
                    audience: audience.clone(),
                    slot: id.slot,
                    text,
                    result,
                };
                self.submitting = Some(PendingShare {
                    audience: audience.clone(),
                    progress: Preparing {
                        cancellable: false,
                        name: header.details.title,
                        size,
                        read: size,
                    },
                    items,
                    ack,
                });
                // Do not send a message if the profile cannot hold the offer.
                let result = self.save().and_then(|_| {
                    self.share
                        .try_send(share)
                        .map_err(|_| anyhow::anyhow!(BUSY))
                });
                if result.is_err() {
                    self.submitting = None;
                    self.dirty = true;
                }
                result
            } else {
                self.replace_publication(items, true)
            }
        })();
        if let Err(err) = result {
            for (_, local) in entries {
                local.cleanup(&self.dir);
            }
            if let Some(audience) = audience {
                self.private_error = Some((audience, err.to_string()));
            } else {
                self.error = Some(err.to_string());
            }
        }
        self.changed = true;
    }

    /// Wait without blocking the hub or voice traffic. The private chat
    /// writer validates membership immediately before sending the message.
    pub(super) fn finish_submission(&mut self, closing: bool) {
        let Some(pending) = self.submitting.as_ref() else {
            return;
        };
        let result = match pending.ack.try_recv() {
            Ok(result) => result,
            Err(crossbeam_channel::TryRecvError::Empty) if !closing => return,
            Err(_) => Err(anyhow::anyhow!(private::PRIVATE_FAILED)),
        };
        let pending = self.submitting.take().unwrap();
        let locals = pending
            .items
            .iter()
            .filter_map(|i| i.local.clone())
            .collect::<Vec<_>>();
        if let Err(error) = result.and_then(|_| self.replace_publication(pending.items, false)) {
            for local in locals {
                local.cleanup(&self.dir);
            }
            self.private_error = Some((pending.audience, error.to_string()));
            self.dirty = true;
        } else if self.save().is_err() {
            // The card is already delivered. Keep serving and retry the
            // checkpoint without sending a second chat message.
            self.private_error = Some((pending.audience, STORE_ERROR.into()));
        }
        self.changed = true;
    }

    fn sign_header(&self, header: &Header) -> Result<Record> {
        Ok(Record {
            permit: self.proof.clone(),
            update: Signed::make(&self.key, package::DOMAIN, header)?,
        })
    }

    fn expand(
        &self,
        record: Record,
        raw: Arc<[u8]>,
        locals: Vec<Option<Local>>,
    ) -> Result<Vec<Item>> {
        let (author, header) = Header::read(&record, self.access.me.server)?;
        let id = header.id;
        let audience = header.audience.clone();
        ensure!(
            audience
                .as_ref()
                .is_none_or(|a| a.contains(self.key.public())),
            INVALID
        );
        let (manifest, members) = Manifest::read(header, raw)?;
        ensure!(locals.len() == members.len(), STORE_ERROR);
        let mut out = Vec::with_capacity(members.len() + 1);
        let record = Arc::new(record);
        let mut parent = Item::make(record.clone(), author.clone(), id, None, [0; 32], None);
        parent.manifest = Some(manifest);
        out.push(parent);
        for (i, (f, local)) in members.into_iter().zip(locals).enumerate() {
            let head = &out[0].manifest.as_ref().unwrap().header;
            let root = bytes(&f.root)?;
            let info = Metadata {
                name: f.path,
                size: f.size,
                root: f.root,
                by: head.by.clone(),
                when: head.when,
            };
            out.push(Item::make(
                record.clone(),
                author.clone(),
                Id {
                    file: (i + 1) as u16,
                    ..id
                },
                Some(info),
                root,
                local,
            ));
        }
        for item in &mut out {
            item.audience = audience.clone();
        }
        Ok(out)
    }

    fn check_budget(&self, parent: &Item) -> Result<()> {
        let staged = self.submitting.as_ref().map(|p| &p.items[0]);
        ensure!(
            self.items.contains_key(&parent.id.slot())
                || self.items.keys().filter(|s| s.2 == 0).count() + usize::from(staged.is_some())
                    < MAX_DEVICES * 256,
            BUSY
        );
        let Some(new) = &parent.manifest else {
            return Ok(());
        };
        let mut n = usize::from(new.header.count);
        let mut total = new.raw.len() + parent.record.update.data.len();
        for old in self
            .items
            .values()
            .chain(staged)
            .filter(|i| i.manifest.is_some() && i.id.slot() != parent.id.slot())
        {
            let index = old.manifest.as_ref().unwrap();
            n += usize::from(index.header.count);
            total += index.raw.len() + old.record.update.data.len();
        }
        ensure!(n <= MAX_MEMBERS && total <= MAX_CATALOG, package::LIMIT);
        Ok(())
    }

    pub(super) fn saved_packages(&self) -> Vec<Stored> {
        self.items
            .values()
            .filter(|item| item.manifest.is_some())
            .map(|parent| {
                let children = self
                    .items
                    .range(parent.id.group())
                    .skip(1)
                    .map(|(_, file)| file);
                Stored::capture(parent, children)
            })
            .collect()
    }

    pub(super) fn restore_package(&mut self, saved: Stored) -> Result<()> {
        ensure!(
            saved.data.len() <= (package::MAX_INDEX * 4).div_ceil(3),
            STORE_ERROR
        );
        let items = self.expand(saved.record, decode(&saved.data)?.into(), saved.locals)?;
        self.check_budget(&items[0])?;
        for item in items {
            self.restore_item(item)?;
        }
        Ok(())
    }

    /// Swap a complete slot, then retire its old tasks and owned partials.
    /// A failed local checkpoint must not destroy the previous publication.
    pub(super) fn replace_publication(&mut self, items: Vec<Item>, persist: bool) -> Result<()> {
        let id = items[0].id;
        if let Some(old) = self.items.get(&id.slot()) {
            ensure!(old.audience == items[0].audience, INVALID);
        }
        self.check_budget(&items[0])?;
        let previous: Vec<_> = self
            .items
            .range(id.group())
            .map(|(slot, _)| *slot)
            .collect();
        let old: Vec<_> = previous
            .iter()
            .filter_map(|key| self.items.remove(key))
            .collect();
        let next: Vec<_> = items.iter().map(|it| it.id.slot()).collect();
        self.items
            .extend(items.into_iter().map(|it| (it.id.slot(), it)));
        if persist {
            if let Err(err) = self.save() {
                for key in next {
                    self.items.remove(&key);
                }
                self.items
                    .extend(old.into_iter().map(|it| (it.id.slot(), it)));
                return Err(err);
            }
        } else {
            self.dirty = true;
        }
        for item in old {
            self.retire(item);
        }
        self.announce(id);
        Ok(())
    }

    pub(super) fn edit(&mut self, id: Id, details: Details) -> Result<()> {
        ensure!(details.valid(), package::INVALID_TEXT);
        ensure!(
            id.author == self.key.public(),
            "Só quem publicou pode editar os detalhes."
        );
        let item = self
            .items
            .get(&id.slot())
            .filter(|i| i.id == id && self.access.active(i))
            .context(UNKNOWN)?;
        let mut header = item.manifest.as_ref().context(UNKNOWN)?.header.clone();
        header.details = details;
        header.edit = header.edit.checked_add(1).context(INVALID)?;
        self.apply_edit(self.sign_header(&header)?, header, true)
    }

    fn apply_edit(&mut self, record: Record, header: Header, persist: bool) -> Result<()> {
        let id = header.id;
        let parent = self.items.get_mut(&id.slot()).context(UNKNOWN)?;
        let manifest = parent.manifest.as_mut().context(INVALID)?;
        ensure!(
            header.same_content(&manifest.header) && header.edit > manifest.header.edit,
            INVALID
        );
        let old_header = std::mem::replace(&mut manifest.header, header);
        let record = Arc::new(record);
        let old_record = std::mem::replace(&mut parent.record, record.clone());
        // Editing text also consumes the signed catalog budget. Reject an
        // oversized edit now so this checkpoint can always be reopened.
        let commit = self.check_budget(&self.items[&id.slot()]).and_then(|_| {
            if persist {
                self.save()
            } else {
                self.dirty = true;
                Ok(())
            }
        });
        if let Err(err) = commit {
            let parent = self.items.get_mut(&id.slot()).unwrap();
            parent.manifest.as_mut().unwrap().header = old_header;
            parent.record = old_record;
            return Err(err);
        }
        for (_, it) in self.items.range_mut(id.group()).skip(1) {
            it.record = record.clone();
        }
        for link in self.links.values_mut() {
            link.known.remove(&id.slot());
        }
        self.announce(id);
        Ok(())
    }

    fn accepts_package(&self, from: PublicKey, author: &Permit) -> bool {
        self.access.allowed(author)
            && self
                .links
                .get(&from)
                .is_some_and(|l| l.packages && l.permit.overlaps(author))
    }

    pub(super) fn receive_header(&mut self, from: PublicKey, record: Record) -> Result<()> {
        let (author, header) = Header::read(&record, self.access.me.server)?;
        ensure!(
            self.accepts_package(from, &author)
                && header
                    .audience
                    .as_ref()
                    .is_none_or(|a| a.contains(self.key.public())
                        && a.contains(from)
                        && self.access.audience_active(a)),
            UNKNOWN
        );
        let id = header.id;
        let slot = id.slot();
        if let Some(item) = self.items.get(&slot) {
            ensure!(header.audience == item.audience, INVALID);
            if item.id.revision > id.revision {
                self.send_current(from, slot);
                return Ok(());
            }
            if item.id == id {
                let local = &item.manifest.as_ref().context(INVALID)?.header;
                ensure!(header.same_content(local), INVALID);
                if local.edit > header.edit {
                    self.send_current(from, slot);
                    return Ok(());
                }
                if local.edit == header.edit {
                    ensure!(item.record.update == record.update, INVALID);
                } else {
                    self.apply_edit(record, header, false)?;
                }
                self.received(from, id);
                return Ok(());
            }
        }
        // A sender serializes pages before starting its next announcement.
        // Drop stale buffers before admitting another bounded index.
        let mut reserved = header.length as usize;
        for (&key, link) in self.links.iter_mut() {
            if key == from
                || link
                    .assembly
                    .as_ref()
                    .is_some_and(|s| s.started.elapsed() > Duration::from_secs(30))
            {
                link.assembly = None;
            } else if let Some(a) = &link.assembly {
                reserved += a.header.length as usize;
            }
        }
        ensure!(reserved <= MAX_ASSEMBLY, BUSY);
        self.links.get_mut(&from).unwrap().assembly = Some(Assembly {
            record,
            header,
            raw: vec![],
            started: Instant::now(),
        });
        Ok(())
    }
    fn send_current(&mut self, from: PublicKey, slot: Slot) {
        let link = self.links.get_mut(&from).unwrap();
        link.known.remove(&slot);
        link.mark(slot);
    }
    fn received(&mut self, from: PublicKey, id: Id) {
        let link = self.links.get_mut(&from).unwrap();
        link.known.insert(id.slot(), id.revision);
        link.indexed.insert(id.slot(), id.revision);
        link.mark(id.slot());
    }

    pub(super) fn receive_index(
        &mut self,
        from: PublicKey,
        id: Id,
        page: u16,
        data: String,
    ) -> Result<()> {
        let link = self.links.get_mut(&from).context(UNKNOWN)?;
        let Some(mut assembly) = link.assembly.take() else {
            return Ok(());
        };
        ensure!(
            assembly.header.id == id
                && assembly.started.elapsed() <= Duration::from_secs(30)
                && assembly.raw.len() == usize::from(page) * package::PAGE,
            INVALID
        );
        let data = decode(&data)?;
        let length = assembly.header.length as usize;
        ensure!(
            data.len() == (length - assembly.raw.len()).min(package::PAGE),
            INVALID
        );
        assembly.raw.extend_from_slice(&data);
        if assembly.raw.len() != length {
            link.assembly = Some(assembly);
            return Ok(());
        }
        let count = usize::from(assembly.header.count);
        let items = self.expand(assembly.record, assembly.raw.into(), vec![None; count])?;
        ensure!(
            self.accepts_package(from, &items[0].author)
                && self.access.active(&items[0])
                && items[0].permits(&self.links[&from]),
            UNKNOWN
        );
        // An edit, withdrawal or a faster second source can overtake pages.
        if self
            .items
            .get(&id.slot())
            .is_some_and(|old| old.id.revision >= id.revision)
        {
            return self.receive_header(from, (*items[0].record).clone());
        }
        self.replace_publication(items, false)?;
        self.received(from, id);
        Ok(())
    }

    pub(super) fn receive_coverage(
        &mut self,
        from: PublicKey,
        id: Id,
        parts: Vec<Option<Parts>>,
    ) -> Result<()> {
        let parent = id.publication();
        let item = self
            .items
            .get(&parent.slot())
            .filter(|i| i.id == parent)
            .context(UNKNOWN)?;
        ensure!(
            self.accepts_package(from, &item.author)
                && self.access.active(item)
                && item.permits(&self.links[&from]),
            UNKNOWN
        );
        let manifest = item.manifest.as_ref().context(UNKNOWN)?;
        ensure!(
            id.file > 0
                && usize::from(id.file) + parts.len() <= usize::from(manifest.header.count) + 1,
            INVALID
        );
        for (i, status) in parts.iter().enumerate() {
            let member = Id {
                file: id.file + i as u16,
                ..id
            };
            let info = self.items[&member.slot()].info.as_ref().context(UNKNOWN)?;
            ensure!(status.is_none_or(|p| p.valid(info.size)), INVALID);
        }
        let link = self.links.get_mut(&from).unwrap();
        link.indexed.insert(parent.slot(), id.revision);
        for (i, status) in parts.into_iter().enumerate() {
            let member = Id {
                file: id.file + i as u16,
                ..id
            };
            if let Some(ranges) = status {
                self.changed |= link.available.insert(member, ranges) != Some(ranges);
            } else {
                self.changed |= link.available.remove(&member).is_some();
                self.incoming
                    .retain(|_, d| d.from != from || d.id != member);
            }
        }
        Ok(())
    }
}
