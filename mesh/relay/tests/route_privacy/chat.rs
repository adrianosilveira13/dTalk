//! Four devices on a user-selected loopback relay. The channel and group
//! catch up separately after an outage. The one-to-one chat is live only.
use super::*;
use peer_rooms::{
    ChatTarget, PrivateGroup,
    attachment::{File, Request, Response},
    model::{DirectUpdate, Packet, Server},
};

const TIMEOUT: Duration = Duration::from_secs(8);
const CHANNEL: &str = "channel during outage";
const PRIVATE: &str = "private after manual retry";
const GROUP: &str = "queued group during outage";

fn send(sender: &Node, to: ChatTarget, text: &str) -> Result<()> {
    sender
        .control
        .submit_text(to, None, text.into())?
        .recv_timeout(TIMEOUT)?
}

fn together(nodes: &[&Node]) -> bool {
    nodes.iter().all(|n| {
        let view = n.control.view();
        view.ready
            && view.online as usize == nodes.len()
            && view.links.len() == nodes.len() - 1
            && view
                .links
                .iter()
                .all(|l| l.path == PathKind::Relay && l.groups && l.attachments)
    })
}

fn channel_only(node: &Node) -> bool {
    let rows = node
        .control
        .chat_history()
        .unwrap()
        .recv_timeout(TIMEOUT)
        .unwrap()
        .messages();
    let texts = rows
        .iter()
        .flat_map(|(_, r)| r.iter().map(|m| m.text.as_str()))
        .collect::<Vec<_>>();
    assert!(
        texts.is_empty() || texts == [CHANNEL],
        "only a public post belongs in channel history"
    );
    texts == [CHANNEL]
}

#[test]
fn channel_and_fixed_group_catch_up_separately_after_a_private_relay_restarts() -> Result<()> {
    let (mut relay, network) = Relay::create(Ipv4Addr::LOCALHOST.into())?;
    let channel = Channel::new("Lobby", Kind::Text, 0);
    let room = channel.id;
    let owner = start(
        network.create("Test".into(), 0, Policy::Hybrid, vec![channel], profile(0))?,
        &Memory::default(),
    )?;
    check(&[&owner], "channel owner", || owner.control.view().ready)?;
    owner.control.request(Command::Invite {
        scope: 0,
        single: false,
        lifetime_secs: 180,
    })?;
    let Notice::Invitation(code) = owner.control.notices.recv_timeout(TIMEOUT)? else {
        anyhow::bail!("Missing invitation");
    };
    let ticket = Invitation::parse_on(&code, &network)?;
    let join = |n| {
        start(
            network.join(ticket.clone(), profile(n))?,
            &Memory::default(),
        )
    };
    let (a, b, c) = (join(1)?, join(2)?, join(3)?);
    let all = [&owner, &a, &b, &c];
    check(&all, "initial chat routes", || together(&all))?;
    let [host, alice, bob, caio] = all.map(|n| n.control.view().device);
    let group = PrivateGroup::new(host, vec![alice, bob, caio])?;
    let dm = ChatTarget::Direct(bob);
    let members = ChatTarget::Group(group.clone());

    relay.stop()?;
    check(&all, "all chat routes lost", || {
        all.iter().all(|n| {
            let v = n.control.view();
            v.online == 1 && v.links.is_empty() && v.security.relay == RelayStatus::Unavailable
        })
    })?;
    send(&a, ChatTarget::Channel(room), CHANNEL)?;
    ensure!(send(&a, dm.clone(), "offline private").is_err());
    send(&a, members, GROUP)?;
    let view = a.control.view();
    let queued = &view.group_logs[&group.id()];
    let original = queued.messages().next().unwrap();
    assert_eq!(original.text, GROUP);
    assert_eq!(queued.delivery(original.id), Some((0, 2)));
    assert!(
        [&owner, &b, &c]
            .iter()
            .all(|n| n.control.view().group_logs.is_empty())
    );
    relay.start()?;
    check(&all, "reconnected chat", || {
        together(&all) && all.iter().all(|n| channel_only(n))
    })?;

    check(&all, "queued group and receipts", || {
        [&a, &b, &c].iter().all(|n| {
            n.control
                .view()
                .group_logs
                .get(&group.id())
                .is_some_and(|log| {
                    log.delivery(original.id) == Some((2, 2)) && log.messages().count() == 1
                })
        })
    })?;
    assert!(owner.control.view().group_logs.is_empty());
    send(&a, dm.clone(), PRIVATE)?;
    let bytes = b"private synthetic attachment".repeat(7000);
    let mut file = File::new("check.txt".into(), bytes.clone())?;
    file.rename_stem("trip")?;
    file.set_spoiler(true);
    let Response::Published(message) = a
        .control
        .attachment(Request::Publish {
            to: dm,
            caption: "private file".into(),
            file,
        })?
        .result
        .recv_timeout(TIMEOUT)??
    else {
        anyhow::bail!("Missing private file");
    };
    let mut private = 0;
    let mut grouped = [0; 2];
    let mut descriptor = false;
    check(&all, "separate scopes after retry", || {
        for (i, n) in [&b, &c].into_iter().enumerate() {
            for p in n.rx.try_iter() {
                match p {
                    Packet::Control(Server::Direct {
                        update: DirectUpdate::Message(m),
                        ..
                    }) => {
                        assert_eq!(i, 0);
                        if m.id == message {
                            descriptor = true;
                        } else {
                            assert_eq!(m.text, PRIVATE);
                            private += 1;
                        }
                    }
                    Packet::Control(Server::Group {
                        id,
                        update: DirectUpdate::Message(m),
                        ..
                    }) => {
                        assert_eq!(id, group.id());
                        assert_eq!(
                            (m.id, m.author, m.time),
                            (original.id, original.author, original.time)
                        );
                        assert_eq!(m.text, GROUP);
                        grouped[i] += 1;
                    }
                    _ => {}
                }
            }
        }
        private == 1 && grouped == [1, 1] && descriptor
    })?;
    let fetch = |n: &Node| -> Result<Response> {
        n.control
            .attachment(Request::Download {
                group: None,
                room: 0,
                author: alice,
                message,
            })?
            .result
            .recv_timeout(TIMEOUT)?
    };
    ensure!(fetch(&owner).is_err() && fetch(&c).is_err());
    let Response::Downloaded(received) = fetch(&b)? else {
        anyhow::bail!("Expected private file");
    };
    assert!(received.info().spoiler);
    assert_eq!(received.info().name, "trip.txt");
    assert_eq!(received.data(), bytes);
    assert!(!owner.rx.try_iter().any(|p| matches!(
        p,
        Packet::Control(Server::Group { .. } | Server::Direct { .. })
    )));
    assert!(all.iter().all(|n| channel_only(n)));
    for n in all {
        stop(n)?;
    }
    Ok(())
}
