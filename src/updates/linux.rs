//! Offline, per-user installation of an authenticated Linux desktop release.
//! The old version remains runnable. Only the desktop entry switches over.
mod archive;
mod desktop;
#[cfg(test)]
mod tests;

use super::{ATTEMPT, CURRENT, Staged, replace, transfer};
use anyhow::{Result, bail, ensure};
use desktop::Installation;
use std::{
    ffi::CString,
    fs::{self, File, OpenOptions, Permissions},
    io::{self, Read, Seek, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;

/// A portable executable or an obsolete menu target must stay manual.
pub fn installed() -> bool {
    Installation::running().is_ok()
}

/// Keep the registered per-user launcher in sync with the selected palette.
pub fn set_launcher_icon(palette: u8, png: &[u8]) -> Result<()> {
    Installation::running()?.set_icon(palette, png)
}

// Directory publication may not replace even an empty directory. The launcher
// switch separately needs an atomic exchange with a still-existing file.
fn rename(from: &Path, to: &Path, flags: libc::c_uint) -> io::Result<()> {
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both pointers refer to live, NUL-terminated, absolute paths.
    if unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            flags,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn private_dir(base: &Path) -> Result<TempDir> {
    Ok(tempfile::Builder::new()
        .prefix(".manga.")
        .permissions(Permissions::from_mode(0o700))
        .tempdir_in(base)?)
}

// Probe only the new, fully extracted executable. Avoid shell expansion and
// prevent accidental profile creation or use of the current desktop session.
fn probe(path: &Path, version: &str, base: &Path) -> Result<()> {
    let sandbox = private_dir(base)?;
    let mut output = tempfile::tempfile_in(sandbox.path())?;
    let mut child = Command::new(path)
        .arg("--version")
        .env_clear()
        .env("HOME", sandbox.path())
        .current_dir(sandbox.path())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(output.try_clone()?)
        .spawn()?;
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < Duration::from_secs(10) => {
                thread::sleep(Duration::from_millis(25))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                bail!("New Linux executable did not respond");
            }
        }
    };
    output.rewind()?;
    let mut answer = String::new();
    output.take(128).read_to_string(&mut answer)?;
    ensure!(
        status.success() && answer == format!("Manga {version}\n"),
        "Wrong Linux executable version"
    );
    Ok(())
}

impl Staged {
    /// Call synchronously at exit, while still holding the desktop instance lock.
    /// The caller may start the returned absolute path after releasing that lock.
    pub fn install_linux(&self) -> Result<PathBuf> {
        self.install_at(CURRENT, &Installation::running()?)
    }

    fn install_at(&self, current: &str, installation: &Installation) -> Result<PathBuf> {
        let file = self.verify(current)?;
        replace(&self.dir, ATTEMPT, |out| {
            Ok(out.write_all(self.release.sha256.as_bytes())?)
        })?;
        let base = &installation.base;
        let next = base.join(format!("Manga-{}-x86_64", self.version()));
        let unpacked = private_dir(base)?;
        let copy = self.private_copy(file, base)?;
        archive::extract(copy, self.version(), unpacked.path())?;
        probe(&unpacked.path().join("Manga"), self.version(), base)?;
        promote(installation, unpacked, &next)?;
        Ok(next.join("Manga"))
    }

    // A verified open file can still be written through another descriptor.
    // Authenticate every byte again as it moves to an unlinked private copy.
    fn private_copy(&self, mut file: File, base: &Path) -> Result<File> {
        file.rewind()?;
        let mut copy = tempfile::tempfile_in(base)?;
        transfer(file, &mut copy, &self.release, |_, _| true)?;
        copy.rewind()?;
        Ok(copy)
    }
}

fn promote(installed: &Installation, stage: TempDir, next: &Path) -> Result<()> {
    let base = File::open(&installed.base)?;
    let root = File::open(stage.path())?;
    root.sync_all()?;
    let original = root.metadata()?;
    installed.unchanged()?;
    if let Err(error) = rename(stage.path(), next, libc::RENAME_NOREPLACE) {
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error.into());
        }
        // A power loss between renames may leave a complete version in
        // place. Reuse only an exact match. Never overwrite or merge it.
        same_tree(stage.path(), next)?;
        return installed.publish(next);
    }
    let result = (|| {
        base.sync_all()?;
        installed.publish(next)
    })();
    if result.is_err()
        && installed.unchanged().is_ok()
        && fs::symlink_metadata(next)
            .is_ok_and(|m| m.dev() == original.dev() && m.ino() == original.ino())
    {
        // Move only our own untouched directory back under the cleanup guard.
        // If another installation has taken over, preserve all of its files.
        if rename(next, stage.path(), libc::RENAME_NOREPLACE).is_ok() {
            return result;
        }
    }
    let _ = stage.keep();
    result
}

// Traverse the bounded reference tree, never paths supplied by an existing
// installation. Reject additional entries, links or changes to ownership,
// executable permissions or any file contents.
fn same_tree(reference: &Path, existing: &Path) -> Result<()> {
    const CONFLICT: &str = "Different Linux installation at destination";
    let expected = fs::symlink_metadata(reference)?;
    let found = fs::symlink_metadata(existing)?;
    ensure!(
        expected.mode() == found.mode() && expected.uid() == found.uid(),
        CONFLICT
    );
    if expected.is_dir() {
        let mut children = fs::read_dir(existing)?;
        for entry in fs::read_dir(reference)? {
            let entry = entry?;
            ensure!(children.next().transpose()?.is_some(), CONFLICT);
            same_tree(&entry.path(), &existing.join(entry.file_name()))?;
        }
        ensure!(children.next().is_none(), CONFLICT);
    } else {
        ensure!(
            expected.is_file() && found.nlink() == 1 && expected.len() == found.len(),
            CONFLICT
        );
        let mut left = File::open(reference)?;
        let mut right = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(existing)?;
        let (mut a, mut b) = ([0; 8192], [0; 8192]);
        loop {
            let n = left.read(&mut a)?;
            if n == 0 {
                ensure!(right.read(&mut b)? == 0, CONFLICT);
                break;
            }
            right.read_exact(&mut b[..n])?;
            ensure!(a[..n] == b[..n], CONFLICT);
        }
    }
    Ok(())
}
