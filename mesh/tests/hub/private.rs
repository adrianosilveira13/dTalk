use super::*;
use peer_rooms::{
    hub::{Audience, Batch, Details, PrivateFile},
    model::{DirectUpdate, Packet, Server},
};
const TITLE: &str = "Material exclusivo · Edição 8721";

fn send(node: &Node, audience: &Audience, paths: &[PathBuf]) -> Result<()> {
    act(
        node,
        Request::PublishPrivate {
            audience: audience.clone(),
            details: Details {
                title: TITLE.into(),
                description: "Distribuição restrita".into(),
                ..Default::default()
            },
            entries: Batch::inspect(paths)?.entries,
        },
    )
}
fn get_view(node: &Node, audience: &Audience) -> Arc<hub::View> {
    hub(node).conversation(audience)
}
fn receive(node: &Node, audience: &Audience) -> Result<Id> {
    receive_card(node, audience, true)
}

fn receive_card(node: &Node, audience: &Audience, complete: bool) -> Result<Id> {
    wait_for(node, "private listing", |v| {
        v.conversation(audience).catalog.iter().any(|p| {
            p.title == TITLE
                && if complete {
                    p.seeds() >= 1
                } else {
                    p.available > 0
                }
        })
    })?;
    let view = get_view(node, audience);
    assert_eq!(view.catalog.len(), 1);
    let publication = &view.catalog[0];
    let id = publication.id;
    assert!(id.is_private());
    wait(6, || {
        node.rx.try_iter().any(|packet| {
            let message = match packet {
                Packet::Control(Server::Direct {
                    update: DirectUpdate::Message(m),
                    ..
                }) if audience.members().len() == 2 => m,
                Packet::Control(Server::Group {
                    members,
                    update: DirectUpdate::Message(m),
                    ..
                }) if members
                    == audience
                        .members()
                        .iter()
                        .map(|k| *k.as_bytes())
                        .collect::<Vec<_>>() =>
                {
                    m
                }
                _ => return false,
            };
            let file =
                PrivateFile::parse(&message.text, message.id).expect("live private file message");
            assert_eq!(file.title, TITLE);
            assert_eq!(file.slot, id.slot);
            assert_eq!(file.size, publication.size);
            assert_eq!(file.count as usize, publication.count());
            assert!(PrivateFile::parse(&message.text, message.id.wrapping_add(1)).is_none());
            true
        })
    })?;
    Ok(id)
}
fn incoming(
    node: &Node,
    audience: &Audience,
    file: Id,
    disk: &Disk,
    expected: &[u8],
) -> Result<()> {
    act(
        node,
        Request::Choose {
            id: file.publication(),
            files: vec![file],
            directory: disk.dir(),
        },
    )?;
    wait_for(node, "private complete", |v| {
        status(&v.conversation(audience), file, Status::Complete)
    })?;
    let v = get_view(node, audience);
    let f = v.file(file).unwrap();
    assert!(f.seeding);
    assert_eq!(fs::read(&f.download.as_ref().unwrap().path)?, expected);
    Ok(())
}
fn no_trace(owner: &Node, disk: &Disk, audience: &Audience, file: Id) -> Result<()> {
    assert!(get_view(owner, audience).files.is_empty());
    assert!(hub(owner).files.is_empty());
    assert!(
        act(
            owner,
            Request::Download {
                id: file,
                directory: disk.dir()
            }
        )
        .is_err()
    );
    assert!(
        act(
            owner,
            Request::Choose {
                id: file.publication(),
                files: vec![file],
                directory: disk.dir()
            }
        )
        .is_err()
    );
    assert_eq!(fs::read_dir(disk.dir())?.count(), 0);
    assert!(!owner.rx.try_iter().any(|p| matches!(
        p,
        Packet::Control(Server::Direct { .. } | Server::Group { .. })
    )));
    // The server owner never received a private manifest, even as a cache.
    if let Some(bytes) = &*disk.saved.lock().unwrap() {
        let checkpoint: serde_json::Value = serde_json::from_slice(bytes)?;
        assert!(checkpoint["items"].as_array().unwrap().is_empty());
        assert!(checkpoint["packages"].as_array().unwrap().is_empty());
    }
    Ok(())
}

#[test]
fn direct_transfer_over_ten_mib_private_stop_and_restart_hide_names_from_server_owner() -> Result<()>
{
    let [o, a, b] = [Disk::new()?, Disk::new()?, Disk::new()?];
    let server = owner(&o)?;
    let code = invite(&server, 0, false)?;
    let alice = Device::join(code.clone(), profile(1))?.start(a.clone())?;
    let bob = Device::join(code, profile(2))?.start(b.clone())?;
    connections(&[&server, &alice, &bob])?;
    wait_for(&alice, "packages", |v| v.package_connections == 2)?;
    let me = alice.control.view().device;
    let peer = bob.control.view().device;
    let key = server.control.view().info.server;
    let audience = Audience::new(key, me, ChatTarget::Direct(peer))?;
    let other = Audience::new(key, me, ChatTarget::Direct(server.control.view().device))?;
    let bytes = payload(16 * 1024 * 1024 + 21);
    let first = a.source("Vídeo confidencial.mp4", &bytes)?;
    let second = a.source("anotações.txt", b"not requested")?;
    send(&alice, &audience, &[first.clone(), second])?;
    let id = receive(&bob, &audience)?;
    assert_eq!(receive(&alice, &audience)?, id);
    let large = Id { file: 1, ..id };
    let skipped = Id { file: 2, ..id };
    assert_eq!(
        get_view(&bob, &audience).file(large).unwrap().size,
        bytes.len() as u64
    );
    incoming(&bob, &audience, large, &b, &bytes)?;
    assert!(!b.dir().join("anotações.txt").exists());
    assert_eq!(get_view(&alice, &audience).file(skipped).unwrap().sent, 0);
    wait_for(&alice, "private seed", |v| {
        v.conversation(&audience).file(large).unwrap().seeds() == 2
    })?;
    act(
        &bob,
        Request::Seed {
            id: large,
            enabled: false,
        },
    )?;
    wait_for(&alice, "stop in private", |v| {
        v.conversation(&audience).file(large).unwrap().seeds() == 1
    })?;
    close(&bob)?;
    wait_for(&alice, "offline", |v| v.connections == 1)?;
    assert!(send(&alice, &audience, &[first]).is_err());
    let bob = b.resume()?;
    connections(&[&server, &alice, &bob])?;
    assert!(!get_view(&bob, &audience).file(large).unwrap().seeding);
    for n in [&alice, &bob] {
        assert!(hub(n).files.is_empty() && hub(n).catalog.is_empty());
        assert!(get_view(n, &other).files.is_empty());
    }
    assert!(send(&server, &audience, &[o.source("bad.txt", b"bad")?]).is_err());
    no_trace(&server, &o, &audience, large)?;
    act(&alice, Request::Withdraw(id))?;
    wait_for(&bob, "private withdrawal", |v| {
        v.conversation(&audience).catalog.is_empty()
    })?;
    assert_eq!(fs::read(b.dir().join("Vídeo confidencial.mp4"))?, bytes);
    no_trace(&server, &o, &audience, large)?;
    for n in [&bob, &alice, &server] {
        close(n)?;
    }
    Ok(())
}

#[test]
fn fixed_private_group_can_use_another_seed_without_exposing_it_to_direct_chats() -> Result<()> {
    let [o, a, b, c] = [Disk::new()?, Disk::new()?, Disk::new()?, Disk::new()?];
    let server = owner(&o)?;
    let code = invite(&server, 0, false)?;
    let alice = Device::join(code.clone(), profile(1))?.start(a.clone())?;
    let bob = Device::join(code.clone(), profile(2))?.start(b.clone())?;
    let carol = Device::join(code, profile(3))?.start(c.clone())?;
    connections(&[&server, &alice, &bob, &carol])?;
    wait_for(&alice, "packages", |v| v.package_connections == 3)?;
    let key = server.control.view().info.server;
    let [me, peer, third] = [&alice, &bob, &carol].map(|n| n.control.view().device);
    let audience = Audience::new(
        key,
        me,
        ChatTarget::Group(PrivateGroup::new(key, vec![me, peer, third])?),
    )?;
    let pair = Audience::new(key, me, ChatTarget::Direct(peer))?;
    let bytes = payload(11 * 1024 * 1024 + 374);
    send(&alice, &audience, &[a.source("group.zip", &bytes)?])?;
    let id = receive(&bob, &audience)?;
    assert_eq!(receive(&carol, &audience)?, id);
    let file = Id { file: 1, ..id };
    incoming(&bob, &audience, file, &b, &bytes)?;
    wait_for(&carol, "two private seeds", |v| {
        v.conversation(&audience).file(file).unwrap().seeds() == 2
    })?;
    assert_eq!(hub(&bob).local_groups(key, peer).count(), 1);
    // Blocking another participant hides the entire group, including
    // transfers with an otherwise trusted third party in that same group.
    bob.control
        .request(Command::BlockDevice { device: third })?;
    wait_for(&bob, "suspend hidden group", |v| {
        v.conversation(&audience).files.is_empty()
    })?;
    wait_for(&alice, "retract hidden group availability", |v| {
        v.conversation(&audience)
            .file(file)
            .is_some_and(|f| f.seeds() == 1)
    })?;
    bob.control
        .request(Command::UnblockDevice { device: third })?;
    wait_for(&alice, "restore group availability", |v| {
        v.conversation(&audience)
            .file(file)
            .is_some_and(|f| f.seeds() == 2)
    })?;
    wait_for(&carol, "reconnected group", |v| {
        v.conversation(&audience)
            .file(file)
            .is_some_and(|f| f.seeds() == 2)
    })?;
    close(&alice)?;
    wait_for(&carol, "only private copy", |v| {
        v.conversation(&audience).file(file).unwrap().seeds() == 1
    })?;
    incoming(&carol, &audience, file, &c, &bytes)?;
    assert!(get_view(&bob, &pair).catalog.is_empty());
    assert!(hub(&carol).files.is_empty());
    no_trace(&server, &o, &audience, file)?;
    for n in [&bob, &carol, &server] {
        close(n)?;
    }
    Ok(())
}

#[test]
fn deleting_a_live_card_retires_only_that_offer_and_never_erases_verified_files() -> Result<()> {
    use peer_rooms::model::{Client, DirectAction};
    let [o, a, b] = [Disk::new()?, Disk::new()?, Disk::new()?];
    let server = owner(&o)?;
    let ticket = invite(&server, 0, false)?;
    let alice = Device::join(ticket.clone(), profile(1))?.start(a.clone())?;
    let bob = Device::join(ticket, profile(2))?.start(b.clone())?;
    connections(&[&server, &alice, &bob])?;
    wait_for(&alice, "private links", |v| v.package_connections == 2)?;
    let [host, me, peer] = [&server, &alice, &bob].map(|n| n.control.view().device);
    let pair = Audience::new(host, me, ChatTarget::Direct(peer))?;
    let group = PrivateGroup::new(host, vec![host, me, peer])?;
    let three = Audience::new(host, me, ChatTarget::Group(group.clone()))?;
    let content = b"Private recording";
    let file = a.source("faixa.wav", content)?;
    send(&alice, &pair, std::slice::from_ref(&file))?;
    let direct_id = receive(&bob, &pair)?;
    assert_eq!(receive(&alice, &pair)?, direct_id);
    incoming(
        &bob,
        &pair,
        Id {
            file: 1,
            ..direct_id
        },
        &b,
        content,
    )?;
    assert!(
        alice
            .control
            .submit_text(
                ChatTarget::Direct(peer),
                Some(direct_id.slot),
                "edited marker".into()
            )?
            .recv_timeout(Duration::from_secs(3))?
            .is_err()
    );
    bob.control
        .attachment(attachment::Request::Forget {
            peer: me,
            message: Some(direct_id.slot),
        })?
        .result
        .recv_timeout(Duration::from_secs(3))??;
    assert!(get_view(&bob, &pair).files[0].seeding);
    send(&alice, &three, &[file])?;
    let group_id = receive(&bob, &three)?;
    assert_eq!(receive(&server, &three)?, group_id);
    assert_eq!(receive(&alice, &three)?, group_id);
    command(
        &alice,
        Client::Direct {
            peer: short_id(host, peer),
            action: DirectAction::Remove { id: direct_id.slot },
        },
    )?;
    for n in [&alice, &bob] {
        wait_for(n, "deleted live direct card", |v| {
            v.conversation(&pair).catalog.is_empty()
        })?;
        assert_eq!(get_view(n, &three).catalog[0].id, group_id);
    }
    assert_eq!(fs::read(b.dir().join("faixa.wav"))?, content);
    alice.control.request(Command::Group {
        group,
        action: DirectAction::Remove { id: group_id.slot },
    })?;
    for n in [&bob, &server, &alice] {
        wait_for(n, "deleted live group card", |v| {
            v.conversation(&three).catalog.is_empty()
        })?;
    }
    for n in [&bob, &alice, &server] {
        close(n)?;
    }
    Ok(())
}

#[test]
fn failed_profile_writes_cannot_send_dangling_cards_or_reactivate_a_stopped_seed() -> Result<()> {
    let [a, b] = [Disk::new()?, Disk::new()?];
    let alice = owner(&a)?;
    let bob = Device::join(invite(&alice, 0, false)?, profile(1))?.start(b.clone())?;
    connections(&[&alice, &bob])?;
    wait_for(&alice, "private file capability", |v| {
        v.package_connections == 1
    })?;
    let me = alice.control.view().device;
    let peer = bob.control.view().device;
    let audience = Audience::new(me, me, ChatTarget::Direct(peer))?;
    let body = b"copy survives a failed checkpoint";
    let paths = [a.source("Kept.txt", body)?];

    *a.writable.lock().unwrap() = false;
    send(&alice, &audience, &paths)?;
    wait_for(&alice, "private write error", |v| {
        let conversation = v.conversation(&audience);
        conversation.preparing.is_none() && conversation.error.is_some()
    })?;
    assert!(get_view(&alice, &audience).catalog.is_empty());
    assert!(
        hub(&alice).error.is_none(),
        "an error in a PV leaked into the server view"
    );
    assert!(get_view(&bob, &audience).catalog.is_empty());
    assert!(!bob.rx.try_iter().any(|p| matches!(
        p,
        Packet::Control(Server::Direct {
            update: DirectUpdate::Message(_),
            ..
        })
    )));
    assert_eq!(fs::read_dir(a.root.path().join("hub"))?.count(), 0);

    *a.writable.lock().unwrap() = true;
    send(&alice, &audience, &paths)?;
    let id = receive(&bob, &audience)?;
    assert_eq!(receive(&alice, &audience)?, id);
    assert!(get_view(&alice, &audience).error.is_none());
    let file = Id { file: 1, ..id };
    incoming(&bob, &audience, file, &b, body)?;
    wait_for(&alice, "second private seed", |v| {
        v.conversation(&audience).file(file).unwrap().seeds() == 2
    })?;

    *b.writable.lock().unwrap() = false;
    assert!(
        act(
            &bob,
            Request::Seed {
                id: file,
                enabled: false
            }
        )
        .is_err()
    );
    assert!(!get_view(&bob, &audience).file(file).unwrap().seeding);
    wait_for(&alice, "stop despite disk failure", |v| {
        v.conversation(&audience).file(file).unwrap().seeds() == 1
    })?;
    *b.writable.lock().unwrap() = true;
    wait(7, || {
        let checkpoint: serde_json::Value =
            serde_json::from_slice(b.saved.lock().unwrap().as_ref().unwrap()).unwrap();
        checkpoint["packages"][0]["locals"][0]["seed"] == false
    })?;
    close(&bob)?;
    let bob = b.resume()?;
    connections(&[&alice, &bob])?;
    assert!(!get_view(&bob, &audience).file(file).unwrap().seeding);
    assert_eq!(hub(&bob).local_pairs(peer).collect::<Vec<_>>(), vec![me]);
    assert_eq!(fs::read(b.dir().join("Kept.txt"))?, body);
    close(&bob)?;
    close(&alice)?;

    // Recreate a crash before the message was acknowledged. Restore must
    // clear just the staging indexes and leave the local original untouched.
    let stage = a
        .last_stage
        .lock()
        .unwrap()
        .clone()
        .context("missing private preflight")?;
    *a.saved.lock().unwrap() = Some(stage);
    let alice = a.resume()?;
    wait_for(&alice, "restore without a private card", |v| v.enabled)?;
    assert!(get_view(&alice, &audience).catalog.is_empty());
    assert_eq!(fs::read_dir(a.root.path().join("hub"))?.count(), 0);
    assert_eq!(fs::read(&paths[0])?, body);
    close(&alice)?;
    Ok(())
}

#[test]
fn queued_private_batch_reaches_late_member_from_restarted_partial_seed() -> Result<()> {
    let [o, a, b, c] = [Disk::new()?, Disk::new()?, Disk::new()?, Disk::new()?];
    let server = owner(&o)?;
    let code = invite(&server, 0, false)?;
    let alice = Device::join(code.clone(), profile(1))?.start(a.clone())?;
    let bob = Device::join(code.clone(), profile(2))?.start(b.clone())?;
    let carol = Device::join(code, profile(3))?.start(c.clone())?;
    connections(&[&server, &alice, &bob, &carol])?;
    let key = server.control.view().info.server;
    let [me, peer, third] = [&alice, &bob, &carol].map(|n| n.control.view().device);
    let group = PrivateGroup::new(key, vec![me, peer, third])?;
    let audience = Audience::new(key, me, ChatTarget::Group(group.clone()))?;
    close(&bob)?;
    close(&carol)?;
    connections(&[&server, &alice])?;
    let bytes = payload(10 * 1024 * 1024 + 173);
    let paths = [
        a.source("01.zip", &bytes)?,
        a.source("02.txt", b"not requested")?,
    ];
    send(&alice, &audience, &paths)?;
    let id = receive(&alice, &audience)?;
    let file = Id { file: 1, ..id };
    let skipped = Id { file: 2, ..id };
    let delivered = |n: &Node, count| {
        let view = n.control.view();
        let Some(log) = view.group_logs.get(&group.id()) else {
            return false;
        };
        let Some(row) = log.messages().next() else {
            return false;
        };
        log.delivery(row.id) == Some((count, 2)) && log.messages().count() == 1
    };
    assert!(delivered(&alice, 0));
    close(&alice)?;
    let alice = a.resume()?;
    let bob = b.resume()?;
    connections(&[&server, &alice, &bob])?;
    assert_eq!(receive(&bob, &audience)?, id);
    wait(10, || delivered(&alice, 1))?;
    incoming(&bob, &audience, file, &b, &bytes)?;
    close(&alice)?;
    close(&bob)?;
    let bob = b.resume()?;
    let carol = c.resume()?;
    connections(&[&server, &bob, &carol])?;
    assert_eq!(receive_card(&carol, &audience, false)?, id);
    assert_eq!(get_view(&carol, &audience).catalog[0].available, 1);
    assert_eq!(get_view(&carol, &audience).catalog[0].seeds(), 0);
    wait(10, || delivered(&bob, 2) && delivered(&carol, 2))?;
    assert_eq!(
        get_view(&carol, &audience).file(skipped).unwrap().seeds(),
        0
    );
    assert!(!b.dir().join("02.txt").exists());
    incoming(&carol, &audience, file, &c, &bytes)?;
    act(
        &bob,
        Request::Seed {
            id: file,
            enabled: false,
        },
    )?;
    wait_for(&carol, "only Carol seeding", |v| {
        v.conversation(&audience)
            .file(file)
            .is_some_and(|f| f.seeds() == 1)
    })?;
    assert_eq!(
        fs::read(
            &get_view(&bob, &audience)
                .file(file)
                .unwrap()
                .download
                .as_ref()
                .unwrap()
                .path
        )?,
        bytes
    );
    no_trace(&server, &o, &audience, file)?;
    assert!(o.account.groups.lock().unwrap().is_empty());
    for n in [&bob, &carol, &server] {
        close(n)?;
    }
    Ok(())
}
