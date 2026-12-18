mod common;
use anyhow::{Result, bail, ensure};
use common::*;
use peer_rooms::{model::*, *};
use std::time::{Duration, Instant};

fn next(n: &Node, mut wanted: impl FnMut(Server) -> bool) -> Result<()> {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(5) {
        if let Ok(Packet::Control(event)) = n.rx.recv_timeout(Duration::from_millis(100))
            && wanted(event)
        {
            return Ok(());
        }
    }
    bail!("Missing expected event")
}
fn history(n: &Node, room: Id, count: usize) -> Result<Vec<Chat>> {
    let mut found = vec![];
    next(n, |s| match s {
        Server::History { room: r, messages } if r == room && messages.len() == count => {
            found = messages;
            true
        }
        _ => false,
    })?;
    Ok(found)
}
#[test]
fn scoped_member_never_sees_a_private_channel_and_revocation_survives_reboot() -> Result<()> {
    let public = Channel::new("aberto", Kind::Text, 0);
    let hidden = Channel::new("equipe", Kind::Text, 1);
    let a = public.id;
    let b = hidden.id;
    let host_mem = Memory::default();
    let owner = create(Policy::Isolated, vec![public, hidden])?.start(host_mem.clone())?;
    let ticket = invite(&owner, a, true)?;
    let guest_mem = Memory::default();
    let joined = Device::join(ticket.clone(), profile(1))?;
    let id = short_id(ticket.server(), joined.public_key());
    let guest = joined.start(guest_mem.clone())?;
    next(
        &guest,
        |s| matches!(s,Server::State{rooms,..} if rooms.len()==1 && rooms[0].id==a),
    )?;
    wait(4, || owner.control.view().online == 2)?;
    let replay = Device::join(ticket, profile(2))?.start(Ephemeral)?;
    next(&replay, |s| matches!(s, Server::Denied { .. }))?;
    command(&owner, Client::Join { room: b })?;
    command(
        &owner,
        Client::Say {
            text: "somente equipe".into(),
        },
    )?;
    history(&owner, b, 1)?;
    command(&guest, Client::Join { room: b })?;
    next(&guest, |s| matches!(s, Server::Warning { .. }))?;
    command(&guest, Client::DeleteRoom { room: b })?;
    next(&guest, |s| matches!(s, Server::Warning { .. }))?;
    command(
        &owner,
        Client::SaveRoom {
            guild: 1,
            kind: Kind::Text,
            room: Some(a),
            name: "Geral".into(),
            icon: 1,
        },
    )?;
    next(
        &guest,
        |s| matches!(s,Server::State{rooms,..} if rooms.len()==1 && rooms[0].name=="Geral"),
    )?;
    command(&owner, Client::Kick { id })?;
    next(&guest, |s| matches!(s, Server::Denied { .. }))?;
    guest.control.shutdown();
    owner.control.shutdown();
    let restarted = host_mem.resume()?;
    ready(&restarted)?;
    assert_eq!(restarted.control.view().tickets.len(), 0);
    ensure!(
        Device::restore(&guest_mem.0.lock().unwrap()).is_err(),
        "Revoked device restored"
    );
    restarted.control.shutdown();
    Ok(())
}

#[test]
fn history_reconciles_edits_after_partition_and_direct_text_never_syncs() -> Result<()> {
    let public = Channel::new("geral", Kind::Text, 0);
    let room = public.id;
    let vault = Memory::default();
    let owner = create(Policy::Isolated, vec![public])?.start(Memory::default())?;
    let ticket = invite(&owner, 0, false)?;
    let writer = Device::join(ticket.clone(), profile(1))?;
    let writer_id = short_id(ticket.server(), writer.public_key());
    let reader = Device::join(ticket, profile(2))?;
    let reader_id = short_id(reader.summary().server, reader.public_key());
    let nodes = vec![
        owner,
        writer.start(Memory::default())?,
        reader.start(vault.clone())?,
    ];
    converge(&nodes, false, 10)?;
    let mut nodes = nodes;
    command(&nodes[1], Client::Say { text: "v1".into() })?;
    let id = history(&nodes[2], room, 1)?[0].id;
    command(
        &nodes[1],
        Client::Direct {
            peer: reader_id,
            action: DirectAction::Typing,
        },
    )?;
    next(
        &nodes[2],
        |s| matches!(s, Server::Direct { peer, update: DirectUpdate::Typing } if peer == writer_id),
    )?;
    assert!(!nodes[1].rx.try_iter().any(|e| matches!(
        e,
        Packet::Control(Server::Direct {
            update: DirectUpdate::Typing,
            ..
        })
    )));
    command(
        &nodes[1],
        Client::Direct {
            peer: reader_id,
            action: DirectAction::Say {
                text: "NÃO REPLICAR".into(),
            },
        },
    )?;
    next(
        &nodes[2],
        |s| matches!(s,Server::Direct{peer,update:DirectUpdate::Message(chat)} if peer==writer_id && chat.text=="NÃO REPLICAR"),
    )?;
    assert!(
        !nodes[0]
            .rx
            .try_iter()
            .any(|e| matches!(e, Packet::Control(Server::Direct { .. })))
    );
    nodes.pop().unwrap().control.shutdown();
    converge(&nodes, false, 4)?;
    command(
        &nodes[1],
        Client::Edit {
            id,
            text: "v2".into(),
        },
    )?;
    for i in 0..8 {
        command(
            &nodes[1],
            Client::Say {
                text: format!("mais {i}"),
            },
        )?;
    }
    history(&nodes[0], room, 9)?;
    drop(nodes.remove(0));
    converge(&nodes, false, 4)?;
    let returned = vault.resume()?;
    let messages = history(&returned, room, 9)?;
    assert!(
        messages
            .iter()
            .any(|m| m.id == id && m.edited && m.text == "v2")
    );
    returned.control.shutdown();
    let saved: serde_json::Value = serde_json::from_slice(&vault.0.lock().unwrap())?;
    assert_eq!(
        saved["history"][room.to_string()].as_array().unwrap().len(),
        9
    );
    assert!(saved.get("direct").is_none());
    nodes[0].control.shutdown();
    Ok(())
}

#[test]
fn storage_failure_never_grants_access_or_consumes_a_single_use_code() -> Result<()> {
    struct RejectFirstGrant(bool);
    impl Vault for RejectFirstGrant {
        fn store(&mut self, _: &Summary, data: &[u8]) -> Result<()> {
            let state: serde_json::Value = serde_json::from_slice(data)?;
            if !self.0 && state["tickets"][0]["uses"] == 1 {
                self.0 = true;
                bail!("Simulated disk full");
            }
            Ok(())
        }
    }
    let owner = create(Policy::Isolated, vec![Channel::new("Test", Kind::Text, 0)])?
        .start(RejectFirstGrant(false))?;
    let ticket = invite(&owner, 0, true)?;
    let denied = Device::join(ticket.clone(), profile(1))?.start(Ephemeral)?;
    next(&denied, |s| matches!(s, Server::Denied { .. }))?;
    assert!(matches!(
        owner.control.notices.recv_timeout(Duration::from_secs(1))?,
        Notice::Error(_)
    ));
    assert_eq!(owner.control.view().tickets[0].uses, 0);
    assert_eq!(owner.control.view().online, 1);
    let admitted = Device::join(ticket, profile(2))?.start(Ephemeral)?;
    let nodes = [owner, admitted];
    converge(&nodes, false, 4)?;
    assert_eq!(nodes[0].control.view().tickets[0].uses, 1);
    for n in nodes {
        n.control.shutdown();
    }
    Ok(())
}

#[test]
fn failed_admin_writes_do_not_publish_or_consume_a_revision() -> Result<()> {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    struct Disk {
        full: Arc<AtomicBool>,
        memory: Memory,
    }
    impl Vault for Disk {
        fn store(&mut self, info: &Summary, data: &[u8]) -> Result<()> {
            ensure!(
                !self.full.load(Ordering::SeqCst),
                "Simulated storage failure"
            );
            self.memory.store(info, data)
        }
    }
    let memory = Memory::default();
    let full = Arc::new(AtomicBool::new(false));
    let public = Channel::new("Chat", Kind::Text, 0);
    let room = public.id;
    let owner = create(
        Policy::Isolated,
        vec![public, Channel::new("Other", Kind::Text, 0)],
    )?
    .start(Disk {
        memory: memory.clone(),
        full: full.clone(),
    })?;
    let ticket = invite(&owner, room, false)?;
    let joining = Device::join(ticket.clone(), profile(1))?;
    let id = short_id(ticket.server(), joining.public_key());
    let guest = joining.start(Ephemeral)?;
    let nodes = [owner, guest];
    converge(&nodes, false, 4)?;
    let [owner, guest] = &nodes;
    full.store(true, Ordering::SeqCst);
    for action in [
        Client::SaveGuild {
            guild: Some(1),
            name: "Uncommitted".into(),
            icon: 1,
        },
        Client::DeleteRoom { room },
        Client::Kick { id },
    ] {
        command(owner, action)?;
        next(
            owner,
            |s| matches!(s, Server::Warning { message } if message.contains("cancelada")),
        )?;
        assert_eq!(owner.control.view().tickets.len(), 1);
        assert_eq!(owner.control.view().info.name, "Arcade");
    }
    // A canceled kick leaves access unchanged. A new signed event confirms
    // the guest was never detached and its original room still exists.
    command(
        guest,
        Client::Say {
            text: "still here".into(),
        },
    )?;
    assert_eq!(history(owner, room, 1)?[0].text, "still here");
    full.store(false, Ordering::SeqCst);
    command(
        owner,
        Client::SaveGuild {
            guild: Some(1),
            name: "Durable".into(),
            icon: 1,
        },
    )?;
    wait(4, || guest.control.view().info.name == "Durable")?;
    command(owner, Client::Kick { id })?;
    next(guest, |s| matches!(s, Server::Denied { .. }))?;
    owner.control.shutdown();
    guest.control.shutdown();
    let back = memory.resume()?;
    ready(&back)?;
    let view = back.control.view();
    assert_eq!(view.info.name, "Durable");
    assert!(view.tickets.is_empty() && view.members.is_empty());
    history(&back, room, 0)?;
    back.control.shutdown();
    Ok(())
}
