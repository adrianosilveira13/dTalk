//! Package destinations are fixed. Confirmed external web links take a separate path.
use anyhow::Result;

#[derive(Clone, Copy)]
pub enum PackageLink {
    Latest,
    Installer,
    Linux,
    Portable,
    Source,
    Protocol,
    Checksums,
}

impl PackageLink {
    fn url(self) -> String {
        let version = env!("CARGO_PKG_VERSION");
        let source = env!("CARGO_PKG_REPOSITORY");
        let asset = match self {
            Self::Latest => return format!("{source}-releases/releases/latest"),
            Self::Installer => format!("Manga-Setup-{version}-x64.exe"),
            Self::Linux => format!("Manga-Linux-{version}-x86_64.tar.gz"),
            Self::Portable => format!("Manga-Windows-{version}-x64.zip"),
            Self::Checksums => format!("Manga-{version}-SHA256SUMS.txt"),
            Self::Source => return format!("{source}/tree/v{version}"),
            Self::Protocol => return format!("{source}/tree/v{version}/docs/protocol"),
        };
        format!("{source}-releases/releases/download/v{version}/{asset}")
    }

    pub fn open(self) -> Result<()> {
        open_url(&self.url())
    }
}

/// Only called from the explicit two-step browser confirmation.
pub fn open_chat_link(url: &str) -> Result<()> {
    let parsed = reqwest::Url::parse(url)?;
    anyhow::ensure!(
        matches!(parsed.scheme(), "http" | "https")
            && parsed.has_host()
            && parsed.username().is_empty()
            && parsed.password().is_none()
            && parsed.as_str() == url,
        "Link inválido."
    );
    open_url(parsed.as_str())
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn open_url(url: &str) -> Result<()> {
    super::unix::open(std::path::Path::new(url))
}

#[cfg(windows)]
fn open_url(url: &str) -> Result<()> {
    use std::ptr::null;
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let url: Vec<_> = url.encode_utf16().chain([0]).collect();
    // Both strings are NUL-terminated and remain alive through ShellExecuteW.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::w!("open"),
            url.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        anyhow::bail!("Could not open default browser");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_follow_the_update_channel_and_pin_this_version() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../../installer/update-channel.json")).unwrap();
        let release = format!(
            "https://github.com/{}/releases/download/v{}/",
            config["repository"].as_str().unwrap(),
            env!("CARGO_PKG_VERSION")
        );
        for link in [
            PackageLink::Installer,
            PackageLink::Linux,
            PackageLink::Portable,
            PackageLink::Checksums,
        ] {
            let url = link.url();
            assert!(url.starts_with(&release));
            assert!(url[release.len()..].contains(env!("CARGO_PKG_VERSION")));
        }
        assert_eq!(
            PackageLink::Latest.url(),
            format!(
                "https://github.com/{}/releases/latest",
                config["repository"].as_str().unwrap()
            )
        );
        assert_eq!(
            PackageLink::Protocol.url(),
            format!("{}/docs/protocol", PackageLink::Source.url())
        );
    }
}
