//! Synthetic records only. Never open a desktop profile or its credentials.
use super::*;
use crate::platform::peers::{
    MediaOptions,
    files::{
        Change, PhotoChange,
        wall::{Import, Wallpaper},
    },
};
use peer_rooms::{
    Channel, Device, LocalAddress, Policy, PublicKey, Vault,
    model::{Kind, Profile},
    soundboard::{Clip, Store as Sounds},
};
use serde_json::{Value, json};

const PASSWORD: &str = "synthetic passphrase 42";
const CHILD: &str = "MANGA_SYNTHETIC_RECOVERY_CHILD";
static SERIAL: Mutex<()> = Mutex::new(());

struct Sandbox(PathBuf);
impl Sandbox {
    fn new() -> Result<Self> {
        let dir =
            std::env::temp_dir().join(format!("manga-recovery-{:016x}", moxim::core::random_id()));
        fs::create_dir(&dir)?;
        Ok(Self(dir))
    }

    fn profile(&self, name: &str) -> Result<LocalVault> {
        let root = self.0.join(name);
        fs::create_dir(&root)?;
        let vault = LocalVault(root);
        vault.save_profile(&json!({"nickname":name,"download_sounds":false}))?;
        Ok(vault)
    }

    fn upload(&self) -> Result<PathBuf> {
        let input = self.0.join("private-file.png");
        image::RgbImage::from_pixel(150, 175, image::Rgb([71, 93, 224])).save(&input)?;
        Ok(input)
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn profile(name: &str) -> Profile {
    Profile {
        name: name.into(),
        avatar: 1,
    }
}

fn device(name: &str) -> Result<Device> {
    Device::create(
        name.into(),
        0,
        Policy::Isolated,
        vec![Channel::new("Lobby", Kind::Text, 0)],
        profile("LocalUser"),
    )
}

fn save(vault: &mut LocalVault, name: &str) -> Result<PublicKey> {
    let setup = device(name)?.configure(
        profile("LocalUser"),
        LocalAddress {
            ip: [10, 20, 30, 40].into(),
            port: 12000,
        },
        peer_rooms::Choices {
            metrics: true,
            ..Default::default()
        },
    )?;
    let key = setup.public_key();
    // A pre-2.0 device must be upgraded with the original key and history.
    let mut record: Value = serde_json::from_slice(&setup.snapshot()?)?;
    record["format"] = 1.into();
    record.as_object_mut().unwrap().remove("trust");
    Vault::store(vault, setup.summary(), &serde_json::to_vec(&record)?)?;
    assert_eq!(
        LocalVault::load(vault, key, &Default::default())?.public_key(),
        key
    );
    Ok(key)
}

fn original() -> Result<Clip> {
    Clip::encode(&[[1200, -2000]; 1000])
}

fn source(temp: &Sandbox) -> Result<LocalVault> {
    let mut vault = temp.profile("Original")?;
    let first = save(&mut vault, "Private-A")?;
    let second = save(&mut vault, "Private-B")?;
    let mut prefs = MediaOptions::default();
    prefs.board.master = 194;
    prefs.microphone = Some("Personal equipment".to_owned());
    vault.save_media_options(first, &prefs)?;
    let photo = temp.upload()?;
    vault.photo(Some(first), PhotoChange::Choose(photo.clone(), false))?;
    let (wall, _) = Import::open(&photo)?;
    let wallpaper = Wallpaper {
        scenes: vec![wall.scene.clone()],
        ..Default::default()
    };
    vault.save_wallpaper(second, 1, &wallpaper, &[wall])?;
    Sounds::store(&mut vault, first, &original()?, true)?;
    Sounds::store(&mut vault, second, &original()?, false)?;
    Sounds::store(
        &mut vault,
        second,
        &Clip::encode(&[[987, 787]; 1400])?,
        false,
    )?;
    assert!(vault.files(Change::Inspect)?.cached > 0);
    vault.remember(first)?;
    Ok(vault)
}

fn check(mut vault: LocalVault) -> Result<()> {
    let (servers, failed) = vault.saved()?;
    assert_eq!((servers.len(), failed), (2, 0));
    assert!(vault.recent().is_none());
    let first = servers[0].server;
    let second = servers[1].server;
    assert_eq!(servers[0].name, "Private-A");
    assert_eq!(servers[1].name, "Private-B");
    for server in &servers {
        assert!(!server.choices.metrics);
        assert_eq!(server.local, LocalAddress::default());
        assert_eq!(
            vault.load(server.server, &Default::default())?.public_key(),
            server.server
        );
    }
    assert_eq!(vault.media_options(first)?.board.master, 194);
    assert_eq!(vault.media_options(second)?.board.master, 100);
    assert!(Sounds::load(&mut vault, first, original()?.sha256())?.is_some());
    assert!(Sounds::load(&mut vault, second, original()?.sha256())?.is_none());
    assert!(Sounds::inventory(&mut vault, second)?.unwrap().is_empty());
    assert_eq!(vault.files(Change::Clear)?.cached, 0);
    let photo = vault.photo(Some(first), PhotoChange::Load)?;
    assert!(photo.image.is_some() && !photo.shared && photo.custom);
    let wall = vault.wallpaper(second, 1)?;
    assert!(vault.scene(second, 1, &wall.scenes[0]).is_ok());
    assert!(vault.scene(first, 1, &wall.scenes[0]).is_err());
    assert!(Sounds::load(&mut vault, first, original()?.sha256())?.is_some());
    Ok(())
}

fn restore_on_second_pc(root: PathBuf) -> Result<()> {
    // cfg(test) on Linux creates a new in-memory key in each process.
    // DPAPI is account-bound, so a second Windows process alone is not a
    // different Windows account. Verify that route separately in native QA.
    let destination = LocalVault(root.join("Target"));
    fs::create_dir(&destination.0)?;
    destination.save_profile(&json!({"nickname":"New PC","download_sounds":false}))?;
    let home = destination.photo(
        None,
        PhotoChange::Choose(root.join("private-file.png"), false),
    )?;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let from = LocalVault(root.join("Original"));
        assert!(from.read_profile::<Value>().is_err());
        assert_eq!(from.saved()?.1, 2);
    }
    let archive = root.join("copy.manga.age");
    let summary = destination.restore_backup(&archive, PASSWORD)?;
    assert_eq!((summary.servers, summary.files), (2, 3));
    assert_eq!(
        destination.read_profile::<Value>()?,
        Some(json!({"nickname":"New PC","download_sounds":false}))
    );
    assert_eq!(
        destination.photo(None, PhotoChange::Load)?.image,
        home.image
    );
    assert_eq!(
        destination
            .restore_backup(&archive, PASSWORD)
            .unwrap_err()
            .to_string(),
        OCCUPIED
    );
    check(destination)
}

#[test]
fn portable_encrypted_copy_reseals_under_an_independent_profile() -> Result<()> {
    if let Some(folder) = std::env::var_os(CHILD) {
        return restore_on_second_pc(PathBuf::from(folder));
    }
    let _guard = SERIAL.lock();
    let temp = Sandbox::new()?;
    let source = source(&temp)?;
    let archive = temp.0.join("copy.manga.age");
    let summary = source.backup(&archive, PASSWORD)?;
    assert_eq!((summary.servers, summary.files), (2, 3));
    let protected = fs::read(&archive)?;
    assert!(protected.starts_with(b"age-encryption.org/v1\n"));
    assert!(summary.bytes > 0 && summary.bytes < protected.len() as u64);
    for text in [
        PASSWORD,
        "Private-A",
        "LocalUser",
        "private-file.png",
        "Personal equipment",
    ] {
        assert!(!protected.windows(text.len()).any(|s| s == text.as_bytes()));
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&archive)?.permissions().mode() & 0o077, 0);
    }
    assert!(source.backup(&archive, PASSWORD).is_err());
    assert_eq!(fs::read(&archive)?, protected);
    let status = std::process::Command::new(std::env::current_exe()?)
        .env(CHILD, &temp.0)
        .args(["--exact", "platform::peers::recovery::tests::portable_encrypted_copy_reseals_under_an_independent_profile"])
        .status()?;
    ensure!(status.success(), "Falha ao restaurar no segundo processo.");
    let restored = LocalVault(temp.0.join("Target"));
    assert!(restored.0.join("perfil.mgp").exists());
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    assert!(restored.read_profile::<Value>().is_err());
    assert!(source.files(Change::Inspect)?.cached > 0);
    assert_eq!(source.saved()?.1, 0);
    Ok(())
}

#[test]
fn wrong_password_truncation_tampering_and_trailing_data_do_not_activate() -> Result<()> {
    let _guard = SERIAL.lock();
    let temp = Sandbox::new()?;
    let source = source(&temp)?;
    let target = temp.profile("New profile")?;
    let before = fs::read(target.0.join("perfil.mgp"))?;
    let archive = temp.0.join("copy.age");
    source.backup(&archive, PASSWORD)?;
    let mut data = fs::read(&archive)?;
    assert_eq!(
        target
            .restore_backup(&archive, "different password")
            .unwrap_err()
            .to_string(),
        INVALID
    );
    for change in 0..3 {
        let mut damaged = data.clone();
        match change {
            0 => {
                damaged.pop();
            }
            1 => *damaged.last_mut().unwrap() ^= 0x10,
            _ => damaged.extend_from_slice(b"private-trailer"),
        }
        fs::write(&archive, &damaged)?;
        let error = target.restore_backup(&archive, PASSWORD).unwrap_err();
        assert_eq!(format!("{error:#}"), INVALID);
        assert_eq!(target.saved()?.0.len(), 0);
        assert_eq!(fs::read(target.0.join("perfil.mgp"))?, before);
        assert_eq!(fs::read_dir(&target.0)?.count(), 1);
    }
    // A syntactically plausible age header must not request excessive work.
    let pos = data.windows(4).position(|w| w == b" 17\n").unwrap();
    data[pos + 1..pos + 3].copy_from_slice(b"39");
    fs::write(&archive, &data)?;
    assert_eq!(
        target
            .restore_backup(&archive, PASSWORD)
            .unwrap_err()
            .to_string(),
        INVALID
    );
    assert_eq!(fs::read_dir(&target.0)?.count(), 1);
    Ok(())
}

fn until(condition: &str, mut ready: impl FnMut() -> bool) -> Result<()> {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(12);
    while !ready() {
        ensure!(Instant::now() < deadline, "Tempo esgotado em {condition}");
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

fn send(node: &peer_rooms::Node, request: peer_rooms::model::Client) -> Result<()> {
    ensure!(node.tx.send(request.into()).is_ok(), "Fila encerrada.");
    Ok(())
}

fn received(node: &peer_rooms::Node, text: &str) -> bool {
    use peer_rooms::model::{Packet, Server};
    node.rx.try_iter().any(|p| {
        matches!(p, Packet::Control(Server::History {messages, ..})
        if messages.iter().any(|entry| entry.text == text))
    })
}

fn denied(node: &peer_rooms::Node) -> bool {
    use peer_rooms::model::{Packet, Server};
    node.rx
        .try_iter()
        .any(|p| matches!(p, Packet::Control(Server::Denied { .. })))
}

#[test]
fn chat_history_reopens_offline_and_stale_backup_cannot_reverse_revocation() -> Result<()> {
    use peer_rooms::{Command, Ephemeral, Invitation, Notice as Event, model::Client, short_id};
    use std::time::Duration;
    let _guard = SERIAL.lock();
    let temp = Sandbox::new()?;
    let source = temp.profile("Member")?;
    let owner_home = temp.profile("Owner")?;
    let owner = device("Local")?;
    let server = owner.public_key();
    let host = owner.start(owner_home.clone())?;
    until("primeira abertura", || host.control.view().ready)?;
    host.control.request(Command::Invite {
        scope: 0,
        single: true,
        lifetime_secs: 180,
    })?;
    let Event::Invitation(code) = host.control.notices.recv_timeout(Duration::from_secs(4))? else {
        anyhow::bail!("Convite de teste ausente.");
    };
    let joined = Device::join(Invitation::parse(&code)?, profile("Partner"))?;
    let id = short_id(server, joined.public_key());
    let guest = joined.start(source.clone())?;
    until("dois membros", || {
        host.control.view().online == 2 && guest.control.view().ready
    })?;
    const SENTINEL: &str = "private-chat-content-1339";
    send(
        &host,
        Client::Say {
            text: SENTINEL.into(),
        },
    )?;
    until("mensagem recebida", || received(&guest, SENTINEL))?;
    let stale = temp.0.join("before.age");
    source.backup(&stale, PASSWORD)?;
    send(&host, Client::Kick { id })?;
    until("revogação", || denied(&guest))?;
    guest.control.shutdown();
    assert!(source.load(server, &Default::default()).is_err());
    let rejected = temp.0.join("after.age");
    assert!(source.backup(&rejected, PASSWORD).is_err());
    assert!(!rejected.exists());

    let recovered = temp.profile("Stale")?;
    recovered.restore_backup(&stale, PASSWORD)?;
    let offline_copy = recovered
        .load(server, &Default::default())?
        .start(recovered.clone())?;
    until("recusa após recuperar chave antiga", || {
        denied(&offline_copy)
    })?;
    offline_copy.control.shutdown();
    assert_eq!(host.control.view().online, 1);
    assert!(recovered.load(server, &Default::default()).is_err());
    host.control.shutdown();

    let owner_archive = temp.0.join("owner.age");
    owner_home.backup(&owner_archive, PASSWORD)?;
    for path in [owner_home.file(server)?, owner_archive.clone()] {
        assert!(
            !fs::read(path)?
                .windows(SENTINEL.len())
                .any(|w| w == SENTINEL.as_bytes())
        );
    }
    let replacement = temp.profile("ReopenedOwner")?;
    replacement.restore_backup(&owner_archive, PASSWORD)?;
    let reopened = replacement
        .load(server, &Default::default())?
        .start(Ephemeral)?;
    until("histórico local restaurado", || {
        received(&reopened, SENTINEL)
    })?;
    reopened.control.shutdown();
    Ok(())
}

#[test]
fn destination_is_rechecked_under_the_commit_lock() -> Result<()> {
    let temp = Sandbox::new()?;
    let mut source = temp.profile("Old")?;
    save(&mut source, "Source")?;
    let mut stream = Vec::new();
    archive::write(&source, &mut stream)?;
    let mut destination = temp.profile("New")?;
    let target = destination.recovery_target()?;
    let stage = Stage::new(&target)?;
    let root = stage.0.clone();
    let mut incoming = LocalVault(root.clone());
    archive::read(&destination, &mut incoming, &mut stream.as_slice())?;
    let live = save(&mut destination, "Concurrent")?;
    let path = destination.file(live)?;
    let before = fs::read(&path)?;
    assert!(stage.activate(&destination, &target).is_err());
    assert!(!root.exists());
    assert_eq!(fs::read(&path)?, before);
    assert_eq!(destination.saved()?.0.len(), 1);
    assert_eq!(destination.saved()?.0[0].server, live);
    fs::write(&path, b"damaged")?;
    assert!(destination.recovery_target().is_err());
    assert_eq!(fs::read(&path)?, b"damaged");
    Ok(())
}

#[test]
fn malicious_frames_cannot_choose_paths_or_allocate_unbounded_records() -> Result<()> {
    let temp = Sandbox::new()?;
    let destination = temp.profile("Clean")?;
    let target = destination.recovery_target()?;
    let old = device("Old")?.snapshot()?;
    let mut frames = Vec::new();
    let start = b"Manga/Recovery/1\0";
    for count in [0u32, 129, u32::MAX] {
        frames.push([start.as_slice(), &count.to_le_bytes()].concat());
    }
    let header = [start.as_slice(), &1u32.to_le_bytes()].concat();
    frames.push([header.as_slice(), &u32::MAX.to_le_bytes()].concat());
    let mut record = Vec::new();
    for bytes in [old.as_slice(), b"{}"] {
        record.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        record.extend_from_slice(bytes);
    }
    let index = br#"{"photo":"Inherit","cache":{}}"#;
    for (data, count, suffix) in [
        (index.as_slice(), 0u32, b"MangaEndextra".as_slice()),
        (index.as_slice(), 0, b"MangaEn"),
        (index.as_slice(), u32::MAX, b"MangaEnd"),
        (
            br#"{"photo":{"Selected":"../../outside"},"cache":{}}"#,
            0,
            b"MangaEnd",
        ),
        (
            br#"{"photo":"Inherit","cache":{"x":{"kind":"Sound","last_used":1,"source":null}}}"#,
            0,
            b"MangaEnd",
        ),
    ] {
        frames.push(
            [
                header.as_slice(),
                &record,
                &(data.len() as u32).to_le_bytes(),
                data,
                &count.to_le_bytes(),
                suffix,
            ]
            .concat(),
        );
    }
    let duplicate = [
        record.as_slice(),
        &(index.len() as u32).to_le_bytes(),
        index,
    ]
    .concat();
    frames.push(
        [
            start.as_slice(),
            &2u32.to_le_bytes(),
            &duplicate,
            &duplicate,
            &[0u8; 4],
            b"MangaEnd",
        ]
        .concat(),
    );
    for frame in frames {
        let stage = Stage::new(&target)?;
        let mut incoming = LocalVault(stage.0.clone());
        assert!(archive::read(&destination, &mut incoming, &mut frame.as_slice()).is_err());
        drop(stage);
        assert_eq!(fs::read_dir(&destination.0)?.count(), 1);
    }
    assert!(!temp.0.join("outside").exists());
    assert!(destination.saved()?.0.is_empty());
    Ok(())
}

#[test]
fn custom_relay_requires_separate_local_import_and_preserves_relay_only() -> Result<()> {
    use peer_rooms::RelayCredential;
    let _guard = SERIAL.lock();
    let temp = Sandbox::new()?;
    let mut source = temp.profile("Source")?;
    let destination = temp.profile("Destination")?;
    let endpoint = "https://127.0.0.1:8443/";
    let host = rcgen::generate_simple_self_signed(["127.0.0.1".to_owned()])?;
    let token = RelayCredential::new(endpoint, host.cert.der(), &[29; 32])?;
    source.save_relay(&token)?;
    let relays = source.relay(token.id())?.into_relays();
    let identity = relays
        .create(
            "Room".into(),
            1,
            Policy::Community,
            vec![Channel::new("Chat", Kind::Text, 0)],
            profile("Local"),
        )?
        .configure(
            profile("Local"),
            LocalAddress::default(),
            peer_rooms::Choices {
                relay_only: true,
                metrics: true,
                ..Default::default()
            },
        )?;
    Vault::store(&mut source, identity.summary(), &identity.snapshot()?)?;
    let mut plain = Vec::new();
    archive::write(&source, &mut plain)?;
    for secret in [
        endpoint.as_bytes(),
        b"P2PN1-",
        host.cert.der().as_ref(),
        &[29; 32],
    ] {
        assert!(!plain.windows(secret.len()).any(|w| w == secret));
    }
    let path = temp.0.join("transport.age");
    source.backup(&path, PASSWORD)?;
    let error = destination.restore_backup(&path, PASSWORD).unwrap_err();
    assert!(error.to_string().contains("relay original"));
    assert!(!format!("{error:#}").contains(token.id()));
    assert!(destination.relays()?.0.is_empty() && destination.saved()?.0.is_empty());
    destination.save_relay(&token)?;
    destination.restore_backup(&path, PASSWORD)?;
    let restored = destination.load(identity.public_key(), &relays)?;
    assert!(restored.summary().choices.relay_only);
    assert!(!restored.summary().choices.metrics);
    Ok(())
}

#[test]
fn password_limits_and_interrupted_backups_do_not_leave_a_completed_file() -> Result<()> {
    let _guard = SERIAL.lock();
    let temp = Sandbox::new()?;
    let mut source = temp.profile("Damaged")?;
    let path = temp.0.join("copy.age");
    for invalid in ["", "short", "            ", &"x".repeat(1025)] {
        assert!(source.backup(&path, invalid).is_err());
        assert!(!path.exists());
    }
    let member = save(&mut source, "B")?;
    save(&mut source, "A")?;
    fs::write(source.file(member)?, b"damaged")?;
    assert!(source.backup(&path, PASSWORD).is_err());
    assert!(!path.exists());
    assert_eq!(fs::read_dir(&temp.0)?.count(), 1);
    let lock = RECOVERY.lock();
    assert_eq!(
        source.backup(&path, PASSWORD).unwrap_err().to_string(),
        BUSY
    );
    drop(lock);
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn backup_input_rejects_links_special_files_and_oversized_headers() -> Result<()> {
    use std::os::unix::fs::symlink;
    let _guard = SERIAL.lock();
    let temp = Sandbox::new()?;
    let destination = temp.profile("Clean")?;
    let path = temp.0.join("oversized.age");
    let fake = temp.0.join("link.age");
    fs::write(&path, b"private marker")?;
    symlink(&path, &fake)?;
    assert!(destination.backup(&fake, PASSWORD).is_err());
    assert_eq!(fs::read(&path)?, b"private marker");
    for candidate in [fake.as_path(), Path::new("/dev/null")] {
        assert!(destination.restore_backup(candidate, PASSWORD).is_err());
    }
    fs::File::options()
        .write(true)
        .open(&path)?
        .set_len(FILE_LIMIT + 1)?;
    assert!(destination.restore_backup(&path, PASSWORD).is_err());
    fs::write(
        &path,
        [
            b"age-encryption.org/v1\n-> scrypt ".as_slice(),
            &vec![b'A'; HEADER_LIMIT * 2],
        ]
        .concat(),
    )?;
    assert!(destination.restore_backup(&path, PASSWORD).is_err());
    assert_eq!(fs::read_dir(&destination.0)?.count(), 1);
    Ok(())
}
