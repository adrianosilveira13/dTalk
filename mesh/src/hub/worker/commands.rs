//! Local user actions and durable changes to the signed catalog.
use super::*;
use crate::{
    hub::protocol::Listing,
    identity::{encode, now, random_id},
};

impl Worker {
    pub(super) fn cancel_prepare(&mut self) {
        if let Some(p) = self.prepare.take() {
            p.task.cancel();
            p.local.cleanup(&self.dir);
            self.changed = true;
        }
    }

    pub(super) fn act(&mut self, request: Request) -> Result<()> {
        let me = self.key.public();
        let id = match &request {
            Request::Publish(file) => {
                ensure!(
                    self.prepare.is_none(),
                    "Aguarde a preparação do arquivo anterior."
                );
                let path = file.path.clone();
                ensure!(
                    !self.items.values().any(|i| i.id.author == me
                        && i.info.is_some()
                        && i.local.as_ref().and_then(|l| l.source.as_ref()) == Some(file)),
                    "Este arquivo já está no hub."
                );
                ensure!(
                    !path.starts_with(&self.dir) && disk::valid_name(file.name()),
                    INVALID
                );
                let local = Local {
                    index: random_id(),
                    source: Some(file.clone()),
                    part: None,
                    ranges: Parts::default(),
                    seed: true,
                    paused: false,
                };
                let index = local.index(&self.dir);
                ensure!(!index.try_exists()?, STORE_ERROR);
                let source = file.clone();
                let task = Task::spawn(move |read, stop| {
                    let root = tree::build(source.read()?, &index, source.size, read, stop)?;
                    source.read()?;
                    Ok(root)
                })?;
                self.prepare = Some(PreparingFile { local, task });
                return Ok(());
            }
            Request::CancelPublish => {
                self.cancel_prepare();
                return Ok(());
            }
            Request::Download { id, .. }
            | Request::Pause(id)
            | Request::Resume(id)
            | Request::Cancel(id)
            | Request::Seed { id, .. }
            | Request::Withdraw(id)
            | Request::Forget(id) => *id,
        };
        let slot = id.slot();
        let item = self
            .items
            .get(&slot)
            .filter(|it| it.id == id && self.access.allowed(&it.author))
            .context(UNKNOWN)?;
        let info = item.info.as_ref().context(UNKNOWN)?;
        let mut local = item.local.clone();
        let mut remove = None;
        let mut started = false;
        match request {
            Request::Publish(_) | Request::CancelPublish => unreachable!(),
            Request::Download {
                directory, seed, ..
            } => {
                ensure!(
                    id.author != me && local.is_none(),
                    "Este download já está na fila."
                );
                let part = disk::Part::start(&directory, &info.name, info.size)?;
                let new = Local {
                    part: Some(part),
                    index: random_id(),
                    source: None,
                    ranges: Parts::default(),
                    seed,
                    paused: false,
                };
                if let Err(e) = disk::create(&new.index(&self.dir)) {
                    let _ = new.part.as_ref().unwrap().discard();
                    return Err(e).context(STORE_ERROR);
                }
                local = Some(new);
                started = true;
            }
            Request::Pause(_) => {
                let l = local.as_mut().context(UNKNOWN)?;
                ensure!(l.part.is_some(), UNKNOWN);
                l.paused = true;
            }
            Request::Resume(_) => {
                let l = local.as_mut().context(UNKNOWN)?;
                let part = l.part.as_ref().context(MISSING)?;
                let current = part.file(false)?;
                disk::open(&l.index(&self.dir), true)?;
                ensure!(
                    free_space(part.target.parent().context(MISSING)?)?
                        >= info.size - l.ranges.bytes(info.size),
                    NO_SPACE
                );
                // A shortened or damaged partial can be retried from scratch.
                if current.metadata()?.len() < l.ranges.bytes(info.size)
                    || item.error.as_deref() == Some(INVALID)
                {
                    l.ranges = Parts::default();
                    part.file(true)?.set_len(0)?;
                }
                l.paused = false;
            }
            Request::Cancel(_) | Request::Forget(_) => {
                let l = local.take().context(UNKNOWN)?;
                ensure!(
                    id.author != me && l.part.is_some() == matches!(request, Request::Cancel(_)),
                    UNKNOWN
                );
                remove = Some(l);
            }
            Request::Seed { enabled, .. } => {
                let l = local.as_mut().context(UNKNOWN)?;
                let source = l.source.as_ref().context(MISSING)?;
                if enabled {
                    source.read()?;
                    disk::open(&l.index(&self.dir), false)?;
                }
                l.seed = enabled;
            }
            Request::Withdraw(_) => {
                ensure!(id.author == me, "Só quem publicou pode retirar o anúncio.");
                let next = Id {
                    revision: id.revision.checked_add(1).context(UNKNOWN)?,
                    ..id
                };
                return self.commit(
                    Listing {
                        server: self.access.me.server,
                        id: next,
                        file: None,
                    },
                    None,
                );
            }
        }
        let it = self.items.get_mut(&slot).unwrap();
        let previous = std::mem::replace(&mut it.local, local);
        if let Err(e) = self.save() {
            let item = self.items.get_mut(&slot).unwrap();
            let failed = std::mem::replace(&mut item.local, previous);
            if let Some(file) = failed
                && started
            {
                file.cleanup(&self.dir);
            }
            return Err(e);
        }
        self.invalidate(id);
        let item = self.items.get_mut(&slot).unwrap();
        item.error = None;
        item.rate = Rate::default();
        item.resumed = false;
        if let Some(l) = remove {
            l.cleanup(&self.dir);
        }
        self.announce(id);
        Ok(())
    }

    fn commit(&mut self, listing: Listing, local: Option<Local>) -> Result<()> {
        let slot = listing.id.slot();
        let record = Record::sign(&self.key, self.proof.clone(), &listing)?;
        let item = Item::new(record, self.access.me.server, local)?;
        let old = self.items.insert(slot, item);
        if let Err(e) = self.save() {
            self.items.remove(&slot);
            if let Some(old) = old {
                self.items.insert(slot, old);
            }
            return Err(e);
        }
        if let Some(old) = old {
            self.retire(old);
        }
        self.announce(listing.id);
        Ok(())
    }

    pub(super) fn publish(&mut self, local: Local, root: [u8; 32]) -> Result<()> {
        let author = self.key.public();
        let slot = (0..=u8::MAX)
            .find(|slot| {
                self.items
                    .get(&(author, *slot))
                    .is_none_or(|i| i.info.is_none())
            })
            .context("Retire uma publicação antiga antes de publicar outro arquivo.")?;
        let revision = self
            .items
            .get(&(author, slot))
            .map_or(1, |i| i.id.revision.saturating_add(1))
            .max(now());
        let source = local.source.as_ref().context(INVALID)?;
        source.read()?;
        let file = Metadata {
            name: source.name().into(),
            size: source.size,
            by: self.access.name.clone(),
            when: now(),
            root: encode(root),
        };
        self.commit(
            Listing {
                server: self.access.me.server,
                id: Id {
                    author,
                    slot,
                    revision,
                },
                file: Some(file),
            },
            Some(local),
        )
    }
}
