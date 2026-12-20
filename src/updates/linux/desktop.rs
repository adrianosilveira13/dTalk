//! Recognize the exact executable and desktop entry installed by install_linux.sh.
//! Keep the user's spelling of HOME when quoting Exec, even on systems where
//! /home is a symlink and /proc/self/exe reports a different absolute path.
use super::{CURRENT, rename};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::HashMap,
    env,
    fs::{self, File, Metadata, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

const ID: &str = "io.github.adrianosilveira13.Manga";
const MAX_ENTRY: u64 = 64 * 1024;

type Identity = (u64, u64);

fn identity(metadata: &Metadata) -> Identity {
    (metadata.dev(), metadata.ino())
}

fn owned(metadata: &Metadata) -> bool {
    // SAFETY: geteuid has no arguments or preconditions.
    metadata.uid() == unsafe { libc::geteuid() } && metadata.mode() & 0o6022 == 0
}

fn directory(path: &Path) -> Result<Identity> {
    let metadata = fs::symlink_metadata(path)?;
    ensure!(
        metadata.is_dir() && owned(&metadata),
        "Unsafe installation directory"
    );
    Ok(identity(&metadata))
}

fn executable(app: &Path) -> Result<Identity> {
    directory(app)?;
    let metadata = fs::symlink_metadata(app.join("Manga"))?;
    ensure!(
        metadata.is_file() && owned(&metadata) && metadata.mode() & 0o100 != 0,
        "Invalid installed executable"
    );
    Ok(identity(&metadata))
}

#[derive(PartialEq, Eq)]
struct Entry {
    identity: Identity,
    text: String,
}

impl Entry {
    fn read(path: &Path) -> Result<Self> {
        let input = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        let metadata = input.metadata()?;
        ensure!(
            metadata.is_file() && metadata.nlink() == 1 && owned(&metadata),
            "Invalid Manga launcher"
        );
        let mut text = String::new();
        input.take(MAX_ENTRY + 1).read_to_string(&mut text)?;
        ensure!(
            text.len() as u64 <= MAX_ENTRY && !text.contains('\0'),
            "Invalid desktop entry"
        );
        Ok(Self {
            identity: identity(&metadata),
            text,
        })
    }

    fn validate(&self, app: &Path) -> Result<u8> {
        let mut lines = self.text.lines();
        ensure!(
            lines.next() == Some("[Desktop Entry]"),
            "Unsupported desktop entry"
        );
        let mut fields = HashMap::new();
        for line in lines {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = line.split_once('=').context("Unexpected desktop entry")?;
            ensure!(
                !key.is_empty() && key.trim() == key && fields.insert(key, value).is_none(),
                "Ambiguous desktop entry"
            );
        }
        let (exec, default_icon) = launch_fields(app)?;
        for (key, expected) in [
            ("Type", "Application"),
            ("Name", "Manga"),
            ("Terminal", "false"),
            ("StartupWMClass", ID),
            ("Exec", &exec),
        ] {
            ensure!(
                fields.get(key) == Some(&expected),
                "Launcher does not match this installation"
            );
        }
        let icon = fields.get("Icon").context("Missing launcher icon")?;
        if **icon == default_icon {
            return Ok(0);
        }
        // Only the seven built-in alternatives generated beside our versioned
        // installs are acceptable. Never take a filesystem path from this entry.
        (1..=7)
            .find(|i| *icon == accent_path(app, *i).to_string_lossy().replace('\\', r"\\"))
            .context("Unrecognized launcher icon")
    }

    fn write_for(&self, app: &Path, palette: u8, mut output: impl Write) -> Result<()> {
        let (exec, mut icon) = launch_fields(app)?;
        if palette != 0 {
            icon = accent_path(app, palette)
                .to_string_lossy()
                .replace('\\', r"\\");
        }
        for line in self.text.lines() {
            if line.starts_with("Exec=") {
                writeln!(output, "Exec={exec}")?;
            } else if line.starts_with("Icon=") {
                writeln!(output, "Icon={icon}")?;
            } else {
                writeln!(output, "{line}")?;
            }
        }
        Ok(())
    }
}

fn accent_path(app: &Path, palette: u8) -> PathBuf {
    app.with_file_name(format!(".Manga-accent-{palette}.png"))
}

fn launch_fields(app: &Path) -> Result<(String, String)> {
    let path = app.to_str().context("Invalid installation path")?;
    let mut exec = String::new();
    if path.contains('%') {
        exec.push_str("/usr/bin/env -- ");
    }
    exec.push('"');
    // First quote the Exec argument, then escape the desktop string value.
    for c in path.chars() {
        match c {
            '\\' => exec.push_str(r"\\\\"),
            '"' | '$' | '`' => {
                exec.push_str(r"\\");
                exec.push(c);
            }
            '%' => exec.push_str("%%"),
            _ => exec.push(c),
        }
    }
    exec.push_str("/Manga\"");
    Ok((exec, format!("{}/Manga.png", path.replace('\\', r"\\"))))
}

pub(super) struct Installation {
    pub(super) base: PathBuf,
    menu: PathBuf,
    app: PathBuf,
    original: Entry,
    palette: u8,
    dirs: (Identity, Identity),
    program: Identity,
}

impl Installation {
    pub(super) fn running() -> Result<Self> {
        // SAFETY: the process ID queries have no preconditions.
        let (uid, real_uid) = unsafe { (libc::geteuid(), libc::getuid()) };
        ensure!(
            uid != 0 && uid == real_uid && cfg!(target_arch = "x86_64"),
            "Per-user update unavailable"
        );
        let home = env::var_os("HOME").context("Missing home directory")?;
        let data = env::var_os("XDG_DATA_HOME").map(PathBuf::from);
        let installed = Self::at(
            Path::new(&home),
            data.as_deref(),
            &env::current_exe()?,
            CURRENT,
        )?;
        // The old path could now point to another inode while this copy is running.
        ensure!(
            identity(&fs::metadata("/proc/self/exe")?) == installed.program,
            "Running executable was replaced"
        );
        Ok(installed)
    }

    pub(super) fn at(
        home: &Path,
        data: Option<&Path>,
        running: &Path,
        version: &str,
    ) -> Result<Self> {
        let home = home.to_str().context("Invalid home directory")?;
        let base = PathBuf::from(format!("{home}/.local/opt"));
        let data = data
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_owned)
            .unwrap_or_else(|| Path::new(home).join(".local/share"));
        let menu = data.join("applications");
        ensure!(
            base.is_absolute() && menu.is_absolute() && !home.contains(char::is_control),
            "Invalid installation location"
        );
        let dirs = (directory(&base)?, directory(&menu)?);
        let app = base.join(format!("Manga-{version}-x86_64"));
        let program = executable(&app)?;
        ensure!(
            running.is_absolute() && running.canonicalize()? == app.join("Manga").canonicalize()?,
            "Portable copy"
        );
        let original = Entry::read(&menu.join(format!("{ID}.desktop")))?;
        let palette = original.validate(&app)?;
        Ok(Self {
            base,
            menu,
            app,
            original,
            palette,
            dirs,
            program,
        })
    }

    pub(super) fn unchanged(&self) -> Result<()> {
        ensure!(
            self.dirs == (directory(&self.base)?, directory(&self.menu)?)
                && self.program == executable(&self.app)?
                && Entry::read(&self.launcher())? == self.original,
            "Installation changed while updating"
        );
        Ok(())
    }

    fn launcher(&self) -> PathBuf {
        self.menu.join(format!("{ID}.desktop"))
    }

    /// On Wayland, Plasma resolves the task icon via the desktop ID. Keep
    /// theme icons outside the signed version directories so installations
    /// remain byte-identical and the chosen color survives a version switch.
    pub(super) fn set_icon(&self, palette: u8, png: &[u8]) -> Result<()> {
        ensure!(palette <= 7, "Unknown palette");
        if palette != 0 {
            ensure!(!png.is_empty() && png.len() <= 256 * 1024, "Invalid icon");
            let dest = accent_path(&self.app, palette);
            match OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(&dest)
            {
                Ok(mut file) => {
                    let metadata = file.metadata()?;
                    ensure!(
                        metadata.is_file()
                            && metadata.nlink() == 1
                            && owned(&metadata)
                            && metadata.len() == png.len() as u64,
                        "Unexpected icon file"
                    );
                    let mut bytes = vec![0; png.len()];
                    file.read_exact(&mut bytes)?;
                    ensure!(bytes == png, "Icon file modified");
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    let mut temp = tempfile::Builder::new()
                        .prefix(".manga.")
                        .tempfile_in(&self.base)?;
                    temp.write_all(png)?;
                    temp.as_file().sync_all()?;
                    self.unchanged()?;
                    temp.persist_noclobber(dest)?;
                }
                Err(err) => return Err(err.into()),
            }
        }
        if self.palette == palette {
            return Ok(());
        }
        self.switch_launcher(&self.app, palette)
    }

    pub(super) fn publish(&self, next: &Path) -> Result<()> {
        self.switch_launcher(next, self.palette)
    }

    fn switch_launcher(&self, next: &Path, palette: u8) -> Result<()> {
        let mut file = tempfile::Builder::new()
            .prefix(".manga.")
            .tempfile_in(&self.menu)?;
        self.original.write_for(next, palette, &mut file)?;
        file.as_file().sync_all()?;
        let replacement = identity(&file.as_file().metadata()?);
        let menu = File::open(&self.menu)?;
        self.unchanged()?;
        let live = self.launcher();
        // EXCHANGE does not recreate a removed launcher. Retain the exchanged
        // entry until we know it belonged to this version, even if a concurrent
        // manual install changed it immediately after the final check above.
        let (_file, backup) = file.keep()?;
        if let Err(err) = rename(&backup, &live, libc::RENAME_EXCHANGE) {
            let _ = fs::remove_file(&backup);
            return Err(err.into());
        }
        if Entry::read(&backup).as_ref().ok() != Some(&self.original) {
            if fs::symlink_metadata(&live).is_ok_and(|m| identity(&m) == replacement) {
                rename(&backup, &live, libc::RENAME_EXCHANGE)?;
                let _ = fs::remove_file(backup);
            }
            bail!("Launcher was changed concurrently");
        }
        // The launcher is committed. Neither cleanup error should invalidate
        // the now-live directory or its executable.
        let _ = fs::remove_file(backup);
        let _ = menu.sync_all();
        Ok(())
    }
}
