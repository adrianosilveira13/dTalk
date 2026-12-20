use super::*;
use anyhow::Context;
use ed25519_dalek::{Signer, SigningKey};
use manifest::{Envelope, MAX_INSTALLER, version};
use sha2::{Digest, Sha256};
use std::{
    net::TcpListener,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

const PRODUCT: &str = "org.example.dtalk.fixture";
const REPO: &str = "test/fixture";
const IMAGE: &[u8] = b"test bytes only, never execute";

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        write!(s, "{b:02x}").unwrap();
        s
    })
}

fn key() -> SigningKey {
    SigningKey::from_bytes(&[42; 32])
}

fn channel() -> Channel {
    let config = serde_json::json!({"product":PRODUCT, "repository":REPO,
        "public_key":hex(&key().verifying_key().to_bytes())});
    Channel::parse(&config.to_string()).unwrap().unwrap()
}

fn fixture() -> Release {
    let published = now().unwrap();
    Release {
        schema: 1,
        product: PRODUCT.into(),
        repository: REPO.into(),
        channel: "stable".into(),
        target: manifest::TARGET.into(),
        version: "1.20.0".into(),
        published,
        expires: published + 3600,
        size: IMAGE.len() as u64,
        sha256: hex(&Sha256::digest(IMAGE)),
    }
}

fn sign(value: &Release) -> Vec<u8> {
    let signed = serde_json::to_string(value).unwrap();
    let signature = hex(&key()
        .sign(&[b"dTalk desktop update v1\0".as_slice(), signed.as_bytes()].concat())
        .to_bytes());
    serde_json::to_vec(&Envelope { signed, signature }).unwrap()
}

// Published windows-x64.json for v1.19.0. Retain the original signed bytes
// to exercise a real pre-rotation cache without the old private key.
const PRE_ROTATION: &[u8] = br#"{
  "signed": "{\"channel\":\"stable\",\"expires\":1805414397,\"product\":\"io.github.adrianosilveira13.dtalk.windows-reference\",\"published\":1797638397,\"repository\":\"adrianosilveira13/dTalk-releases\",\"schema\":1,\"sha256\":\"c9974d8f42b8fff003a4752f81d7018664bad51283c841e7091ab48482842086\",\"size\":65743922,\"target\":\"windows-x86_64\",\"version\":\"1.19.0\"}",
  "signature": "bbe01dd852493f1ef8e91319e81a4ba98c2d5ef88daf3797ea55663a87fc77cf18d897f887d6898bb6f47cc833b4e89513a72ecf5a5adad6902ab29ae2b6280d"
}"#;

fn migration_fixture() -> (Channel, Release) {
    let mut release = fixture();
    release.product = "io.github.adrianosilveira13.dtalk.windows-reference".into();
    release.repository = "adrianosilveira13/dTalk-releases".into();
    release.version = "2.0.2".into();
    let config = serde_json::json!({
        "product": release.product, "repository": release.repository,
        "public_key": hex(&key().verifying_key().to_bytes())
    });
    let c = Channel::parse(&config.to_string()).unwrap().unwrap();
    (c, release)
}

#[test]
fn retired_key_is_limited_to_older_local_windows_history() {
    let (c, _) = migration_fixture();
    assert!(c.authenticate(PRE_ROTATION).is_err());
    assert!(c.history(PRE_ROTATION, "1.19.0").is_err());
    assert!(channel().history(PRE_ROTATION, "2.0.0").is_err());
    for installed in ["1.20.0", "2.0.0", "2.0.1"] {
        let previous = c.history(PRE_ROTATION, installed);
        assert_eq!(previous.is_ok(), cfg!(windows));
        if let Ok(r) = previous {
            assert_eq!(r.version, "1.19.0");
        }
    }
    let mut modified: Envelope = serde_json::from_slice(PRE_ROTATION).unwrap();
    modified.signed = modified.signed.replace("1.19.0", "1.18.0");
    assert!(
        c.history(&serde_json::to_vec(&modified).unwrap(), "2.0.0")
            .is_err()
    );
}

#[cfg(windows)]
#[test]
fn old_windows_cache_migrates_only_with_a_fresh_authenticated_release() -> Result<()> {
    let folder = Folder::create();
    let path = folder.0.join(INDEX_CACHE);
    fs::write(&path, PRE_ROTATION)?;
    let (c, r) = migration_fixture();
    let (feed, server) = serve(vec![
        index(PRE_ROTATION.to_vec()),
        index(sign(&r)),
        image(&r, IMAGE.to_vec()),
        index(sign(&r)),
    ])?;
    // Never trust the former key for the online feed, even on an older install.
    let error = c
        .stage(&folder.0, "1.4.0", &feed, |_, _| true)
        .err()
        .unwrap();
    assert_eq!(UpdateIssue::classify(&error), UpdateIssue::Verification);
    assert_eq!(fs::read(&path)?, PRE_ROTATION);
    assert!(!folder.0.join(PAYLOAD).exists());
    let staged = c
        .stage(&folder.0, "2.0.0", &feed, |_, _| true)?
        .context("Expected upgrade")?;
    assert_eq!(fs::read(&path)?, sign(&r));
    staged.verify("2.0.0")?;
    // An old index cannot approve a staged installer, even after a manual install.
    fs::write(&path, PRE_ROTATION)?;
    assert!(staged.verify("2.0.0").is_err());
    assert!(
        c.stage(&folder.0, &r.version, &feed, |_, _| true)?
            .is_none()
    );
    assert_eq!(fs::read(path)?, sign(&r));
    assert!(!folder.0.join(PAYLOAD).exists());
    server.join().unwrap()?;
    Ok(())
}

#[test]
fn invalid_history_and_stale_metadata_are_distinct_and_leave_the_cache_alone() -> Result<()> {
    let folder = Folder::create();
    let path = folder.0.join(INDEX_CACHE);
    let (c, r) = migration_fixture();
    let expired = Release {
        published: r.published - 3600,
        expires: r.published - 1,
        ..r.clone()
    };
    let newer = Release {
        version: "2.0.3".into(),
        ..r.clone()
    };
    let (feed, server) = serve(vec![
        index(sign(&r)),
        index(sign(&r)),
        index(sign(&expired)),
        index(sign(&r)),
    ])?;
    for (data, reason) in [
        (b"broken".to_vec(), UpdateIssue::History),
        (vec![b' '; MAX_INDEX as usize + 1], UpdateIssue::History),
        (sign(&r), UpdateIssue::Validity),
        (sign(&newer), UpdateIssue::Version),
    ] {
        fs::write(&path, &data)?;
        let error = c
            .stage(&folder.0, "2.0.0", &feed, |_, _| true)
            .err()
            .unwrap();
        assert_eq!(UpdateIssue::classify(&error), reason);
        assert_eq!(fs::read(&path)?, data);
        assert!(!folder.0.join(PAYLOAD).exists());
    }
    server.join().unwrap()?;
    Ok(())
}

#[test]
fn unconfigured_builds_are_offline_and_invalid_config_is_rejected() {
    assert!(
        Channel::parse(r#"{"product":"A","repository":"owner/repo","public_key":null}"#)
            .unwrap()
            .is_none()
    );
    Channel::embedded().unwrap();
    for repo in [
        "x/../y",
        "/foo",
        "a//b",
        "x/y?q",
        "x/y#z",
        "a/..",
        "x@invalid.org/z",
        "https://github.com/u/r",
    ] {
        let json = serde_json::json!({"product":PRODUCT,"repository":repo,"public_key":null});
        assert!(Channel::parse(&json.to_string()).is_err());
    }
    let json =
        serde_json::json!({"product":PRODUCT,"repository":REPO,"public_key":"00".repeat(32)});
    assert!(Channel::parse(&json.to_string()).is_err());
}

#[test]
fn rejects_unsigned_modified_oversized_and_misrouted_manifests() {
    let c = channel();
    let r = fixture();
    let signed = sign(&r);
    assert_eq!(c.authenticate(&signed).unwrap(), r);
    if cfg!(target_os = "macos") {
        assert_eq!(r.asset(), "Manga-macOS-1.20.0-arm64.zip");
        assert_eq!(download::INDEX, "macos-arm64.json");
        assert_eq!(r.target, "macos-aarch64");
    } else if cfg!(target_os = "linux") {
        assert_eq!(r.asset(), "Manga-Linux-1.20.0-x86_64.tar.gz");
        assert_eq!(download::INDEX, "linux-x64.json");
    } else {
        assert_eq!(r.asset(), "Manga-Setup-1.20.0-x64.exe");
        assert_eq!(download::INDEX, "windows-x64.json");
    }
    let mut tampered: Envelope = serde_json::from_slice(&signed).unwrap();
    tampered.signed.push(' ');
    assert!(
        c.authenticate(&serde_json::to_vec(&tampered).unwrap())
            .is_err()
    );
    assert!(c.authenticate(&serde_json::to_vec(&r).unwrap()).is_err());
    assert!(c.authenticate(&vec![b' '; MAX_INDEX as usize + 1]).is_err());
    let wrong = SigningKey::from_bytes(&[7; 32]).verifying_key();
    let other = serde_json::json!({"product": PRODUCT, "repository": REPO, "public_key": hex(&wrong.to_bytes())});
    let other = Channel::parse(&other.to_string()).unwrap().unwrap();
    assert!(other.authenticate(&signed).is_err());
    for bad in [
        Release {
            schema: 2,
            ..r.clone()
        },
        Release {
            product: "other".into(),
            ..r.clone()
        },
        Release {
            repository: "user/other".into(),
            ..r.clone()
        },
        Release {
            target: "windows-x86".into(),
            ..r.clone()
        },
        Release {
            target: if cfg!(target_os = "linux") {
                "windows-x86_64"
            } else {
                "linux-x86_64"
            }
            .into(),
            ..r.clone()
        },
        Release {
            channel: "beta".into(),
            ..r.clone()
        },
        Release {
            size: 0,
            ..r.clone()
        },
        Release {
            size: MAX_INSTALLER + 1,
            ..r.clone()
        },
        Release {
            sha256: "X".repeat(64),
            ..r.clone()
        },
        Release {
            expires: r.published,
            ..r.clone()
        },
        Release {
            expires: r.published + 91 * 86400,
            ..r.clone()
        },
        Release {
            version: "../foo.exe".into(),
            ..r.clone()
        },
    ] {
        assert!(c.authenticate(&sign(&bad)).is_err());
    }
}

#[test]
fn version_floor_and_expiry_are_enforced() {
    let r = fixture();
    let t = r.published;
    assert!(r.check("1.19.255", None, t).unwrap());
    assert!(!r.check("1.20.0", None, t).unwrap());
    assert!(r.check("2.0.0", None, t).is_err());
    assert!(r.check("1.0.0", None, r.expires).is_err());
    assert!(r.check("1.0.0", None, t - 301).is_err());
    for old in [
        Release {
            version: "2.0.0".into(),
            ..r.clone()
        },
        Release {
            sha256: "00".repeat(32),
            ..r.clone()
        },
        Release {
            published: t + 1,
            ..r.clone()
        },
        Release {
            expires: r.expires + 1,
            ..r.clone()
        },
    ] {
        assert!(r.check("1.0.0", Some(&old), t).is_err());
    }
    for input in [
        "",
        "1",
        "1.0",
        "0.01.2",
        "1.2.3.dev",
        "1.2.3-beta",
        "-1.2.3",
        "+1.2.3",
        "1.2.65536",
        "1.2.3/../x",
    ] {
        assert!(version(input).is_err(), "{input}");
    }
}

#[test]
fn transfer_checks_the_actual_stream_and_honors_cancellation() {
    let r = fixture();
    let mut sink = Vec::new();
    transfer(IMAGE, &mut sink, &r, |_, _| true).unwrap();
    assert_eq!(sink, IMAGE);
    for (bad, reason) in [
        (&IMAGE[..2], UpdateIssue::Download),
        (&vec![0; IMAGE.len()][..], UpdateIssue::Verification),
        (&vec![1; IMAGE.len() + 1][..], UpdateIssue::Verification),
    ] {
        let error = transfer(bad, io::sink(), &r, |_, _| true).unwrap_err();
        assert_eq!(UpdateIssue::classify(&error), reason);
    }
    assert!(transfer(IMAGE, io::sink(), &r, |_, _| false).is_err());
}

struct Folder(PathBuf);
impl Folder {
    fn create() -> Self {
        let p = std::env::temp_dir().join(format!("dtalk-check-{:016x}", crate::core::random_id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A short-lived local TLS server with a test-specific trust root and no proxy.
fn serve(files: Vec<(String, Vec<u8>)>) -> Result<(Feed, thread::JoinHandle<Result<()>>)> {
    use rustls::{ServerConfig, ServerConnection, StreamOwned, pki_types::PrivatePkcs8KeyDer};
    let pair = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()])?;
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let url = format!("https://{}", listener.local_addr()?);
    let feed = Feed::local(url, pair.cert.der())?;
    let config = Arc::new(
        ServerConfig::builder_with_provider(iroh::tls::default_provider())
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(
                vec![pair.cert.der().clone()],
                PrivatePkcs8KeyDer::from(pair.signing_key.serialize_der()).into(),
            )?,
    );
    let handle = thread::spawn(move || -> Result<()> {
        use std::io::{BufRead, BufReader};
        for (path, bytes) in files {
            let end = Instant::now() + Duration::from_secs(15);
            let socket = loop {
                match listener.accept() {
                    Ok((s, _)) => break s,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < end => {
                        thread::sleep(Duration::from_millis(10))
                    }
                    Err(e) => return Err(e.into()),
                }
            };
            // Windows accepts new sockets in the nonblocking mode inherited from the listener.
            socket.set_nonblocking(false)?;
            socket.set_read_timeout(Some(Duration::from_secs(6)))?;
            socket.set_write_timeout(Some(Duration::from_secs(15)))?;
            let mut tls = StreamOwned::new(ServerConnection::new(config.clone())?, socket);
            let mut request = BufReader::new(&mut tls);
            let mut line = String::new();
            request.read_line(&mut line)?;
            ensure!(
                line.starts_with(&format!("GET /{path} HTTP/1.1")),
                "Unexpected request {line}"
            );
            loop {
                line.clear();
                ensure!(request.read_line(&mut line)? > 0, "Short request");
                if line == "\r\n" {
                    break;
                }
                ensure!(
                    !line.to_ascii_lowercase().starts_with("authorization:"),
                    "Unexpected credentials"
                );
            }
            write!(
                tls,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            )?;
            tls.write_all(&bytes)?;
            tls.flush()?;
        }
        Ok(())
    });
    Ok((feed, handle))
}

fn index(data: Vec<u8>) -> (String, Vec<u8>) {
    (format!("latest/download/{}", download::INDEX), data)
}
fn image(r: &Release, data: Vec<u8>) -> (String, Vec<u8>) {
    (format!("download/v{}/{}", r.version, r.asset()), data)
}

/// Exercise the published assets with the real HTTP client, without running the installer.
#[test]
#[ignore = "contacts GitHub and downloads the latest stable package for this OS"]
fn published_release_matches_this_build() -> Result<()> {
    let folder = Folder::create();
    let channel = Channel::embedded()?.context("Missing release key")?;
    let feed = Feed::github(&channel)?;
    let staged = channel
        .stage(&folder.0, "0.0.0", &feed, |_, _| true)?
        .context("Missing stable update")?;
    assert_eq!(staged.version(), CURRENT);
    staged.verify("0.0.0")?;
    assert!(channel.check(&folder.0, |_, _| true)?.is_none());
    assert!(!folder.0.join(PAYLOAD).exists());
    Ok(())
}

#[test]
fn local_https_stages_reuses_rechecks_and_cleans_up_after_upgrade() -> Result<()> {
    let folder = Folder::create();
    let r = fixture();
    let c = channel();
    let (feed, server) = serve(vec![
        index(sign(&r)),
        image(&r, IMAGE.to_vec()),
        index(sign(&r)),
        index(sign(&r)),
    ])?;
    fs::write(folder.0.join("dtalk-0123456789abcdef.part"), b"interrupted")?;
    fs::write(folder.0.join("unrelated.part"), b"keep")?;
    let staged = c
        .stage(&folder.0, "1.3.0", &feed, |_, _| true)?
        .context("expected an update")?;
    assert_eq!(staged.version(), r.version);
    assert!(!folder.0.join("dtalk-0123456789abcdef.part").exists());
    assert_eq!(fs::read(folder.0.join("unrelated.part"))?, b"keep");
    assert!(!staged.attempted());
    staged.verify("1.3.0")?;
    assert!(c.stage(&folder.0, "1.3.0", &feed, |_, _| true)?.is_some());
    fs::write(folder.0.join(PAYLOAD), vec![0; IMAGE.len()])?;
    assert!(staged.verify("1.3.0").is_err());
    assert!(
        c.stage(&folder.0, &r.version, &feed, |_, _| true)?
            .is_none()
    );
    assert!(!folder.0.join(PAYLOAD).exists());
    server.join().unwrap()?;
    Ok(())
}

#[test]
fn invalid_download_never_replaces_a_good_file_and_replay_is_blocked() -> Result<()> {
    let folder = Folder::create();
    let r = fixture();
    let old = Release {
        version: "1.18.0".into(),
        ..r.clone()
    };
    let (feed, server) = serve(vec![
        index(sign(&r)),
        image(&r, vec![1; IMAGE.len()]),
        index(sign(&old)),
    ])?;
    let path = folder.0.join(PAYLOAD);
    fs::write(&path, b"prior")?;
    for _ in 0..2 {
        assert!(
            channel()
                .stage(&folder.0, "1.2.0", &feed, |_, _| true)
                .is_err()
        );
    }
    assert_eq!(fs::read(path)?, b"prior");
    assert!(
        fs::read_dir(&folder.0)?.all(|p| !p
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".part"))
    );
    server.join().unwrap()?;
    Ok(())
}

/// Only the Windows test binary has this path. The caller installs the isolated NSIS
/// test identity first and provides a one-use public key and Python-signed manifest.
#[cfg(windows)]
#[test]
#[ignore = "requires scripts/test-update.ps1 and the two disposable NSIS test builds"]
fn windows_installer_handoff() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let root =
        PathBuf::from(std::env::var_os("DTALK_TEST_DIRECTORY").context("Use the update harness")?);
    let old = std::env::var("DTALK_TEST_FROM")?;
    let (identity, executable) = if root.join(&old).join("Fluxo-Teste-Instalador.exe").is_file() {
        ("FluxoValidacaoInstalador", "Fluxo.exe")
    } else if root.join(&old).join("Moxim-Teste-Instalador.exe").is_file() {
        ("MoximValidacaoInstalador", "Moxim.exe")
    } else {
        ("MangaValidacaoInstalador", "Manga.exe")
    };
    let installed = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("No local app data")?)
        .join("Programs")
        .join(identity)
        .join(executable);
    let _lock = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(installed)?;
    let config = fs::read_to_string(root.join("test-channel.json"))?;
    let test = Channel::parse(&config)?.context("No fixture key")?;
    ensure!(test.repository == REPO, "Use only the offline test channel");
    let signed = read_limited(&root.join("windows-x64.json"), MAX_INDEX)?;
    let r = test.authenticate(&signed)?;
    ensure!(
        r.product == PRODUCT && r.version == CURRENT,
        "Not the expected fixture"
    );
    let bytes = read_limited(&root.join("Manga-Teste-Instalador.exe"), MAX_INSTALLER)?;
    let (feed, server) = serve(vec![index(signed), image(&r, bytes)])?;
    // A fixture has a fresh signing key. Never reuse another run's trusted history.
    let staging = root.join(std::env::var("DTALK_TEST_STAGING")?);
    fs::create_dir(&staging)?;
    let staged = test
        .stage(&staging, &old, &feed, |_, _| true)?
        .context("No upgrade")?;
    server.join().unwrap()?;
    let restart = std::env::var("DTALK_TEST_RESTART").as_deref() == Ok("1");
    staged.launch_for(&old, restart)?;
    ensure!(staged.attempted(), "Expected a saved retry marker");
    // Hold the test executable open long enough to catch an installer that skips the wait.
    thread::sleep(Duration::from_millis(1700));
    Ok(())
}

/// Exercise the first check after NSIS exits, including the previous
/// generation's verified cache and retry marker. Only the test channel and
/// a fresh staging directory created by the Windows harness are accepted.
#[cfg(windows)]
#[test]
#[ignore = "requires the completed handoff from scripts/test-update.ps1"]
fn windows_after_installer() -> Result<()> {
    let root =
        PathBuf::from(std::env::var_os("DTALK_TEST_DIRECTORY").context("Use the update harness")?);
    let dir = root
        .join(std::env::var("DTALK_TEST_STAGING")?)
        .canonicalize()?;
    ensure!(
        dir.parent() == Some(root.canonicalize()?.as_path())
            && dir
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|name| name.starts_with("staging-"))
    );
    let config = fs::read_to_string(root.join("test-channel.json"))?;
    let test = Channel::parse(&config)?.context("Missing temporary test key")?;
    let signed = read_limited(&root.join("windows-x64.json"), MAX_INDEX)?;
    let release = test.authenticate(&signed)?;
    ensure!(test.repository == REPO && release.product == PRODUCT && release.version == CURRENT);
    ensure!(read_limited(&dir.join(INDEX_CACHE), MAX_INDEX)? == signed);
    ensure!(dir.join(PAYLOAD).is_file() && dir.join(ATTEMPT).is_file());
    let (feed, server) = serve(vec![index(signed)])?;
    ensure!(test.stage(&dir, CURRENT, &feed, |_, _| true)?.is_none());
    server.join().unwrap()?;
    ensure!(dir.join(INDEX_CACHE).is_file());
    ensure!(!dir.join(PAYLOAD).exists() && !dir.join(ATTEMPT).exists());
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "Requires the freshly packaged Apple Silicon zip in dist/"]
fn macos_staged_archive_installs_into_a_disposable_bundle() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path().join("Updates");
    let app = temp.path().join("Manga.app");
    fs::create_dir(&app)?;
    fs::write(app.join("previous"), b"old version")?;
    fs::create_dir(&dir)?;
    let payload = dir.join(PAYLOAD);
    fs::copy(format!("dist/Manga-macOS-{CURRENT}-arm64.zip"), &payload)?;
    let mut release = fixture();
    release.version = CURRENT.into();
    release.size = fs::metadata(&payload)?.len();
    release.sha256 = hex(&Sha256::digest(fs::read(&payload)?));
    fs::write(dir.join(INDEX_CACHE), sign(&release))?;
    let staged = Staged {
        dir,
        release,
        channel: channel(),
    };
    let executable = staged.install_bundle("2.0.2", &app)?;
    assert!(!app.join("previous").exists());
    let probe = std::process::Command::new(executable)
        .arg("--version")
        .output()?;
    assert_eq!(
        String::from_utf8(probe.stdout)?.trim(),
        format!("Manga {CURRENT}")
    );
    Ok(())
}
