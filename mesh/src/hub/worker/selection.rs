//! Selection and local controls. Each user action changes one protected
//! checkpoint, including Stop, and never removes a completed user file.
use super::*;
use crate::identity::random_id;

impl Worker {
    pub(super) fn publication(&self, id: Id) -> Result<&Item> {
        self.items
            .get(&id.slot())
            .filter(|i| {
                id.file == 0
                    && i.id == id
                    && (i.info.is_some() || i.manifest.is_some())
                    && self.access.active(i)
            })
            .context(UNKNOWN)
    }

    pub(super) fn favorite(&mut self, id: Id, enabled: bool) -> Result<()> {
        let previous = self.publication(id)?.favorite;
        self.items.get_mut(&id.slot()).unwrap().favorite = enabled;
        if let Err(err) = self.save() {
            self.items.get_mut(&id.slot()).unwrap().favorite = previous;
            return Err(err);
        }
        self.changed = true;
        Ok(())
    }

    fn prepare_download(&self, file: &Metadata, directory: &Path) -> Result<Local> {
        let part = disk::Part::start_relative(directory, &file.name, file.size)?;
        let local = Local {
            part: Some(part),
            index: random_id(),
            source: None,
            ranges: Parts::default(),
            // Verified pieces are offered during transfer. After whole-file
            // verification this same flag becomes the persistent seed state.
            seed: true,
            paused: false,
            priority: false,
        };
        if let Err(e) = disk::create(&local.index(&self.dir)) {
            let _ = local.part.as_ref().unwrap().discard();
            return Err(e).context(STORE_ERROR);
        }
        Ok(local)
    }

    pub(super) fn choose(
        &mut self,
        id: Id,
        files: Vec<Id>,
        directory: PathBuf,
        replace: bool,
    ) -> Result<()> {
        self.publication(id)?;
        ensure!(
            id.author != self.key.public() && (1..=MAX_FILES).contains(&files.len()),
            UNKNOWN
        );
        let mut selected = BTreeSet::new();
        let mut needed = 0_u64;
        let mut additional = Vec::new();
        for member in files {
            ensure!(
                member.publication() == id && selected.insert(member),
                INVALID
            );
            let item = self
                .items
                .get(&member.slot())
                .filter(|i| i.id == member)
                .context(UNKNOWN)?;
            let meta = item.info.as_ref().context(UNKNOWN)?;
            if let Some(local) = &item.local {
                ensure!(
                    replace && local.part.is_some(),
                    "Este download já está na fila."
                );
            } else {
                additional.push((member, meta));
                needed = needed.checked_add(meta.size).context(NO_SPACE)?;
            }
        }
        let mut changes = vec![];
        if !additional.is_empty() {
            let destination = disk::folder(&directory)?;
            ensure!(!destination.starts_with(&self.dir), INVALID);
            for member in &selected {
                let item = &self.items[&member.slot()];
                if let Some(local) = &item.local
                    && let Some(part) = &local.part
                    && part.target.starts_with(&destination)
                {
                    let size = item.info.as_ref().context(UNKNOWN)?.size;
                    needed = needed
                        .checked_add(size - local.ranges.bytes(size))
                        .context(NO_SPACE)?;
                }
            }
            ensure!(free_space(&destination)? >= needed, NO_SPACE);
            for (member, file) in additional {
                match self.prepare_download(file, &destination) {
                    Ok(local) => changes.push((member, Some(local))),
                    Err(err) => {
                        for (_, local) in changes {
                            if let Some(local) = local {
                                local.cleanup(&self.dir);
                            }
                        }
                        return Err(err);
                    }
                }
            }
        }
        if replace {
            for (_, item) in self.items.range(id.group()) {
                if item.local.as_ref().is_some_and(|l| l.part.is_some())
                    && !selected.contains(&item.id)
                {
                    changes.push((item.id, None));
                }
            }
        }
        self.change(changes, false)
    }

    pub(super) fn priority_file(&mut self, id: Id, enabled: bool) -> Result<()> {
        self.publication(id.publication())?;
        ensure!(
            self.items
                .get(&id.slot())
                .is_some_and(|i| i.id == id && i.local.as_ref().is_some_and(|l| l.part.is_some())),
            UNKNOWN
        );
        let mut changed = Vec::new();
        for (key, i) in self.items.range_mut(id.group()) {
            if let Some(l) = &mut i.local {
                changed.push((*key, l.priority));
                l.priority = i.id == id && enabled;
            }
        }
        if let Err(e) = self.save() {
            for (key, previous) in changed {
                self.items
                    .get_mut(&key)
                    .unwrap()
                    .local
                    .as_mut()
                    .unwrap()
                    .priority = previous;
            }
            return Err(e);
        }
        self.changed = true;
        Ok(())
    }

    pub(super) fn single(&mut self, id: Id, action: GroupAction) -> Result<()> {
        self.publication(id.publication())?;
        let item = self
            .items
            .get(&id.slot())
            .filter(|i| i.id == id)
            .context(UNKNOWN)?;
        let proposal = self.propose(item, action)?;
        self.change(vec![(id, proposal)], action == GroupAction::Seed(false))
    }

    pub(super) fn group(&mut self, id: Id, action: GroupAction) -> Result<()> {
        self.publication(id)?;
        let mut changes = vec![];
        for (_, item) in self.items.range(id.group()) {
            let Some(l) = &item.local else { continue };
            let applicable = match action {
                GroupAction::Pause => l.part.is_some() && !l.paused,
                GroupAction::Resume => l.part.is_some() && l.paused,
                GroupAction::Cancel => l.part.is_some(),
                GroupAction::Forget => l.source.is_some(),
                GroupAction::Seed(enabled) => l.seed != enabled,
            };
            if applicable {
                changes.push((item.id, self.propose(item, action)?));
            }
        }
        ensure!(!changes.is_empty(), UNKNOWN);
        self.change(changes, action == GroupAction::Seed(false))
    }

    fn propose(&self, item: &Item, action: GroupAction) -> Result<Option<Local>> {
        let meta = item.info.as_ref().context(UNKNOWN)?;
        let mut local = item.local.clone().context(UNKNOWN)?;
        match action {
            GroupAction::Pause => {
                ensure!(local.part.is_some(), UNKNOWN);
                local.paused = true;
            }
            GroupAction::Resume => {
                let part = local.part.as_ref().context(MISSING)?;
                let current = part.file(false)?;
                disk::open(&local.index(&self.dir), true)?;
                let length = current.metadata()?.len();
                let minimum = if local.ranges.back > 0 {
                    meta.size
                } else {
                    local.ranges.bytes(meta.size)
                };
                if length < minimum || length > meta.size || item.error.as_deref() == Some(INVALID)
                {
                    if length > meta.size {
                        part.file(true)?.set_len(meta.size)?;
                    }
                    local.ranges = Parts::default();
                }
                ensure!(
                    free_space(part.target.parent().context(MISSING)?)?
                        >= meta.size - local.ranges.bytes(meta.size),
                    NO_SPACE
                );
                local.paused = false;
            }
            GroupAction::Cancel | GroupAction::Forget => {
                ensure!(
                    item.id.author != self.key.public()
                        && local.part.is_some() == (action == GroupAction::Cancel),
                    UNKNOWN
                );
                return Ok(None);
            }
            GroupAction::Seed(enabled) => {
                if enabled {
                    if let Some(source) = &local.source {
                        source.read()?;
                    } else {
                        local.part.as_ref().context(MISSING)?.file(false)?;
                    }
                    disk::open(&local.index(&self.dir), false)?;
                }
                local.seed = enabled;
            }
        }
        Ok(Some(local))
    }

    /// A failed checkpoint rolls a selection back and removes only new
    /// partials. Never undo an explicit Stop just because the disk is full.
    fn change(&mut self, changes: Vec<(Id, Option<Local>)>, stop: bool) -> Result<()> {
        if changes.is_empty() {
            return Ok(());
        }
        let mut previous = Vec::with_capacity(changes.len());
        for (id, next) in changes {
            let item = self.items.get_mut(&id.slot()).unwrap();
            previous.push((id, std::mem::replace(&mut item.local, next)));
        }
        if !stop && let Err(err) = self.save() {
            for (id, old) in previous {
                let item = self.items.get_mut(&id.slot()).unwrap();
                let created = old.is_none();
                if let Some(local) = std::mem::replace(&mut item.local, old)
                    && created
                {
                    local.cleanup(&self.dir);
                }
            }
            return Err(err);
        }
        for (id, old) in previous {
            self.invalidate(id);
            let item = self.items.get_mut(&id.slot()).unwrap();
            if item.local.as_ref().is_none_or(|l| !l.paused) {
                item.error = None;
            }
            item.rate = Rate::default();
            item.resumed = false;
            if let Some(local) = old
                && item.local.is_none()
            {
                local.cleanup(&self.dir);
            }
            self.announce(id);
        }
        if stop {
            self.save()?;
        }
        Ok(())
    }
}
