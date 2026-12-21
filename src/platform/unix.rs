//! Desktop filesystem and clock operations shared by Linux and macOS.
use super::data_root;
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::SystemTime,
};

pub(super) const APP_ID: &str = "io.github.adrianosilveira13.Manga";
pub struct Instance(fs::File);

impl Drop for Instance {
    fn drop(&mut self) {
        // Unlock explicitly. A concurrent spawn may briefly inherit another
        // descriptor referring to this file between fork and exec.
        let _ = self.0.unlock();
    }
}

pub(super) fn private_dir(path: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    let info = fs::symlink_metadata(path)?;
    // SAFETY: geteuid takes no arguments and cannot fail.
    ensure!(
        info.is_dir() && info.uid() == unsafe { libc::geteuid() },
        "Escolha uma pasta pessoal para os dados do Manga."
    );
    if info.mode() & 0o077 != 0 {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn lock(path: &Path) -> Result<Option<Instance>> {
    let file = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW)
        .mode(0o600)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(Instance(file))),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

pub(super) fn single_instance(dir: &Path) -> Result<Option<Instance>> {
    let instance = lock(&dir.join(".desktop.lock"))?;
    #[cfg(target_os = "linux")]
    if instance.is_none() {
        let _ = std::os::unix::net::UnixDatagram::unbound()?
            .send_to(b"open", dir.join(".desktop.sock"));
    }
    Ok(instance)
}

pub(in crate::platform) fn exclusive(key: peer_rooms::PublicKey) -> Result<Instance> {
    let root = cfg!(target_os = "linux")
        .then(|| env::var_os("XDG_RUNTIME_DIR"))
        .flatten()
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or(data_root()?)
        .join(APP_ID);
    private_dir(&root)?;
    let name = format!("{}.lock", blake3::hash(key.as_bytes()).to_hex());
    lock(&root.join(name))?
        .context("Este servidor já está em uso. Volte a ele pela barra superior.")
}

pub(super) fn open(path: &Path) -> Result<()> {
    let mut child = Command::new(if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else {
        "xdg-open"
    })
    .arg(path)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub fn show_folder(path: &Path) -> Result<()> {
    ensure!(path.is_dir(), "Pasta local indisponível.");
    open(path)
}

pub fn packages(dir: &Path) -> Result<()> {
    let path = dir.join("Pacotes");
    fs::create_dir_all(&path)?;
    show_folder(&path)
}

fn local_time(ms: u64) -> Option<libc::tm> {
    let seconds: libc::time_t = (ms / 1000).try_into().ok()?;
    let mut result = std::mem::MaybeUninit::uninit();
    // SAFETY: localtime_r initializes the entire output on success.
    unsafe {
        (!libc::localtime_r(&seconds, result.as_mut_ptr()).is_null()).then(|| result.assume_init())
    }
}

pub fn day_number(ms: u64) -> Option<u32> {
    local_time(ms).map(|t| {
        (t.tm_year + 1900) as u32 * 10_000 + (t.tm_mon + 1) as u32 * 100 + t.tm_mday as u32
    })
}
pub fn formatted_time(ms: u64) -> String {
    local_time(ms).map_or_else(
        || "--:--".to_owned(),
        |t| format!("{:02}:{:02}", t.tm_hour, t.tm_min),
    )
}
pub fn report_time(modified: SystemTime) -> String {
    let ms = modified
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    local_time(ms).map_or_else(
        || moxim::i18n::tr("Sem data").to_owned(),
        |t| moxim::i18n::report_time(t.tm_mday, t.tm_mon + 1, t.tm_hour, t.tm_min),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_one_writer_per_profile_and_private_permissions() -> Result<()> {
        let dir = env::temp_dir().join(format!("manga-test-{}", moxim::core::random_id()));
        private_dir(&dir)?;
        assert_eq!(fs::metadata(&dir)?.mode() & 0o777, 0o700);
        let first = single_instance(&dir)?.unwrap();
        assert!(single_instance(&dir)?.is_none());
        drop(first);
        assert!(single_instance(&dir)?.is_some());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
