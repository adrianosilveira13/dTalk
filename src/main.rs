#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod platform;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod ui;

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
fn main() {
    moxim::i18n::activate(None);
    if let Err(err) = platform::run() {
        platform::report(&format!("{err:#}"));
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn main() {
    eprintln!(
        "Manga runs on Windows, Linux and macOS. Test the dTalk engine with cargo test --workspace."
    );
}
