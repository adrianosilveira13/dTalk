//! No URLs, redirects, authentication headers or filenames come from a room or a signed document.
use super::{
    UpdateIssue,
    manifest::{Channel, MAX_INDEX, Release},
};
use anyhow::{Context, Result, ensure};
use reqwest::{
    Url,
    blocking::{Client, Response},
    redirect::Policy,
};
use std::{
    io::{Read, Write},
    time::Duration,
};

#[cfg(target_os = "linux")]
pub(super) const INDEX: &str = "linux-x64.json";
#[cfg(target_os = "macos")]
pub(super) const INDEX: &str = "macos-arm64.json";
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(super) const INDEX: &str = "windows-x64.json";

fn allowed(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "release-assets.githubusercontent.com"
                    | "github-releases.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
}

pub(super) struct Feed {
    base: String,
    client: Client,
}

impl Feed {
    pub(super) fn github(channel: &Channel) -> Result<Self> {
        let _ = iroh::tls::default_provider()
            .as_ref()
            .clone()
            .install_default();
        let client = Client::builder()
            .user_agent("dTalk-Desktop-Updater/1")
            .https_only(true)
            .referer(false)
            .connect_timeout(Duration::from_secs(10))
            .redirect(Policy::custom(|r| {
                if r.previous().len() <= 5 && allowed(r.url()) {
                    r.follow()
                } else {
                    r.error("Refused update redirect")
                }
            }))
            .build()?;
        Ok(Self {
            base: format!("https://github.com/{}/releases", channel.repository),
            client,
        })
    }

    fn get(&self, path: &str, seconds: u64) -> Result<Response> {
        let reply = self
            .client
            .get(format!("{}/{}", self.base, path))
            .timeout(Duration::from_secs(seconds))
            .header(reqwest::header::CACHE_CONTROL, "no-cache")
            .send()?;
        ensure!(
            reply.status() == reqwest::StatusCode::OK,
            "Update unavailable"
        );
        Ok(reply)
    }

    pub(super) fn index(&self) -> Result<Vec<u8>> {
        let response = self.get(&format!("latest/download/{INDEX}"), 20)?;
        ensure!(
            response.content_length().is_none_or(|len| len <= MAX_INDEX),
            "Manifest too large"
        );
        let mut bytes = Vec::new();
        response.take(MAX_INDEX + 1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 <= MAX_INDEX, "Manifest too large");
        Ok(bytes)
    }

    pub(super) fn installer(&self, release: &Release) -> Result<Response> {
        let reply = self.get(
            &format!("download/v{}/{}", release.version, release.asset()),
            300,
        )?;
        ensure!(
            reply.content_length().is_none_or(|len| len == release.size),
            "Wrong download size"
        );
        Ok(reply)
    }

    #[cfg(test)]
    pub(super) fn local(base: String, cert: &[u8]) -> Result<Self> {
        let _ = iroh::tls::default_provider()
            .as_ref()
            .clone()
            .install_default();
        let client = Client::builder()
            .https_only(true)
            .no_proxy()
            .tls_certs_only([reqwest::Certificate::from_der(cert)?])
            .redirect(Policy::none())
            .build()?;
        Ok(Self { base, client })
    }
}

pub(super) fn transfer(
    mut reader: impl Read,
    mut writer: impl Write,
    release: &Release,
    mut progress: impl FnMut(u64, u64) -> bool,
) -> Result<()> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    let mut bytes = [0; 64 * 1024];
    let mut total = 0;
    loop {
        ensure!(progress(total, release.size), "Cancelled");
        let len = reader.read(&mut bytes).context(UpdateIssue::Download)?;
        if len == 0 {
            break;
        }
        total += len as u64;
        ensure!(total <= release.size, UpdateIssue::Verification);
        hash.update(&bytes[..len]);
        writer.write_all(&bytes[..len])?;
    }
    ensure!(total == release.size, UpdateIssue::Download);
    ensure!(
        hash.finalize().as_slice() == super::manifest::decode::<32>(&release.sha256)?,
        UpdateIssue::Verification
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_trusted_https_redirects() {
        for good in [
            "https://github.com/test",
            "https://release-assets.githubusercontent.com/path?sig=1",
        ] {
            assert!(allowed(&Url::parse(good).unwrap()));
        }
        for bad in [
            "http://github.com/",
            "https://github.com.evil.invalid/",
            "https://github.com@untrusted.invalid/",
            "https://user@github.com/",
            "https://127.0.0.1/",
            "https://github.com:8080/",
            "https://raw.githubusercontent.com/",
        ] {
            assert!(!allowed(&Url::parse(bad).unwrap()), "{bad}");
        }
    }
}
