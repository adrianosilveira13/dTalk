use super::*;
use crate::updates::{Channel, INDEX_CACHE, PAYLOAD, Release, manifest::Envelope, now};
use ed25519_dalek::{Signer, SigningKey};
use flate2::{Compression, write::GzEncoder};
use sha2::{Digest, Sha256};
use std::os::unix::fs::symlink;

const OLD: &str = "1.20.0";
const NEW: &str = "2.0.0";
const ID: &str = "io.github.adrianosilveira13.Manga";

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, byte| {
        write!(s, "{byte:02x}").unwrap();
        s
    })
}

// Offline update cache signed by a throwaway fixture key.
fn staged(dir: &Path, bytes: &[u8]) -> Result<Staged> {
    let key = SigningKey::from_bytes(&[47; 32]);
    let config = serde_json::json!({
        "product": "test.manga", "repository": "test/desktop",
        "public_key": hex(&key.verifying_key().to_bytes()),
    });
    let channel = Channel::parse(&config.to_string())?.unwrap();
    let published = now()?;
    let release = Release {
        schema: 1,
        product: "test.manga".into(),
        repository: "test/desktop".into(),
        channel: "stable".into(),
        target: "linux-x86_64".into(),
        version: NEW.into(),
        published,
        expires: published + 3600,
        size: bytes.len() as u64,
        sha256: hex(&Sha256::digest(bytes)),
    };
    let signed = serde_json::to_string(&release)?;
    let message = [b"dTalk desktop update v1\0".as_slice(), signed.as_bytes()].concat();
    let signature = hex(&key.sign(&message).to_bytes());
    fs::create_dir_all(dir)?;
    fs::write(
        dir.join(INDEX_CACHE),
        serde_json::to_vec(&Envelope { signed, signature })?,
    )?;
    fs::write(dir.join(PAYLOAD), bytes)?;
    Ok(Staged {
        channel,
        release,
        dir: dir.to_owned(),
    })
}

struct Example {
    _temp: TempDir,
    home: PathBuf,
    app: PathBuf,
    launcher: PathBuf,
}

impl Example {
    fn new() -> Result<Self> {
        let root = tempfile::tempdir()?;
        let home = root.path().join("Manga home");
        let app = home.join(format!(".local/opt/Manga-{OLD}-x86_64"));
        let menu = home.join(".local/share/applications");
        let launcher = menu.join(format!("{ID}.desktop"));
        for dir in [&app, &menu] {
            std::os::unix::fs::DirBuilderExt::mode(fs::DirBuilder::new().recursive(true), 0o700)
                .create(dir)?;
        }
        fs::write(app.join("Manga"), "old")?;
        fs::set_permissions(app.join("Manga"), Permissions::from_mode(0o700))?;
        let path = app.to_str().unwrap();
        fs::write(
            &launcher,
            format!(
                "[Desktop Entry]\nType=Application\nName=Manga\nExec=\"{path}/Manga\"\nIcon={path}/Manga.png\nTerminal=false\nStartupWMClass={ID}\nGenericName[es]=Chat de voz y texto\n"
            ),
        )?;
        fs::set_permissions(&launcher, Permissions::from_mode(0o600))?;
        Ok(Self {
            _temp: root,
            home,
            app,
            launcher,
        })
    }

    fn installed(&self) -> Result<Installation> {
        Installation::at(&self.home, None, &self.app.join("Manga"), OLD)
    }

    fn next(&self) -> PathBuf {
        self.home.join(format!(".local/opt/Manga-{NEW}-x86_64"))
    }
}

fn checksum(header: &mut [u8]) {
    header[148..156].fill(b' ');
    let check = header[..512].iter().map(|&b| u32::from(b)).sum::<u32>();
    header[148..156].copy_from_slice(format!("{check:06o}\0 ").as_bytes());
}

fn member(name: &str, data: &[u8]) -> Vec<u8> {
    let mut header = vec![0; 512];
    let path = format!("Manga-Linux-{NEW}-x86_64/{name}");
    header[..path.len()].copy_from_slice(path.as_bytes());
    let mode = if matches!(name, "Manga" | "instalar.sh") {
        "0000755"
    } else {
        "0000644"
    };
    header[100..107].copy_from_slice(mode.as_bytes());
    header[108..115].fill(b'0');
    header[116..123].fill(b'0');
    header[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
    header[136..147].fill(b'0');
    header[156] = b'0';
    header[257..265].copy_from_slice(b"ustar\x0000");
    checksum(&mut header);
    header.extend(data);
    header.resize(header.len().next_multiple_of(512), 0);
    header
}

fn members() -> Vec<u8> {
    let mut content = Vec::new();
    for &name in archive::REQUIRED {
        let data: &[u8] = match name {
            "Manga" => b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0\x3e\0",
            "instalar.sh" => b"#!/usr/bin/env bash\nversion='2.0.0'\nexit 1\n",
            _ => b"data",
        };
        content.extend(member(name, data));
    }
    content
}

fn gzip(tar: &[u8]) -> Vec<u8> {
    let mut stream = GzEncoder::new(Vec::new(), Compression::fast());
    stream.write_all(tar).unwrap();
    stream.write_all(&[0; 1024]).unwrap();
    stream.finish().unwrap()
}

#[test]
fn portable_obsolete_and_ambiguous_launchers_are_never_updated() -> Result<()> {
    let case = Example::new()?;
    let installed = case.installed()?;
    let binary = case.app.join("Manga");
    Installation::at(&case.home, Some(Path::new("")), &binary, OLD)?;
    let portable = case.home.join("Manga");
    fs::copy(&binary, &portable)?;
    assert!(Installation::at(&case.home, None, &portable, OLD).is_err());
    assert!(Installation::at(&case.home, None, &binary, NEW).is_err());
    assert!(Installation::at(&case.home, Some(Path::new("relative")), &binary, OLD).is_err());
    let original = fs::read_to_string(&case.launcher)?;
    for bad in [
        original.replace(OLD, NEW),
        format!("{original}Exec=/bin/false\n"),
        original.replace("Icon=", "Other="),
        original.replace("Exec=", "Exec ="),
    ] {
        fs::write(&case.launcher, bad)?;
        assert!(case.installed().is_err());
    }
    let changed = fs::read(&case.launcher)?;
    let empty = private_dir(&installed.base)?;
    assert!(promote(&installed, empty, &case.next()).is_err());
    assert!(!case.next().exists());
    assert_eq!(fs::read(&case.launcher)?, changed);
    fs::remove_file(&case.launcher)?;
    let fake = case.home.join("shortcut");
    fs::write(&fake, &original)?;
    symlink(&fake, &case.launcher)?;
    assert!(case.installed().is_err());
    fs::remove_file(&case.launcher)?;
    fs::write(&case.launcher, original)?;
    fs::remove_file(&binary)?;
    symlink(&portable, &binary)?;
    assert!(case.installed().is_err());
    Ok(())
}

#[test]
fn theme_icon_survives_update_without_modifying_program_files() -> Result<()> {
    let case = Example::new()?;
    let old = fs::read_to_string(&case.launcher)?;
    let png = include_bytes!("../../../assets/manga.png");
    let current = case.installed()?;
    current.set_icon(0, &[])?;
    current.unchanged()?;
    assert!(current.set_icon(8, png).is_err());
    assert!(current.set_icon(5, &[]).is_err());
    current.set_icon(5, png)?;
    let themed = fs::read_to_string(&case.launcher)?;
    assert!(themed.contains("/.Manga-accent-5.png\n"));
    assert!(themed.contains("GenericName[es]"));
    let ruby = case.installed()?;
    let icon = ruby.base.join(".Manga-accent-5.png");
    assert_eq!(fs::read(icon)?, png);
    ruby.set_icon(5, png)?;
    ruby.unchanged()?;
    let link = ruby.base.join(".Manga-accent-7.png");
    symlink(&case.launcher, &link)?;
    assert!(ruby.set_icon(7, png).is_err());
    assert!(link.is_symlink());
    ruby.unchanged()?;
    ruby.set_icon(0, &[])?;
    assert_eq!(fs::read_to_string(&case.launcher)?, old);
    case.installed()?.set_icon(5, png)?;
    let current = case.installed()?;
    let stage = private_dir(&current.base)?;
    archive::extract(&gzip(&members())[..], NEW, stage.path())?;
    promote(&current, stage, &case.next())?;
    assert_eq!(
        fs::read_to_string(&case.launcher)?,
        themed.replace(OLD, NEW)
    );
    let updated = Installation::at(&case.home, None, &case.next().join("Manga"), NEW)?;
    updated.set_icon(0, &[])?;
    assert_eq!(fs::read_to_string(&case.launcher)?, old.replace(OLD, NEW));
    Ok(())
}

#[test]
fn extract_and_switch_preserves_the_old_tree_and_translated_menu() -> Result<()> {
    let case = Example::new()?;
    let installed = case.installed()?;
    let stage = private_dir(&installed.base)?;
    let mut tar = members();
    tar.extend(member("docs/more/novo guia.txt", b"guide"));
    tar.extend(member("licencas/extra.txt", b"notice"));
    archive::extract(&gzip(&tar)[..], NEW, stage.path())?;
    assert!(!stage.path().join("instalar.sh").exists());
    let old = fs::read_to_string(&case.launcher)?;
    promote(&installed, stage, &case.next())?;
    assert_eq!(
        fs::read(case.next().join("docs/more/novo guia.txt"))?,
        b"guide"
    );
    assert_eq!(fs::read(case.next().join("licencas/extra.txt"))?, b"notice");
    assert_eq!(fs::read(case.app.join("Manga"))?, b"old");
    assert_eq!(fs::read_to_string(&case.launcher)?, old.replace(OLD, NEW));
    assert!(case.installed().is_err());
    Installation::at(&case.home, None, &case.next().join("Manga"), NEW)?;
    Ok(())
}

#[test]
fn conflicts_and_menu_write_failure_do_not_replace_user_files() -> Result<()> {
    let case = Example::new()?;
    let installed = case.installed()?;
    let original = fs::read(&case.launcher)?;
    fs::create_dir(case.next())?;
    let fresh = private_dir(&installed.base)?;
    fs::write(fresh.path().join("Manga"), b"new")?;
    assert!(promote(&installed, fresh, &case.next()).is_err());
    fs::remove_dir(case.next())?;
    symlink(&case.app, case.next())?;
    assert!(promote(&installed, private_dir(&installed.base)?, &case.next()).is_err());
    assert!(case.next().is_symlink());
    fs::remove_file(case.next())?;
    // Root can override the ordinary owner's read-only directory.
    if fs::metadata(&case.launcher)?.uid() != 0 {
        let menu = case.launcher.parent().unwrap();
        fs::set_permissions(menu, Permissions::from_mode(0o500))?;
        let failure = promote(&installed, private_dir(&installed.base)?, &case.next());
        fs::set_permissions(menu, Permissions::from_mode(0o700))?;
        assert!(failure.is_err());
        assert!(!case.next().exists());
    }
    assert_eq!(fs::read(&case.launcher)?, original);
    assert_eq!(fs::read(case.app.join("Manga"))?, b"old");
    Ok(())
}

#[test]
fn mutation_of_an_open_payload_fails_and_renaming_cannot_substitute_code() -> Result<()> {
    let root = tempfile::tempdir()?;
    let update = staged(root.path(), b"verified")?;
    let path = root.path().join(PAYLOAD);
    let open = update.verify(OLD)?;
    fs::write(&path, b"modified")?;
    assert!(update.private_copy(open, root.path()).is_err());
    fs::write(&path, b"verified")?;
    let open = update.verify(OLD)?;
    fs::rename(&path, root.path().join("other"))?;
    fs::write(&path, b"modified")?;
    let mut original = Vec::new();
    update
        .private_copy(open, root.path())?
        .read_to_end(&mut original)?;
    assert_eq!(original, b"verified");
    assert!(update.verify(OLD).is_err());
    Ok(())
}

#[test]
fn interrupted_installation_recovers_only_an_identical_complete_tree() -> Result<()> {
    let case = Example::new()?;
    let current = case.installed()?;
    let next = case.next();
    let bytes = gzip(&members());
    let prepared = || {
        let stage = private_dir(&current.base)?;
        archive::extract(&bytes[..], NEW, stage.path())?;
        Ok::<_, anyhow::Error>(stage)
    };
    let first = prepared()?;
    fs::rename(first.path(), &next)?;
    let program = next.join("Manga");
    let inode = fs::metadata(&program)?.ino();
    let extra = next.join("personal");
    fs::write(&extra, "do not remove")?;
    assert!(promote(&current, prepared()?, &next).is_err());
    assert_eq!(fs::read_to_string(&extra)?, "do not remove");
    fs::remove_file(&extra)?;
    let doc = next.join("docs/local-privacy.md");
    fs::write(&doc, "edit")?;
    assert!(promote(&current, prepared()?, &next).is_err());
    assert_eq!(fs::read(&doc)?, b"edit");
    fs::remove_file(&doc)?;
    symlink(next.join("docs/network-privacy.md"), &doc)?;
    assert!(promote(&current, prepared()?, &next).is_err());
    current.unchanged()?;
    fs::remove_file(&doc)?;
    fs::write(&doc, "data")?;
    fs::set_permissions(&doc, Permissions::from_mode(0o600))?;
    promote(&current, prepared()?, &next)?;
    assert_eq!(fs::metadata(&program)?.ino(), inode);
    Installation::at(&case.home, None, &program, NEW)?;
    Ok(())
}

#[test]
fn signed_install_failure_marks_the_attempt_but_tampering_cannot_authorize_it() -> Result<()> {
    let case = Example::new()?;
    let current = case.installed()?;
    let dir = case.home.join("cache");
    let update = staged(&dir, &gzip(&members()))?;
    fs::write(dir.join(PAYLOAD), b"corrupt")?;
    assert!(update.install_at(OLD, &current).is_err());
    assert!(!update.attempted());
    fs::write(dir.join(PAYLOAD), gzip(&members()))?;
    // The miniature ELF header passes format inspection but cannot be run.
    assert!(update.install_at(OLD, &current).is_err());
    assert!(update.attempted());
    current.unchanged()?;
    assert!(!case.next().exists());
    assert_eq!(fs::read_dir(&current.base)?.count(), 1);
    Ok(())
}

#[test]
fn paths_links_extensions_and_resource_limits_are_checked_before_writing() -> Result<()> {
    let root = tempfile::tempdir()?;
    let victim = root.path().join("victim");
    fs::create_dir(&victim)?;
    let check = |bad: Vec<u8>| {
        let stage = private_dir(root.path())?;
        let mut tar = bad;
        tar.extend(members());
        assert!(archive::extract(&gzip(&tar)[..], NEW, stage.path()).is_err());
        Ok::<_, anyhow::Error>(())
    };
    for name in [
        "../victim/file",
        "docs/../../victim/file",
        "docs//extra",
        "/tmp/file",
        "docs/./extra",
        "other",
        "docs/\\extra",
        "docs/bad\nname",
        "LEIA-ME.txt",
    ] {
        check(member(name, b"data"))?;
    }
    for kind in b"12xgKLS5" {
        let mut entry = member("docs/override", b"data");
        entry[156] = *kind;
        checksum(&mut entry);
        check(entry)?;
    }
    let mut long = member("docs/huge", b"tiny");
    long[124..135].copy_from_slice(b"77777777777");
    checksum(&mut long);
    check(long)?;
    let mut invalid = member("docs/test", b"data");
    invalid[148] ^= 1;
    check(invalid)?;
    let mut excess = Vec::new();
    for index in 0..256 {
        excess.extend(member(&format!("docs/{index}"), b"a"));
    }
    check(excess)?;
    let stage = private_dir(root.path())?;
    symlink(&victim, stage.path().join("docs"))?;
    assert!(archive::extract(&gzip(&members())[..], NEW, stage.path()).is_err());
    assert_eq!(fs::read_dir(victim)?.count(), 0);
    Ok(())
}

#[test]
fn malformed_archive_bodies_and_extra_gzip_streams_are_rejected() -> Result<()> {
    let root = tempfile::tempdir()?;
    let tar = members();
    let archive = gzip(&tar);
    let mut wrong_crc = archive.clone();
    let crc = archive.len() - 8;
    wrong_crc[crc] ^= 1;
    let mut bad_padding = tar.clone();
    bad_padding[516] = 1;
    let mut garbage = tar.clone();
    garbage.extend([0; 1024]);
    garbage.push(1);
    for bytes in [
        gzip(&tar[1024..]),
        gzip(&bad_padding),
        gzip(&garbage),
        wrong_crc,
        archive[..archive.len() - 1].to_vec(),
        [archive.clone(), archive.clone()].concat(),
    ] {
        let stage = private_dir(root.path())?;
        assert!(archive::extract(&bytes[..], NEW, stage.path()).is_err());
    }
    let stage = private_dir(root.path())?;
    assert!(archive::extract(&archive[..], OLD, stage.path()).is_err());
    Ok(())
}

#[test]
#[ignore = "requires the official 1.20.0 Linux executable and 2.0.0 Linux archive in dist/"]
fn official_packages_with_the_real_installer_and_escaped_home() -> Result<()> {
    // Pin both inputs before executing a real binary. A fresh local key signs
    // the update fixture. No network, credentials or real profile are used.
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("dist");
    let old = fs::read(dist.join(format!("Manga-Linux-{OLD}-x86_64/Manga")))?;
    assert_eq!(
        hex(&Sha256::digest(&old)),
        "d712d141e82b7e8950fb34f733eb98e66b9b3d496bbcf0dfd58066765a333ca1"
    );
    let archive = fs::read(dist.join(format!("Manga-Linux-{NEW}-x86_64.tar.gz")))?;
    assert_eq!(
        hex(&Sha256::digest(&archive)),
        "11f30c9b4b8adb87e350dc66126fa653d2171dfb15a0cc941d7760ab46058d13"
    );
    let root = tempfile::tempdir()?;
    let home = root.path().join(r#"Pessoa com espaço 50% $ " ` \ fim"#);
    let data = root.path().join("custom menu");
    let profile = data.join("Manga");
    fs::create_dir_all(&profile)?;
    fs::write(profile.join("sentinel"), b"preserve")?;
    let source = private_dir(root.path())?;
    for name in ["Manga.png", "dfn3_ll.nnef.tar", "LEIA-ME.txt"] {
        fs::write(source.path().join(name), b"old")?;
    }
    for name in ["docs", "licencas"] {
        fs::create_dir(source.path().join(name))?;
    }
    fs::write(source.path().join("Manga"), &old)?;
    fs::set_permissions(source.path().join("Manga"), Permissions::from_mode(0o700))?;
    let run_installer = |path: &Path, version: &str| -> Result<()> {
        let script =
            include_str!("../../../scripts/install_linux.sh").replace("@VERSION@", version);
        fs::write(path.join("instalar.sh"), script)?;
        let result = Command::new("/usr/bin/bash")
            .arg("instalar.sh")
            .current_dir(path)
            .env_clear()
            .env("HOME", &home)
            .env("XDG_DATA_HOME", &data)
            .env("PATH", "/usr/bin:/bin")
            .stdin(Stdio::null())
            .output()?;
        ensure!(result.status.success(), "Fixture installation failed");
        Ok(())
    };
    run_installer(source.path(), OLD)?;
    let current = home.join(format!(".local/opt/Manga-{OLD}-x86_64/Manga"));
    let installed = Installation::at(&home, Some(&data), &current, OLD)?;
    assert!(probe(&current, NEW, &installed.base).is_err());
    let update = staged(&root.path().join("offline"), &archive)?;
    let executable = update.install_at(OLD, &installed)?;
    assert_eq!(
        executable,
        home.join(format!(".local/opt/Manga-{NEW}-x86_64/Manga"))
    );
    assert!(update.attempted());
    Installation::at(&home, Some(&data), &executable, NEW)?;
    assert!(installed.unchanged().is_err());
    assert_eq!(fs::read(current)?, old);
    assert!(!executable.with_file_name("instalar.sh").exists());
    let launcher = data.join(format!("applications/{ID}.desktop"));
    let upgraded = fs::read(&launcher)?;
    // Running the official manual installation on the same tree must agree
    // with all 32 published files and reproduce the same desktop entry.
    let manual = private_dir(root.path())?;
    archive::extract(&archive[..], NEW, manual.path())?;
    run_installer(manual.path(), NEW)?;
    assert_eq!(fs::read(&launcher)?, upgraded);
    assert_eq!(fs::read(profile.join("sentinel"))?, b"preserve");
    assert_eq!(fs::read_dir(profile)?.count(), 1);
    Ok(())
}
