//! Keep the network and media workers alive when the user closes the window.
//! An explicit quit follows the normal eframe exit path, including staged updates.
use super::brand;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{cell::RefCell, path::Path, ptr, rc::Rc};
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

// Only the root window installs this subclass. Its thread keeps the icon
// available when Explorer restarts, including while the window is hidden.
thread_local! {
    static IMAGE: RefCell<Option<Rc<WindowIcons>>> = const { RefCell::new(None) };
}

struct WindowIcons {
    taskbar: NativeIcon,
    tray: NativeIcon,
}

struct NativeIcon(HICON);

impl Drop for NativeIcon {
    fn drop(&mut self) {
        // SAFETY: exactly one NativeIcon owns each successful CreateIcon.
        unsafe {
            DestroyIcon(self.0);
        }
    }
}

fn themed_icon(color: [u8; 3], width: u32, height: u32, unread: bool) -> Option<NativeIcon> {
    let mut bgra = brand::unread(brand::small(color, width, height), unread).rgba;
    let width = width as usize;
    // CreateIcon's monochrome AND rows are padded to 16-bit boundaries.
    let stride = width.div_ceil(16) * 2;
    let mut mask = vec![0u8; stride * height as usize];
    for (i, pixel) in bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if pixel[3] == 0 {
            let x = i % width;
            mask[(i / width) * stride + x / 8] |= 0x80 >> (x % 8);
            pixel.fill(0);
        }
        pixel.swap(0, 2);
    }
    // SAFETY: both buffers have a complete row for every scan line.
    // CreateIcon copies them and returns an independently owned handle.
    let handle = unsafe {
        CreateIcon(
            ptr::null_mut(),
            width as i32,
            height as i32,
            1,
            32,
            mask.as_ptr(),
            bgra.as_ptr(),
        )
    };
    (!handle.is_null()).then(|| NativeIcon(handle))
}

fn set_color(hwnd: HWND, color: [u8; 3], unread: bool) {
    // SAFETY: the two metric queries require no input pointers.
    let (width, height) = unsafe { (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON)) };
    if let Some(tray) = themed_icon(
        color,
        width.clamp(16, 256) as u32,
        height.clamp(16, 256) as u32,
        unread,
    ) && let Some(taskbar) = themed_icon(color, 256, 256, unread)
    {
        // winit's set_window_icon updates ICON_SMALL only. Keep both large
        // icons alive across WM_SETICON, even if the window is reentered.
        let next = Rc::new(WindowIcons { taskbar, tray });
        let previous = IMAGE.replace(Some(next.clone()));
        // SAFETY: the window belongs to this thread and next owns the icon.
        unsafe {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, next.taskbar.0 as isize);
        }
        drop(previous);
    }
}

pub struct Tray {
    window: HWND,
    language: u8,
    color: [u8; 3],
    unread: bool,
    in_call: bool,
}

impl Tray {
    pub fn announce_chat(&self) {
        let mut icon = data(self.window);
        icon.uFlags = NIF_INFO | NIF_REALTIME;
        icon.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
        for (out, unit) in icon.szInfoTitle.iter_mut().zip("Manga".encode_utf16()) {
            *out = unit;
        }
        for (out, unit) in icon
            .szInfo
            .iter_mut()
            .take(255)
            .zip(moxim::i18n::tr("Você tem mensagens não lidas.").encode_utf16())
        {
            *out = unit;
        }
        // SAFETY: the window owns this registered icon. Both strings are
        // NUL-terminated constants and the Shell takes a copy of the data.
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &icon);
        }
    }
    pub fn update(&mut self, in_call: bool, color: [u8; 3], unread: bool) {
        let language = moxim::i18n::language();
        if self.in_call != in_call {
            self.in_call = in_call;
            IN_CALL.store(in_call, std::sync::atomic::Ordering::Relaxed);
        }
        if self.color != color || self.language != language || self.unread != unread {
            if self.color != color || self.unread != unread {
                set_color(self.window, color, unread);
                self.unread = unread;
                self.color = color;
            }
            self.language = language;
            register(self.window);
        }
    }
    pub fn hide(&self) -> bool {
        // Queue the same close action used by Alt+F4, outside the drawing pass.
        unsafe { PostMessageW(self.window, WM_SYSCOMMAND, SC_CLOSE as usize, 0) != 0 }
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
    // Hold the icon across Shell calls without holding a RefCell borrow
    // through reentrant window messages. The fallback resource is shared.
    let image = IMAGE.with_borrow(Clone::clone);
    // SAFETY: a live owned HICON or shared module resource is used here.
    unsafe {
        icon.hIcon = if let Some(image) = &image {
            image.tray.0
        } else {
            let module = GetModuleHandleW(ptr::null());
            if module.is_null() {
                return false;
            }
            LoadImageW(
                module,
                ICON as *const u16,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_SHARED,
            )
        };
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
                let _icons = IMAGE.take();
                IN_CALL.store(false, std::sync::atomic::Ordering::Relaxed);
                RemovePropW(hwnd, PROFILE);
                RemoveWindowSubclass(hwnd, Some(message), id);
                return DefSubclassProc(hwnd, event, w, l);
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
        set_color(hwnd, brand::DEFAULT, false);
        register(hwnd);
    }
    Some(Tray {
        window: hwnd,
        language: moxim::i18n::language(),
        color: brand::DEFAULT,
        unread: false,
        in_call: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Graphics::Gdi::*;

    // Read only the synthetic icon's bitmap, never a desktop or other window.
    fn pixels(icon: &NativeIcon, size: i32) -> Vec<u8> {
        let mut info = ICONINFO::default();
        let mut image = BITMAPINFO::default();
        image.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        image.bmiHeader.biWidth = size;
        image.bmiHeader.biHeight = -size;
        image.bmiHeader.biPlanes = 1;
        image.bmiHeader.biBitCount = 32;
        let mut buffer = vec![0u8; (size * size * 4) as usize];
        // SAFETY: one owned pair of bitmaps and a top-down 32-bit target.
        let rows = unsafe {
            assert_ne!(GetIconInfo(icon.0, &mut info), 0);
            let dc = CreateCompatibleDC(ptr::null_mut());
            let n = GetDIBits(
                dc,
                info.hbmColor,
                0,
                size as u32,
                buffer.as_mut_ptr().cast(),
                &mut image,
                DIB_RGB_COLORS,
            );
            DeleteDC(dc);
            DeleteObject(info.hbmMask);
            DeleteObject(info.hbmColor);
            n
        };
        assert_eq!(rows, size);
        for pixel in buffer.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        buffer
    }

    #[test]
    fn native_tray_bitmaps_have_themed_background_and_white_mark() {
        for color in crate::ui::test_logo_colors() {
            for size in [16, 20, 24, 32, 48, 64] {
                let native = themed_icon(color, size, size, false).unwrap();
                let actual = pixels(&native, size as i32);
                let expected = brand::small(color, size, size);
                for (pixel, theme) in actual
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(expected.rgba.as_chunks::<4>().0.iter())
                {
                    assert_eq!(pixel[3], theme[3]);
                    if theme[3] == 255 {
                        assert_eq!(pixel, theme);
                    }
                }
            }
        }
    }

    #[test]
    #[ignore = "run only on an isolated Windows desktop"]
    fn taskbar_restart_keeps_the_palette_and_releases_replaced_icons() {
        use raw_window_handle::{Win32WindowHandle, WindowHandle};
        use std::num::NonZeroIsize;
        // SAFETY: the test owns this hidden window and its subclass on this thread.
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                windows_sys::w!("STATIC"),
                windows_sys::w!("Tray test"),
                WS_POPUP,
                0,
                0,
                32,
                32,
                ptr::null_mut(),
                ptr::null_mut(),
                GetModuleHandleW(ptr::null()),
                ptr::null(),
            );
            let raw = Win32WindowHandle::new(NonZeroIsize::new(hwnd as isize).unwrap());
            let window = WindowHandle::borrow_raw(RawWindowHandle::Win32(raw));
            let mut tray = install(&window, Path::new("tray-fixture"), false).unwrap();
            let restart = RegisterWindowMessageW(windows_sys::w!("TaskbarCreated"));
            let current = || IMAGE.with_borrow(|item| Rc::downgrade(item.as_ref().unwrap()));
            let mut previous = None::<std::rc::Weak<WindowIcons>>;
            for color in crate::ui::test_logo_colors() {
                tray.update(false, color, false);
                if let Some(old) = previous.take() {
                    assert!(old.upgrade().is_none());
                }
                let active = current();
                let large = SendMessageW(hwnd, WM_GETICON, ICON_BIG as usize, 0);
                assert_ne!(large, 0);
                assert_eq!(large, active.upgrade().unwrap().taskbar.0 as isize);
                tray.update(true, color, false);
                tray.update(true, color, false);
                assert!(active.ptr_eq(&current()));
                SendMessageW(hwnd, restart, 0, 0);
                assert_eq!(SendMessageW(hwnd, WM_GETICON, ICON_BIG as usize, 0), large);
                assert!(active.ptr_eq(&current()));
                previous = Some(active);
            }
            assert_ne!(DestroyWindow(hwnd), 0);
            assert!(previous.unwrap().upgrade().is_none());
            assert!(IMAGE.with_borrow(Option::is_none));
        }
    }
}
