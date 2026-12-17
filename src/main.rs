#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod platform;
#[cfg(windows)]
mod ui;

#[cfg(windows)]
fn main() {
    if let Err(err) = platform::run() {
        platform::report(&format!("{err:#}"));
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "The reference client runs on Windows. Test the dTalk engine with cargo test --workspace."
    );
}
