//! File handles and non-clobbering local destinations. No network message
//! supplies a local path. A partial is created exclusively next to the destination.
use super::*;
use anyhow::{Context, ensure};
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
#[cfg(windows)]
use std::os::windows::{
    ffi::OsStrExt,
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    path::Path,
    time::SystemTime,
};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::*;

fn regular(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return false;
    }
    !meta.is_symlink()
}

pub(super) fn folder(path: &Path) -> Result<PathBuf> {
    let info = fs::symlink_metadata(path).context("Confira a pasta de destino.")?;
    ensure!(
        regular(&info) && info.is_dir(),
        "Confira a pasta de destino."
    );
    let path = fs::canonicalize(path)?;
    ensure!(
        path.to_str().is_some(),
        "Escolha uma pasta com nome válido."
    );
    Ok(path)
}

pub fn free_space(path: &Path) -> Result<u64> {
    let path = folder(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
        let mut info = std::mem::MaybeUninit::<libc::statvfs>::uninit();
        // SAFETY: the string is NUL terminated and statvfs writes the
        // whole output structure on success.
        let info = unsafe {
            if libc::statvfs(path.as_ptr(), info.as_mut_ptr()) != 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            info.assume_init()
        };
        #[allow(clippy::unnecessary_cast)]
        return Ok((info.f_bavail as u64).saturating_mul(info.f_frsize as u64));
    }
    #[cfg(windows)]
    {
        let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut free = 0;
        // SAFETY: a live, terminated UTF-16 directory and writable output.
        if unsafe {
            GetDiskFreeSpaceExW(
                path.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(free)
    }
    #[cfg(not(any(unix, windows)))]
    anyhow::bail!("Não foi possível conferir o espaço livre.")
}

pub(super) fn valid_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) || ((stem.starts_with("LPT") || stem.starts_with("COM"))
        && stem.chars().count() == 4
        && stem.chars().last().is_some_and(char::is_numeric));
    let unsafe_char = |c: char| {
        c.is_control()
            || r#"\/:*?"<>|"#.contains(c)
            || matches!(
                c,
                '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                    | '\u{2060}'..='\u{206f}' | '\u{feff}'
            )
    };
    !stem.is_empty()
        && name.trim() == name
        && !name.ends_with('.')
        && name.len() <= 255
        && !reserved
        && !name.chars().any(unsafe_char)
}

fn options(write: bool) -> OpenOptions {
    let mut options = OpenOptions::new();
    options.read(true).write(write);
    #[cfg(unix)]
    options
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    #[cfg(windows)]
    options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    options
}

pub(super) fn open(path: &Path, write: bool) -> Result<File> {
    let file = options(write).open(path).context(MISSING)?;
    let meta = file.metadata()?;
    ensure!(regular(&meta) && meta.is_file(), MISSING);
    Ok(file)
}
pub(super) fn create(path: &Path) -> Result<File> {
    Ok(options(true).create_new(true).open(path)?)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Identity(u64, u64);
fn identity(file: &File, exclusive: bool) -> Result<Identity> {
    #[cfg(unix)]
    {
        let info = file.metadata()?;
        ensure!(!exclusive || info.nlink() == 1, INVALID);
        Ok(Identity(info.dev(), info.ino()))
    }
    #[cfg(windows)]
    {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: borrowed handle remains open, output structure has the
        // exact ABI of the Windows API.
        ensure!(
            unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } != 0,
            INVALID
        );
        ensure!(!exclusive || info.nNumberOfLinks == 1, INVALID);
        Ok(Identity(
            info.dwVolumeSerialNumber.into(),
            (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        ))
    }
    #[cfg(not(any(unix, windows)))]
    anyhow::bail!(INVALID)
}

/// Local approval binds the exact ordinary file that the picker displayed.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Selection {
    pub(super) path: PathBuf,
    pub(super) size: u64,
    modified: SystemTime,
    identity: Identity,
}
impl Selection {
    pub fn inspect(path: &Path) -> Result<Self> {
        let name = path.file_name().and_then(|s| s.to_str()).context(INVALID)?;
        ensure!(
            valid_name(name),
            "Escolha um arquivo com nome válido, sem caminhos ou caracteres reservados."
        );
        let path = folder(path.parent().context(INVALID)?)?.join(name);
        let file = open(&path, false)?;
        let meta = file.metadata()?;
        Ok(Self {
            path,
            size: meta.len(),
            modified: meta.modified()?,
            identity: identity(&file, false)?,
        })
    }
    pub fn name(&self) -> &str {
        self.path.file_name().and_then(|s| s.to_str()).unwrap_or("")
    }
    pub fn size(&self) -> u64 {
        self.size
    }
    pub(super) fn read(&self) -> Result<File> {
        let parent = self.path.parent().context(MISSING)?;
        ensure!(folder(parent)? == parent, MISSING);
        let file = open(&self.path, false)?;
        let info = file.metadata()?;
        ensure!(
            identity(&file, false)? == self.identity
                && info.len() == self.size
                && info.modified()? == self.modified,
            MISSING
        );
        Ok(file)
    }
}

/// The token is generated locally. Recheck the file identity before every
/// reopen and before deleting a cancelled transfer.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Part {
    pub target: PathBuf,
    token: u64,
    identity: Identity,
}
impl Part {
    pub fn start(directory: &Path, name: &str, size: u64) -> Result<Self> {
        ensure!(valid_name(name), INVALID);
        let directory = folder(directory)?;
        ensure!(free_space(&directory)? >= size, NO_SPACE);
        let mut part = Self {
            target: destination(&directory, name)?,
            token: crate::identity::random_id(),
            identity: Identity(0, 0),
        };
        let file = create(&part.path()).context("Não foi possível gravar nesta pasta.")?;
        part.identity = identity(&file, true)?;
        Ok(part)
    }
    fn path(&self) -> PathBuf {
        self.target
            .with_file_name(format!(".manga-{:016x}.part", self.token))
    }
    pub fn file(&self, write: bool) -> Result<File> {
        let parent = self.target.parent().context(MISSING)?;
        ensure!(folder(parent)? == parent, MISSING);
        let file = open(&self.path(), write)?;
        ensure!(identity(&file, true)? == self.identity, INVALID);
        Ok(file)
    }
    pub fn discard(&self) -> Result<()> {
        if self.path().try_exists()? {
            drop(self.file(false)?);
            fs::remove_file(self.path())?;
        }
        Ok(())
    }
    pub fn recovered(&self) -> Option<Selection> {
        if self.path().try_exists().ok()? {
            return None;
        }
        let file = Selection::inspect(&self.target).ok()?;
        (file.identity == self.identity).then_some(file)
    }
    pub fn finish(&mut self) -> Result<Selection> {
        self.file(true)?.sync_all()?;
        if self.target.try_exists()? {
            self.target = destination(
                self.target.parent().context(INVALID)?,
                self.target
                    .file_name()
                    .and_then(|s| s.to_str())
                    .context(INVALID)?,
            )?;
        }
        let mut temp = tempfile::TempPath::try_from_path(self.path())?;
        // A failed rename must leave the verified parts available to retry.
        temp.disable_cleanup(true);
        temp.persist_noclobber(&self.target).map_err(|e| {
            if e.error.kind() == std::io::ErrorKind::AlreadyExists {
                anyhow::anyhow!(EXISTS)
            } else {
                anyhow::anyhow!("Não foi possível concluir o arquivo na pasta escolhida.")
            }
        })?;
        let selection = Selection::inspect(&self.target)?;
        ensure!(selection.identity == self.identity, INVALID);
        Ok(selection)
    }
}

fn destination(dir: &Path, name: &str) -> Result<PathBuf> {
    let mut path = dir.join(name);
    let filename = Path::new(name);
    let stem = filename
        .file_stem()
        .and_then(|s| s.to_str())
        .context(INVALID)?;
    let ext = &name[stem.len()..];
    for i in 1..=10_000 {
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(path),
            Err(e) => return Err(e.into()),
            Ok(_) => (),
        }
        let suffix = format!(" ({i}){ext}");
        let mut base = stem;
        while base.len() + suffix.len() > 255 && !base.is_empty() {
            base = &base[..base.char_indices().last().unwrap().0];
        }
        ensure!(!base.is_empty(), EXISTS);
        path = dir.join(format!("{base}{suffix}"));
    }
    anyhow::bail!(EXISTS)
}

/// File/folder aliases must also be unambiguous on case-insensitive and
/// Unicode-normalizing filesystems. Reject both orders of "a" vs "a/b".
#[derive(Default)]
pub(super) struct Paths(BTreeMap<String, (String, bool)>);
impl Paths {
    pub fn insert(&mut self, path: &str) -> bool {
        if !valid_path(path) {
            return false;
        }
        let nfc = icu_normalizer::ComposingNormalizerBorrowed::new_nfc();
        let mut key = String::new();
        let mut parts = path.split('/').peekable();
        let mut new = vec![];
        while let Some(name) = parts.next() {
            let dir = parts.peek().is_some();
            key.push('/');
            key.push_str(&nfc.normalize(&name.to_uppercase().to_lowercase()));
            if let Some((existing, was_dir)) = self.0.get(&key) {
                if !*was_dir || !dir || existing != name {
                    return false;
                }
            } else {
                new.push((key.clone(), (name.to_owned(), dir)));
            }
        }
        self.0.extend(new);
        true
    }
}

fn valid_path(path: &str) -> bool {
    path.len() <= 1024
        && path.split('/').count() <= 32
        && path.split('/').all(|name| {
            let ext = name
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_ascii_lowercase());
            valid_name(name) && !matches!(ext.as_deref(), Some("lnk" | "url" | "desktop"))
        })
}

/// A user-selected file and its proposed public relative path.
#[derive(Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub source: Selection,
}

#[derive(Default, Clone, Debug)]
pub struct Batch {
    pub entries: Vec<Entry>,
    pub skipped: usize,
    pub duplicates: usize,
}

impl Batch {
    /// Run outside the UI thread. Inspect only ordinary, visible files.
    /// Directory symlinks and Windows reparse points are never traversed.
    pub fn inspect(paths: &[PathBuf]) -> Result<Self> {
        let mut out = Batch::default();
        let mut names = Paths::default();
        let mut seen = BTreeSet::new();
        let mut visited = 0;
        let mut pending = vec![];
        ensure!(paths.len() <= MAX_FILES, package::LIMIT);
        for root in paths.iter().rev() {
            pending.push((root.clone(), String::new(), None::<PathBuf>));
        }
        while let Some((path, parent, root)) = pending.pop() {
            visited += 1;
            ensure!(visited <= MAX_FILES * 8, package::LIMIT);
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                out.skipped += 1;
                continue;
            };
            let relative = if parent.is_empty() {
                name.to_owned()
            } else {
                format!("{parent}/{name}")
            };
            let Ok(meta) = fs::symlink_metadata(&path) else {
                out.skipped += 1;
                continue;
            };
            if !regular(&meta) || !valid_path(&relative) {
                out.skipped += 1;
                continue;
            }
            #[cfg(windows)]
            if meta.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0 {
                out.skipped += 1;
                continue;
            }
            if meta.is_dir() {
                let Ok(dir) = folder(&path) else {
                    out.skipped += 1;
                    continue;
                };
                if root.as_ref().is_some_and(|r| !dir.starts_with(r)) {
                    out.skipped += 1;
                    continue;
                }
                let root = root.unwrap_or_else(|| dir.clone());
                let Ok(children) = fs::read_dir(&dir) else {
                    out.skipped += 1;
                    continue;
                };
                for child in children {
                    ensure!(pending.len() + visited < MAX_FILES * 8, package::LIMIT);
                    if let Ok(child) = child {
                        pending.push((child.path(), relative.clone(), Some(root.clone())));
                    } else {
                        out.skipped += 1;
                    }
                }
            } else if meta.is_file()
                && let Ok(source) = Selection::inspect(&path)
                && root.as_ref().is_none_or(|r| source.path.starts_with(r))
            {
                if seen.contains(&source.path) || !names.insert(&relative) {
                    out.duplicates += 1;
                } else {
                    ensure!(out.entries.len() < MAX_FILES, package::LIMIT);
                    seen.insert(source.path.clone());
                    out.entries.push(Entry {
                        path: relative,
                        source,
                    });
                }
            } else {
                out.skipped += 1;
            }
        }
        out.entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    /// Append a picker result without changing the indices of earlier
    /// choices. The UI can keep its current checkboxes and collapsed nodes.
    pub fn merge(&mut self, other: Self) -> Result<()> {
        let mut names = Paths::default();
        let mut seen = BTreeSet::new();
        for entry in &self.entries {
            ensure!(names.insert(&entry.path), INVALID);
            seen.insert(entry.source.path.clone());
        }
        let mut extra = Vec::new();
        let mut duplicates = other.duplicates;
        for entry in other.entries {
            if seen.contains(&entry.source.path) || !names.insert(&entry.path) {
                duplicates += 1;
            } else {
                seen.insert(entry.source.path.clone());
                extra.push(entry);
            }
        }
        ensure!(
            self.entries.len() + extra.len() <= MAX_FILES,
            package::LIMIT
        );
        self.entries.extend(extra);
        self.skipped += other.skipped;
        self.duplicates += duplicates;
        Ok(())
    }
}

impl Part {
    /// Resolve one validated component at a time under a canonical picker
    /// root. Never use create_dir_all on a path supplied by another device.
    pub fn start_relative(base: &Path, relative: &str, size: u64) -> Result<Self> {
        ensure!(valid_path(relative), INVALID);
        let mut dir = folder(base)?;
        let mut parts = relative.split('/').peekable();
        while let Some(component) = parts.next() {
            if parts.peek().is_none() {
                return Self::start(&dir, component, size);
            }
            dir.push(component);
            match fs::create_dir(&dir) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(e).context("Não foi possível gravar nesta pasta."),
            }
            ensure!(folder(&dir)? == dir, INVALID);
        }
        anyhow::bail!(INVALID)
    }
}
