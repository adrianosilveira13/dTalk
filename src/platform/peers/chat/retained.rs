//! Opt-in private attachment copies. One protected file per message. They
//! never enter the publication cache when reopened, even on the author's
//! device. The writer also serializes removals against pending snapshots.
use super::*;
use crossbeam_channel::{Receiver, Sender};
use peer_rooms::attachment::{File, Info, MAX_SIZE};
use std::path::Path;

const MAX_FILES: usize = 128;
const BUDGET: u64 = 128 * 1024 * 1024;
const MAX_SEALED: u64 = MAX_SIZE as u64 + 64 * 1024;

pub(super) enum Write {
    History(Record),
    File(u64, Option<File>, Sender<Result<()>>),
}

pub(super) fn name_parts(name: &str) -> Option<(&str, u64)> {
    let (stem, hex) = name.strip_suffix(".mga")?.rsplit_once('-')?;
    if hex.len() != 16 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let id = u64::from_str_radix(hex, 16).ok()?;
    (id != 0).then_some((stem, id))
}

fn descriptor(row: &Chat) -> Option<Info> {
    Info::parse(&row.text).map(|(_, info)| info)
}

impl Scope {
    pub(super) fn attachment_path(&self, target: Conversation, id: u64) -> PathBuf {
        let mut path = self.path(target);
        let mut name = path.file_stem().unwrap().to_os_string();
        name.push(format!("-{id:016x}.mga"));
        path.set_file_name(name);
        path
    }

    fn binding(&self, target: Conversation, id: u64, info: &Info) -> Vec<u8> {
        let mut purpose = self.purpose(target);
        purpose.extend_from_slice(b"/attachment/");
        purpose.extend_from_slice(&id.to_be_bytes());
        purpose.extend_from_slice(info.message("").as_bytes());
        purpose
    }

    fn check_file(&self, target: Conversation, id: u64, info: &Info) -> Result<()> {
        ensure!(
            !matches!(target, Conversation::Channel(_)) && id != 0,
            INVALID
        );
        let stored = self.load(target)?;
        let expected = stored
            .messages
            .iter()
            .find(|m| m.id == id)
            .and_then(descriptor);
        ensure!(expected.as_ref() == Some(info), INVALID);
        Ok(())
    }

    fn read_file(&self, target: Conversation, id: u64, info: Info) -> Result<File> {
        self.check_file(target, id, &info)?;
        let sealed = bounded(&self.attachment_path(target, id), MAX_SEALED)?;
        let data = open(&sealed, &self.binding(target, id, &info))?;
        File::received(info, data.to_vec())
    }

    pub(super) fn write_file(
        &self,
        target: Conversation,
        id: u64,
        file: Option<&File>,
    ) -> Result<()> {
        ensure!(
            !matches!(target, Conversation::Channel(_)) && id != 0,
            INVALID
        );
        directory(&self.root, false)?;
        let path = self.attachment_path(target, id);
        let Some(file) = file else {
            return remove(&path);
        };
        self.check_file(target, id, file.info())?;
        if present(&path)? {
            self.read_file(target, id, file.info().clone())?;
            return Ok(());
        }
        ensure!(file.info().verify(file.data()), INVALID);
        let sealed = protect(file.data(), &self.binding(target, id, file.info()))?;
        ensure!(sealed.len() as u64 <= MAX_SEALED, INVALID);
        let prefix = self.device_prefix();
        let mut count = 1;
        let mut bytes = sealed.len() as u64;
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry
                .file_name()
                .to_str()
                .is_some_and(|s| s.starts_with(&prefix) && name_parts(s).is_some())
            {
                count += 1;
                bytes = bytes.saturating_add(entry.metadata()?.len());
                ensure!(count <= MAX_FILES && bytes <= BUDGET, INVALID);
            }
        }
        replace(&path, &sealed)
    }

    pub(super) fn load_with_files(&self, target: Conversation) -> Result<Record> {
        let mut record = self.load(target)?;
        // Do not open or decode any attachment without another explicit click.
        for row in &record.messages {
            if descriptor(row).is_some()
                && present(&self.attachment_path(target, row.id)).unwrap_or(false)
            {
                record.kept.push(row.id);
            }
        }
        Ok(record)
    }

    pub(super) fn prune_files(
        &self,
        target: Conversation,
        old: &Record,
        new: &Record,
    ) -> Result<()> {
        if old.messages.is_empty() {
            return Ok(());
        }
        let mut by_id = None;
        for row in &old.messages {
            let Some(info) = descriptor(row) else {
                continue;
            };
            let current = by_id.get_or_insert_with(|| {
                new.messages
                    .iter()
                    .map(|m| (m.id, m))
                    .collect::<HashMap<_, _>>()
            });
            if !current
                .get(&row.id)
                .is_some_and(|m| m.author == row.author && descriptor(m).as_ref() == Some(&info))
            {
                remove(&self.attachment_path(target, row.id))?;
            }
        }
        Ok(())
    }

    pub(super) fn erase_files(&self, target: Conversation) -> Result<()> {
        if matches!(target, Conversation::Channel(_)) {
            return Ok(());
        }
        let path = self.path(target);
        let prefix = path.file_stem().and_then(|s| s.to_str()).unwrap();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry
                .file_name()
                .to_str()
                .and_then(name_parts)
                .is_some_and(|(stem, _)| stem == prefix)
            {
                remove(&entry.path())?;
            }
        }
        Ok(())
    }
}

fn remove(path: &Path) -> Result<()> {
    if present(path)? {
        remove_snapshot(path)?;
    }
    Ok(())
}

impl Archive {
    pub fn attachment(
        &self,
        target: Conversation,
        id: u64,
        info: Info,
    ) -> impl FnOnce() -> Result<File> + Send + 'static + use<> {
        let scope = self.scope.clone();
        move || scope.read_file(target, id, info)
    }

    pub fn keep(
        &mut self,
        target: Conversation,
        id: u64,
        file: Option<File>,
    ) -> Receiver<Result<()>> {
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.pending
            .lock()
            .push_back((target, Write::File(id, file, tx)));
        if self.worker.is_none() {
            self.start()
        }
        rx
    }
}
