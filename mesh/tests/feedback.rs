//! Shared pins and emoji use their own negotiated channel collection. Private
//! reactions go over a pairwise link and never populate a channel snapshot.
mod common;
use anyhow::Result;
use common::*;
use peer_rooms::{model::*, *};
use std::time::Duration;

fn has(node: &Node, room: Id, test: impl Fn(&Chat) -> bool) -> bool {
    node.control
        .chat_history()
        .ok()
        .and_then(|rx| rx.recv_timeout(Duration::from_secs(1)).ok())
        .is_some_and(|h| {
            h.messages()
                .into_iter()
                .any(|(r, rows)| r == room && rows.iter().any(&test))
        })
}
fn stop(node: &Node) -> Result<()> {
    node.control.shutdown();
    wait(6, || node.control.is_stopped())
}

#[test]
fn shared_pins_and_emoji_survive_reopen_and_sync_with_late_joiners_in_scope() -> Result<()> {
    let a = Channel::new("general", Kind::Text, 1);
    let b = Channel::new("other", Kind::Text, 2);
    let (room, other) = (a.id, b.id);
    let data = Memory::default();
    let owner = create(Policy::Isolated, vec![a, b])?.start(data.clone())?;
    let member = Device::join(invite(&owner, room, true)?, profile(1))?.start(Ephemeral)?;
    wait(8, || {
        owner.control.view().links.iter().any(|p| p.feedback)
            && member.control.view().links.iter().any(|p| p.feedback)
    })?;
    command(
        &member,
        Client::ChannelChat {
            room,
            action: DirectAction::Say {
                text: "game night".into(),
            },
        },
    )?;
    let mut next = None;
    wait(5, || {
        for packet in owner.rx.try_iter() {
            if let Packet::Control(Server::Posted {
                room: r, message, ..
            }) = packet
                && room == r
            {
                next = Some(message);
            }
        }
        next.is_some()
    })?;
    let id = next.unwrap();
    command(
        &member,
        Client::PinMessage {
            room,
            id,
            pinned: true,
        },
    )?;
    command(
        &member,
        Client::ChannelChat {
            room,
            action: DirectAction::React { id, icon: 95 },
        },
    )?;
    wait(5, || {
        has(&owner, room, |m| {
            !m.pinned && m.reactions.len() == 1 && m.reactions[0].icon == 95
        })
    })?;
    command(
        &owner,
        Client::PinMessage {
            room,
            id,
            pinned: true,
        },
    )?;
    command(
        &owner,
        Client::ChannelChat {
            room,
            action: DirectAction::React { id, icon: 95 },
        },
    )?;
    command(
        &owner,
        Client::ChannelChat {
            room,
            action: DirectAction::React { id, icon: 1 },
        },
    )?;
    let matches = |m: &Chat| {
        m.pinned
            && m.id == id
            && m.reactions.len() == 2
            && m.reactions[1].icon == 95
            && m.reactions[1].users.len() == 2
    };
    wait(5, || has(&member, room, matches))?;
    let newcomer = Device::join(invite(&owner, room, true)?, profile(2))?.start(Ephemeral)?;
    let other_room = Device::join(invite(&owner, other, true)?, profile(3))?.start(Ephemeral)?;
    wait(10, || {
        other_room.control.view().online == 2 && has(&newcomer, room, matches)
    })?;
    assert!(!has(&other_room, room, |_| true));
    assert!(
        !newcomer
            .rx
            .try_iter()
            .any(|p| matches!(p, Packet::Control(Server::Posted { .. })))
    );
    for n in [&other_room, &newcomer, &member, &owner] {
        stop(n)?;
    }
    let restored = data.resume()?;
    ready(&restored)?;
    assert!(has(&restored, room, matches));
    // Earlier clients read the original collection without the extra field.
    let mut legacy: serde_json::Value = serde_json::from_slice(&data.0.lock().unwrap())?;
    assert!(legacy.as_object_mut().unwrap().remove("feedback").is_some());
    Device::restore(&serde_json::to_vec(&legacy)?)?;
    stop(&restored)
}

#[test]
fn paired_reactions_are_private_and_never_change_channel_search_results() -> Result<()> {
    let a = Channel::new("general", Kind::Text, 1);
    let owner = create(Policy::Isolated, vec![a])?.start(Ephemeral)?;
    let invitation = invite(&owner, 0, false)?;
    let alice = Device::join(invitation.clone(), profile(1))?.start(Ephemeral)?;
    let bob = Device::join(invitation, profile(2))?.start(Ephemeral)?;
    wait(10, || {
        [&alice, &bob, &owner]
            .iter()
            .all(|n| n.control.view().links.iter().filter(|l| l.feedback).count() == 2)
    })?;
    let uid = |n: &Node| short_id(owner.control.view().device, n.control.view().device);
    command(
        &alice,
        Client::Direct {
            peer: uid(&bob),
            action: DirectAction::Say {
                text: "private".into(),
            },
        },
    )?;
    let mut msg = None;
    wait(4, || {
        for p in bob.rx.try_iter() {
            if let Packet::Control(Server::Direct {
                update: DirectUpdate::Message(m),
                ..
            }) = p
            {
                msg = Some(m.id);
            }
        }
        msg.is_some()
    })?;
    for count in [1, 0] {
        command(
            &bob,
            Client::Direct {
                peer: uid(&alice),
                action: DirectAction::React {
                    id: msg.unwrap(),
                    icon: 95,
                },
            },
        )?;
        wait(5, || {
            alice.rx.try_iter().any(|p|matches!(p,Packet::Control(Server::Direct{update:DirectUpdate::Changed(m),..}) if m.reactions.len()==count && !m.pinned))
        })?;
    }
    assert!(
        !owner
            .rx
            .try_iter()
            .any(|p| matches!(p, Packet::Control(Server::Direct { .. })))
    );
    for n in [&bob, &alice, &owner] {
        let rows = n
            .control
            .chat_history()?
            .recv_timeout(Duration::from_secs(2))?
            .messages();
        assert!(rows.iter().all(|(_, rows)| rows.is_empty()));
        stop(n)?;
    }
    Ok(())
}

#[test]
fn submissions_are_bound_to_the_exact_destination_and_report_local_rejection() -> Result<()> {
    let general = Channel::new("general", Kind::Text, 1);
    let other = Channel::new("other", Kind::Text, 2);
    let (room, hidden) = (general.id, other.id);
    let owner = create(Policy::Isolated, vec![general, other])?.start(Ephemeral)?;
    let member = Device::join(invite(&owner, room, true)?, profile(1))?.start(Ephemeral)?;
    wait(8, || {
        owner.control.view().online == 2 && member.control.view().online == 2
    })?;
    let member_key = member.control.view().device;
    let send = |n: &Node, to: ChatTarget, edit: Option<u64>, text: &str| -> Result<()> {
        n.control
            .submit_text(to, edit, text.into())?
            .recv_timeout(Duration::from_secs(4))?
    };
    let to = ChatTarget::Channel(room);
    assert!(send(&member, ChatTarget::Channel(hidden), None, "wrong room").is_err());
    assert!(send(&member, to.clone(), None, &"a".repeat(MAX_TEXT + 1)).is_err());
    assert!(send(&member, to.clone(), Some(u64::MAX), "missing").is_err());
    send(&member, to.clone(), None, "hello")?;
    wait(4, || has(&owner, room, |m| m.text == "hello"))?;
    let id = owner
        .control
        .chat_history()?
        .recv_timeout(Duration::from_secs(4))?
        .messages()
        .into_iter()
        .find(|(id, _)| *id == room)
        .unwrap()
        .1[0]
        .id;
    assert!(send(&owner, to.clone(), Some(id), "not my edit").is_err());
    send(&member, to.clone(), Some(id), "changed")?;
    wait(5, || has(&owner, room, |m| m.text == "changed" && m.edited))?;
    assert!(!has(&owner, hidden, |_| true));
    let peer = ChatTarget::Direct(member_key);
    assert!(send(&owner, peer.clone(), Some(u64::MAX), "missing").is_err());
    assert!(send(&owner, peer.clone(), None, " ").is_err());
    send(&owner, peer.clone(), None, "private")?;
    wait(4, || {
        member.rx.try_iter().any(|p|matches!(p,Packet::Control(Server::Direct{update:DirectUpdate::Message(m),..}) if m.text=="private"))
    })?;
    stop(&member)?;
    wait(6, || owner.control.view().online == 1)?;
    drain(&owner);
    assert!(send(&owner, peer.clone(), None, "disconnected").is_err());
    assert!(
        !owner
            .rx
            .try_iter()
            .any(|p| matches!(p, Packet::Control(Server::Direct { .. })))
    );
    assert!(!has(&owner, room, |m| m.text != "changed"));
    stop(&owner)
}

#[test]
fn channel_audience_checks_authenticated_owner_and_recipient_presence() -> Result<()> {
    let chat = Channel::new("updates", Kind::Text, 1);
    let room = chat.id;
    let owner = create(Policy::Isolated, vec![chat])?.start(Ephemeral)?;
    let member = Device::join(invite(&owner, room, true)?, profile(1))?.start(Ephemeral)?;
    wait(5, || {
        owner.control.view().online == 2 && member.control.view().online == 2
    })?;
    let publish = |author: &Node, recipient: &Node, text: &str, expected: bool| -> Result<()> {
        command(
            author,
            Client::ChannelChat {
                room,
                action: DirectAction::Say {
                    text: text.to_string(),
                },
            },
        )?;
        let mut seen = None;
        wait(5, || {
            for packet in recipient.rx.try_iter() {
                if let Packet::Control(Server::Posted {
                    room: id,
                    broadcast,
                    silent,
                    ..
                }) = packet
                    && id == room
                {
                    seen = Some((broadcast, silent));
                }
            }
            seen.is_some()
        })?;
        assert_eq!(seen, Some((expected, text.starts_with("@silent "))));
        Ok(())
    };
    publish(&member, &owner, "@everyone cannot escalate", false)?;
    publish(&owner, &member, "@here players online", true)?;
    publish(&owner, &member, "`@everyone` is a token", false)?;
    member.control.request(Command::Away(true))?;
    wait(5, || {
        owner
            .control
            .view()
            .roster
            .iter()
            .any(|p| p.status == Availability::Away)
    })?;
    publish(&owner, &member, "@here excludes away", false)?;
    publish(&owner, &member, "@everyone includes away", true)?;
    publish(&owner, &member, "@silent @everyone check later", true)?;
    stop(&member)?;
    stop(&owner)
}
