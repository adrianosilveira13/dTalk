//! One artificial participant per process. Only the driver receives the
//! short-lived invitation over its private pipe. No real devices or profiles.
use anyhow::{Context, Result, bail, ensure};
use peer_rooms::{model::*, *};
use serde_json::json;
use std::{
    fs::File,
    io::{self, BufRead, BufReader},
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

fn send(node: &Node, packet: impl Into<Packet<Client>>) -> Result<()> {
    ensure!(
        node.tx.try_send(packet.into()).is_ok(),
        "Local input unavailable"
    );
    Ok(())
}

#[derive(Default)]
struct Observation {
    longest_voice_ms: u32,
    direct: u64,
    relay: u64,
    original: u64,
    concealed: u64,
    reordered: u64,
    jitter_p95_ms: u32,
}

struct TestVault(mpsc::SyncSender<Observation>);

impl Vault for TestVault {
    fn store(&mut self, _: &Summary, _: &[u8]) -> Result<()> {
        Ok(())
    }

    fn record(&mut self, report: &metrics::Report) -> Result<()> {
        if let Some(last) = report.samples.last()
            && last.issue.is_some()
        {
            let longest_voice_ms = report
                .samples
                .iter()
                .filter_map(|s| s.voice_interval_max_ms)
                .max()
                .unwrap_or_default();
            self.0.try_send(Observation {
                longest_voice_ms,
                direct: last.totals.path_to_direct,
                relay: last.totals.path_to_relay,
                original: last.totals.voice_in,
                concealed: last.totals.voice_concealed,
                reordered: last.totals.voice_reordered,
                jitter_p95_ms: report
                    .samples
                    .iter()
                    .filter_map(|s| s.jitter_p95_ms)
                    .max()
                    .unwrap_or_default(),
            })?;
        }
        Ok(())
    }
}

fn start(reports: mpsc::SyncSender<Observation>, pc: &upload::Control) -> Result<(Node, Id)> {
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    let (network, name, code): (serde_json::Value, String, Option<String>) =
        serde_json::from_str(&line)?;
    if let Some(code) = network.as_str() {
        let access = RelayCredential::parse(code)?;
        ensure!(access.url() == super::RELAY, "Expected the lab relay");
        access.install()?;
    } else {
        install_relay_profile(&[super::RELAY], vec![serde_json::from_value(network)?])?;
    }
    let profile = Profile { name, avatar: 1 };
    let (device, room) = if let Some(code) = code {
        let invite = Invitation::parse(&code)?;
        let room = invite.scope();
        (Device::join(invite, profile)?, room)
    } else {
        let channel = Channel::new("Arena", Kind::Voice, 0);
        let room = channel.id;
        (
            Device::create("Lab".into(), 1, Policy::Hybrid, vec![channel], profile)?,
            room,
        )
    };
    let owner = device.summary().owner;
    let summary = device.summary().clone();
    let node = device
        .configure(
            summary.profile,
            summary.local,
            Choices {
                metrics: true,
                relay_only: std::env::var("ROOM_LAB_RELAY_ONLY").as_deref() == Ok("1"),
                ..Choices::default()
            },
        )?
        .start_with_upload(TestVault(reports), pc)?;
    let start = Instant::now();
    while !node.control.view().ready {
        ensure!(
            start.elapsed() < Duration::from_secs(40),
            "Lab connection timeout"
        );
        if let Ok(Notice::Error(reason)) = node.control.notices.try_recv() {
            bail!(reason);
        }
        thread::sleep(Duration::from_millis(10));
    }
    send(&node, Client::Join { room })?;
    if owner {
        node.control.request(Command::Invite {
            scope: room,
            single: false,
            lifetime_secs: 300,
        })?;
        let Notice::Invitation(ticket) =
            node.control.notices.recv_timeout(Duration::from_secs(5))?
        else {
            bail!("No lab ticket")
        };
        println!("{}", json!({"ticket":ticket}));
    } else {
        println!("{}", json!({"joined":true}));
    }
    Ok((node, room))
}

fn frames(arg: usize, stream: u64) -> Result<Vec<Video>> {
    let Some(path) = std::env::args_os().nth(arg) else {
        return Ok(vec![]);
    };
    let mut reader = flv::Reader::open(BufReader::new(File::open(path)?), stream)?;
    let mut frames = Vec::new();
    while frames.len() < 180
        && let Ok(v) = reader.read_frame()
    {
        frames.push(v);
    }
    ensure!(
        frames.len() >= 60 && frames[0].key,
        "Use at least 60 synthetic FLV frames"
    );
    Ok(frames)
}

#[derive(Default)]
struct Interval {
    previous: Option<Instant>,
    longest_ms: u64,
}

impl Interval {
    fn note(&mut self) {
        let now = Instant::now();
        if let Some(before) = self.previous.replace(now) {
            self.longest_ms = self.longest_ms.max((now - before).as_millis() as u64);
        }
    }
}

pub fn run() -> Result<()> {
    let mut video = frames(2, 17)?;
    let mut reduced = frames(3, 18)?;
    let mut reduced_received = 0;
    let mut reduced_start = None;
    let mut suggestion = None;
    let mut adaptive = false;
    let (reports, response) = mpsc::sync_channel(1);
    let pc = upload::Control::default();
    let (node, room) = start(reports, &pc)?;
    let mut refresh = Instant::now();
    let (commands, input) = mpsc::sync_channel(8);
    thread::spawn(move || {
        for cmd in io::stdin().lock().lines().map_while(Result::ok) {
            if commands.send(cmd).is_err() {
                break;
            }
        }
    });
    let pcm: Arc<[u8]> = (0..480)
        .flat_map(|i| {
            (((i as f32 * std::f32::consts::TAU / 48.).sin() * 8000.) as i16).to_le_bytes()
        })
        .collect::<Vec<_>>()
        .into();
    let mut playback: Option<Instant> = None;
    let (mut voice, mut images) = (0u64, 0u64);
    let mut chat = false;
    let mut audio_ok = false;
    let mut received = 0u64;
    let mut played = 0u64;
    let mut synthesized = 0u64;
    let mut voice_interval = Interval::default();
    let mut frame_interval = Interval::default();
    loop {
        if Instant::now() >= refresh {
            // Constant on purpose. The forwarding trial has to react to
            // actual path conditions without a hint from the driver.
            pc.observe(Some(40_000));
            refresh = Instant::now() + Duration::from_secs(1);
        }
        for packet in node.rx.try_iter() {
            match packet {
                Packet::Control(Server::State { rooms, .. }) if video.is_empty() => {
                    if let Some(call) = rooms.iter().find(|r| r.id == room)
                        && call.watching.is_none()
                        && let Some(live) = call.broadcasts.first()
                    {
                        send(
                            &node,
                            Client::SelectScreen {
                                room,
                                screen: Some(live.screen()),
                            },
                        )?;
                    }
                }
                Packet::Control(Server::History { messages, .. }) => {
                    chat |= messages.iter().any(|m| m.text == "after owner");
                }
                Packet::Control(Server::Denied { .. } | Server::Ending | Server::OffAir { .. }) => {
                    bail!("Room ended")
                }
                Packet::Audio(block) => {
                    played += 1;
                    synthesized += u64::from(block.opus.is_none());
                    voice_interval.note();
                    audio_ok |= block
                        .data
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .any(|v| i16::from_le_bytes(*v).unsigned_abs() > 1000);
                }
                Packet::Video(v) => {
                    ensure!(
                        matches!(v.stream, 17 | 18) && flv::valid(&v),
                        "Invalid test video"
                    );
                    reduced_received += u64::from(v.stream == 18);
                    frame_interval.note();
                    received += 1;
                }
                _ => {}
            }
        }
        if let Some(at) = playback
            && Instant::now() >= at
        {
            let us = at.elapsed().as_micros() as u64;
            if voice * 10000 <= us {
                send(&node, Packet::Audio(Audio::pcm(0, 0, pcm.clone())))?;
                voice += 1;
            }
            let (offset, start, fps) = reduced_start.unwrap_or((0, 0, 60));
            let index = images - offset;
            if !video.is_empty() && start + index * 1_000_000 / fps <= us {
                send(
                    &node,
                    Packet::Video(video[index as usize % video.len()].clone()),
                )?;
                images += 1;
            }
        }
        match input.recv_timeout(Duration::from_millis(1)) {
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(cmd) => match cmd.as_str() {
                "volunteer" => node.control.request(Command::Forwarding(Help::Viewing))?,
                "adaptive" => {
                    ensure!(
                        !reduced.is_empty() && playback.is_some(),
                        "Missing fallback clip"
                    );
                    adaptive = true;
                }
                "go" => {
                    ensure!(playback.is_none(), "Already sending");
                    send(
                        &node,
                        Client::Status {
                            room,
                            mic: true,
                            deaf: false,
                        },
                    )?;
                    if !video.is_empty() {
                        send(
                            &node,
                            Client::Start {
                                room,
                                replace: None,
                                stream: 17,
                                quality: Quality::default(),
                                audio: false,
                                demo: true,
                            },
                        )?;
                    }
                    playback = Some(
                        Instant::now()
                            .checked_add(Duration::from_millis(400))
                            .context("Invalid start time")?,
                    );
                }
                "text" => send(
                    &node,
                    Client::Say {
                        text: "after owner".into(),
                    },
                )?,
                "pause" => playback = None,
                "quit" => break,
                "measure" => {
                    node.control
                        .request(Command::Mark(metrics::Issue::Connection))?;
                    let result = response.recv_timeout(Duration::from_secs(3))?;
                    println!(
                        "{}",
                        json!({
                            "voice_ms": result.longest_voice_ms, "direct": result.direct,
                            "relay": result.relay, "original": result.original,
                            "concealed": result.concealed, "reordered": result.reordered,
                            "max_sample_jitter_p95_ms": result.jitter_p95_ms,
                        })
                    );
                }
                "stats" => {
                    let v = node.control.view();
                    let t = v.totals;
                    if let Some(p) = v.video_pressure
                        && let Some((_, kbps)) = p.lower_target(17, Quality::default(), 12_000)
                    {
                        suggestion = Some(kbps);
                        if adaptive && reduced_start.is_none() {
                            // This synthetic client has exactly two pre-encoded renditions.
                            let start = playback.context("No video")?.elapsed().as_micros() as u64;
                            send(
                                &node,
                                Client::Start {
                                    room,
                                    replace: Some(17),
                                    stream: 18,
                                    quality: Quality {
                                        height: 720,
                                        fps: 30,
                                    },
                                    audio: false,
                                    demo: true,
                                },
                            )?;
                            video = std::mem::take(&mut reduced);
                            reduced_start = Some((images, start + 400_000, 30));
                        }
                    }
                    println!(
                        "{}",
                        json!({
                            "online":v.online,"direct":v.gauges.direct,"relay":v.gauges.relay,
                            "relay_only":v.info.choices.relay_only,
                            "relay_down":v.security.relay == RelayStatus::Unavailable,
                            "voice":v.gauges.voice,"input":t.voice_in,"gaps":t.voice_gap,
                            "played":played, "tone":audio_ok,"sent":voice,"images":images,"received":received,
                            "reconnects":t.reconnects,"handovers":t.handovers,"chat":chat,
                            "drops":t.queue_dropped,"rtt":v.rtt_ms,"coordinator":v.coordinator,
                            "concealed":t.voice_concealed,"late":t.voice_late,
                            "synthesized":synthesized,"reordered":t.voice_reordered,
                            "advised_kbps":suggestion,"reduced_received":reduced_received,
                            "voice_ms":voice_interval.longest_ms,
                            "frame_ms":frame_interval.longest_ms,
                            "video_gaps":t.video_gaps,"lost":t.quic_lost,
                            "forwarded":v.contributed, "allowed":pc.status().allowance_kbps,
                            "forwarding":pc.status().forwarding_kbps,
                            "path_to_direct":t.path_to_direct,"path_to_relay":t.path_to_relay,
                        })
                    );
                }
                _ => bail!("Unknown lab command"),
            },
        }
    }
    node.control.shutdown();
    Ok(())
}
