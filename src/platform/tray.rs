//! Keep the network and media workers alive when the user closes the window.
//! An explicit quit follows the normal eframe exit path, including staged updates.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{path::Path, ptr};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Shell::*, WindowsAndMessaging::*},
};

const ICON: usize = 1;
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
const SHOW: u32 = WM_APP + 0x365;
const OPEN: usize = 0x4D01;
const QUIT: usize = 0x4D02;
const MIC: usize = 0x4D03;
const SOUND: usize = 0x4D04;
const LEAVE: usize = 0x4D05;
static IN_CALL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const PROFILE: *const u16 = windows_sys::w!("Manga.Desktop.Profile");

pub struct Tray(HWND, u8);

impl Tray {
    pub fn update(&mut self, in_call: bool) {
        let language = moxim::i18n::language();
        if self.1 != language && register(self.0) {
            self.1 = language;
        }
        IN_CALL.store(in_call, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn hide(&self) -> bool {
        // Queue the same close action used by Alt+F4, outside the drawing pass.
        unsafe { PostMessageW(self.0, WM_SYSCOMMAND, SC_CLOSE as usize, 0) != 0 }
    }
}

// Match only a window using the same local profile, even if two copies have
// the same title. The value is a tag, never a pointer or a filesystem path.
fn profile_tag(dir: &Path) -> usize {
    let hash = blake3::hash(dir.as_os_str().as_encoded_bytes());
    usize::from_le_bytes(hash.as_bytes()[..size_of::<usize>()].try_into().unwrap()).max(1)
}

pub(super) fn reopen(dir: &Path) -> bool {
    let tag = profile_tag(dir);
    // SAFETY: the strings are static and NUL-terminated. Send the command
    // to the owner thread so restoring a hidden window never blocks launch.
    unsafe {
        for title in [
            windows_sys::w!("Manga"),
            windows_sys::w!("Manga · Servidor P2P"),
        ] {
            let mut window = ptr::null_mut();
            loop {
                window = FindWindowExW(ptr::null_mut(), window, ptr::null(), title);
                if window.is_null() {
                    break;
                }
                if GetPropW(window, PROFILE) as usize == tag {
                    let mut pid = 0;
                    GetWindowThreadProcessId(window, &mut pid);
                    if pid != 0 {
                        AllowSetForegroundWindow(pid);
                    }
                    return PostMessageW(window, WM_COMMAND, OPEN, 0) != 0;
                }
            }
        }
    }
    false
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ICON as u32,
        ..Default::default()
    }
}

fn register(hwnd: HWND) -> bool {
    let mut icon = data(hwnd);
    icon.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
    icon.uCallbackMessage = SHOW;
    for (out, unit) in icon
        .szTip
        .iter_mut()
        .zip(moxim::i18n::tr("Manga · Clique para abrir").encode_utf16())
    {
        *out = unit;
    }
    // SAFETY: group 1 is an embedded icon, shared for the module lifetime.
    unsafe {
        let module = GetModuleHandleW(ptr::null());
        if module.is_null() {
            return false;
        }
        icon.hIcon = LoadImageW(
            module,
            ICON as *const u16,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_SHARED,
        );
        !icon.hIcon.is_null()
            && (Shell_NotifyIconW(NIM_MODIFY, &icon) != 0 || Shell_NotifyIconW(NIM_ADD, &icon) != 0)
    }
}

fn show(hwnd: HWND) {
    // SAFETY: only called for the live, subclassed window on its owner thread.
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else if IsWindowVisible(hwnd) == 0 {
            ShowWindow(hwnd, SW_SHOW);
        }
        SetForegroundWindow(hwnd);
    }
}

fn menu(hwnd: HWND) {
    // SAFETY: the popup has no submenus or borrowed item data. Windows posts
    // WM_COMMAND to this window for a selection and nothing on dismissal.
    unsafe {
        let mut at = POINT::default();
        if GetCursorPos(&mut at) == 0 {
            return;
        }
        let popup = CreatePopupMenu();
        if popup.is_null() {
            return;
        }
        AppendMenuW(
            popup,
            MF_STRING,
            OPEN,
            super::wide(moxim::i18n::tr("&Abrir Manga")).as_ptr(),
        );
        if IN_CALL.load(std::sync::atomic::Ordering::Relaxed) {
            for (id, title) in [
                (MIC, "Microfone"),
                (SOUND, "Som da chamada"),
                (LEAVE, "Sair da chamada"),
            ] {
                AppendMenuW(
                    popup,
                    MF_STRING,
                    id,
                    super::wide(moxim::i18n::tr(title)).as_ptr(),
                );
            }
        }
        AppendMenuW(popup, MF_SEPARATOR, 0, ptr::null());
        AppendMenuW(
            popup,
            MF_STRING,
            QUIT,
            super::wide(moxim::i18n::tr("&Sair do Manga")).as_ptr(),
        );
        SetMenuDefaultItem(popup, OPEN as u32, 0);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(
            popup,
            TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            at.x,
            at.y,
            0,
            hwnd,
            ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(popup);
    }
}

unsafe extern "system" fn message(
    hwnd: HWND,
    event: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    created: usize,
) -> LRESULT {
    // SAFETY: installed on the owner thread. No Rust borrow crosses a callback.
    unsafe {
        match event {
            SHOW if w == ICON => {
                match l as u32 {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK | NIN_SELECT | NIN_KEYSELECT
                    | NIN_BALLOONUSERCLICK => show(hwnd),
                    WM_RBUTTONUP | WM_CONTEXTMENU => menu(hwnd),
                    _ => {}
                }
                return 0;
            }
            WM_COMMAND if l == 0 && w == OPEN => {
                show(hwnd);
                return 0;
            }
            WM_COMMAND if l == 0 && matches!(w, MIC | SOUND | LEAVE) => {
                super::request_tray(match w {
                    MIC => super::TrayRequest::Microphone,
                    SOUND => super::TrayRequest::Headphones,
                    _ => super::TrayRequest::Leave,
                });
                show(hwnd);
                return 0;
            }
            WM_COMMAND if l == 0 && w == QUIT => {
                // Bypass just our own close handler, never the winit event loop.
                return DefSubclassProc(hwnd, WM_CLOSE, 0, 0);
            }
            // Preserve the external WM_CLOSE contract for unattended --p2p sessions.
            WM_CLOSE | WM_SYSCOMMAND
                if (event == WM_CLOSE && id == 1)
                    || (event == WM_SYSCOMMAND && w as u32 & 0xfff0 == SC_CLOSE) =>
            {
                // Never strand a hidden process if Explorer is unavailable.
                let command = if register(hwnd) { SW_HIDE } else { SW_MINIMIZE };
                ShowWindow(hwnd, command);
                return 0;
            }
            WM_NCDESTROY => {
                Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
                RemovePropW(hwnd, PROFILE);
                RemoveWindowSubclass(hwnd, Some(message), id);
            }
            _ if created != 0
                && event as usize == created
                && !register(hwnd)
                && IsWindowVisible(hwnd) == 0 =>
            {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, event, w, l)
    }
}

pub fn install(window: &impl HasWindowHandle, dir: &Path, unattended: bool) -> Option<Tray> {
    let RawWindowHandle::Win32(win) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    let hwnd = win.hwnd.get() as HWND;
    // SAFETY: creation runs on the root window thread. The subclass carries
    // only an integer message ID. WM_NCDESTROY removes the icon and property.
    unsafe {
        let restart = RegisterWindowMessageW(windows_sys::w!("TaskbarCreated"));
        let id = if unattended { 2 } else { 1 };
        if SetWindowSubclass(hwnd, Some(message), id, restart as usize) == 0 {
            return None;
        }
        SetPropW(hwnd, PROFILE, ptr::without_provenance_mut(profile_tag(dir)));
        register(hwnd);
    }
    Some(Tray(hwnd, moxim::i18n::language()))
}
