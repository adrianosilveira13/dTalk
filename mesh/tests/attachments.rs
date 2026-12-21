//! Real isolated peers, synthetic files only. The owner is an ordinary
//! bystander to a private conversation between the other two devices.
mod common;
use anyhow::{Result, bail};
use common::*;
use peer_rooms::{attachment::*, model::*, *};
use std::time::Duration;

fn file(n: &Node, request: Request) -> Result<Response> {
    n.control
        .attachment(request)?
        .result
        .recv_timeout(Duration::from_secs(9))?
}
fn publish(n: &Node, to: Destination, caption: &str, data: &[u8]) -> Result<u64> {
    let mut attachment = File::new("partida.png".into(), data.to_vec())?;
    attachment.set_spoiler(true);
    match file(
        n,
        Request::Publish {
            to,
            caption: caption.into(),
            file: attachment,
        },
    )? {
        Response::Published(id) => Ok(id),
        _ => bail!("No publication"),
    }
}
fn fetch(n: &Node, author: PublicKey, room: Id, message: u64) -> Result<File> {
    match file(
        n,
        Request::Download {
            group: None,
            room,
            author,
            message,
        },
    )? {
        Response::Downloaded(item) => Ok(item),
        _ => bail!("No file"),
    }
}
fn stop(n: &Node) -> Result<()> {
    n.control.shutdown();
    wait(5, || n.control.is_stopped())
}

#[test]
fn private_files_stay_between_the_pair_and_never_enter_server_snapshots() -> Result<()> {
    let chat = Channel::new("chat", Kind::Text, 1);
    let room = chat.id;
    let vaults = [Memory::default(), Memory::default(), Memory::default()];
    let owner = create(Policy::Isolated, vec![chat])?.start(vaults[0].clone())?;
    let ticket = invite(&owner, 0, false)?;
    let alice = Device::join(ticket.clone(), profile(1))?.start(vaults[1].clone())?;
    let bob = Device::join(ticket, profile(2))?.start(vaults[2].clone())?;
    wait(8, || {
        [&alice, &bob, &owner].iter().all(|n| {
            let view = n.control.view();
            view.online == 3 && view.links.iter().filter(|l| l.attachments).count() == 2
        })
    })?;
    let a = alice.control.view().device;
    let b = bob.control.view().device;
    let payload = b"private file bytes, fixture only".repeat(6000);
    let message = publish(
        &alice,
        Destination::Direct(b),
        "pairwise caption 93814",
        &payload,
    )?;
    wait(5, || {
        bob.rx.try_iter().any(|p|matches!(p,Packet::Control(Server::Direct{update:DirectUpdate::Message(m),..}) if m.id==message))
    })?;
    assert!(
        !owner
            .rx
            .try_iter()
            .any(|p| matches!(p, Packet::Control(Server::Direct { .. })))
    );
    assert!(fetch(&owner, a, 0, message).is_err());
    assert!(fetch(&bob, a, room, message).is_err());
    let received = fetch(&bob, a, 0, message)?;
    assert!(received.info().spoiler);
    assert_eq!(received.data(), payload.as_slice());
    file(
        &alice,
        Request::Forget {
            peer: b,
            message: Some(message),
        },
    )?;
    assert!(fetch(&bob, a, 0, message).is_err());
    let uid = short_id(owner.control.view().device, a);
    let react = Client::Direct {
        peer: uid,
        action: DirectAction::React {
            id: message,
            icon: 1,
        },
    };
    // Bob can still react to his copy. Alice receives a later message over
    // the same ordered link without an update to the erased row.
    drain(&alice);
    command(&bob, react)?;
    command(
        &bob,
        Client::Direct {
            peer: uid,
            action: DirectAction::Say {
                text: "still here".into(),
            },
        },
    )?;
    let mut reaction = false;
    let mut next = None;
    wait(6, || {
        for p in alice.rx.try_iter() {
            if let Packet::Control(Server::Direct { update, .. }) = p {
                match update {
                    DirectUpdate::Changed(m) => assert_ne!(m.id, message),
                    DirectUpdate::Message(m) if m.text == "still here" => next = Some(m.id),
                    _ => {}
                }
            }
        }
        reaction |= bob.rx.try_iter().any(|p| {
            matches!(p,Packet::Control(Server::Direct{
            update: DirectUpdate::Changed(m),..}) if m.id==message && m.reactions.len()==1)
        });
        next.is_some() && reaction
    })?;
    file(
        &alice,
        Request::Forget {
            peer: b,
            message: None,
        },
    )?;
    command(
        &bob,
        Client::Direct {
            peer: uid,
            action: DirectAction::Edit {
                id: next.unwrap(),
                text: "late edit".into(),
            },
        },
    )?;
    command(
        &bob,
        Client::Direct {
            peer: uid,
            action: DirectAction::Say {
                text: "new thread".into(),
            },
        },
    )?;
    wait(6, || {
        for p in alice.rx.try_iter() {
            if let Packet::Control(Server::Direct { update, .. }) = p {
                match update {
                    DirectUpdate::Changed(_) => panic!("erased row returned"),
                    DirectUpdate::Message(m) if m.text == "new thread" => return true,
                    _ => {}
                }
            }
        }
        false
    })?;
    for n in [&bob, &alice, &owner] {
        stop(n)?;
    }
    for vault in vaults {
        let raw = vault.0.lock().unwrap();
        assert!(!raw.is_empty());
        for part in [
            "pairwise caption 93814",
            "private file bytes",
            "partida.png",
            "manga://file/",
        ] {
            assert!(!raw.windows(part.len()).any(|w| w == part.as_bytes()));
        }
    }
    Ok(())
}

#[test]
fn channel_download_obeys_scope_and_deletion_and_never_converts_votes_to_unread() -> Result<()> {
    let chat = Channel::new("a", Kind::Text, 1);
    let outside = Channel::new("b", Kind::Text, 2);
    let (room, other) = (chat.id, outside.id);
    let owner = create(Policy::Isolated, vec![chat, outside])?.start(Ephemeral)?;
    let member = Device::join(invite(&owner, room, true)?, profile(1))?.start(Ephemeral)?;
    let outsider = Device::join(invite(&owner, other, true)?, profile(2))?.start(Ephemeral)?;
    wait(8, || {
        owner.control.view().online == 3
            && member.control.view().online == 2
            && member.control.view().links.iter().any(|l| l.attachments)
            && owner
                .control
                .view()
                .links
                .iter()
                .filter(|l| l.attachments)
                .count()
                == 2
            && outsider.control.view().online == 2
    })?;
    let author = owner.control.view().device;
    let data = vec![88; CHUNK_TEST];
    let id = publish(&owner, Destination::Channel(room), "room file", &data)?;
    let mut notifications = 0;
    wait(4, || {
        member.rx.try_iter().any(|packet| match packet {
            Packet::Control(Server::Posted {
                room: r, message, ..
            }) if r == room && message == id => {
                notifications += 1;
                false
            }
            Packet::Control(Server::History { messages, .. }) => {
                messages.iter().any(|m| m.id == id)
            }
            _ => false,
        })
    })?;
    assert_eq!(notifications, 1);
    assert!(fetch(&outsider, author, room, id).is_err());
    assert!(fetch(&member, author, 0, id).is_err());
    assert_eq!(fetch(&member, author, room, id)?.data(), data);
    command(
        &owner,
        Client::ChannelChat {
            room,
            action: DirectAction::React { id, icon: 1 },
        },
    )?;
    wait(4, || {
        member.rx.try_iter().any(|packet| match packet {
            Packet::Control(Server::Posted { .. }) => {
                notifications += 1;
                false
            }
            Packet::Control(Server::History { messages, .. }) => messages
                .iter()
                .any(|m| m.id == id && !m.reactions.is_empty()),
            _ => false,
        })
    })?;
    assert_eq!(notifications, 1);
    let ongoing = member.control.attachment(Request::Download {
        group: None,
        room,
        author,
        message: id,
    })?;
    wait(3, || ongoing.progress.received() > 0)?;
    command(
        &owner,
        Client::ChannelChat {
            room,
            action: DirectAction::Remove { id },
        },
    )?;
    assert!(
        ongoing
            .result
            .recv_timeout(Duration::from_secs(4))?
            .is_err()
    );
    assert!(fetch(&member, author, room, id).is_err());
    assert_eq!(owner.control.view().online, 3);
    for n in [&member, &outsider, &owner] {
        stop(n)?;
    }
    Ok(())
}
const CHUNK_TEST: usize = 512 * 1024 + 19;
