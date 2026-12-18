//! Enumerate windows only while the local picker is open.
//! Check each HWND against its PID before capture. Never send it over the network.
use std::{mem::size_of, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::{
        Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        Gdi::*,
    },
    UI::WindowsAndMessaging::*,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    Window { handle: u64, pid: u32 },
    Monitor { handle: u64 },
    Demo,
}

#[derive(Clone, Debug)]
pub struct Source {
    pub target: Target,
    pub label: String,
    pub width: i32,
    pub height: i32,
}

impl Target {
    /// Recheck a selection immediately before preview or sharing. Unlike an
    /// ongoing capture, a new selection must be visible and not minimized.
    pub fn selectable(self) -> bool {
        if !self.available() {
            return false;
        }
        let Self::Window { handle, .. } = self else {
            return true;
        };
        let h = handle as HWND;
        // SAFETY: all APIs validate the handle, which may already be stale.
        unsafe { IsWindowVisible(h) != 0 && IsIconic(h) == 0 && !protected(h) }
    }

    pub fn available(self) -> bool {
        match self {
            Target::Demo => true,
            Target::Monitor { handle } => {
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                // SAFETY: GetMonitorInfo validates the handle. info has the required size and alignment.
                unsafe { GetMonitorInfoW(handle as HMONITOR, &mut info) != 0 }
            }
            Target::Window { handle, pid } => {
                let mut current = 0u32;
                // SAFETY: the API handles stale HWNDs and borrows the pointer only for the call.
                unsafe {
                    GetWindowThreadProcessId(handle as HWND, &mut current) != 0 && current == pid
                }
            }
        }
    }
}

fn protected(h: HWND) -> bool {
    let mut flag = 0;
    // SAFETY: a top-level window may opt out of capture. DWM enforces
    // this too on windows where the affinity query is unavailable.
    unsafe { GetWindowDisplayAffinity(h, &mut flag) != 0 && flag != WDA_NONE }
}

pub fn list() -> Vec<Source> {
    let mut sources: Vec<Source> = vec![];
    // SAFETY: enumeration is synchronous and does not retain LPARAM.
    // Only the callbacks access the vector during each call.
    unsafe {
        let data = &mut sources as *mut _ as LPARAM;
        EnumDisplayMonitors(null_mut(), std::ptr::null(), Some(monitor), data);
        EnumWindows(Some(window), data);
    }
    sources
}

unsafe extern "system" fn monitor(h: HMONITOR, _: HDC, rect: *mut RECT, ctx: LPARAM) -> i32 {
    // SAFETY: EnumDisplayMonitors and list() guarantee these pointers.
    unsafe {
        let list = &mut *(ctx as *mut Vec<Source>);
        let r = *rect;
        list.push(Source {
            target: Target::Monitor { handle: h as u64 },
            label: format!("Tela {}", list.len() + 1),
            width: r.right - r.left,
            height: r.bottom - r.top,
        });
    }
    1
}

unsafe extern "system" fn window(h: HWND, ctx: LPARAM) -> i32 {
    // SAFETY: this callback owns the buffers and passes explicit lengths.
    unsafe {
        if IsWindowVisible(h) == 0
            || IsIconic(h) != 0
            || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
        {
            return 1;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == 0 || pid == std::process::id() {
            return 1;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast(),
            4,
        );
        let mut rect = RECT::default();
        if cloaked != 0
            || protected(h)
            || GetWindowRect(h, &mut rect) == 0
            || rect.right - rect.left < 96
            || rect.bottom - rect.top < 64
        {
            return 1;
        }
        let mut title = [0u16; 512];
        let n = GetWindowTextW(h, title.as_mut_ptr(), title.len() as i32);
        if n <= 0 {
            return 1;
        }
        let label = String::from_utf16_lossy(&title[..n as usize]);
        if label.trim().is_empty() || label == "Program Manager" {
            return 1;
        }
        let list = &mut *(ctx as *mut Vec<Source>);
        list.push(Source {
            target: Target::Window {
                handle: h as u64,
                pid,
            },
            label,
            width: rect.right - rect.left,
            height: rect.bottom - rect.top,
        });
    }
    1
}
