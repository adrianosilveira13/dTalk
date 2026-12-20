//! Install a signed, architecture-specific update while holding the profile lock.
//! All staging is on the destination volume, outside the user's profile.
use super::*;
use std::{
    env,
    os::unix::fs::MetadataExt,
    process::{Command, Stdio},
};

const EXE: &str = "Contents/MacOS/Manga";
const ID: &str = "io.github.adrianosilveira13.Manga";

fn application() -> Result<PathBuf> {
    ensure!(cfg!(target_arch = "aarch64"), "Unsupported architecture");
    let path = env::current_exe()?;
    let app = path.ancestors().nth(3).context("Missing bundle")?;
    let system = Path::new("/Applications/Manga.app");
    let user = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|home| home.join("Applications/Manga.app"));
    ensure!(
        app == system || user.as_deref() == Some(app),
        "Portable copy"
    );
    ensure!(
        path == app.join(EXE) && app.canonicalize()? == app && fs::symlink_metadata(app)?.is_dir(),
        "Unexpected bundle location"
    );
    ensure!(
        fs::metadata(app)?.uid() == unsafe { libc::geteuid() },
        "Not the owner"
    );
    Ok(app.to_owned())
}

pub fn installed() -> bool {
    application().is_ok()
}

fn validate_bundle(app: &Path, expected: &str) -> Result<()> {
    let plist = app.join("Contents/Info.plist");
    for (key, value) in [
        ("CFBundleIdentifier", ID),
        ("CFBundleShortVersionString", expected),
        ("CFBundleExecutable", "Manga"),
    ] {
        let result = Command::new("/usr/bin/plutil")
            .args(["-extract", key, "raw", "-o", "-"])
            .arg(&plist)
            .output()?;
        ensure!(
            result.status.success() && std::str::from_utf8(&result.stdout)?.trim() == value,
            "Wrong bundle metadata"
        );
    }
    ensure!(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict", "--deep"])
            .arg(app)
            .output()?
            .status
            .success(),
        "Invalid bundle signature"
    );
    let check = Command::new(app.join(EXE))
        .arg("--version")
        .stdin(Stdio::null())
        .output()?;
    ensure!(
        check.status.success()
            && std::str::from_utf8(&check.stdout)?.trim() == format!("Manga {expected}"),
        "Version mismatch"
    );
    Ok(())
}

fn check_tree(path: &Path) -> Result<()> {
    let info = fs::symlink_metadata(path)?;
    ensure!(
        info.is_dir() || (info.is_file() && info.nlink() == 1),
        "Link or special file in app"
    );
    if info.is_dir() {
        for item in fs::read_dir(path)? {
            check_tree(&item?.path())?;
        }
    }
    Ok(())
}

fn swap(a: &Path, b: &Path) -> Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let a = CString::new(a.as_os_str().as_bytes())?;
    let b = CString::new(b.as_os_str().as_bytes())?;
    // SAFETY: both NUL-terminated paths stay valid until the syscall returns.
    if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

impl Staged {
    pub fn install_macos(&self) -> Result<PathBuf> {
        self.install_bundle(CURRENT, &application()?)
    }
    pub(super) fn install_bundle(&self, current: &str, app: &Path) -> Result<PathBuf> {
        use io::Seek;
        let mut download = self.verify(current)?;
        replace(&self.dir, ATTEMPT, |f| {
            Ok(f.write_all(self.release.sha256.as_bytes())?)
        })?;
        ensure!(fs::symlink_metadata(app)?.is_dir(), "Missing installed app");
        let base = app.parent().context("Missing application folder")?;
        let stage = tempfile::Builder::new()
            .prefix(".manga-update-")
            .tempdir_in(base)?;
        let zip = stage.path().join("update.zip");
        let mut file = File::create_new(&zip)?;
        download.rewind()?;
        transfer(download, &mut file, &self.release, |_, _| true)?;
        file.sync_all()?;
        drop(file);
        let extract = stage.path().join("new");
        fs::create_dir(&extract)?;
        ensure!(
            Command::new("/usr/bin/ditto")
                .args(["-x", "-k", "--norsrc"])
                .arg(&zip)
                .arg(&extract)
                .output()?
                .status
                .success(),
            "Could not extract update"
        );
        let next = extract.join("Manga.app");
        ensure!(
            fs::read_dir(&extract)?.count() == 1 && fs::symlink_metadata(&next)?.is_dir(),
            "Unexpected archive layout"
        );
        check_tree(&next)?;
        validate_bundle(&next, self.version())?;
        swap(&next, app)?;
        if let Err(e) = validate_bundle(app, self.version()) {
            if let Err(rollback) = swap(&next, app) {
                // Preserve the old bundle for recovery if the volume went away.
                let _ = stage.keep();
                return Err(rollback);
            }
            return Err(e);
        }
        Ok(app.join(EXE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundle_exchange_can_be_rolled_back() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let old = folder.path().join("Manga.app");
        let next = folder.path().join("new");
        for dir in [&old, &next] {
            fs::create_dir(dir)?;
        }
        fs::write(old.join("version"), "before")?;
        fs::write(next.join("version"), "after")?;
        swap(&old, &next)?;
        assert_eq!(fs::read_to_string(old.join("version"))?, "after");
        swap(&old, &next)?;
        assert_eq!(fs::read_to_string(old.join("version"))?, "before");
        std::os::unix::fs::symlink(&old, next.join("link"))?;
        assert!(check_tree(&next).is_err());
        Ok(())
    }
}
