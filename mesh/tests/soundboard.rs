mod common;
use anyhow::{Context, Result};
use common::*;
use peer_rooms::{Channel, Device, Ephemeral, Node, Policy, model::Kind, soundboard::*};
use std::time::Duration;

fn ask(node: &Node, action: Request) -> Result<Option<Clip>> {
    node.control
        .soundboard(action)?
        .recv_timeout(Duration::from_secs(15))?
}
fn labels(name: &str, category: &str) -> Labels {
    Labels {
        name: name.into(),
        category: category.into(),
        icon: Icon::Emoji(6),
    }
}
fn clip() -> Result<Clip> {
    Clip::encode(
        &(0..RATE * 3)
            .map(|i| [((i as f32 * 0.04).sin() * 14000.) as i16, 67])
            .collect::<Vec<_>>(),
    )
}

#[test]
fn any_uploader_author_only_deletion_and_private_preview_across_peers() -> Result<()> {
    let backup = Memory::default();
    let storage = Memory::default();
    let owner = create(
        Policy::Isolated,
        vec![Channel::new("Arcade", Kind::Voice, 0)],
    )?
    .start(backup.clone())?;
    let code = invite(&owner, 0, false)?;
    let a = Device::join(code.clone(), profile(1))?.start(storage.clone())?;
    let b = Device::join(code, profile(2))?.start(Ephemeral)?;
    wait(8, || {
        a.control.view().online == 3 && b.control.view().online == 3
    })?;
    let view = |n: &Node| n.control.view().soundboard;
    ask(&a, Request::Category("Memes".into()))?;
    wait(5, || {
        view(&owner).has_category("MEMES") && view(&b).has_category("Memes")
    })?;
    assert!(ask(&b, Request::Category("  memes ".into())).is_err());
    let audio = clip()?;
    let mut first = labels("Teste", "Memes");
    first.icon = Icon::photo(&vec![128; ICON_SIDE * ICON_SIDE * 4])?;
    ask(&a, Request::Add(first.clone(), audio.clone()))?;
    ask(&b, Request::Add(first.clone(), audio.clone()))?;
    wait(6, || {
        [&a, &b, &owner].iter().all(|n| view(n).sounds.len() == 2)
    })?;
    let id = |n: &Node| {
        view(&owner)
            .sounds
            .iter()
            .find(|s| s.id.author == n.control.view().device)
            .unwrap()
            .id
    };
    let start = id(&a);
    assert!(view(&b).find(start).unwrap().labels == first);
    assert!(ask(&owner, Request::Remove(start)).is_err());
    assert!(ask(&b, Request::Remove(start)).is_err());
    assert!(
        ask(
            &a,
            Request::Permissions(Permissions {
                edit: true,
                broadcast: false
            })
        )
        .is_err()
    );
    assert!(ask(&b, Request::Edit(start, labels("Outro", "Memes"))).is_err());
    let mine = ask(&a, Request::Preview(start))?.context("No local audio")?;
    let theirs = ask(&b, Request::Preview(start))?.context("No requested audio")?;
    assert_eq!(mine.sha256(), audio.sha256());
    assert_eq!(theirs.bytes(), audio.bytes());
    assert_eq!(theirs.decode()?.len(), 3 * RATE);
    for n in [&owner, &a, &b] {
        assert!(
            n.rx.try_iter()
                .all(|p| !matches!(p, peer_rooms::model::Packet::Audio(_)))
        );
    }
    ask(&owner, Request::Edit(start, labels("Novo ícone", "Jogos")))?;
    wait(6, || view(&b).find(start).is_none())?;
    let changed = id(&a);
    assert_eq!(changed.author, start.author);
    assert_eq!(view(&a).find(changed).unwrap().hash, audio.sha256());
    assert!(ask(&owner, Request::Remove(changed)).is_err());
    ask(
        &owner,
        Request::Permissions(Permissions {
            edit: true,
            broadcast: false,
        }),
    )?;
    wait(5, || view(&a).permissions.edit && view(&b).permissions.edit)?;
    ask(&b, Request::Edit(changed, labels("Editado", "Reações")))?;
    wait(5, || view(&owner).find(changed).is_none())?;
    let updated = id(&a);
    assert!(ask(&b, Request::Remove(updated)).is_err());
    assert!(ask(&a, Request::Remove(start)).is_err());
    ask(&a, Request::Remove(updated))?;
    wait(6, || {
        view(&owner).sounds.len() == 1 && view(&b).sounds.len() == 1
    })?;
    assert_eq!(view(&a).sounds[0].id.author, b.control.view().device);
    ask(&a, Request::Add(first, audio.clone()))?;
    wait(6, || view(&owner).sounds.len() == 2)?;
    let reused = id(&a);
    assert_eq!(reused.slot, start.slot);
    assert!(ask(&a, Request::Remove(updated)).is_err());
    a.control.shutdown();
    b.control.shutdown();
    owner.control.shutdown();
    wait(8, || owner.control.is_stopped() && a.control.is_stopped())?;
    let restored = backup.resume()?;
    ready(&restored)?;
    assert!(view(&restored).find(reused).is_some());
    assert!(view(&restored).find(start).is_none());
    assert!(view(&restored).has_category("Memes"));
    assert!(view(&restored).permissions.edit);
    assert!(ask(&restored, Request::Remove(reused)).is_err());
    let a = storage.resume()?;
    ready(&a)?;
    ask(&a, Request::Remove(reused))?;
    wait(9, || view(&restored).find(reused).is_none())?;
    a.control.shutdown();
    restored.control.shutdown();
    Ok(())
}

#[test]
fn libraries_do_not_cross_unrelated_grants_or_server_boundaries() -> Result<()> {
    let left = Channel::new("A", Kind::Voice, 0);
    let right = Channel::new("B", Kind::Voice, 1);
    let (l, r) = (left.id, right.id);
    let owner = create(Policy::Isolated, vec![left, right])?.start(Ephemeral)?;
    let a = Device::join(invite(&owner, l, true)?, profile(1))?.start(Ephemeral)?;
    let b = Device::join(invite(&owner, r, true)?, profile(2))?.start(Ephemeral)?;
    let other =
        create(Policy::Isolated, vec![Channel::new("A", Kind::Voice, 0)])?.start(Ephemeral)?;
    ready(&a)?;
    ready(&b)?;
    ready(&other)?;
    ask(&a, Request::Category("Privado".into()))?;
    ask(&a, Request::Add(labels("A", "Privado"), clip()?))?;
    wait(6, || owner.control.view().soundboard.sounds.len() == 1)?;
    let id = owner.control.view().soundboard.sounds[0].id;
    for node in [&b, &other] {
        assert!(node.control.view().soundboard.sounds.is_empty());
        assert!(!node.control.view().soundboard.has_category("Privado"));
        assert!(ask(node, Request::Preview(id)).is_err());
        assert!(ask(node, Request::Remove(id)).is_err());
    }
    for n in [a, b, other, owner] {
        n.control.shutdown();
    }
    Ok(())
}

#[test]
fn full_minute_survives_a_superseded_preview_and_concurrent_catalog_changes() -> Result<()> {
    let voice = Channel::new("Arcade", Kind::Voice, 0);
    let room = voice.id;
    let owner = create(Policy::Isolated, vec![voice])?.start(Ephemeral)?;
    let guest = Device::join(invite(&owner, 0, true)?, profile(2))?.start(Ephemeral)?;
    ready(&guest)?;
    for node in [&owner, &guest] {
        command(node, peer_rooms::model::Client::Join { room })?;
    }
    wait(8, || {
        [&owner, &guest]
            .iter()
            .all(|node| node.control.view().links.iter().any(|l| l.in_voice))
    })?;
    let minute = Clip::encode(&vec![[0; 2]; MAX_FRAMES])?;
    let tiny = clip()?;
    ask(
        &guest,
        Request::Add(labels("Minuto", "Jogos"), minute.clone()),
    )?;
    ask(&guest, Request::Add(labels("Curto", "Jogos"), tiny.clone()))?;
    wait(5, || owner.control.view().soundboard.sounds.len() == 2)?;
    let lib = owner.control.view().soundboard;
    let (short, long) = (lib.sounds[0].id, lib.sounds[1].id);
    let obsolete = owner.control.soundboard(Request::Preview(long))?;
    std::thread::sleep(Duration::from_millis(660));
    assert_eq!(
        ask(&owner, Request::Preview(short))?.unwrap().bytes(),
        tiny.bytes()
    );
    assert!(obsolete.recv_timeout(Duration::from_secs(1)).is_err());
    let pending = owner.control.soundboard(Request::Preview(long))?;
    for n in 0..8 {
        let mut more = labels(&format!("Extra {n}"), "Jogos");
        more.icon = Icon::photo(&vec![n; ICON_SIDE * ICON_SIDE * 4])?;
        ask(&guest, Request::Add(more, tiny.clone()))?;
    }
    let downloaded = pending.recv_timeout(Duration::from_secs(16))??.unwrap();
    assert_eq!(downloaded.sha256(), minute.sha256());
    assert_eq!(downloaded.decode()?.len(), MAX_FRAMES);
    assert_eq!(owner.control.view().soundboard.sounds.len(), 10);
    for node in [&owner, &guest] {
        assert_eq!(node.control.view().online, 2);
        assert!(node.control.view().links.iter().any(|l| l.in_voice));
        assert!(
            node.rx
                .try_iter()
                .all(|p| !matches!(p, peer_rooms::model::Packet::Audio(_)))
        );
    }
    guest.control.shutdown();
    owner.control.shutdown();
    Ok(())
}

#[test]
fn failed_checkpoints_never_publish_or_destroy_a_recording() -> Result<()> {
    use peer_rooms::{Summary, Vault};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    #[derive(Default, Clone)]
    struct Disk {
        blocked: Arc<AtomicBool>,
        memory: Memory,
        background: bool,
    }
    impl Vault for Disk {
        fn store(&mut self, info: &Summary, bytes: &[u8]) -> Result<()> {
            anyhow::ensure!(!self.blocked.load(Ordering::SeqCst), "Storage full");
            self.memory.store(info, bytes)
        }
        fn background_writer(&self) -> Option<Box<dyn Vault>> {
            self.background
                .then(|| Box::new(self.clone()) as Box<dyn Vault>)
        }
    }
    for background in [false, true] {
        let disk = Disk {
            background,
            ..Default::default()
        };
        let owner = create(
            Policy::Isolated,
            vec![Channel::new("Arcade", Kind::Voice, 0)],
        )?
        .start(disk.clone())?;
        let guest = Device::join(invite(&owner, 0, true)?, profile(2))?.start(Ephemeral)?;
        ready(&guest)?;
        let audio = clip()?;
        ask(&owner, Request::Add(labels("A", "Jogos"), audio.clone()))?;
        wait(5, || guest.control.view().soundboard.sounds.len() == 1)?;
        let id = guest.control.view().soundboard.sounds[0].id;
        disk.blocked.store(true, Ordering::SeqCst);
        assert!(ask(&owner, Request::Remove(id)).is_err());
        assert!(owner.control.view().soundboard.find(id).is_some());
        assert!(ask(&owner, Request::Add(labels("B", "Jogos"), audio.clone())).is_err());
        assert_eq!(owner.control.view().soundboard.sounds.len(), 1);
        assert_eq!(
            ask(&owner, Request::Preview(id))?.unwrap().sha256(),
            audio.sha256()
        );
        disk.blocked.store(false, Ordering::SeqCst);
        ask(&owner, Request::Category("Ritmo".into()))?;
        wait(5, || guest.control.view().soundboard.has_category("Ritmo"))?;
        assert!(guest.control.view().soundboard.find(id).is_some());
        assert_eq!(guest.control.view().soundboard.sounds.len(), 1);
        ask(&owner, Request::Remove(id))?;
        wait(6, || guest.control.view().soundboard.sounds.is_empty())?;
        guest.control.shutdown();
        owner.control.shutdown();
    }
    Ok(())
}
