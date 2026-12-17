mod common;
use anyhow::Result;
use common::*;
use peer_rooms::{model::*, *};
use std::time::Duration;

fn apply(n: &Node, code: String, accepted: bool) -> Result<()> {
    let count = n.control.view().contacts;
    n.control.request(Command::Reconnect { code })?;
    let state = n.control.notices.recv_timeout(Duration::from_secs(2))?;
    assert_eq!(matches!(state, Notice::Info(_)), accepted);
    if !accepted {
        assert_eq!(n.control.view().contacts, count);
    }
    Ok(())
}

#[test]
fn recover_without_the_owner_or_any_shared_live_contact() -> Result<()> {
    let voice = Channel::new("Voice", Kind::Voice, 0);
    let hidden = Channel::new("Private", Kind::Text, 1);
    let (room, other) = (voice.id, hidden.id);
    let host = create(Policy::Isolated, vec![voice, hidden])?.start(Ephemeral)?;
    let mut stored = vec![];
    for (i, scope) in [room, room, other].into_iter().enumerate() {
        let vault = Memory::default();
        let d = Device::join(invite(&host, scope, true)?, profile(i + 1))?;
        let guest = d.start(vault.clone())?;
        ready(&guest)?;
        wait(3, || host.control.view().online == 2)?;
        // Only the owner has been seen. The next guest joins after we leave.
        guest.control.shutdown();
        wait(3, || host.control.view().online == 1)?;
        stored.push(vault);
    }
    host.control.shutdown();
    // Saving a different interface must not corrupt dormant loopback records.
    let changed = Device::restore(&stored[0].0.lock().unwrap())?.configure(
        profile(1),
        LocalAddress {
            ip: "192.168.1.55".parse()?,
            port: 0,
        },
        Choices::default(),
    )?;
    assert!(Device::restore(&changed.snapshot()?).is_ok());
    let nodes = stored
        .iter()
        .map(Memory::resume)
        .collect::<Result<Vec<_>>>()?;
    for n in &nodes {
        ready(n)?;
        assert_eq!(n.control.view().contacts, 1);
        assert_eq!(n.control.view().online, 1);
    }
    let separate =
        create(Policy::Isolated, vec![Channel::new("Other", Kind::Text, 0)])?.start(Ephemeral)?;
    ready(&separate)?;
    let code = nodes[0].control.view().recovery_code()?;
    assert!(Invitation::parse(&code).is_err());
    apply(&separate, code.clone(), false)?;
    apply(&nodes[2], code.clone(), false)?;
    apply(&nodes[0], code.clone(), false)?;
    let mut bad = code.clone();
    bad.replace_range(60..61, if &code[60..61] == "A" { "B" } else { "A" });
    apply(&nodes[1], bad, false)?;
    apply(&nodes[1], code, true)?;
    for n in &nodes[..2] {
        command(n, Client::Join { room })?;
    }
    converge(&nodes[..2], true, 5)?;
    assert_eq!(nodes[2].control.view().online, 1);
    // Persisting the new contact removes the need to exchange codes again.
    for n in nodes {
        n.control.shutdown();
    }
    let back = [stored[0].resume()?, stored[1].resume()?];
    converge(&back, false, 7)?;
    for n in back {
        n.control.shutdown();
    }
    separate.control.shutdown();
    Ok(())
}

#[test]
fn busy_port_publishes_a_fresh_route_on_the_same_adapter() -> Result<()> {
    let occupied = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let local = LocalAddress {
        port: occupied.local_addr()?.port(),
        ..Default::default()
    };
    let d = create(Policy::Isolated, vec![Channel::new("a", Kind::Voice, 1)])?.configure(
        profile(0),
        local,
        Choices::default(),
    )?;
    let owner = d.start(Ephemeral)?;
    ready(&owner)?;
    let bound = owner.control.view().info.local;
    assert_eq!(bound.ip, local.ip);
    assert_ne!(bound.port, local.port);
    let guest = Device::join(invite(&owner, 0, true)?, profile(1))?.start(Ephemeral)?;
    let nodes = [owner, guest];
    converge(&nodes, false, 4)?;
    for n in nodes {
        n.control.shutdown();
    }
    Ok(())
}
