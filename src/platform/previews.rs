//! Local-only previews. DWM composes window thumbnails directly into the
//! picker. Only the visible monitor cards need a small GDI copy.
use eframe::egui::{ColorImage, Rect, Vec2};
use moxim::media::sources::Target;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{HWND, RECT, SIZE},
    Graphics::{Dwm::*, Gdi::*},
    UI::WindowsAndMessaging::*,
};

mod identity;
pub use identity::identify;

#[derive(Clone, Copy)]
pub struct Host(isize);

impl Host {
    pub fn new(frame: &eframe::Frame) -> Option<Self> {
        match frame.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(w) => Some(Self(w.hwnd.get())),
            _ => None,
        }
    }

    pub fn visible(self) -> bool {
        // SAFETY: USER32 checks the borrowed window handle.
        unsafe { IsWindowVisible(self.0 as HWND) != 0 && IsIconic(self.0 as HWND) == 0 }
    }
}

mod thumbnail;
pub use thumbnail::{RADIUS, Thumbnail, cover};

pub fn monitor(handle: u64) -> Option<MONITORINFO> {
    let mut m = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: GetMonitorInfoW validates the handle and initializes this buffer.
    (unsafe { GetMonitorInfoW(handle as HMONITOR, &mut m) } != 0).then_some(m)
}

pub fn screen(host: Host, handle: u64) -> Option<ColorImage> {
    let r = monitor(handle)?.rcMonitor;
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    if width <= 0 || height <= 0 || !host.visible() {
        return None;
    }
    let factor = (480. / width as f32).min(300. / height as f32);
    let w = (factor * width as f32).round() as i32;
    let h = (factor * height as f32).round() as i32;
    bitmap(w, h, true, |dc| {
        // SAFETY: each DC belongs to this worker. Never use CAPTUREBLT
        // or try another capture method if the desktop is unavailable.
        unsafe {
            let from = GetDC(null_mut());
            if from.is_null() {
                return false;
            }
            SetStretchBltMode(dc, HALFTONE);
            SetBrushOrgEx(dc, 0, 0, null_mut());
            let ok = StretchBlt(dc, 0, 0, w, h, from, r.left, r.top, width, height, SRCCOPY);
            ReleaseDC(null_mut(), from);
            ok != 0
        }
    })
}

fn bitmap(w: i32, h: i32, opaque: bool, draw: impl FnOnce(HDC) -> bool) -> Option<ColorImage> {
    if !(1..=480).contains(&w) || !(1..=300).contains(&h) {
        return None;
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    // SAFETY: a top-down uncompressed 32-bit DIB has a stride of w * 4.
    // Access the bytes only after flushing GDI and before deleting the DIB.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let image = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if image.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, image);
        let len = (w * h * 4) as usize;
        std::ptr::write_bytes(bits.cast::<u8>(), 0, len);
        let mut bytes = None;
        if !old.is_null() && draw(dc) && GdiFlush() != 0 {
            let mut buf = std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec();
            let mask = !opaque && buf.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
            for p in buf.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
                if opaque || (mask && p[..3] != [0; 3]) {
                    p[3] = 255;
                }
            }
            bytes = Some(buf);
        }
        SelectObject(dc, old);
        DeleteObject(image);
        DeleteDC(dc);
        bytes.map(|rgba| ColorImage::from_rgba_premultiplied([w as usize, h as usize], &rgba))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Reads connected displays into bounded buffers, never stores or transmits pixels"]
    fn monitor_frames_stay_local_and_preserve_aspect() {
        // SAFETY: the desktop HWND is used only for the visibility guard.
        let host = Host(unsafe { GetDesktopWindow() } as isize);
        let mut count = 0;
        for source in moxim::media::sources::list() {
            let Target::Monitor { handle } = source.target else {
                continue;
            };
            for _ in 0..2 {
                let image = screen(host, handle).expect("no monitor frame");
                let [w, h] = image.resolution();
                assert!((1..=480).contains(&w) && (1..=300).contains(&h));
                let aspect = source.width as f64 / source.height as f64;
                assert!((w as f64 / h as f64 - aspect).abs() < 0.02);
                assert!(image.pixels().iter().all(|p| p.a() == 255));
            }
            count += 1;
        }
        assert!(count > 0);
        assert!(screen(host, 0).is_none());
    }
}
