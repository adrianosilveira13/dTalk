mod common;
use anyhow::Result;
use common::*;
use peer_rooms::{model::*, *};

fn survive(policy: Policy, count: usize) -> Result<()> {
    let voice = Channel::new("Voz", Kind::Voice, 1);
    let room = voice.id;
    let mut nodes = vec![create(policy, vec![voice])?.start(Ephemeral)?];
    let ticket = invite(&nodes[0], 0, false)?;
    let vault = Memory::default();
    for i in 1..count {
        let d = Device::join(ticket.clone(), profile(i))?;
        nodes.push(if i == 1 {
            d.start(vault.clone())?
        } else {
            d.start(Ephemeral)?
        });
        ready(&nodes[i])?;
    }
    converge(&nodes, false, 25)?;
    let before = nodes[0].control.view();
    assert_eq!(before.links.len(), count - 1);
    assert!(before.links.iter().all(|l| !l.in_voice));
    for node in &nodes {
        command(node, Client::Join { room })?;
    }
    converge(&nodes, true, 10)?;
    assert!(nodes.iter().all(|n| n.control.view().coordinator == 1));
    wait(10, || {
        nodes.iter().all(|n| {
            n.control.view().links.iter().all(|link| {
                link.rtt_ms.is_some()
                    && link.in_voice
                    && match policy {
                        Policy::Isolated => link.path == PathKind::Direct,
                        _ => link.path != PathKind::Pending,
                    }
            })
        })
    })?;
    let pairs = (count - 1) * (count - 2) / 2;
    for node in &nodes[..2] {
        node.control.request(Command::CheckLinks)?;
    }
    wait(5, || {
        nodes[..2].iter().all(|n| {
            n.control.view().check.is_some_and(|check| {
                check.mutual == check.pairs && usize::from(check.pairs) == pairs
            })
        })
    })?;
    // Drop all handles. No owner leave message, transfer or successor grant.
    drop(nodes.remove(0));
    converge(&nodes, true, 15)?;
    assert!(nodes[0].control.view().check.is_none());
    assert!(
        nodes
            .iter()
            .all(|n| n.control.view().links.iter().all(|l| l.id != 1))
    );
    let leader = nodes[0].control.view().coordinator;
    assert_ne!(leader, 1);
    assert!(
        nodes
            .iter()
            .all(|n| n.control.view().coordinator == leader && !n.control.view().info.owner)
    );
    nodes[0].control.request(Command::Invite {
        scope: 0,
        single: false,
        lifetime_secs: 90,
    })?;
    assert!(matches!(
        nodes[0]
            .control
            .notices
            .recv_timeout(std::time::Duration::from_secs(2))?,
        Notice::Error(_)
    ));
    // Restart a member while the original owner remains absent.
    nodes.remove(0).control.shutdown();
    converge(&nodes, true, 15)?;
    nodes.push(vault.resume()?);
    ready(nodes.last().unwrap())?;
    command(nodes.last().unwrap(), Client::Join { room })?;
    converge(&nodes, true, 24)?;
    while nodes.len() > 1 {
        nodes.pop().unwrap().control.shutdown();
    }
    converge(&nodes, true, 12)?;
    assert!(nodes[0].control.view().ready);
    nodes[0].control.shutdown();
    Ok(())
}

#[test]
fn eight_lan_members_survive_owner_loss_and_cold_restart() -> Result<()> {
    survive(Policy::Isolated, 8)
}

#[test]
#[ignore = "requires public relay access, synthetic users only"]
fn three_hybrid_members_survive_owner_loss() -> Result<()> {
    survive(Policy::Hybrid, 3)
}

#[test]
#[ignore = "requires public relays, synthetic voice only"]
fn one_relay_only_guest_keeps_voice_after_owner_departure() -> Result<()> {
    use std::time::Duration;

    let voice = Channel::new("Voice", Kind::Voice, 1);
    let room = voice.id;
    let owner = create(Policy::Hybrid, vec![voice])?.start(Ephemeral)?;
    let ticket = invite(&owner, 0, false)?;
    let prefs = Choices {
        relay_only: true,
        ..Default::default()
    };
    let listener = Device::join(ticket.clone(), profile(1))?.configure(
        profile(1),
        LocalAddress::default(),
        prefs,
    )?;
    let id = short_id(ticket.server(), listener.public_key());
    let saved = Memory::default();
    let mut nodes = vec![listener.start(saved.clone())?];
    ready(&nodes[0])?;
    let source = Device::join(ticket.clone(), profile(2))?;
    let from = short_id(ticket.server(), source.public_key());
    nodes.push(source.start(Ephemeral)?);
    nodes.push(owner);
    converge(&nodes, false, 40)?;
    for node in &nodes {
        command(node, Client::Join { room })?;
    }
    converge(&nodes, true, 10)?;
    wait(10, || {
        nodes[0].control.view().gauges.relay == 2
            && nodes[1..].iter().all(|n| {
                n.control
                    .view()
                    .links
                    .iter()
                    .any(|l| l.id == id && l.path == PathKind::Relay)
            })
    })?;
    nodes[0]
        .control
        .request(Command::Configure(Choices::default()))?;
    assert!(matches!(
        nodes[0]
            .control
            .notices
            .recv_timeout(Duration::from_secs(2))?,
        Notice::Error(_)
    ));
    assert!(nodes[0].control.view().info.choices.relay_only);
    assert!(
        Device::restore(&saved.0.lock().unwrap())?
            .summary()
            .choices
            .relay_only
    );

    nodes.pop().unwrap().control.shutdown();
    converge(&nodes, true, 15)?;
    command(
        &nodes[1],
        Client::Status {
            room,
            mic: true,
            deaf: false,
        },
    )?;
    // Give reliable presence a round trip before sending unordered audio.
    std::thread::sleep(Duration::from_secs(1));
    let mut received = 0;
    let mut peak = 0;
    for i in 0..50 {
        let tone: Vec<u8> = (0..480)
            .flat_map(|x| ((((i * 480 + x) as f32 * 0.05).sin() * 12000.) as i16).to_le_bytes())
            .collect();
        nodes[1]
            .tx
            .send(Packet::Audio(Audio::pcm(0, 0, tone.into())))
            .unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    wait(5, || {
        for event in nodes[0].rx.try_iter() {
            if let Packet::Audio(block) = event {
                assert_eq!(block.user, from);
                assert_eq!(block.data.len(), 960);
                received += 1;
                for v in block.data.as_chunks::<2>().0 {
                    peak = peak.max(i16::from_le_bytes(*v).unsigned_abs());
                }
            }
        }
        received >= 20 && peak > 3000
    })?;
    wait(4, || nodes[0].control.view().totals.voice_in >= 20)?;
    for node in nodes {
        let view = node.control.view();
        assert_eq!(
            (view.gauges.voice, view.gauges.relay, view.gauges.direct),
            (2, 1, 0)
        );
        node.control.shutdown();
    }
    Ok(())
}
