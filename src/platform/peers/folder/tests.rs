//! All records and identities in this test are disposable and loopback-only.
use super::*;
use peer_rooms::{Channel, Command, Invitation, Node, Notice, Policy, model::*};
use std::time::{Duration, Instant};

struct Sandbox(PathBuf);

impl Sandbox {
    fn new() -> Result<Self> {
        let dir = std::env::temp_dir().join(format!("manga-vault-{}", moxim::core::random_id()));
        fs::create_dir(&dir)?;
        Ok(Self(dir))
    }
    fn vault(&self, path: &str) -> Result<LocalVault> {
        let root = self.0.join(path);
        fs::create_dir_all(&root)?;
        Ok(LocalVault(root))
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn owner() -> Result<(Device, Id)> {
    let chat = Channel::new("general", Kind::Text, 0);
    let id = chat.id;
    Ok((
        Device::create(
            "Manga".into(),
            1,
            Policy::Isolated,
            vec![chat, Channel::new("private", Kind::Text, 0)],
            Profile {
                name: "A".into(),
                avatar: 1,
            },
        )?,
        id,
    ))
}

fn wait(mut condition: impl FnMut() -> bool) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !condition() {
        ensure!(
            Instant::now() < deadline,
            "Timed out waiting for test peers"
        );
        std::thread::sleep(Duration::from_millis(15));
    }
    Ok(())
}

fn history(node: &Node, room: Id) -> Result<()> {
    ensure!(node.tx.send(Client::Join { room }.into()).is_ok());
    wait(|| {
        node.rx.try_iter().any(|packet| {
        matches!(packet, Packet::Control(Server::History{room:r,messages}) if r == room && messages.iter().any(|m|m.text=="saved chat"))
    })
    })
}

#[test]
fn owner_scoped_guest_invitation_and_history_survive_folder_change() -> Result<()> {
    let temp = Sandbox::new()?;
    let host = temp.vault("host")?;
    let member = temp.vault("guest")?;
    let (device, room) = owner()?;
    let key = device.public_key();
    let a = device.start(host.clone())?;
    wait(|| a.control.view().ready)?;
    a.control.request(Command::Invite {
        scope: room,
        single: false,
        lifetime_secs: 300,
    })?;
    let Notice::Invitation(code) = a.control.notices.recv_timeout(Duration::from_secs(5))? else {
        anyhow::bail!("Missing invitation")
    };
    let user = Device::join(
        Invitation::parse(&code)?,
        Profile {
            name: "B".into(),
            avatar: 2,
        },
    )?;
    let id = user.public_key();
    let b = user.start(member.clone())?;
    wait(|| b.control.view().ready && a.control.view().online == 2)?;
    for node in [&a, &b] {
        ensure!(node.tx.send(Client::Join { room }.into()).is_ok());
    }
    ensure!(
        a.tx.send(
            Client::Say {
                text: "saved chat".into()
            }
            .into()
        )
        .is_ok()
    );
    history(&b, room)?;
    for node in [&a, &b] {
        node.control.shutdown();
    }
    wait(|| a.control.is_stopped() && b.control.is_stopped())?;
    let settings = MediaOptions {
        chat: Some(false),
        game_volume: Some(0.4),
        ..Default::default()
    };
    let mut resumed = vec![];
    for (i, vault) in [host, member].into_iter().enumerate() {
        vault.remember(key)?;
        vault.save_media_options(key, &settings)?;
        let photo = vault.0.join("avatar.png");
        fs::write(&photo, include_bytes!("../../../../assets/manga.png"))?;
        let expected = vault
            .photo(Some(key), files::PhotoChange::Choose(photo, true))?
            .image;
        assert!(expected.is_some());
        let old = vault.default_servers();
        let unrelated = old.join("other.txt");
        fs::write(&unrelated, b"unchanged")?;
        let dest = temp.vault(&format!("Dados João {i}"))?.default_servers();
        let bytes = fs::read(vault.file(key)?)?;
        assert_eq!(vault.relocate(&dest)?, 0);
        let reopened = LocalVault(vault.0.clone());
        assert_eq!(reopened.servers()?, dest);
        assert!(reopened.files(files::Change::Inspect)?.cached > 0);
        assert_eq!(reopened.files(files::Change::Clear)?.cached, 0);
        assert_eq!(
            reopened.photo(Some(key), files::PhotoChange::Load)?.image,
            expected
        );
        assert!(!old.join(LocalVault::filename(key)).exists());
        assert_eq!(fs::read(&unrelated)?, b"unchanged");
        assert_eq!(fs::read(reopened.file(key)?)?, bytes);
        assert_eq!(reopened.recent(), Some(key));
        assert!(reopened.media_options(key)? == settings);
        let restored = reopened.load(key, &Default::default())?;
        assert_eq!(restored.public_key(), [key, id][i]);
        assert_eq!(restored.summary().owner, i == 0);
        assert_eq!(restored.summary().scope, [0, room][i]);
        let running = restored.start(reopened.clone())?;
        wait(|| running.control.view().ready)?;
        history(&running, room)?;
        if i == 0 {
            assert_eq!(running.control.view().tickets.len(), 1);
        }
        // A writer created before moving back must use the current path.
        assert_eq!(reopened.relocate(&old)?, 0);
        assert_eq!(reopened.servers()?, old);
        assert!(!dest.exists());
        assert!(reopened.media_options(key)? == settings);
        resumed.push((running, reopened));
    }
    wait(|| resumed.iter().all(|(n, _)| n.control.view().online == 2))?;
    for (node, vault) in resumed {
        node.control.shutdown();
        wait(|| node.control.is_stopped())?;
        assert_eq!(vault.saved()?.0.len(), 1);
        assert!(!vault.location_file().exists());
    }
    Ok(())
}

#[test]
fn failed_commit_collision_or_disconnected_drive_never_overwrite_an_identity() -> Result<()> {
    let temp = Sandbox::new()?;
    let mut vault = temp.vault("main")?;
    let dest = temp.vault("alternative")?.default_servers();
    let (device, _) = owner()?;
    let key = device.public_key();
    let data = device.snapshot()?;
    assert!(!vault.location_file().exists());
    assert_eq!(vault.servers()?, vault.default_servers());
    vault.store(device.summary(), &data)?;
    let old = vault.file(key)?;
    let saved = fs::read(&old)?;
    let path = vault.0.join("test.png");
    fs::write(&path, include_bytes!("../../../../assets/manga.png"))?;
    let photo = vault
        .photo(Some(key), files::PhotoChange::Choose(path, true))?
        .image;
    let outcome = vault.move_with(&dest, |_, _| {
        assert_eq!(fs::read(dest.join(LocalVault::filename(key)))?, saved);
        anyhow::bail!("Simulated disk full")
    });
    assert!(outcome.is_err());
    assert_eq!(
        vault.photo(Some(key), files::PhotoChange::Load)?.image,
        photo
    );
    assert!(!dest.exists() && !vault.location_file().exists());
    assert_eq!(fs::read(&old)?, saved);
    assert!(vault.load(key, &Default::default())?.summary().owner);
    fs::create_dir(&dest)?;
    let existing = dest.join(LocalVault::filename(key));
    fs::write(&existing, b"keep this record")?;
    assert!(vault.relocate(&dest).is_err());
    assert_eq!(fs::read(&existing)?, b"keep this record");
    fs::remove_file(&existing)?;
    vault.relocate(&dest)?;
    let moved = dest.with_file_name("offline");
    fs::rename(&dest, &moved)?;
    assert!(vault.saved().is_err());
    assert!(vault.store(device.summary(), &data).is_err());
    assert!(!old.exists() && !dest.exists());
    fs::create_dir(&dest)?;
    fs::write(dest.join(MARKER), b"bad drive")?;
    assert!(vault.store(device.summary(), &data).is_err());
    assert_eq!(fs::read(moved.join(LocalVault::filename(key)))?, saved);
    Ok(())
}
