//! Operator state stays outside the application and the source distribution.
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use peer_rooms::{MAX_RELAY_CODE, RelayCredential};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    net::IpAddr,
    path::Path,
};
use zeroize::{Zeroize, Zeroizing};

const ADMIN: &str = "operator.json";
const ACCESS: &str = "network.txt";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    pub url: String,
    pub port: u16,
    pub certificate: String,
    pub key: String,
}

impl Drop for Identity {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

impl Identity {
    pub fn certificate(&self) -> Result<Vec<u8>> {
        Ok(B64.decode(&self.certificate)?)
    }
    pub fn key(&self) -> Result<Vec<u8>> {
        Ok(B64.decode(&self.key)?)
    }
    fn credential(&self, token: &[u8; 32]) -> Result<RelayCredential> {
        RelayCredential::new(&self.url, &self.certificate()?, token)
    }
    fn issue(&self) -> Result<RelayCredential> {
        let mut token = Zeroizing::new([0u8; 32]);
        getrandom::fill(&mut *token)
            .ok()
            .context("Random source unavailable")?;
        self.credential(&token)
    }
}

fn url(host: &str, port: u16) -> Result<String> {
    ensure!(port > 0, "An HTTPS port is required");
    let authority = if let Ok(ip) = host.parse::<IpAddr>() {
        ensure!(
            !ip.is_unspecified() && !ip.is_multicast(),
            "Use the advertised host"
        );
        match ip {
            IpAddr::V4(ip) => ip.to_string(),
            IpAddr::V6(_) => anyhow::bail!("Use a DNS hostname with an AAAA record for IPv6"),
        }
    } else {
        ensure!(
            host.len() <= 253
                && host.is_ascii()
                && host.split('.').all(|part| (1..=63).contains(&part.len())
                    && !part.starts_with('-')
                    && !part.ends_with('-')
                    && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')),
            "Use a DNS name without a scheme, port, path or trailing dot"
        );
        format!("{}.", host.to_ascii_lowercase())
    };
    Ok(if port == 443 {
        format!("https://{authority}/")
    } else {
        format!("https://{authority}:{port}/")
    })
}

fn create(path: &Path, contents: &[u8]) -> Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut out = options.open(path)?;
    out.write_all(contents)?;
    out.sync_all()?;
    Ok(())
}

pub fn init(dir: &Path, host: &str, port: u16) -> Result<RelayCredential> {
    let url = url(host, port)?;
    let pair = rcgen::generate_simple_self_signed([host.to_owned()])?;
    let identity = Identity {
        url,
        port,
        certificate: B64.encode(pair.cert.der()),
        key: B64.encode(Zeroizing::new(pair.signing_key.serialize_der()).as_slice()),
    };
    let credential = identity.issue()?;
    let mut folder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        folder.mode(0o700);
    }
    folder
        .recursive(false)
        .create(dir)
        .context("Use a new directory in a private location")?;
    create(
        &dir.join(ADMIN),
        &Zeroizing::new(serde_json::to_vec(&identity)?),
    )?;
    create(&dir.join(ACCESS), credential.export()?.as_bytes())?;
    Ok(credential)
}

fn private(path: &Path, directory: bool) -> Result<()> {
    let meta = path.symlink_metadata()?;
    ensure!(
        if directory {
            meta.is_dir()
        } else {
            meta.is_file()
        },
        "Unexpected state path"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ensure!(
            meta.permissions().mode() & 0o077 == 0,
            "Remove group and other permissions on relay state"
        );
    }
    Ok(())
}

fn read(mut f: &File, max: usize) -> Result<Zeroizing<Vec<u8>>> {
    let mut bytes = Zeroizing::new(Vec::new());
    (&mut f).take(max as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= max, "Unexpected file length");
    Ok(bytes)
}

/// Hold this lock for the lifetime of the server. A token cannot be
/// replaced while an old instance is still authorizing connections.
pub struct Locked {
    pub identity: Identity,
    _file: File,
}
impl Locked {
    pub fn open(dir: &Path) -> Result<Self> {
        private(dir, true)?;
        let path = dir.join(ADMIN);
        private(&path, false)?;
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        file.try_lock()
            .context("Stop the running relay before replacing access")?;
        let identity: Identity = serde_json::from_slice(&read(&file, 16384)?)
            .ok()
            .context("Invalid operator file")?;
        Ok(Self {
            identity,
            _file: file,
        })
    }
    pub fn access(&self, dir: &Path) -> Result<RelayCredential> {
        let path = dir.join(ACCESS);
        private(&path, false)?;
        let data = read(&File::open(path)?, MAX_RELAY_CODE)?;
        let credential = RelayCredential::parse(std::str::from_utf8(&data)?)?;
        ensure!(
            credential.id() == self.identity.credential(&[0; 32])?.id(),
            "The credential belongs to a different operator"
        );
        Ok(credential)
    }
    pub fn rotate(&self, dir: &Path) -> Result<RelayCredential> {
        let fresh = self.identity.issue()?;
        let temporary = dir.join("access.new");
        create(&temporary, fresh.export()?.as_bytes())?;
        fs::rename(temporary, dir.join(ACCESS))?;
        Ok(fresh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn temporary() -> std::path::PathBuf {
        let unique = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("relay-qa-{}-{unique}", std::process::id()))
    }
    #[test]
    fn token_rotation_preserves_pinned_network_but_revokes_the_old_credential() -> Result<()> {
        let dir = temporary();
        let profile = init(&dir, "127.0.0.1", 8443)?;
        assert!(init(&dir, "localhost", 8443).is_err());
        let old = profile.export()?;
        let bytes = B64.decode(old.strip_prefix("P2PN1-").unwrap())?;
        let data: serde_json::Value = serde_json::from_slice(&bytes)?;
        let token = data["token"].as_str().unwrap().as_bytes();
        assert!(profile.authorizes(token));
        assert!(!profile.authorizes(b""));
        assert!(!profile.authorizes(&[b'a'; 43]));
        assert!(RelayCredential::parse("P2P1-abc").is_err());
        let locked = Locked::open(&dir)?;
        assert!(Locked::open(&dir).is_err());
        assert!(locked.access(&dir)?.authorizes(token));
        let fresh = locked.rotate(&dir)?;
        assert_eq!(fresh.id(), profile.id());
        assert!(!fresh.authorizes(token));
        let saved = locked.access(&dir)?;
        assert!(!saved.authorizes(token));
        assert_eq!(fresh.export()?.as_str(), saved.export()?.as_str());
        let other = init(&dir.join("other"), "127.0.0.1", 8443)?;
        assert_ne!(other.id(), profile.id());
        fs::write(dir.join(ACCESS), other.export()?.as_bytes())?;
        assert!(locked.access(&dir).is_err());
        drop(locked);
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn accepts_dns_and_ipv4_origins_without_paths_or_credentials() -> Result<()> {
        for host in ["relay.test", "192.0.2.1"] {
            let dir = temporary();
            let relay = init(&dir, host, 443)?;
            assert!(relay.url().starts_with("https://"));
            assert!(!relay.url().contains(":443/"));
            fs::remove_dir_all(dir)?;
        }
        for host in [
            "0.0.0.0",
            "::1",
            "[::1]",
            "relay.test/path",
            "user@host",
            "-host",
            "h:80",
            "foo..test",
        ] {
            assert!(url(host, 443).is_err());
        }
        Ok(())
    }
}
