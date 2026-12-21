//! Three group members and an unrelated server owner use actual loopback links.
mod common;
use anyhow::{Result, bail};
use common::*;
use peer_rooms::{
    attachment::{File, Request, Response},
    model::*,
    *,
};
use std::time::Duration;

const TIME: Duration = Duration::from_secs(5);
fn receive(node: &Node, group: &PrivateGroup, test: impl Fn(&DirectUpdate) -> bool) -> Result<()> {
    wait(6, || {
        node.rx.try_iter().any(|packet| {
            if let Packet::Control(Server::Group {
                id,
                members,
                update,
                ..
            }) = packet
            {
                assert_eq!(id, group.id());
                assert_eq!(members, group.keys());
                return test(&update);
            }
            false
        })
    })
}
fn download(n: &Node, author: PublicKey, message: u64, group: Option<GroupId>) -> Result<File> {
    let result = n
        .control
        .attachment(Request::Download {
            group,
            room: 0,
            author,
            message,
        })?
        .result
        .recv_timeout(TIME)??;
    if let Response::Downloaded(f) = result {
        Ok(f)
    } else {
        bail!("No download")
    }
}
fn stop(n: &Node) -> Result<()> {
    n.control.shutdown();
    wait(6, || n.control.is_stopped())
}
#[test]
fn group_membership_is_fixed_and_only_the_selected_devices_receive_content() -> Result<()> {
    let room = Channel::new("test", Kind::Text, 1);
    let vaults = [
        Memory::default(),
        Memory::default(),
        Memory::default(),
        Memory::default(),
    ];
    let owner = create(Policy::Isolated, vec![room])?.start(vaults[0].clone())?;
    let invite = invite(&owner, 0, false)?;
    let join = |i: usize| Device::join(invite.clone(), profile(i))?.start(vaults[i].clone());
    let (alice, bob, caio) = (join(1)?, join(2)?, join(3)?);
    let nodes = [&owner, &alice, &bob, &caio];
    wait(10, || {
        nodes.iter().all(|n| {
            n.control.view().online == 4
                && n.control
                    .view()
                    .links
                    .iter()
                    .filter(|p| p.groups && p.attachments && p.feedback)
                    .count()
                    == 3
        })
    })?;
    let [host, a, b, c] = nodes.map(|n| n.control.view().device);
    let group = PrivateGroup::new(host, vec![a, b, c])?;
    assert!(PrivateGroup::new(host, vec![a, b, b]).is_err());
    assert!(PrivateGroup::new(host, vec![a, b]).is_err());
    assert_eq!(group.id(), PrivateGroup::new(host, vec![c, b, a])?.id());
    assert_ne!(group.id(), PrivateGroup::new(host, vec![host, b, a])?.id());
    let mut keys = group.keys();
    keys.swap(0, 1);
    assert!(PrivateGroup::from_keys(host, &keys).is_err());
    let send = |n: &Node, edit, text: &str| -> Result<()> {
        n.control
            .submit_text(ChatTarget::Group(group.clone()), edit, text.into())?
            .recv_timeout(TIME)?
    };
    assert!(send(&owner, None, "not a member").is_err());
    send(&alice, None, "only invited 221")?;
    let mut msg = 0;
    wait(6, || {
        alice.rx.try_iter().any(|p| {
            if let Packet::Control(Server::Group {
                id,
                members,
                author,
                update: DirectUpdate::Message(m),
            }) = p
            {
                assert_eq!(id, group.id());
                assert_eq!(members, group.keys());
                assert_eq!(author, short_id(host, a));
                msg = m.id;
                return true;
            }
            false
        })
    })?;
    for node in [&bob, &caio] {
        receive(
            node,
            &group,
            |u| matches!(u,DirectUpdate::Message(m) if m.text=="only invited 221" && m.id==msg),
        )?;
    }
    assert!(send(&bob, Some(msg), "not allowed").is_err());
    send(&alice, Some(msg), "private correction 221")?;
    receive(
        &caio,
        &group,
        |u| matches!(u,DirectUpdate::Changed(m) if m.id==msg && m.edited && m.text=="private correction 221"),
    )?;
    bob.control.request(Command::Group {
        group: group.clone(),
        action: DirectAction::React { id: msg, icon: 95 },
    })?;
    receive(
        &alice,
        &group,
        |u| matches!(u,DirectUpdate::Changed(m) if m.id==msg && m.reactions.iter().any(|r|r.icon==95 && r.users==[short_id(host,b)])),
    )?;
    let payload = b"group data fixture".repeat(7000);
    let result = alice
        .control
        .attachment(Request::Publish {
            to: ChatTarget::Group(group.clone()),
            file: File::new("group-221.png".into(), payload.clone())?,
            caption: "anexo".into(),
        })?
        .result
        .recv_timeout(TIME)??;
    let Response::Published(file) = result else {
        bail!("missing file")
    };
    for node in [&bob, &caio] {
        receive(
            node,
            &group,
            |u| matches!(u,DirectUpdate::Message(m) if m.id==file),
        )?;
    }
    assert!(download(&owner, a, file, Some(group.id())).is_err());
    assert!(download(&bob, a, file, None).is_err());
    assert!(download(&bob, a, file, Some([0; 32])).is_err());
    assert_eq!(download(&bob, a, file, Some(group.id()))?.data(), payload);
    caio.control
        .attachment(Request::ForgetGroup {
            group: group.id(),
            message: Some(file),
        })?
        .result
        .recv_timeout(TIME)??;
    assert!(download(&caio, a, file, Some(group.id())).is_err());
    assert_eq!(download(&bob, a, file, Some(group.id()))?.data(), payload);
    alice.control.request(Command::Group {
        group: group.clone(),
        action: DirectAction::Remove { id: msg },
    })?;
    receive(
        &bob,
        &group,
        |u| matches!(u,DirectUpdate::Removed(id) if *id==msg),
    )?;
    for n in nodes {
        assert!(
            n.control
                .chat_history()?
                .recv_timeout(TIME)?
                .messages()
                .iter()
                .all(|(_, messages)| messages.is_empty())
        );
    }
    assert!(!owner.rx.try_iter().any(|p| matches!(
        p,
        Packet::Control(Server::Group { .. } | Server::Direct { .. })
    )));
    stop(&caio)?;
    wait(5, || {
        alice.control.view().online == 3 && bob.control.view().online == 3
    })?;
    drain(&bob);
    assert!(send(&alice, None, "offline").is_err());
    assert!(download(&bob, a, file, Some(group.id())).is_err());
    assert!(
        !bob.rx
            .try_iter()
            .any(|p| matches!(p, Packet::Control(Server::Group { .. })))
    );
    for n in [&alice, &bob, &owner] {
        stop(n)?;
    }
    for v in vaults {
        let raw = v.0.lock().unwrap();
        assert!(!raw.is_empty());
        for text in [
            "only invited 221",
            "private correction 221",
            "group-221.png",
            "group data fixture",
        ] {
            assert!(!raw.windows(text.len()).any(|w| w == text.as_bytes()));
        }
    }
    Ok(())
}

#[test]
fn the_owner_cannot_bridge_two_members_with_disjoint_grants() -> Result<()> {
    let a = Channel::new("a", Kind::Text, 1);
    let b = Channel::new("b", Kind::Text, 2);
    let (id_a, id_b) = (a.id, b.id);
    let owner = create(Policy::Isolated, vec![a, b])?.start(Ephemeral)?;
    let alice = Device::join(invite(&owner, id_a, true)?, profile(1))?.start(Ephemeral)?;
    let bob = Device::join(invite(&owner, id_b, true)?, profile(2))?.start(Ephemeral)?;
    wait(8, || {
        owner.control.view().online == 3
            && owner
                .control
                .view()
                .links
                .iter()
                .filter(|l| l.groups)
                .count()
                == 2
    })?;
    let devices = [&owner, &alice, &bob].map(|n| n.control.view().device);
    let g = PrivateGroup::new(devices[0], devices.to_vec())?;
    assert!(
        owner
            .control
            .submit_text(ChatTarget::Group(g), None, "no cross-scope".into())?
            .recv_timeout(TIME)?
            .is_err()
    );
    for n in [&alice, &bob, &owner] {
        assert!(
            !n.rx
                .try_iter()
                .any(|p| matches!(p, Packet::Control(Server::Group { .. })))
        );
        stop(n)?;
    }
    Ok(())
}
