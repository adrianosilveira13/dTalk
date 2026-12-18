mod common;
use anyhow::Result;
use common::*;
use peer_rooms::{Availability::*, model::*, *};

fn sees(node: &Node, name: &str, status: Availability, count: usize) -> bool {
    let view = node.control.view();
    view.roster.len() == count
        && view
            .roster
            .iter()
            .filter(|m| m.profile.name == name && m.status == status)
            .count()
            == 1
}

#[test]
fn offline_before_first_contact_rejoin_idle_and_persist_without_addresses() -> Result<()> {
    let room = Channel::new("Voz", Kind::Voice, 1);
    let voice = room.id;
    let host = create(Policy::Isolated, vec![room])?.start(Ephemeral)?;
    let ticket = invite(&host, 0, false)?;
    let first = Memory::default();
    let a = Device::join(ticket.clone(), profile(1))?.start(first.clone())?;
    wait(8, || sees(&host, "Peer 1", Online, 2))?;
    a.control.shutdown();
    wait(5, || sees(&host, "Peer 1", Offline, 2))?;

    let second = Memory::default();
    let b = Device::join(ticket, profile(2))?.start(second.clone())?;
    wait(8, || sees(&b, "Peer 1", Offline, 3))?;
    let before = b.control.view();
    assert_eq!(before.online, 2);
    assert_eq!(before.contacts, 1);
    assert!(before.members.is_empty());
    assert_eq!(before.roster.iter().filter(|m| m.host).count(), 1);
    assert!(before.roster.iter().any(|m| m.profile == profile(1)));
    let a = first.resume()?;
    wait(10, || {
        b.control.view().online == 3 && sees(&b, "Peer 1", Online, 3)
    })?;
    command(&a, Client::Join { room: voice })?;
    command(&b, Client::Join { room: voice })?;
    wait(5, || b.control.view().gauges.voice == 2)?;
    a.control.request(Command::Away(true))?;
    wait(5, || {
        sees(&host, "Peer 1", Away, 3) && sees(&b, "Peer 1", Away, 3)
    })?;
    assert_eq!(b.control.view().gauges.voice, 2);
    a.control.request(Command::Away(false))?;
    wait(5, || sees(&b, "Peer 1", Online, 3))?;
    a.control.request(Command::UpdateProfile(profile(7)))?;
    wait(5, || {
        sees(&b, "Peer 7", Online, 3) && sees(&host, "Peer 7", Online, 3)
    })?;
    a.control.request(Command::Away(true))?;
    wait(5, || sees(&b, "Peer 7", Away, 3))?;
    a.control.shutdown();
    wait(6, || sees(&b, "Peer 7", Offline, 3))?;
    b.control.shutdown();
    host.control.shutdown();
    let b = second.resume()?;
    wait(5, || {
        sees(&b, "Peer 7", Offline, 3) && sees(&b, "Peer 0", Offline, 3)
    })?;
    assert_eq!(b.control.view().online, 1);
    b.control.shutdown();
    Ok(())
}

#[test]
fn owner_filters_nonoverlapping_rooms_and_removes_revoked_members() -> Result<()> {
    let left = Channel::new("A", Kind::Text, 0);
    let right = Channel::new("B", Kind::Text, 1);
    let (l, r) = (left.id, right.id);
    let host = create(Policy::Isolated, vec![left, right])?.start(Ephemeral)?;
    let a = Device::join(invite(&host, l, true)?, profile(1))?;
    let id = short_id(a.summary().server, a.public_key());
    let a = a.start(Ephemeral)?;
    wait(5, || sees(&host, "Peer 1", Online, 2))?;
    a.control.shutdown();
    wait(5, || sees(&host, "Peer 1", Offline, 2))?;
    let b = Device::join(invite(&host, r, true)?, profile(2))?.start(Ephemeral)?;
    wait(5, || sees(&host, "Peer 2", Online, 3))?;
    let c = Device::join(invite(&host, 0, true)?, profile(3))?.start(Ephemeral)?;
    wait(8, || {
        sees(&c, "Peer 1", Offline, 4) && sees(&b, "Peer 3", Online, 3)
    })?;
    assert!(!b.control.view().roster.iter().any(|p| p.id == id));
    command(&host, Client::Kick { id })?;
    wait(6, || {
        sees(&c, "Peer 2", Online, 3) && host.control.view().roster.len() == 3
    })?;
    assert!(!c.control.view().roster.iter().any(|p| p.id == id));
    b.control.shutdown();
    c.control.shutdown();
    host.control.shutdown();
    Ok(())
}

#[test]
fn pre_extension_snapshot_recovers_labels_without_inventing_online_links() -> Result<()> {
    let host_mem = Memory::default();
    let guest_mem = Memory::default();
    let host = create(Policy::Isolated, vec![Channel::new("Text", Kind::Text, 0)])?
        .start(host_mem.clone())?;
    let guest = Device::join(invite(&host, 0, true)?, profile(1))?.start(guest_mem.clone())?;
    wait(5, || sees(&host, "Peer 1", Online, 2))?;
    command(
        &host,
        Client::Say {
            text: "visible message".into(),
        },
    )?;
    wait(8, || {
        guest.rx.try_iter().any(|packet| matches!(packet,
        Packet::Control(Server::History {messages, ..}) if messages.iter().any(|m| m.text == "visible message")))
    })?;
    guest.control.shutdown();
    host.control.shutdown();
    for storage in [&guest_mem, &host_mem] {
        let mut snapshot = storage.0.lock().unwrap();
        let mut data: serde_json::Value = serde_json::from_slice(&snapshot)?;
        data.as_object_mut().unwrap().remove("profiles");
        *snapshot = serde_json::to_vec(&data)?;
    }
    let restored = guest_mem.resume()?;
    wait(5, || sees(&restored, "Peer 0", Offline, 2))?;
    restored.control.shutdown();
    let owner = host_mem.resume()?;
    wait(5, || sees(&owner, "Peer 1", Offline, 2))?;
    owner.control.shutdown();
    Ok(())
}
