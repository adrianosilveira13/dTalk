mod common;
#[cfg(feature = "custom-relays")]
#[path = "video/upload.rs"]
mod shared_upload;
#[path = "video/simultaneous.rs"]
mod simultaneous;
#[path = "video/sound_relay.rs"]
mod sound_relay;
use anyhow::{Result, ensure};
use common::*;
use peer_rooms::{model::*, *};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const STREAM: u64 = 99;

// A dedicated loopback relay keeps synthetic media tests off public
// infrastructure. Configure it before any device initializes the relay map.
fn configure_relay() -> Result<()> {
    #[cfg(feature = "custom-relays")]
    if let Some(path) = std::env::var_os("DTALK_TEST_LOOPBACK") {
        static LOCAL: std::sync::Once = std::sync::Once::new();
        let credential = zeroize::Zeroizing::new(std::fs::read_to_string(path)?);
        let relay = RelayCredential::parse(&credential)?;
        ensure!(relay.url().starts_with("https://127.0.0.1:"));
        LOCAL.call_once(|| {
            relay
                .install()
                .expect("install test relay before first use")
        });
    }
    Ok(())
}

fn tag(key: bool, configuration: bool, size: usize) -> Arc<[u8]> {
    let mut data = vec![0u8; size + 15];
    data[0] = 9;
    data[1..4].copy_from_slice(&(size as u32).to_be_bytes()[1..]);
    data[11] = if key { 0x17 } else { 0x27 };
    data[12] = u8::from(!configuration);
    data[size + 11..].copy_from_slice(&(size as u32 + 11).to_be_bytes());
    data.into()
}
fn sample(key: bool, stream: u64) -> Video {
    let init = if key {
        [
            b"FLV\x01\x01\0\0\0\x09\0\0\0\0".as_slice(),
            &tag(true, true, 20),
        ]
        .concat()
    } else {
        vec![]
    };
    Video {
        key,
        stream,
        init: init.into(),
        frame: tag(key, false, 8192),
    }
}
fn burst(nodes: &[Node], hidden: Option<usize>, stream: u64) -> Result<()> {
    let mut frames = vec![0; nodes.len()];
    let mut game = vec![0; nodes.len()];
    let start = Instant::now();
    for i in 0..67 {
        if i < 60 {
            ensure!(
                nodes[0]
                    .tx
                    .send(Packet::Video(sample(i % 12 == 0, stream)))
                    .is_ok()
            );
            ensure!(
                nodes[0]
                    .tx
                    .send(Packet::Audio(Audio::pcm(0, stream, vec![1; 1920].into())))
                    .is_ok()
            );
        }
        let deadline = start + Duration::from_micros(16667 * (i + 1));
        std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
        for (j, node) in nodes.iter().enumerate() {
            for event in node.rx.try_iter() {
                match event {
                    Packet::Video(v) => {
                        assert_eq!(v.stream, stream);
                        assert_eq!(v.frame, sample(v.key, stream).frame);
                        frames[j] += 1;
                    }
                    Packet::Audio(a) if a.stream == stream => game[j] += 1,
                    _ => {}
                }
            }
        }
    }
    eprintln!("received video {frames:?}, game {game:?}");
    for i in 0..nodes.len() {
        if Some(i) == hidden || i == 0 {
            assert_eq!((frames[i], game[i]), (0, 0));
        } else {
            ensure!(
                frames[i] >= 36 && game[i] >= 36,
                "Insufficient frames for viewer {i}"
            );
        }
    }
    Ok(())
}

fn watch(node: &Node, room: Id, stream: u64) -> Result<()> {
    let mut screen = None;
    wait(5, || {
        for event in node.rx.try_iter() {
            if let Packet::Control(Server::State { rooms, .. }) = event {
                screen = rooms
                    .iter()
                    .find(|r| r.id == room)
                    .and_then(|r| r.broadcasts.iter().find(|b| b.stream == stream))
                    .map(Broadcast::screen);
            }
        }
        screen.is_some()
    })?;
    command(node, Client::SelectScreen { room, screen })
}

fn edges(node: &Node, edge: VideoEdge) -> usize {
    node.control
        .view()
        .links
        .iter()
        .filter(|l| l.video == Some(edge))
        .count()
}

fn video(policy: Policy, n: usize) -> Result<()> {
    configure_relay()?;
    let voice = Channel::new("Call", Kind::Voice, 1);
    let room = voice.id;
    let mut host = create(policy, vec![voice])?.start(Ephemeral)?;
    let ticket = invite(&host, 0, false)?;
    let mut nodes = Vec::new();
    for i in 1..n {
        let choices = Choices {
            help: if i == 2 { Help::Blind } else { Help::Never },
            mbps: 60,
            ..Default::default()
        };
        let d = Device::join(ticket.clone(), profile(i))?.configure(
            profile(i),
            LocalAddress::default(),
            choices,
        )?;
        nodes.push(d.start(Ephemeral)?);
        ready(nodes.last().unwrap())?;
    }
    nodes.push(host);
    converge(&nodes, false, 28)?;
    for node in &nodes {
        command(node, Client::Join { room })?;
    }
    converge(&nodes, true, 14)?;
    host = nodes.pop().unwrap();
    let hidden = if policy == Policy::Community {
        command(&nodes[1], Client::Watch { enabled: false })?;
        Some(1)
    } else {
        None
    };
    std::thread::sleep(Duration::from_millis(180));
    command(
        &nodes[0],
        Client::Start {
            room,
            replace: None,
            quality: Quality::default(),
            audio: true,
            demo: true,
            stream: STREAM,
        },
    )?;
    for (index, viewer) in nodes.iter().enumerate().skip(1) {
        if Some(index) != hidden {
            watch(viewer, room, STREAM)?;
        }
    }
    watch(&host, room, STREAM)?;
    std::thread::sleep(Duration::from_millis(250));
    burst(&nodes, hidden, STREAM)?;
    wait(3, || nodes[0].control.view().totals.video_source_bytes > 0)?;
    let context = nodes[0].control.view().gauges.video.unwrap();
    assert_eq!(context.height, 1080);
    assert_eq!(context.target_fps, 60);
    assert_eq!(context.role, metrics::VideoRole::Source);
    assert_eq!(
        context.viewers,
        Some((n - 1 - usize::from(hidden.is_some())) as u8)
    );
    assert_eq!(context.helpers, Some(u8::from(policy != Policy::Isolated)));
    for (index, node) in nodes.iter().enumerate().skip(1) {
        let context = node.control.view().gauges.video.unwrap();
        let role = if Some(index) == hidden {
            metrics::VideoRole::Helper
        } else {
            metrics::VideoRole::Viewer
        };
        assert_eq!(context.role, role);
        assert_eq!((context.viewers, context.helpers), (None, None));
    }
    if policy == Policy::Isolated {
        assert_eq!(nodes[1].control.view().contributed, 0);
        assert_eq!(nodes[0].control.view().totals.video_avoided_bytes, 0);
    } else {
        wait(3, || {
            nodes[1].control.view().contributed > 0
                && nodes[0].control.view().totals.video_avoided_bytes > 0
        })?;
    }
    let source = &nodes[0];
    let helper = &nodes[1];
    let relayed = nodes
        .iter()
        .chain(std::iter::once(&host))
        .map(|n| edges(n, VideoEdge::FromHelper))
        .sum::<usize>();
    assert_eq!(
        edges(source, VideoEdge::ToHelper),
        usize::from(policy != Policy::Isolated)
    );
    assert_eq!(edges(helper, VideoEdge::FromSource), 1);
    assert_eq!(edges(helper, VideoEdge::ToViewer), relayed);
    assert_eq!(relayed > 0, policy != Policy::Isolated);
    assert_eq!(
        edges(source, VideoEdge::ToHelper) + edges(source, VideoEdge::ToViewer) + relayed,
        n - 1
    );
    drop(host);
    converge(&nodes, true, 12)?;
    burst(&nodes, hidden, STREAM)?;
    drop(nodes.remove(1));
    converge(&nodes, true, 12)?;
    burst(&nodes, None, STREAM)?;
    assert!(nodes[0].control.view().totals.rekeys >= 3);
    wait(3, || {
        nodes
            .iter()
            .skip(1)
            .all(|n| edges(n, VideoEdge::FromSource) == 1)
    })?;
    assert_eq!(edges(&nodes[0], VideoEdge::ToHelper), 0);
    command(&nodes[0], Client::Stop { stream: STREAM })?;
    for node in nodes {
        node.control.shutdown();
    }
    Ok(())
}

#[test]
fn video_and_stereo_survive_two_departures() -> Result<()> {
    video(Policy::Isolated, 8)
}
#[test]
#[ignore = "requires public relay access, synthetic media only"]
fn a_viewer_reduces_fanout_then_leaves() -> Result<()> {
    video(Policy::Hybrid, 5)
}
#[test]
#[ignore = "requires public relay access, synthetic media only"]
fn community_helper_cannot_watch_and_leaves() -> Result<()> {
    video(Policy::Community, 5)
}

#[test]
#[ignore = "requires public relay access, synthetic media only"]
fn viewer_quota_and_opt_out_fall_back_without_stopping_the_call() -> Result<()> {
    configure_relay()?;
    let channel = Channel::new("Screen", Kind::Voice, 0);
    let room = channel.id;
    let host = create(Policy::Hybrid, vec![channel])?.start(Ephemeral)?;
    let ticket = invite(&host, room, false)?;
    let mut nodes = Vec::new();
    let mut limits = Choices {
        help: Help::Viewing,
        mbps: 60,
        limit_mib: 1,
        ..Choices::default()
    };
    for i in 1..=5 {
        let mut d = Device::join(ticket.clone(), profile(i))?;
        if i == 2 {
            d = d.configure(profile(i), LocalAddress::default(), limits)?;
        }
        nodes.push(d.start(Ephemeral)?);
        ready(nodes.last().unwrap())?;
    }
    nodes.push(host);
    converge(&nodes, false, 28)?;
    drop(nodes.pop());
    for node in &nodes {
        command(node, Client::Join { room })?;
    }
    converge(&nodes, true, 14)?;
    wait(20, || {
        nodes.iter().all(|n| n.control.view().gauges.direct == 4)
    })?;
    let origin = &nodes[0];
    let helper = &nodes[1];
    let begin = |stream| {
        command(
            origin,
            Client::Start {
                room,
                replace: None,
                quality: Quality::default(),
                audio: true,
                demo: true,
                stream,
            },
        )?;
        for viewer in &nodes[1..] {
            watch(viewer, room, stream)?;
        }
        Ok::<_, anyhow::Error>(())
    };
    begin(STREAM)?;
    wait(3, || origin.control.view().totals.rekeys >= 1)?;
    // Three destinations will need more than 1 MiB for this burst.
    burst(&nodes, None, STREAM)?;
    wait(4, || origin.control.view().totals.video_fallbacks == 1)?;
    wait(3, || helper.control.view().quota_paused())?;
    let capped = helper.control.view().contributed;
    assert!((983_040..=1_048_576).contains(&capped));
    burst(&nodes, None, STREAM)?;
    assert_eq!(helper.control.view().contributed, capped);
    assert_eq!(origin.control.view().totals.video_fallbacks, 1);

    // A new broadcast can use an increased allowance. An explicit refusal
    // must stop forwarding even with a positive balance.
    command(origin, Client::Stop { stream: STREAM })?;
    limits.limit_mib = 32;
    helper
        .control
        .request(Command::SessionLimit(limits.limit_mib))?;
    wait(3, || helper.control.view().info.choices == limits)?;
    assert!(!helper.control.view().quota_paused());
    std::thread::sleep(Duration::from_millis(200));
    let next = STREAM + 1;
    begin(next)?;
    std::thread::sleep(Duration::from_millis(200));
    burst(&nodes, None, next)?;
    wait(3, || helper.control.view().contributed > capped)?;
    let rekeys = origin.control.view().totals.rekeys;
    // Adjacent clicks may arrive before the UI gets a fresh view. Neither
    // limit can restore forwarding after the participant has opted out.
    limits.help = Help::Never;
    limits.mbps = 3;
    limits.limit_mib = 64;
    helper.control.request(Command::Forwarding(Help::Never))?;
    helper.control.request(Command::UploadLimit(limits.mbps))?;
    helper
        .control
        .request(Command::SessionLimit(limits.limit_mib))?;
    wait(3, || helper.control.view().info.choices == limits)?;
    wait(4, || origin.control.view().totals.rekeys > rekeys)?;
    let declined = helper.control.view().contributed;
    burst(&nodes, None, next)?;
    assert_eq!(helper.control.view().contributed, declined);
    converge(&nodes, true, 6)?;
    for node in nodes {
        node.control.shutdown();
    }
    Ok(())
}
