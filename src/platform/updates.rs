//! Only the registered per-user installation can launch its own Windows updater.
use super::wide;
use std::{env, fs, os::windows::ffi::OsStringExt, path::PathBuf};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegGetValueW,
};

fn location() -> Option<PathBuf> {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Manga");
    let value = wide("InstallLocation");
    let mut data = [0u16; 1024];
    let mut size = std::mem::size_of_val(&data) as u32;
    // SAFETY: the names are NUL-terminated, the destination is a writable UTF-16 buffer and
    // the size is specified in bytes. RegGetValueW guarantees a terminating NUL on success.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            std::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 || size < 4 || !size.is_multiple_of(2) {
        return None;
    }
    Some(PathBuf::from(std::ffi::OsString::from_wide(
        &data[..size as usize / 2 - 1],
    )))
}

pub fn installed() -> bool {
    let (Some(dir), Some(root), Ok(exe)) =
        (location(), env::var_os("LOCALAPPDATA"), env::current_exe())
    else {
        return false;
    };
    // A registered Fluxo upgrade keeps the original program folder. Standalone
    // binaries are ineligible, even when another copy is installed on the PC.
    let programs = PathBuf::from(root).join("Programs");
    let allowed = ["Manga", "Moxim", "Fluxo"].iter().any(|name| {
        let root = programs.join(name);
        dir == root || dir == root.join("App")
    });
    allowed
        && dir.join("Desinstalar.exe").is_file()
        && fs::canonicalize(dir.join("Manga.exe")).is_ok_and(|registered| {
            fs::canonicalize(exe).is_ok_and(|running| registered == running)
        })
}

pub fn guide_available() -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
    let Ok(exe) = env::current_exe() else {
        return false;
    };
    let file = exe.with_file_name("GuiaManga.exe");
    !file.exists()
        || fs::OpenOptions::new()
            .write(true)
            .share_mode(FILE_SHARE_READ)
            .open(file)
            .is_ok()
}
