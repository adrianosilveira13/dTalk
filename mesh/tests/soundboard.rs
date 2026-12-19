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

struct Manual;
impl peer_rooms::Vault for Manual {
    fn store(&mut self, _: &peer_rooms::Summary, _: &[u8]) -> Result<()> {
        Ok(())
    }
    fn download_sounds(&self) -> bool {
        false
    }
    fn share_cached_sounds(&self) -> bool {
        false
    }
}

fn status(n: &Node, id: Id) -> Option<Availability> {
    n.control.view().sound_status.get(&id).copied()
}

#[test]
fn only_an_authorized_helper_replaces_an_offline_uploader() -> Result<()> {
    use peer_rooms::Command;
    let owner = create(
        Policy::Isolated,
        vec![Channel::new("Arcade", Kind::Voice, 0)],
    )?
    .start(Ephemeral)?;
    let code = invite(&owner, 0, false)?;
    let a = Device::join(code.clone(), profile(1))?.start(Ephemeral)?;
    let b = Device::join(code, profile(2))?.start(Manual)?;
    wait(8, || {
        a.control.view().online == 3 && b.control.view().online == 3
    })?;
    assert!(owner.control.view().download_sounds && owner.control.view().share_cached_sounds);
    assert!(!b.control.view().download_sounds && !b.control.view().share_cached_sounds);
    let audio = clip()?;
    ask(&a, Request::Add(labels("Som", "Jogos"), audio.clone()))?;
    let id = a.control.view().soundboard.sounds[0].id;
    wait(7, || {
        status(&owner, id) == Some(Availability::Local)
            && status(&b, id) == Some(Availability::Remote)
    })
    .context("Default preload and manual mode")?;
    assert!(ask(&b, Request::Local(id))?.is_none());
    assert!(owner.control.effects.is_empty() && b.control.effects.is_empty());
    owner.control.request(Command::ShareCachedSounds(false))?;
    a.control.shutdown();
    wait(8, || {
        a.control.is_stopped()
            && b.control.view().online == 2
            && status(&b, id) == Some(Availability::Unavailable)
    })
    .context("Stop helping and lose direct source")?;
    assert!(ask(&b, Request::Preview(id)).is_err());
    b.control.request(Command::DownloadSounds(true))?;
    owner.control.request(Command::ShareCachedSounds(true))?;
    wait(8, || status(&b, id) == Some(Availability::Local))
        .context("Recover from helper without author")?;
    assert_eq!(ask(&b, Request::Local(id))?.unwrap().bytes(), audio.bytes());
    assert!(b.control.effects.is_empty());
    owner.control.shutdown();
    wait(8, || b.control.view().online == 1)?;
    assert_eq!(
        ask(&b, Request::Preview(id))?.unwrap().bytes(),
        audio.bytes()
    );
    b.control.shutdown();
    Ok(())
}

#[test]
fn only_explicit_authorized_call_actions_reach_the_same_room_with_sender_identity() -> Result<()> {
    use peer_rooms::model::Client;
    let left = Channel::new("Arcade", Kind::Voice, 0);
    let right = Channel::new("Arena", Kind::Voice, 1);
    let (room, other) = (left.id, right.id);
    let owner = create(Policy::Isolated, vec![left, right])?.start(Ephemeral)?;
    let code = invite(&owner, 0, false)?;
    let sender = Device::join(code.clone(), profile(1))?.start(Ephemeral)?;
    let outside = Device::join(code, profile(2))?.start(Ephemeral)?;
    wait(8, || {
        sender.control.view().online == 3 && outside.control.view().online == 3
    })?;
    ask(&owner, Request::Add(labels("Efeito", "Reações"), clip()?))?;
    let id = owner.control.view().soundboard.sounds[0].id;
    wait(6, || {
        [&sender, &outside]
            .iter()
            .all(|n| status(n, id) == Some(Availability::Local))
    })?;
    assert!(ask(&sender, Request::Play(id)).is_err());
    for n in [&sender, &owner] {
        command(n, Client::Join { room })?;
    }
    command(&outside, Client::Join { room: other })?;
    wait(7, || {
        [&sender, &owner]
            .iter()
            .all(|n| n.control.view().links.iter().any(|l| l.in_voice))
    })?;
    let set = |broadcast| {
        ask(
            &owner,
            Request::Permissions(Permissions {
                edit: false,
                broadcast,
            }),
        )
    };
    set(false)?;
    wait(5, || {
        !sender.control.view().soundboard.permissions.broadcast
    })?;
    assert!(ask(&sender, Request::Play(id)).is_err());
    assert!(ask(&sender, Request::Preview(id))?.is_some());
    assert!(owner.control.effects.is_empty() && sender.control.effects.is_empty());
    set(true)?;
    wait(5, || sender.control.view().soundboard.permissions.broadcast)?;
    let control = |room, action| Request::InCall {
        room,
        sound: id,
        action,
    };
    assert!(ask(&sender, control(other, EffectAction::Play)).is_err());
    assert!(ask(&sender, control(other, EffectAction::Pause)).is_err());
    for _ in 0..12 {
        ask(&sender, control(room, EffectAction::Play))?;
    }
    for n in [&sender, &owner] {
        for _ in 0..12 {
            let event = n.control.effects.recv_timeout(Duration::from_secs(3))?;
            assert_eq!(event.sender, sender.control.view().device);
            assert_eq!(event.sound, id);
            assert_eq!(event.action, EffectAction::Play);
            assert_ne!(event.sender, event.sound.author);
            assert_eq!(event.room, room);
        }
        assert!(n.control.effects.is_empty());
    }
    for action in [EffectAction::Pause, EffectAction::Resume] {
        ask(&sender, control(room, action))?;
        for n in [&sender, &owner] {
            let event = n.control.effects.recv_timeout(Duration::from_secs(3))?;
            assert_eq!(event.action, action);
            assert_eq!(event.sender, sender.control.view().device);
            assert_eq!(event.room, room);
            assert_eq!(event.sound, id);
        }
    }
    assert!(
        outside
            .control
            .effects
            .recv_timeout(Duration::from_millis(500))
            .is_err()
    );
    assert!(ask(&outside, Request::Play(id)).is_err());
    for n in [sender, outside, owner] {
        n.control.shutdown()
    }
    Ok(())
}

#[test]
fn call_triggers_do_not_fetch_missing_audio_or_bypass_manual_mode() -> Result<()> {
    use peer_rooms::{Command, model::Client};
    let voice = Channel::new("Arcade", Kind::Voice, 0);
    let room = voice.id;
    let owner = create(Policy::Isolated, vec![voice])?.start(Ephemeral)?;
    let listener = Device::join(invite(&owner, 0, true)?, profile(1))?.start(Manual)?;
    ready(&listener)?;
    for n in [&owner, &listener] {
        command(n, Client::Join { room })?;
    }
    let audio = Clip::encode(&vec![[0, 2]; RATE * 40])?;
    ask(&owner, Request::Add(labels("Long", "Jogos"), audio.clone()))?;
    let id = owner.control.view().soundboard.sounds[0].id;
    wait(6, || {
        status(&listener, id) == Some(Availability::Remote)
            && owner.control.view().links.iter().any(|l| l.in_voice)
    })?;
    ask(&owner, Request::Play(id))?;
    assert!(
        listener
            .control
            .effects
            .recv_timeout(Duration::from_millis(350))
            .is_err()
    );
    assert!(ask(&listener, Request::Local(id))?.is_none());
    assert_eq!(status(&listener, id), Some(Availability::Remote));
    listener.control.request(Command::DownloadSounds(true))?;
    wait(5, || {
        status(&listener, id) == Some(Availability::Downloading)
    })?;
    listener.control.request(Command::DownloadSounds(false))?;
    wait(5, || {
        !listener.control.view().download_sounds
            && status(&listener, id) == Some(Availability::Remote)
    })?;
    assert!(ask(&listener, Request::Local(id))?.is_none());
    let preview = listener.control.soundboard(Request::Preview(id))?;
    wait(5, || {
        status(&listener, id) == Some(Availability::Downloading)
    })?;
    // A second disable while a user-requested preview runs must leave it alone.
    listener.control.request(Command::DownloadSounds(false))?;
    assert_eq!(
        preview
            .recv_timeout(Duration::from_secs(12))??
            .unwrap()
            .bytes(),
        audio.bytes()
    );
    wait(5, || status(&listener, id) == Some(Availability::Local))?;
    assert!(listener.control.effects.is_empty());
    ask(&owner, Request::Play(id))?;
    assert_eq!(
        listener
            .control
            .effects
            .recv_timeout(Duration::from_secs(3))?
            .sound,
        id
    );
    command(
        &listener,
        Client::Status {
            room,
            mic: false,
            deaf: true,
        },
    )?;
    std::thread::sleep(Duration::from_millis(1050));
    ask(&owner, Request::Play(id))?;
    assert!(
        listener
            .control
            .effects
            .recv_timeout(Duration::from_millis(450))
            .is_err()
    );
    for n in [listener, owner] {
        n.control.shutdown();
    }
    Ok(())
}

#[test]
fn revocation_removes_a_cached_authors_library_and_stops_retrieval() -> Result<()> {
    use peer_rooms::{model::Client, short_id};
    let owner = create(
        Policy::Isolated,
        vec![Channel::new("Arcade", Kind::Voice, 0)],
    )?
    .start(Ephemeral)?;
    let author = Device::join(invite(&owner, 0, true)?, profile(1))?;
    let person = short_id(author.summary().server, author.public_key());
    let author = author.start(Ephemeral)?;
    let reader = Device::join(invite(&owner, 0, true)?, profile(2))?.start(Ephemeral)?;
    wait(7, || {
        author.control.view().online == 3 && reader.control.view().online == 3
    })?;
    ask(&author, Request::Add(labels("Removed", "Jogos"), clip()?))?;
    let id = author.control.view().soundboard.sounds[0].id;
    wait(8, || {
        [&owner, &reader]
            .iter()
            .all(|n| status(n, id) == Some(Availability::Local))
    })?;
    command(&owner, Client::Kick { id: person })?;
    wait(8, || {
        [&owner, &reader]
            .iter()
            .all(|n| n.control.view().soundboard.find(id).is_none() && status(n, id).is_none())
    })?;
    for n in [&owner, &reader] {
        assert!(ask(n, Request::Preview(id)).is_err());
        assert!(ask(n, Request::Local(id)).is_err());
        assert!(ask(n, Request::Play(id)).is_err());
    }
    for n in [reader, author, owner] {
        n.control.shutdown();
    }
    Ok(())
}
