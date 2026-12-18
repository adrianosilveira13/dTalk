//! Resolve only visible cards on a worker. Keep executable paths local to
//! this module and use the owning application instead of parsing titles.
use super::*;
use windows_sys::Win32::{
    Foundation::CloseHandle,
    Storage::FileSystem::*,
    System::{Threading::*, WindowsProgramming::DRIVE_FIXED},
    UI::Shell::ExtractIconExW,
};

#[derive(Default)]
pub struct Identity {
    pub name: String,
    pub image: Option<ColorImage>,
}

pub fn identify(target: Target) -> Identity {
    let Target::Window { handle, pid } = target else {
        return Identity::default();
    };
    if !target.selectable() {
        return Identity::default();
    }
    let window = handle as HWND;
    let mut info = Identity::default();
    if let Some(path) = process_image(pid) {
        let text = String::from_utf16_lossy(&path[..path.len() - 1]);
        let stem = std::path::Path::new(&text)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        info.name = stem.to_owned();
        // Avoid opening network paths, including mapped drives.
        if path.len() > 3 && path[1..3] == [b':' as u16, b'\\' as u16] {
            let root = [path[0], path[1], path[2], 0];
            // SAFETY: root is NUL terminated.
            if unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_FIXED {
                if let Some(name) = description(&path) {
                    info.name = name;
                }
                if !stem.eq_ignore_ascii_case("ApplicationFrameHost") {
                    info.image = file_icon(&path);
                }
            }
        }
    }
    if info.image.is_none() && target.selectable() {
        info.image = window_icon(window);
    }
    info
}

fn process_image(pid: u32) -> Option<Vec<u16>> {
    let mut path = vec![0; 2048];
    let mut len = (path.len() - 1) as u32;
    // SAFETY: the query has limited rights and the handle is closed here.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 || len == 0 {
            return None;
        }
    }
    path.truncate(len as usize + 1);
    Some(path)
}

fn description(path: &[u16]) -> Option<String> {
    // SAFETY: the path is NUL terminated. The version APIs borrow the backing
    // block for each returned field. Check its bounds before reading UTF-16.
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), null_mut());
        if !(1..=1_048_576).contains(&size) {
            return None;
        }
        let mut buf = vec![0u32; (size as usize).div_ceil(4)];
        let block = buf.as_mut_ptr().cast();
        if GetFileVersionInfoW(path.as_ptr(), 0, size, block) == 0 {
            return None;
        }
        let field = |query: &str, binary: bool| {
            let key: Vec<_> = query.encode_utf16().chain([0]).collect();
            let mut len = 0;
            let mut ptr = null_mut();
            if VerQueryValueW(block, key.as_ptr(), &mut ptr, &mut len) == 0 {
                return None;
            }
            let n = if binary { len / 2 } else { len } as usize;
            if !(1..=1024).contains(&n)
                || !ptr.cast::<u16>().is_aligned()
                || (ptr as usize).wrapping_sub(block as usize)
                    > (size as usize).checked_sub(n * 2)?
            {
                return None;
            }
            Some(std::slice::from_raw_parts(ptr.cast::<u16>(), n))
        };
        let table = field(r"\VarFileInfo\Translation", true)?;
        let (lang, cp) = (*table.first()?, *table.get(1)?);
        for attr in ["FileDescription", "ProductName"] {
            let key = format!(r"\StringFileInfo\{lang:04x}{cp:04x}\{attr}");
            if let Some(data) = field(&key, false) {
                let name: String = String::from_utf16_lossy(data)
                    .chars()
                    .filter(|ch| !ch.is_control())
                    .take(96)
                    .collect();
                if !name.trim().is_empty() {
                    return Some(name.trim().to_owned());
                }
            }
        }
    }
    None
}

fn file_icon(path: &[u16]) -> Option<ColorImage> {
    let mut icon = null_mut();
    // SAFETY: ExtractIconEx returns one caller-owned icon on success.
    unsafe {
        if ExtractIconExW(path.as_ptr(), 0, &mut icon, null_mut(), 1) != 1 || icon.is_null() {
            return None;
        }
        let image = render(icon);
        DestroyIcon(icon);
        image
    }
}

fn window_icon(window: HWND) -> Option<ColorImage> {
    // SAFETY: the source owns both WM_GETICON and class icons. USER32
    // validates them again when drawing. Never wait on a hung application.
    unsafe {
        let mut id = 0;
        SendMessageTimeoutW(
            window,
            WM_GETICON,
            ICON_BIG as usize,
            0,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            40,
            &mut id,
        );
        if id == 0 {
            id = GetClassLongPtrW(window, GCLP_HICON);
        }
        if id == 0 {
            id = GetClassLongPtrW(window, GCLP_HICONSM);
        }
        if id == 0 {
            return None;
        }
        render(id as HICON)
    }
}

fn render(icon: HICON) -> Option<ColorImage> {
    // SAFETY: render into a compatible 32-bit bitmap of the requested size.
    bitmap(32, 32, false, |dc| unsafe {
        DrawIconEx(dc, 0, 0, icon, 32, 32, 0, null_mut(), DI_NORMAL) != 0
    })
}
