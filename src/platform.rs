#[cfg(windows)]
use anyhow::ensure;
use anyhow::{Context, Result};
use eframe::egui;
use std::{env, io::Read, path::PathBuf};
#[cfg(windows)]
use std::{
    os::windows::{
        io::{FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    process::{Command, Stdio},
};
#[cfg(windows)]
use windows_sys::Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::*};
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use unix::*;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(windows)]
mod activity;
#[cfg(windows)]
pub use activity::away;
mod links;
pub use links::{PackageLink, open_chat_link};
mod diagnostics;
pub use diagnostics::{ReportExport, SavedReport};
pub mod brand;
pub mod entry;
pub mod peers;
#[cfg(windows)]
pub mod previews;
mod protection;
pub mod quality;
mod resources;
pub use resources::Sampler;
#[cfg(windows)]
mod shortcuts;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
pub use tray::{Tray, install as install_tray};
#[cfg(windows)]
pub mod updates;
#[cfg(windows)]
pub use shortcuts::GameKeys;

// One interactive desktop per process. Tray requests only show UI.
// Switching audio, accepting a device or leaving a call requires the user.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayRequest {
    Microphone = 1,
    Headphones = 2,
    Leave = 3,
}

static TRAY_REQUEST: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
pub fn request_tray(action: TrayRequest) {
    TRAY_REQUEST.store(action as u8, std::sync::atomic::Ordering::Release);
}
pub fn next_tray_request() -> Option<TrayRequest> {
    match TRAY_REQUEST.swap(0, std::sync::atomic::Ordering::AcqRel) {
        1 => Some(TrayRequest::Microphone),
        2 => Some(TrayRequest::Headphones),
        3 => Some(TrayRequest::Leave),
        _ => None,
    }
}

pub type Prepared = (peer_rooms::Device, Option<Instance>);

#[cfg(windows)]
/// Follow the Windows animation effects setting, including changes made while running.
pub fn animations_enabled() -> bool {
    let mut enabled = 1i32;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes a single Win32 BOOL.
    unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0);
    }
    enabled != 0
}

pub struct Launch {
    pub dir: PathBuf,
    pub peer: Option<Prepared>,
    pub qa: bool,
    pub open_audio: bool,
    pub zoom: f32,
}
pub enum Guide {
    Setup,
    Metrics,
}
#[cfg(windows)]
pub fn open_guide(page: Guide) -> Result<()> {
    let exe = env::current_exe()?.with_file_name("GuiaManga.exe");
    ensure!(
        exe.is_file(),
        "GuiaManga.exe ausente. Extraia o pacote completo do Manga."
    );
    Command::new(exe)
        .arg(match page {
            Guide::Setup => "--p2p",
            Guide::Metrics => "--metricas",
        })
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("Não foi possível abrir o guia local.")?;
    Ok(())
}
#[cfg(windows)]
pub fn show_folder(path: &std::path::Path) -> Result<()> {
    let windows = PathBuf::from(env::var_os("WINDIR").context("Windows indisponível")?);
    ensure!(path.is_dir(), "Pasta local indisponível.");
    Command::new(windows.join("explorer.exe"))
        .arg(path)
        .spawn()?;
    Ok(())
}
#[cfg(windows)]
pub fn packages(dir: &std::path::Path) -> Result<()> {
    let windows = PathBuf::from(env::var_os("WINDIR").context("Windows indisponível")?);
    let folder = dir.join("Pacotes");
    ensure!(folder.is_dir(), "A pasta de pacotes não está disponível.");
    let setup = folder.join(concat!(
        "Manga-Setup-",
        env!("CARGO_PKG_VERSION"),
        "-x64.exe"
    ));
    let mut explorer = Command::new(windows.join("explorer.exe"));
    if setup.is_file() {
        explorer.arg("/select,").arg(setup);
    } else {
        explorer.arg(folder);
    }
    explorer.spawn()?;
    Ok(())
}

#[cfg(windows)]
fn fit_screen(size: &mut [f32; 2]) -> f32 {
    let mut r = RECT::default();
    // SAFETY: the query writes only to our local RECT. Before the window opens,
    // the work area is already expressed in logical Windows coordinates.
    if unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0) } == 0 {
        return 1.;
    }
    let w = (r.right - r.left) as f32 - 14.;
    let h = (r.bottom - r.top) as f32 - 14.;
    if w < 640. || h < 420. {
        return 1.;
    }
    size[0] = size[0].min(w);
    size[1] = size[1].min(h);
    (w / 930.).min(h / 610.).min(1.)
}
pub struct Network {
    pub name: String,
    pub ip: String,
}

pub fn interfaces() -> Vec<Network> {
    let mut options = Vec::new();
    for nic in if_addrs::get_if_addrs().unwrap_or_default() {
        let ip = nic.ip();
        if matches!(ip, std::net::IpAddr::V4(v4) if v4.is_private())
            && !nic.is_loopback()
            && !matches!(nic.oper_status, if_addrs::IfOperStatus::Down)
        {
            options.push(Network {
                ip: ip.to_string(),
                name: nic.name,
            });
        }
    }
    options.sort_by_key(|o| {
        let n = o.name.to_lowercase();
        let virtual_nic = [
            "vethernet",
            "virtual",
            "vpn",
            "wsl",
            "nord",
            "hyper-v",
            "docker",
            "vmware",
        ]
        .iter()
        .any(|s| n.contains(s));
        (virtual_nic, !o.ip.starts_with("192.168."), o.ip.clone())
    });
    options.dedup_by(|a, b| a.ip == b.ip);
    options
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
#[cfg(windows)]
pub fn report(detail: &str) {
    let detail = startup_message(detail);
    eprintln!("Manga · {detail}");
    if cfg!(debug_assertions) && env::args().any(|s| s == "--qa") {
        return;
    }
    // SAFETY: the NUL-terminated UTF-16 buffers outlive the call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(detail).as_ptr(),
            wide("Manga").as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}
// Windows closes the non-owned mutex on the last handle. It is safe for
// the network worker to hold and release it after the last vault write.
#[cfg(windows)]
type Instance = OwnedHandle;
#[cfg(windows)]
fn single_instance(dir: &std::path::Path) -> Result<Option<Instance>> {
    // SAFETY: the mutex is local to the session and user. Only our window is affected.
    unsafe {
        // Use the original mutex when both client generations share a vault.
        let product = if dir.ends_with("Fluxo") {
            "Fluxo"
        } else if dir.ends_with("Moxim") {
            "Moxim"
        } else {
            "Manga"
        };
        let h = CreateMutexW(
            std::ptr::null(),
            0,
            wide(&format!(
                "Local\\{product}.Native.{}",
                blake3::hash(dir.as_os_str().as_encoded_bytes()).to_hex()
            ))
            .as_ptr(),
        );
        ensure!(!h.is_null(), "Não foi possível iniciar o aplicativo.");
        let already = GetLastError() == ERROR_ALREADY_EXISTS;
        let handle = Instance::from_raw_handle(h);
        if already {
            if tray::reopen(dir) {
                return Ok(None);
            }
            let mut window = FindWindowW(std::ptr::null(), wide("Manga").as_ptr());
            if window.is_null() {
                window = FindWindowW(std::ptr::null(), wide("Moxim").as_ptr());
            }
            if window.is_null() && product == "Fluxo" {
                window = FindWindowW(std::ptr::null(), wide("Fluxo").as_ptr());
            }
            if !window.is_null() {
                if IsIconic(window) != 0 {
                    ShowWindow(window, SW_RESTORE);
                }
                SetForegroundWindow(window);
            }
            Ok(None)
        } else {
            Ok(Some(handle))
        }
    }
}
// Never forward an error chain, OS path or command argument to stderr, a
// desktop notification, a dialog process or the Windows event history.
fn startup_message(detail: &str) -> &'static str {
    if detail.contains("cofre")
        || detail.contains("perfil protegido")
        || detail.contains("conta atual do Windows")
    {
        moxim::i18n::tr(
            "Não foi possível abrir o perfil protegido. Desbloqueie o cofre ou use a conta original. Se perdeu a chave, restaure uma cópia em outro perfil.",
        )
    } else if detail.contains("preferências salvas") {
        moxim::i18n::tr("Não foi possível ler as preferências. O perfil original foi mantido.")
    } else if detail.contains("OpenGL") || detail.contains("EGL") {
        moxim::i18n::tr(
            "Não foi possível abrir a janela do Manga. Verifique o suporte gráfico e tente de novo.",
        )
    } else {
        moxim::i18n::tr(
            "Não foi possível iniciar o Manga. Feche outras instâncias e tente de novo.",
        )
    }
}

#[test]
fn startup_failures_do_not_disclose_the_error_chain() {
    for context in ["cofre", "preferências salvas", "EGL", "falha"] {
        let secret = "P2PN1-fixture /home/visitante/conta 192.0.2.2";
        let text = startup_message(&format!("{context}: {secret}"));
        for value in secret.split_whitespace() {
            assert!(!text.contains(value));
        }
    }
}

#[cfg(debug_assertions)]
fn preview_room(vault: &peers::LocalVault) -> Result<entry::Request> {
    // Review mode may reopen only the selected loopback QA server.
    let mut room = Vec::new();
    std::fs::File::open(vault.0.join("qa-review-room"))?
        .take(33)
        .read_to_end(&mut room)?;
    let info = vault
        .saved()?
        .0
        .into_iter()
        .find(|info| {
            info.server.as_bytes().as_slice() == room
                && info.local.ip.is_loopback()
                && info.network.is_none()
                && info.policy == peer_rooms::Policy::Isolated
        })
        .context("Servidor de demonstração indisponível.")?;
    Ok(entry::Request::saved(&info))
}

pub fn run() -> Result<()> {
    #[cfg(not(debug_assertions))]
    std::panic::set_hook(Box::new(|_| {
        eprintln!("Manga · Uma falha interna interrompeu esta operação.");
    }));
    let args: Vec<_> = env::args().collect();
    let qa = cfg!(debug_assertions) && args.iter().any(|s| s == "--qa");
    let is_peer = args.iter().any(|s| s == "--p2p");
    #[cfg(debug_assertions)]
    if !qa
        && env::current_exe()?
            .file_stem()
            .is_some_and(|s| s == "Manga-QA")
    {
        anyhow::bail!("Abra Experimentar-Manga para usar a demonstração local.");
    }
    if args.iter().any(|v| v == "--version") {
        println!("Manga {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let local = data_root()?;
    #[cfg(windows)]
    let local = PathBuf::from(env::var_os("LOCALAPPDATA").context("Perfil local indisponível.")?);
    let mut dir = if qa {
        local.join("MoximStudio-QA")
    } else {
        moxim::profile_path::location(&local)
    };
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    private_dir(&dir)?;
    let _instance = if qa {
        None
    } else {
        let Some(instance) = single_instance(&dir)? else {
            return Ok(());
        };
        Some(instance)
    };
    if qa {
        if let Some(test) = args.iter().find_map(|s| s.strip_prefix("--test=")) {
            match test {
                "p2p-host" | "p2p-source" | "p2p-sink" | "p2p-cross" => dir.push(test),
                "p2p-sink-saved" => dir.push("p2p-sink"),
                _ => {}
            }
        }
        std::fs::create_dir_all(&dir)?;
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    protection::init(&dir, qa)?;
    #[cfg(debug_assertions)]
    let review = qa
        && args.iter().any(|arg| {
            matches!(
                arg.as_str(),
                "--test=p2p-chat-review" | "--test=p2p-chat-review-test"
            )
        });
    #[cfg(not(debug_assertions))]
    let review = false;
    let vault = peers::LocalVault(dir.clone());
    let request = if is_peer && !review {
        let mut raw = Vec::new();
        std::io::stdin().take(16384).read_to_end(&mut raw)?;
        Some(
            serde_json::from_slice::<entry::Request>(&raw)
                .context("Dados de entrada P2P inválidos.")?,
        )
    } else {
        None
    };
    #[cfg(debug_assertions)]
    let request = if review {
        Some(preview_room(&vault)?)
    } else {
        request
    };
    let peer = request.map(|r| r.prepare(vault, qa)).transpose()?;
    let title = if peer.is_some() {
        "Manga · Servidor P2P"
    } else {
        "Manga"
    };
    let icon = brand::icon(brand::DEFAULT);
    let mut size = [1380., 860.];
    let preview = qa && (review || args.iter().any(|arg| arg == "--test=p2p-chat-preview"));
    if qa
        && let Some(arg) = args.iter().find_map(|a| a.strip_prefix("--size="))
        && let Some((w, h)) = arg.split_once('x')
    {
        size = [w.parse()?, h.parse()?];
    }
    let zoom = if qa && !(cfg!(windows) && preview) {
        1.
    } else {
        fit_screen(&mut size)
    };
    let viewport = egui::ViewportBuilder::default()
        .with_title(title)
        .with_icon(icon)
        .with_inner_size(size)
        .with_min_inner_size([930. * zoom, 610. * zoom])
        .with_decorations(cfg!(target_os = "macos"))
        .with_title_shown(!cfg!(target_os = "macos"))
        .with_resizable(true)
        .with_active(!qa || preview);
    #[cfg(target_os = "linux")]
    let viewport = viewport.with_app_id(linux::APP_ID);
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    let launch = Launch {
        open_audio: args.iter().any(|v| v == "--audio"),
        dir,
        peer,
        qa,
        zoom,
    };
    eframe::run_native(
        title,
        options,
        Box::new(move |cc| Ok(Box::new(crate::ui::Desktop::new(cc, launch)?))),
    )
    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    updates::finish(_instance);
    Ok(())
}

#[cfg(windows)]
pub fn day_number(ms: u64) -> Option<u32> {
    local_time(ms)
        .map(|t| u32::from(t.wYear) * 10_000 + u32::from(t.wMonth) * 100 + u32::from(t.wDay))
}
#[cfg(windows)]
pub fn formatted_time(ms: u64) -> String {
    local_time(ms).map_or_else(
        || "--:--".to_owned(),
        |v| format!("{:02}:{:02}", v.wHour, v.wMinute),
    )
}

#[cfg(windows)]
pub fn report_time(modified: std::time::SystemTime) -> String {
    let ms = modified
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    local_time(ms).map_or_else(
        || moxim::i18n::tr("Sem data").to_owned(),
        |v| {
            moxim::i18n::report_time(
                v.wDay.into(),
                v.wMonth.into(),
                v.wHour.into(),
                v.wMinute.into(),
            )
        },
    )
}

#[cfg(windows)]
fn local_time(ms: u64) -> Option<SYSTEMTIME> {
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ticks = ms.saturating_add(11644473600000).saturating_mul(10000);
    let time = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: both structures live on the stack. A null time zone selects
    // the current Windows setting.
    unsafe {
        if FileTimeToSystemTime(&time, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0
        {
            return Some(local);
        }
    }
    None
}
