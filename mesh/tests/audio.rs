mod common;
use anyhow::{Result, ensure};
use common::*;
use peer_rooms::{model::*, *};
use std::time::{Duration, Instant};

fn signal(nodes: &[Node], sender: Id) -> Result<()> {
    let mut got = vec![0; nodes.len()];
    let mut peak = vec![0u16; nodes.len()];
    let started = Instant::now();
    for i in 0..50 {
        let mut pcm = Vec::new();
        for x in 0..480 {
            let sample = (((x + i * 480) as f32 * 0.052).sin() * 12000.) as i16;
            pcm.extend(sample.to_le_bytes());
        }
        ensure!(
            nodes[0]
                .tx
                .send(Packet::Audio(Audio::pcm(1, 0, pcm.into())))
                .is_ok()
        );
        let deadline = started + Duration::from_millis((i + 1) * 10);
        if deadline > Instant::now() {
            std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
        }
        for (n, node) in nodes.iter().enumerate() {
            while let Ok(msg) = node.rx.try_recv() {
                if let Packet::Audio(packet) = msg {
                    ensure!(
                        packet.user == sender && packet.stream == 0 && packet.data.len() == 960
                    );
                    got[n] += 1;
                    for v in packet.data.as_chunks::<2>().0 {
                        peak[n] = peak[n].max(i16::from_le_bytes(*v).unsigned_abs());
                    }
                }
            }
        }
    }
    assert_eq!(got[0], 0);
    for i in 1..nodes.len() - 1 {
        ensure!(
            got[i] >= 36 && peak[i] > 3000,
            "Expected tone at {i}, got {} frames, peak {}",
            got[i],
            peak[i]
        );
    }
    assert_eq!(got[nodes.len() - 1], 0, "Deaf client received sound");
    Ok(())
}

fn voice(policy: Policy, count: usize) -> Result<()> {
    let r = Channel::new("Conversas", Kind::Voice, 0);
    let room = r.id;
    let mut host = create(policy, vec![r])?.start(Ephemeral)?;
    let ticket = invite(&host, 0, false)?;
    let mut nodes = Vec::new();
    let mut sender = 0;
    for i in 1..count {
        let d = Device::join(ticket.clone(), profile(i))?;
        if i == 1 {
            sender = short_id(ticket.server(), d.public_key());
        }
        nodes.push(d.start(Ephemeral)?);
        ready(nodes.last().unwrap())?;
    }
    nodes.push(host);
    converge(&nodes, false, 26)?;
    for n in &nodes {
        command(n, Client::Join { room })?;
    }
    converge(&nodes, true, 12)?;
    host = nodes.pop().unwrap();
    command(
        &nodes[0],
        Client::Status {
            room,
            mic: true,
            deaf: false,
        },
    )?;
    command(
        nodes.last().unwrap(),
        Client::Status {
            room,
            mic: false,
            deaf: true,
        },
    )?;
    std::thread::sleep(Duration::from_millis(220));
    signal(&nodes, sender)?;
    drop(host);
    converge(&nodes, true, 15)?;
    signal(&nodes, sender)?;
    for n in nodes {
        n.control.shutdown();
    }
    Ok(())
}
#[test]
fn opus_fanout_survives_owner_departure() -> Result<()> {
    voice(Policy::Isolated, 8)
}
#[test]
#[ignore = "requires Iroh, synthetic speech tone only"]
fn internet_voice_datagrams() -> Result<()> {
    voice(Policy::Hybrid, 4)
}
