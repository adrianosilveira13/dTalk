//! Reproducible load test. Feed it a generated video-only H.264 FLV.
//! Uses loopback unless a QUIC scenario is explicitly requested. Internet
//! scenarios require observed direct paths before the media load starts,
//! except for tests explicitly restricted to a private loopback relay.
//! All identities, state and voice samples live in RAM. The optional output
//! path gets one received GOP for an independent decoder to inspect.
use anyhow::{Result, bail, ensure};
use peer_rooms::{model::*, *};
use std::{
    fs::File,
    io::{BufReader, Write},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[derive(Default, Clone)]
struct Memory(Arc<Mutex<Vec<u8>>>);
impl Vault for Memory {
    fn store(&mut self, _: &Summary, data: &[u8]) -> Result<()> {
        *self.0.lock().unwrap() = data.to_vec();
        Ok(())
    }
}

fn voice(n: usize) -> Profile {
    Profile {
        name: format!("Client {n}"),
        avatar: (n % 8) as u8,
    }
}
fn send(n: &Node, c: impl Into<Packet<Client>>) -> Result<()> {
    ensure!(n.tx.try_send(c.into()).is_ok(), "Application backpressure");
    Ok(())
}
fn wait_for_screen(n: &Node, room: Id, deadline: Instant) -> Result<Screen> {
    while let Ok(event) = n.rx.recv_deadline(deadline) {
        if let Packet::Control(Server::State { rooms, .. }) = event
            && let Some(live) = rooms
                .iter()
                .find(|r| r.id == room)
                .and_then(|r| r.broadcasts.iter().find(|b| b.stream == 17))
        {
            return Ok(live.screen());
        }
    }
    bail!("Missing test screen announcement")
}

fn wait(nodes: &[Node], in_voice: bool, relay_only: bool) -> Result<()> {
    for _ in 0..1600 {
        for n in nodes {
            while n.rx.try_recv().is_ok() {}
        }
        if nodes.iter().all(|n| {
            let s = n.control.view();
            s.ready
                && s.online == nodes.len() as u32
                && (if relay_only {
                    s.gauges.relay
                } else {
                    s.gauges.direct
                }) + 1
                    == s.online
                && (!in_voice || s.gauges.voice == s.online)
        }) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(20));
    }
    bail!("Room did not converge on the requested paths")
}

#[cfg(feature = "custom-relays")]
fn local_relay() -> Result<()> {
    use std::io::Read;
    let mut code = zeroize::Zeroizing::new(String::new());
    std::io::stdin()
        .take((MAX_RELAY_CODE + 1) as u64)
        .read_to_string(&mut code)?;
    let relay = RelayCredential::parse(&code)?;
    ensure!(
        relay.url() == "https://127.0.0.1/" || relay.url().starts_with("https://127.0.0.1:"),
        "Use a dedicated loopback relay for load tests"
    );
    relay.install()
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1).peekable();
    let members = if args.peek().is_some_and(|v| v.starts_with("--members=")) {
        args.next().unwrap()["--members=".len()..].parse::<usize>()?
    } else {
        8
    };
    ensure!((4..=MAX_PEOPLE).contains(&members), "Use 4 to 12 members");
    let permanent = members - 1;
    let (policy, help) = match args.peek().map(String::as_str) {
        Some("--direct") => (Policy::Hybrid, Help::Never),
        Some("--hybrid") => (Policy::Hybrid, Help::Viewing),
        Some("--community") => (Policy::Community, Help::Blind),
        _ => (Policy::Isolated, Help::Never),
    };
    if policy != Policy::Isolated {
        args.next();
        ensure!(
            (5..=8).contains(&members),
            "Use 5 to 8 members in a QUIC trial"
        );
    }
    let cycle = args.peek().is_some_and(|s| s == "--cycle-viewer");
    if cycle {
        args.next();
    }
    let relay_only = args.peek().is_some_and(|s| s == "--force-loopback-relay");
    let local = relay_only || args.peek().is_some_and(|s| s == "--loopback-relay");
    if local {
        ensure!(policy != Policy::Isolated, "Use a QUIC scenario");
        args.next();
        #[cfg(feature = "custom-relays")]
        local_relay()?;
        #[cfg(not(feature = "custom-relays"))]
        bail!("Enable the custom-relays feature");
    }
    let blind = help == Help::Blind;
    let path = args
        .next()
        .expect("usage: soak [--members=N] [--direct|--hybrid|--community] [--cycle-viewer] [--loopback-relay|--force-loopback-relay] <source.flv> <seconds> [received.flv]");
    let duration = args.next().expect("seconds").parse::<u64>()?;
    ensure!((12..=86_400).contains(&duration), "Use 12 to 86400 seconds");
    let output = args.next();
    ensure!(args.next().is_none(), "Extra arguments");
    let mut input = flv::Reader::open(BufReader::new(File::open(path)?), 17)?;
    let mut frames = Vec::new();
    while frames.len() < 180
        && let Ok(v) = input.read_frame()
    {
        frames.push(v);
    }
    ensure!(
        frames.len() >= 60 && frames[0].key,
        "Expected at least 60 AVC frames starting with an IDR"
    );
    let mut output = output
        .map(|name| File::options().create_new(true).write(true).open(name))
        .transpose()?;
    let r = Channel::new("Arena", Kind::Voice, 0);
    let room = r.id;
    let vault = Memory::default();
    let mut nodes = vec![
        Device::create("Test".into(), 0, policy, vec![r], voice(0))?
            .configure(
                voice(0),
                LocalAddress::default(),
                Choices {
                    relay_only,
                    ..Choices::default()
                },
            )?
            .start(vault.clone())?,
    ];
    wait(&nodes, false, relay_only)?;
    nodes[0].control.request(Command::Invite {
        scope: 0,
        single: false,
        lifetime_secs: 600,
    })?;
    let Notice::Invitation(code) = nodes[0]
        .control
        .notices
        .recv_timeout(Duration::from_secs(4))?
    else {
        bail!("Invite failed");
    };
    for i in 1..members {
        let mut d = Device::join(Invitation::parse(&code)?, voice(i))?;
        if relay_only || (i == 2 && help != Help::Never) {
            d = d.configure(
                voice(i),
                LocalAddress::default(),
                Choices {
                    help: if i == 2 { help } else { Help::Never },
                    relay_only,
                    mbps: 60,
                    limit_mib: 2048,
                    ..Default::default()
                },
            )?;
        }
        nodes.push(d.start(Ephemeral)?);
        wait(&nodes, false, relay_only)?;
    }
    for node in &nodes {
        send(node, Client::Join { room })?;
    }
    wait(&nodes, true, relay_only)?;
    // The first entries now survive each forced owner loss.
    nodes.rotate_left(1);
    println!(
        "links={} policy={policy:?} help={help:?} loopback_relay={local} relay_only={relay_only}",
        members * (members - 1) / 2
    );
    send(
        &nodes[0],
        Client::Start {
            room,
            replace: None,
            quality: Quality::default(),
            demo: true,
            audio: false,
            stream: 17,
        },
    )?;
    send(
        &nodes[1],
        Client::Status {
            room,
            mic: true,
            deaf: false,
        },
    )?;
    // Subscribe only when each viewer knows the exact source. A delayed
    // presence over a relay cannot be handled by a single timed click.
    let deadline = Instant::now() + Duration::from_secs(10);
    let source = wait_for_screen(&nodes[0], room, deadline)?;
    let watch = |enabled: bool| Client::SelectScreen {
        room,
        screen: enabled.then_some(source),
    };
    for (index, node) in nodes.iter().enumerate().skip(1) {
        ensure!(wait_for_screen(node, room, deadline)? == source);
        if !blind || index != 1 {
            send(node, watch(true))?;
        }
    }
    thread::sleep(Duration::from_millis(350));
    let start = Instant::now();
    let mut v = 0u64;
    let mut a = 0u64;
    let mut seen = vec![0u64; permanent];
    let mut heard = vec![0u64; permanent];
    let mut concealed = vec![0u64; permanent];
    let mut next_toggle = Duration::from_millis(723);
    let mut toggles = 0;
    let mut owner_watches = true;
    let mut next_report = 10;
    let mut dropout = (duration / 3).clamp(5, 60);
    let mut restart = None;
    let mut restarts = 0;
    let mut handovers = 0;
    let mut saved = 0;
    let mut next_check = Duration::ZERO;
    let mut relay_peak = 0;
    let mut relay_checks = 0;
    let mut restored = false;
    let mut bytes = 0;
    let samples: Arc<[u8]> = (0..480)
        .flat_map(|i| {
            (((i as f32) * std::f32::consts::TAU / 120.)
                .sin()
                .mul_add(8000., 0.) as i16)
                .to_le_bytes()
        })
        .collect::<Vec<_>>()
        .into();
    while start.elapsed().as_secs() < duration {
        let elapsed = start.elapsed();
        let s = elapsed.as_secs();
        if s >= dropout
            && nodes.len() == members
            && (handovers == 0 || duration.saturating_sub(s) > 35)
        {
            drop(nodes.pop().unwrap());
            restored = false;
            restart = Some(s + if duration > 60 { 15 } else { 3 });
            dropout += 1800;
            handovers += 1;
        }
        if restart.is_some_and(|t| s >= t) {
            ensure!(
                nodes
                    .iter()
                    .all(|n| n.control.view().online == permanent as u32),
                "Did not survive owner loss"
            );
            let d = Device::restore(&vault.0.lock().unwrap())?;
            nodes.push(d.start(vault.clone())?);
            restarts += 1;
            restart = None;
        }
        if elapsed >= next_check {
            next_check = elapsed + Duration::from_millis(200);
            let mut connected = nodes.len() == members;
            let mut relayed = 0;
            for node in &nodes {
                let g = node.control.view().gauges;
                ensure!(
                    local || g.voice <= g.peers.saturating_sub(g.relay) + 1,
                    "A call path switched to a relay, stopping this high-bandwidth test"
                );
                ensure!(!relay_only || g.direct == 0, "Unexpected direct path");
                relayed += g.relay;
                connected &= g.direct + (if local { g.relay } else { 0 }) == permanent as u32;
            }
            relay_peak = relay_peak.max(relayed);
            relay_checks += u64::from(relayed > 0);
            if connected && restarts > 0 && !restored {
                send(&nodes[permanent], Client::Join { room })?;
                send(&nodes[permanent], watch(true))?;
                restored = true;
                owner_watches = true;
            }
        }
        // Only the owner changes subscriptions. Every other viewer must
        // keep receiving across the key rotations, including helper paths.
        if cycle && elapsed >= next_toggle && (handovers == 0 || restored) {
            next_toggle = elapsed + Duration::from_millis(723);
            owner_watches = !owner_watches;
            send(&nodes[permanent], watch(owner_watches))?;
            toggles += 1;
        }
        let us = elapsed.as_micros() as u64;
        if v < duration * 60 && us >= v * 1_000_000 / 60 {
            let frame = frames[v as usize % frames.len()].clone();
            bytes += frame.frame.len() + frame.init.len();
            send(&nodes[0], Packet::Video(frame))?;
            v += 1;
        }
        if a < duration * 100 && us >= a * 10_000 {
            send(&nodes[1], Packet::Audio(Audio::pcm(0, 0, samples.clone())))?;
            a += 1;
        }
        for (i, n) in nodes.iter().enumerate() {
            for item in n.rx.try_iter() {
                match item {
                    Packet::Video(frame) if i < permanent => {
                        ensure!(!blind || i != 1, "Helper received clear video");
                        ensure!(frame.stream == 17 && flv::valid(&frame), "Bad frame");
                        if i == 2
                            && saved < 60
                            && let Some(file) = &mut output
                        {
                            file.write_all(&frame.init)?;
                            file.write_all(&frame.frame)?;
                            saved += 1;
                        }
                        seen[i] += 1;
                    }
                    Packet::Audio(packet) if i < permanent => {
                        ensure!(
                            packet.data.len() == 960 && packet.stream == 0,
                            "Bad voice block"
                        );
                        if packet.opus.is_some() {
                            heard[i] += 1;
                        } else {
                            concealed[i] += 1;
                        }
                    }
                    Packet::Control(
                        Server::Denied { .. } | Server::Ending | Server::OffAir { .. },
                    ) => bail!("Unexpected session end"),
                    _ => {}
                }
            }
        }
        if s >= next_report {
            println!(
                "elapsed_s={s} online={} sent={v} min_video={} min_audio={} concealed={} forwarded={} handovers={handovers} restarts={restarts}",
                nodes[0].control.view().online,
                seen[1 + usize::from(blind)..].iter().min().unwrap(),
                heard
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != 1)
                    .map(|(_, v)| v)
                    .min()
                    .unwrap(),
                concealed.iter().sum::<u64>(),
                nodes[1].control.view().contributed
            );
            next_report += 60;
        }
        let wake = start + Duration::from_micros((v * 1_000_000 / 60).min(a * 10_000));
        thread::sleep(wake.saturating_duration_since(Instant::now()));
    }
    // Drain the transport after the last scheduled send.
    thread::sleep(Duration::from_millis(150));
    for (i, n) in nodes.iter().take(permanent).enumerate() {
        for packet in n.rx.try_iter() {
            match packet {
                Packet::Video(_) => seen[i] += 1,
                Packet::Audio(p) if p.opus.is_some() => heard[i] += 1,
                Packet::Audio(_) => concealed[i] += 1,
                _ => {}
            }
        }
    }
    // Wait for the last counters to be reflected in the one-second view.
    thread::sleep(Duration::from_millis(1100));
    let view = nodes[0].control.view();
    let online = view.online;
    let totals = view.totals;
    let contributed = nodes[1].control.view().contributed;
    let received: Vec<_> = nodes
        .iter()
        .take(permanent)
        .map(|n| n.control.view().totals)
        .collect();
    println!(
        "{}",
        serde_json::json!({
            "seconds":duration, "online":online, "policy":policy, "help":help,
            "owner_disconnects":handovers, "restores":restarts,
            "video_sent":v, "video_bytes":bytes, "voice_sent":a,
            "video_received":seen, "voice_received":heard, "voice_concealed":concealed,
            "voice_gap":received.iter().map(|t|t.voice_gap).collect::<Vec<_>>(),
            "voice_reordered":received.iter().map(|t|t.voice_reordered).collect::<Vec<_>>(),
            "voice_late":received.iter().map(|t|t.voice_late).collect::<Vec<_>>(),
            "queue_dropped":received.iter().map(|t|t.queue_dropped).collect::<Vec<_>>(),
            "video_gaps":received.iter().map(|t|t.video_gaps).collect::<Vec<_>>(),
            "source_bytes":totals.video_source_bytes, "avoided_bytes":totals.video_avoided_bytes,
            "helper_bytes":contributed, "fallbacks":totals.video_fallbacks,
            "dropped_at_source":totals.video_dropped,
            "relay_only":relay_only, "relay_checks":relay_checks,"relay_peak":relay_peak,
            "path_to_relay":received.iter().map(|t|t.path_to_relay).sum::<u64>(),
            "path_to_direct":received.iter().map(|t|t.path_to_direct).sum::<u64>(),
            "watch_changes":toggles,"rekeys":totals.rekeys,
            "video_drops":received.iter().map(|t|t.video_dropped).collect::<Vec<_>>(),
        })
    );
    for n in nodes {
        n.control.shutdown();
    }
    ensure!(
        !cycle || toggles > 2 && totals.rekeys >= toggles,
        "Insufficient key rotations"
    );
    ensure!(
        online == members as u32 && handovers == restarts && handovers > 0,
        "Failed to reassemble"
    );
    ensure!(
        restored && view.gauges.voice == members as u32,
        "Owner did not rejoin voice"
    );
    ensure!(
        (contributed > 0) == (help != Help::Never)
            && (totals.video_avoided_bytes > 0) == (help != Help::Never),
        "Forwarding did not match the chosen policy"
    );
    ensure!(
        !blind || seen[1] == 0,
        "Unexpected clear video at blind helper"
    );
    for i in 0..permanent {
        ensure!(
            i == 0 || (blind && i == 1) || seen[i] * 100 >= v * 95,
            "Insufficient video continuity at {i}"
        );
        ensure!(
            i == 1 || heard[i] * 100 >= a * 95,
            "Insufficient voice continuity at {i}"
        );
    }
    Ok(())
}
