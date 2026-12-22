//! Local user actions and durable changes to the signed catalog.
use super::*;
use crate::{
    hub::protocol::Listing,
    identity::{encode, now, random_id},
};

impl Worker {
    pub(super) fn cancel_prepare(&mut self) {
        if let Some(batch) = self.batch.take() {
            batch.cancel(&self.dir);
            self.changed = true;
        }
        if let Some(p) = self.prepare.take() {
            p.task.cancel();
            p.local.cleanup(&self.dir);
            self.changed = true;
        }
    }

    pub(super) fn act(&mut self, request: Request) -> Result<()> {
        let me = self.key.public();
        ensure!(self.access.allowed(&self.access.me), UNKNOWN);
        match request {
            Request::PublishBatch { details, entries } => self.start_batch(None, details, entries),
            Request::PublishPrivate {
                audience,
                details,
                entries,
            } => self.start_batch(Some(audience), details, entries),
            Request::Edit { id, details } => self.edit(id, details),
            Request::Favorite { id, enabled } => self.favorite(id, enabled),
            Request::Choose {
                id,
                files,
                directory,
            } => self.choose(id, files, directory, true),
            Request::Group { id, action } => self.group(id, action),
            Request::Priority { id, enabled } => self.priority_file(id, enabled),
            Request::Publish(file) => {
                ensure!(
                    self.prepare.is_none() && self.batch.is_none() && self.submitting.is_none(),
                    "Aguarde a preparação do arquivo anterior."
                );
                let path = file.path.clone();
                ensure!(
                    !self.items.values().any(|i| i.id.author == me
                        && i.audience.is_none()
                        && i.info.is_some()
                        && i.local.as_ref().and_then(|l| l.source.as_ref()) == Some(&file)),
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
                    priority: false,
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
                Ok(())
            }
            Request::CancelPublish => {
                self.cancel_prepare();
                Ok(())
            }
            Request::Download { id, directory } => {
                self.choose(id.publication(), vec![id], directory, false)
            }
            Request::Pause(id) => self.single(id, GroupAction::Pause),
            Request::Resume(id) => self.single(id, GroupAction::Resume),
            Request::Cancel(id) => self.single(id, GroupAction::Cancel),
            Request::Forget(id) => self.single(id, GroupAction::Forget),
            Request::Seed { id, enabled } => self.single(id, GroupAction::Seed(enabled)),
            Request::Withdraw(id) => {
                ensure!(id.author == me, "Só quem publicou pode retirar o anúncio.");
                let audience = self.publication(id)?.audience.clone();
                let next = Id {
                    revision: id.revision.checked_add(1).context(UNKNOWN)?,
                    ..id
                };
                self.commit(
                    Listing {
                        audience,
                        server: self.access.me.server,
                        id: next,
                        file: None,
                    },
                    None,
                )
            }
        }
    }

    fn commit(&mut self, listing: Listing, local: Option<Local>) -> Result<()> {
        let record = Record::sign(&self.key, self.proof.clone(), &listing)?;
        let item = Item::new(record, self.access.me.server, local)?;
        // Withdrawals and Stop must take effect even if the profile disk
        // is temporarily unwritable. save() leaves a failed checkpoint dirty.
        if listing.file.is_none() {
            self.replace_publication(vec![item], false)?;
            self.save()
        } else {
            self.replace_publication(vec![item], true)
        }
    }

    pub(super) fn publish(&mut self, local: Local, root: [u8; 32]) -> Result<()> {
        let id = self.next_id()?;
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
                audience: None,
                server: self.access.me.server,
                id,
                file: Some(file),
            },
            Some(local),
        )
    }
}
