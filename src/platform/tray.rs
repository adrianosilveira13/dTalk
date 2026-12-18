//! Restore the existing desktop window from the Windows notification area.
//! Closing the main window still quits the app and removes its icon.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Shell::*, WindowsAndMessaging::*},
};

const ICON: usize = 1;
const SHOW: u32 = WM_APP + 0x365;

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ICON as u32,
        ..Default::default()
    }
}

fn add(hwnd: HWND) {
    let mut icon = data(hwnd);
    icon.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
    icon.uCallbackMessage = SHOW;
    for (out, unit) in icon.szTip.iter_mut().zip("Manga".encode_utf16()) {
        *out = unit;
    }
    // SAFETY: group 1 is embedded by the application resource compiler.
    // LR_SHARED keeps the icon owned by the module until process shutdown.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        if module.is_null() {
            return;
        }
        icon.hIcon = LoadImageW(
            module,
            ICON as *const u16,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_SHARED,
        );
        if !icon.hIcon.is_null() {
            Shell_NotifyIconW(NIM_ADD, &icon);
        }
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
    // SAFETY: the system invokes this on the UI thread, exclusively for the
    // subclassed window. No Rust object is borrowed across the callback.
    unsafe {
        match event {
            SHOW if w == ICON => {
                if matches!(l as u32, WM_LBUTTONUP | WM_LBUTTONDBLCLK | NIN_SELECT) {
                    if IsIconic(hwnd) != 0 {
                        ShowWindow(hwnd, SW_RESTORE);
                    }
                    SetForegroundWindow(hwnd);
                }
                return 0;
            }
            WM_NCDESTROY => {
                Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
                RemoveWindowSubclass(hwnd, Some(message), id);
            }
            _ if created != 0 && event as usize == created => add(hwnd),
            _ => {}
        }
        DefSubclassProc(hwnd, event, w, l)
    }
}

pub fn install(window: &impl HasWindowHandle) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let hwnd = win.hwnd.get() as HWND;
    // SAFETY: install during eframe creation on the owning thread. Explorer
    // broadcasts TaskbarCreated after restarting or rebuilding the taskbar.
    unsafe {
        let restart = RegisterWindowMessageW(windows_sys::w!("TaskbarCreated"));
        if SetWindowSubclass(hwnd, Some(message), SHOW as usize, restart as usize) != 0 {
            add(hwnd);
        }
    }
}
