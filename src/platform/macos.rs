//! AppKit actions run on the main event loop. The worker threads never own
//! AppKit objects, and global shortcuts are registered only during calls.
use super::{Guide, TrayRequest, request_tray, unix::open};
use anyhow::{Context, Result, ensure};
use eframe::egui::{Context as Ui, ViewportCommand};
use moxim::media::session::{Action, Session};
use parking_lot::Mutex;
use std::{
    env,
    ffi::{CString, c_char, c_void},
    path::{Path, PathBuf},
};

unsafe extern "C" {
    fn mg_report(message: *const c_char);
    fn mg_bounds(size: *mut f32);
    fn mg_watch_restore(view: *mut c_void, callback: extern "C" fn()) -> *mut c_void;
    fn mg_unwatch_restore(token: *mut c_void);
    fn mg_idle() -> f64;
    fn mg_animations() -> bool;
    fn mg_bind(callback: extern "C" fn(u32)) -> bool;
    fn mg_unbind();
    fn mg_menu(
        names: *const *const c_char,
        call: bool,
        callback: extern "C" fn(u32),
        pixels: *const u8,
    );
    fn mg_menu_remove();
}

pub(super) fn data_root() -> Result<PathBuf> {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .context("Pasta de dados do usuário indisponível.")?;
    Ok(home.join("Library/Application Support"))
}

pub fn report(detail: &str) {
    let text = super::startup_message(detail);
    eprintln!("Manga · {text}");
    if !(cfg!(debug_assertions) && env::args().any(|v| v == "--qa"))
        && let Ok(message) = CString::new(text)
    {
        unsafe { mg_report(message.as_ptr()) }
    }
}

pub fn open_guide(page: Guide) -> Result<()> {
    let name = match page {
        Guide::Setup => "Manga.txt",
        Guide::Metrics => "Metricas.txt",
    };
    let path = env::current_exe()?
        .parent()
        .and_then(Path::parent)
        .context("Guia indisponível.")?
        .join("Resources")
        .join(name);
    ensure!(path.is_file(), "Guia local indisponível.");
    open(&path)
}
pub fn animations_enabled() -> bool {
    unsafe { mg_animations() }
}
pub fn away() -> Option<bool> {
    Some(unsafe { mg_idle() } >= 300.)
}

pub(super) fn fit_screen(size: &mut [f32; 2]) -> f32 {
    *size = [1200., 740.];
    unsafe { mg_bounds(size.as_mut_ptr()) }
    (size[0] / 930.).min(size[1] / 610.).min(1.)
}

type Dispatch = Box<dyn Fn(Action) + Send>;
static DISPATCH: Mutex<Option<Dispatch>> = Mutex::new(None);
extern "C" fn shortcut(index: u32) {
    if let Some(send) = DISPATCH.lock().as_ref() {
        send(match index {
            0 => Action::ToggleMic,
            1 => Action::ToggleSound,
            2 => Action::StopOwnStream,
            _ => return,
        });
    }
}
pub struct GameKeys;
impl GameKeys {
    pub fn register(session: &Session) -> Result<Self> {
        ensure!(
            unsafe { mg_bind(shortcut) },
            "Atalho em uso. Os atalhos globais foram desativados."
        );
        *DISPATCH.lock() = Some(Box::new(session.control()));
        Ok(Self)
    }
}
impl Drop for GameKeys {
    fn drop(&mut self) {
        unsafe { mg_unbind() };
        DISPATCH.lock().take();
    }
}

static CONTEXT: Mutex<Option<Ui>> = Mutex::new(None);

// egui-winit 0.38 caches Minimized(true) after a native Dock restore on
// macOS. eframe skips App::ui until we clear the flag. Only do this once
// AppKit finishes restoring the window, never during the minimize animation.
extern "C" fn restored() {
    let ctx = CONTEXT.lock().clone();
    if let Some(ctx) = ctx {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    }
}

pub struct WindowEvents(*mut c_void);
impl WindowEvents {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        *CONTEXT.lock() = Some(cc.egui_ctx.clone());
        let token = match cc.window_handle().map(|h| h.as_raw()) {
            // SAFETY: creation and teardown run on the AppKit thread. AppKit
            // borrows the NSView only to look up the window being observed.
            Ok(RawWindowHandle::AppKit(view)) => unsafe {
                mg_watch_restore(view.ns_view.as_ptr(), restored)
            },
            _ => std::ptr::null_mut(),
        };
        Self(token)
    }
}
impl Drop for WindowEvents {
    fn drop(&mut self) {
        unsafe { mg_unwatch_restore(self.0) };
        CONTEXT.lock().take();
    }
}

use std::sync::atomic::{AtomicU32, Ordering};
static MENU_COMMAND: AtomicU32 = AtomicU32::new(0);
pub fn take_menu_command() -> u32 {
    MENU_COMMAND.swap(0, Ordering::AcqRel)
}
extern "C" fn menu(index: u32) {
    let Some(ctx) = CONTEXT.lock().clone() else {
        return;
    };
    match index {
        1 => request_tray(TrayRequest::Microphone),
        2 => request_tray(TrayRequest::Headphones),
        3 => request_tray(TrayRequest::Leave),
        4 => return ctx.send_viewport_cmd(ViewportCommand::Close),
        5 | 6 | 11 | 14 => MENU_COMMAND.store(index, Ordering::Release),
        _ => (),
    }
    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    ctx.request_repaint();
}

pub struct Tray(Option<(bool, u8, [u8; 3], bool)>);
impl Tray {
    pub fn update(&mut self, call: bool, color: [u8; 3], unread: bool) {
        let state = (call, moxim::i18n::language(), color, unread);
        if self.0 == Some(state) {
            return;
        }
        self.0 = Some(state);
        let names = [
            "Abrir Manga",
            "Microfone",
            "Som da chamada",
            "Sair da chamada",
            "Sair do Manga",
            "Ajustes…",
            "Buscar atualizações…",
            "Ocultar Manga",
            "Janela",
            "Fechar",
            "Minimizar",
            "Pesquisar no chat",
            "Tela cheia",
            "Ajuda",
            "Ajuda e atalhos",
        ]
        .map(|s| CString::new(moxim::i18n::tr(s)).unwrap_or_default());
        let icon = super::brand::unread(super::brand::small(color, 36, 36), unread);
        // SAFETY: AppKit copies all fifteen titles and the 36 x 36 RGBA icon.
        unsafe {
            mg_menu(
                names.each_ref().map(|s| s.as_ptr()).as_ptr(),
                call,
                menu,
                icon.rgba.as_ptr(),
            )
        }
    }
    pub fn hide(&self) -> bool {
        if let Some(ctx) = CONTEXT.lock().clone() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            return true;
        }
        false
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe { mg_menu_remove() }
    }
}
pub fn install_tray(_: &eframe::CreationContext<'_>, _: &Path, unattended: bool) -> Option<Tray> {
    (!unattended).then(|| Tray(None))
}

pub mod updates {
    use crate::platform::Instance;
    use moxim::{i18n::tr, updates::Staged};
    use std::{os::unix::process::CommandExt, process::Command, sync::Mutex};

    pub use moxim::updates::macos::installed;
    static PENDING: Mutex<Option<(Box<Staged>, bool)>> = Mutex::new(None);

    pub fn guide_available() -> bool {
        true
    }
    pub fn schedule(staged: Box<Staged>, restart: bool) {
        *PENDING.lock().unwrap() = Some((staged, restart));
    }

    // Only after the call, screen capture and window have shut down.
    pub(in crate::platform) fn finish(instance: Option<Instance>) {
        let Some((staged, restart)) = PENDING.lock().unwrap().take() else {
            return;
        };
        let Ok(executable) = staged.install_macos() else {
            super::report(tr(
                "Não foi possível instalar a atualização. Abra o Manga e tente novamente em Ajustes → Atualizações.",
            ));
            return;
        };
        if restart {
            drop(instance);
            let _ = Command::new(executable).exec();
            super::report(tr(
                "Atualização instalada. Abra o Manga pela pasta Aplicativos.",
            ));
        }
    }
}
pub mod previews {
    pub struct Host;
    impl Host {
        pub fn new(_: &eframe::Frame) -> Option<Self> {
            None
        }
    }
}

#[cfg(debug_assertions)]
pub fn qa_restore_from_dock() -> bool {
    unsafe extern "C" {
        fn mg_qa_restore() -> bool;
    }
    unsafe { mg_qa_restore() }
}

#[cfg(debug_assertions)]
pub fn qa_minimize(close: bool) {
    unsafe extern "C" {
        fn mg_qa_minimize(close: bool);
    }
    unsafe {
        mg_qa_minimize(close);
    }
}
