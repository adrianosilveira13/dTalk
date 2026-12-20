//! The Linux desktop keeps the same profile layout inside the user's XDG data root.
use super::Guide;
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    os::unix::{
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        net::UnixDatagram,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        OnceLock,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, SystemTime},
};

mod launcher;
pub use launcher::Launcher;
mod tray;
pub use tray::{Tray, install as install_tray};
mod shortcuts;
pub use shortcuts::GameKeys;

pub(super) const APP_ID: &str = "io.github.adrianosilveira13.Manga";
pub struct Instance(fs::File);

impl Drop for Instance {
    fn drop(&mut self) {
        // Unlock explicitly. A concurrent spawn may briefly inherit another
        // descriptor referring to this file between fork and exec.
        let _ = self.0.unlock();
    }
}

pub(super) fn data_root() -> Result<PathBuf> {
    let absolute = |var| {
        env::var_os(var)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    absolute("XDG_DATA_HOME")
        .or_else(|| absolute("HOME").map(|p| p.join(".local/share")))
        .context("Pasta de dados do usuário indisponível.")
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
    if instance.is_none() {
        let _ = UnixDatagram::unbound()?.send_to(b"open", dir.join(".desktop.sock"));
    }
    Ok(instance)
}

pub(in crate::platform) fn exclusive(key: peer_rooms::PublicKey) -> Result<Instance> {
    let root = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or(data_root()?)
        .join(APP_ID);
    private_dir(&root)?;
    let name = format!("{}.lock", blake3::hash(key.as_bytes()).to_hex());
    lock(&root.join(name))?
        .context("Este servidor já está em uso. Volte a ele pela barra superior.")
}

pub fn report(detail: &str) {
    show_error(super::startup_message(detail));
}

// Only pass UI strings here. Raw errors can include local paths or room data.
fn show_error(detail: &str) {
    eprintln!("Manga · {detail}");
    if !(cfg!(debug_assertions) && env::args().any(|v| v == "--qa"))
        && (env::var_os("DISPLAY").is_some() || env::var_os("WAYLAND_DISPLAY").is_some())
    {
        let _ = Command::new("kdialog")
            .args(["--title", "Manga", "--error", detail])
            .stdin(Stdio::null())
            .status();
    }
}

pub(super) fn open(path: &Path) -> Result<()> {
    let mut child = Command::new("xdg-open")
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

pub fn open_guide(page: Guide) -> Result<()> {
    let exe = env::current_exe()?;
    let name = match page {
        Guide::Setup => "linux.md",
        Guide::Metrics => "metricas.md",
    };
    let file = exe
        .ancestors()
        .skip(1)
        .take(3)
        .map(|parent| parent.join("docs/pt-BR").join(name))
        .find(|path| path.is_file())
        .context("Guia local ausente. Extraia o pacote completo do Manga.")?;
    open(&file)
}

pub fn animations_enabled() -> bool {
    let Some(home) = env::var_os("HOME") else {
        return true;
    };
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(home).join(".config"));
    let value = fs::read_to_string(config.join("kdeglobals"))
        .ok()
        .and_then(|s| {
            s.lines().find_map(|line| {
                line.strip_prefix("AnimationDurationFactor=")?
                    .parse::<f32>()
                    .ok()
            })
        });
    value != Some(0.)
}

pub(super) fn fit_screen(size: &mut [f32; 2]) -> f32 {
    // winit constrains the initial bounds using the compositor's monitor scale.
    *size = [1200., 740.];
    1.
}

fn local_time(ms: u64) -> Option<libc::tm> {
    let seconds: libc::time_t = (ms / 1000).try_into().ok()?;
    let mut result = std::mem::MaybeUninit::uninit();
    // SAFETY: localtime_r initializes the entire output on success.
    unsafe {
        (!libc::localtime_r(&seconds, result.as_mut_ptr()).is_null()).then(|| result.assume_init())
    }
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

// Desktop-wide idle time only. The network worker always gets a nonblocking read.
pub fn away() -> Option<bool> {
    static START: OnceLock<()> = OnceLock::new();
    static STATE: AtomicU8 = AtomicU8::new(0);
    START.get_or_init(|| {
        std::thread::spawn(|| {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(async {
                use ashpd::zbus::{Connection, Proxy};
                let Ok(bus) = Connection::session().await else {
                    return;
                };
                let Ok(screen) = Proxy::new(
                    &bus,
                    "org.freedesktop.ScreenSaver",
                    "/ScreenSaver",
                    "org.freedesktop.ScreenSaver",
                )
                .await
                else {
                    return;
                };
                loop {
                    let idle: Result<u32, _> = screen.call("GetSessionIdleTime", &()).await;
                    STATE.store(
                        idle.map_or(0, |seconds| if seconds >= 300 { 2 } else { 1 }),
                        Ordering::Relaxed,
                    );
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            });
        });
    });
    match STATE.load(Ordering::Relaxed) {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

pub mod updates {
    use super::{Instance, show_error};
    use moxim::{i18n::tr, updates::Staged};
    use std::{os::unix::process::CommandExt, process::Command, sync::Mutex};

    pub use moxim::updates::linux::installed;

    // One desktop per process. Hand off only a verified download, never a path
    // from command-line arguments, a shared room, or the previous session.
    static PENDING: Mutex<Option<(Box<Staged>, bool)>> = Mutex::new(None);

    pub fn guide_available() -> bool {
        true
    }

    pub fn schedule(staged: Box<Staged>, restart: bool) {
        *PENDING.lock().unwrap() = Some((staged, restart));
    }

    pub(in crate::platform) fn finish(instance: Option<Instance>) {
        let Some((staged, restart)) = PENDING.lock().unwrap().take() else {
            return;
        };
        // Keep the profile lock through extraction and the atomic menu switch.
        // The window, tray socket, voice and worker threads have already closed.
        let Ok(executable) = staged.install_linux() else {
            show_error(tr(
                "Não foi possível instalar a atualização. Abra o Manga pelo menu e tente de novo em Configurações → Atualizações.",
            ));
            return;
        };
        if restart {
            drop(instance);
            // Replace this process instead of opening a second instance that
            // could race the old one or be terminated with its systemd scope.
            let _ = Command::new(executable).exec();
            show_error(tr(
                "Atualização instalada. Abra o Manga pelo menu de aplicativos para continuar.",
            ));
        }
    }
}

// Source previews and selection are delegated to the compositor on Linux.
pub mod previews {
    pub struct Host;
    impl Host {
        pub fn new(_: &eframe::Frame) -> Option<Self> {
            None
        }
    }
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
