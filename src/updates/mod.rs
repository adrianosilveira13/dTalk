//! Signed desktop updates. The dTalk protocol does not depend on this module.
mod download;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
mod manifest;

use self::{
    download::{Feed, transfer},
    manifest::{MAX_INDEX, Release},
};
use anyhow::{Context, Result, ensure};
pub use manifest::Channel;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const INDEX_CACHE: &str = "verified.json";
#[cfg(target_os = "macos")]
const PAYLOAD: &str = "Manga.zip";
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
const PAYLOAD: &str = "setup.exe";
#[cfg(target_os = "linux")]
const PAYLOAD: &str = "Manga.tar.gz";
const ATTEMPT: &str = "attempted.sha256";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Safe to send to the UI. Internal errors may include local paths or signed URLs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateIssue {
    Check,
    Download,
    Verification,
    History,
    Validity,
    Version,
    Storage,
    Other,
}

impl std::fmt::Display for UpdateIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Desktop update failed ({self:?})")
    }
}

impl UpdateIssue {
    pub fn classify(error: &anyhow::Error) -> Self {
        if let Some(problem) = error.downcast_ref::<Self>() {
            *problem
        } else if error.is::<io::Error>() {
            Self::Storage
        } else {
            Self::Other
        }
    }
}

pub struct Staged {
    dir: PathBuf,
    release: Release,
    channel: Channel,
}

fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

/// Publish a completed file on the same volume. Never follow an existing temporary filename.
fn replace(dir: &Path, name: &str, fill: impl FnOnce(&mut File) -> Result<()>) -> Result<()> {
    let tmp = dir.join(format!("dtalk-{:016x}.part", crate::core::random_id()));
    let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let result = (|| {
        fill(&mut file)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, dir.join(name))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn read_limited(path: &Path, max: u64) -> Result<Vec<u8>> {
    let mut input = Vec::new();
    File::open(path)?.take(max + 1).read_to_end(&mut input)?;
    ensure!(input.len() as u64 <= max, "Invalid update cache");
    Ok(input)
}

impl Channel {
    /// Call from a worker. A false progress result cancels the transfer.
    pub fn check(
        &self,
        dir: &Path,
        progress: impl FnMut(u64, u64) -> bool,
    ) -> Result<Option<Staged>> {
        let feed = Feed::github(self).context(UpdateIssue::Check)?;
        self.stage(dir, CURRENT, &feed, progress)
    }

    fn stage(
        &self,
        dir: &Path,
        installed: &str,
        feed: &Feed,
        mut progress: impl FnMut(u64, u64) -> bool,
    ) -> Result<Option<Staged>> {
        let bytes = feed.index().context(UpdateIssue::Check)?;
        let release = self
            .authenticate(&bytes)
            .context(UpdateIssue::Verification)?;
        let index = dir.join(INDEX_CACHE);
        let previous = if index.try_exists().context(UpdateIssue::History)? {
            let data = read_limited(&index, MAX_INDEX).context(UpdateIssue::History)?;
            Some(
                self.history(&data, installed)
                    .context(UpdateIssue::History)?,
            )
        } else {
            None
        };
        let newer = release.check(
            installed,
            previous.as_ref(),
            now().context(UpdateIssue::Validity)?,
        )?;
        ensure!(progress(0, release.size), "Cancelled");
        fs::create_dir_all(dir)?;
        // A shutdown can abandon a partially written download. This directory
        // has one writer. Remove only the update worker's own temporary file format.
        for entry in fs::read_dir(dir)?.flatten() {
            let name = entry.file_name();
            if name
                .to_str()
                .and_then(|s| s.strip_prefix("dtalk-"))
                .and_then(|s| s.strip_suffix(".part"))
                .is_some_and(|id| id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()))
                && entry.file_type().is_ok_and(|kind| kind.is_file())
            {
                let _ = fs::remove_file(entry.path());
            }
        }
        replace(dir, INDEX_CACHE, |out| Ok(out.write_all(&bytes)?))?;
        if !newer {
            let _ = fs::remove_file(dir.join(PAYLOAD));
            let _ = fs::remove_file(dir.join(ATTEMPT));
            return Ok(None);
        }
        let staged = Staged {
            release,
            dir: dir.to_owned(),
            channel: self.clone(),
        };
        if staged.verify(installed).is_err() {
            let reply = feed
                .installer(&staged.release)
                .context(UpdateIssue::Download)?;
            replace(dir, PAYLOAD, |out| {
                transfer(reply, out, &staged.release, &mut progress)?;
                ensure!(
                    progress(staged.release.size, staged.release.size),
                    "Cancelled"
                );
                Ok(())
            })?;
        }
        Ok(Some(staged))
    }
}

impl Staged {
    pub fn version(&self) -> &str {
        &self.release.version
    }

    /// A valid download that failed to install requires another deliberate attempt.
    pub fn attempted(&self) -> bool {
        read_limited(&self.dir.join(ATTEMPT), 64).is_ok_and(|v| v == self.release.sha256.as_bytes())
    }

    fn verify(&self, installed: &str) -> Result<File> {
        let bytes = read_limited(&self.dir.join(INDEX_CACHE), MAX_INDEX)?;
        let release = self.channel.authenticate(&bytes)?;
        ensure!(
            release == self.release && release.check(installed, None, now()?)?,
            "Stale update"
        );
        let path = self.dir.join(PAYLOAD);
        ensure!(
            fs::symlink_metadata(&path)?.file_type().is_file(),
            "Invalid installer file"
        );
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Keep other processes from replacing or writing this file through CreateProcess.
            use windows_sys::Win32::Storage::FileSystem::{
                FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
            };
            options
                .share_mode(FILE_SHARE_READ)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }
        let mut file = options.open(path)?;
        ensure!(
            file.metadata()?.is_file() && file.metadata()?.len() == release.size,
            "Wrong installer length"
        );
        transfer(&mut file, io::sink(), &release, |_, _| true)?;
        Ok(file)
    }

    #[cfg(windows)]
    pub fn launch(&self, restart: bool) -> Result<()> {
        self.launch_for(CURRENT, restart)
    }

    #[cfg(windows)]
    fn launch_for(&self, installed: &str, restart: bool) -> Result<()> {
        use std::process::{self, Command, Stdio};
        let _lock = self.verify(installed)?;
        replace(&self.dir, ATTEMPT, |out| {
            Ok(out.write_all(self.release.sha256.as_bytes())?)
        })?;
        let mut cmd = Command::new(self.dir.join(PAYLOAD));
        cmd.current_dir(&self.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .arg("/S")
            .arg(format!("/DTALKWAIT={}", process::id()));
        if restart {
            cmd.arg("/DTALKRESTART");
        }
        // NSIS waits for our process handle to signal before replacing any installed file.
        cmd.spawn()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
