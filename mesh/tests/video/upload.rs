//! Two concurrent memberships on one simulated PC, using private QUIC links.
use super::*;

fn room(control: &upload::Control) -> Result<(Vec<Node>, Id)> {
    let channel = Channel::new("Call", Kind::Voice, 0);
    let room = channel.id;
    let owner = create(Policy::Hybrid, vec![channel])?.start(Ephemeral)?;
    let ticket = invite(&owner, room, false)?;
    let mut nodes = Vec::new();
    for i in 0..3 {
        let choices = Choices {
            help: if i == 1 { Help::Viewing } else { Help::Never },
            mbps: 60,
            ..Choices::default()
        };
        let device = Device::join(ticket.clone(), profile(i + 1))?.configure(
            profile(i + 1),
            LocalAddress::default(),
            choices,
        )?;
        let node = if i == 1 {
            device.start_with_upload(Ephemeral, control)?
        } else {
            device.start(Ephemeral)?
        };
        ready(&node)?;
        nodes.push(node);
    }
    nodes.push(owner);
    converge(&nodes, false, 28)?;
    for node in &nodes {
        command(node, Client::Join { room })?;
    }
    converge(&nodes, true, 12)?;
    Ok((nodes, room))
}

#[test]
#[ignore = "supply a dedicated loopback relay credential file in DTALK_TEST_LOOPBACK"]
fn one_computer_two_servers_drop_and_resume_in_the_same_broadcast() -> Result<()> {
    std::env::var("DTALK_TEST_LOOPBACK")?;
    configure_relay()?;
    let pc = upload::Control::default();
    let calls = [room(&pc)?, room(&pc)?];
    pc.observe(Some(40_000));
    for (nodes, room) in &calls {
        command(
            &nodes[1],
            Client::Status {
                room: *room,
                mic: true,
                deaf: false,
            },
        )?;
        command(
            &nodes[0],
            Client::Start {
                room: *room,
                stream: STREAM,
                replace: None,
                quality: Quality {
                    height: 720,
                    fps: 60,
                },
                audio: true,
                demo: true,
            },
        )?;
        for node in &nodes[1..] {
            watch(node, *room, STREAM)?;
        }
    }
    let copies = || {
        calls
            .each_ref()
            .map(|(nodes, _)| edges(&nodes[1], VideoEdge::ToViewer))
    };
    let mut resumed = false;
    let mut before_drop = 0;
    let mut last = pc.forwarded_bytes();
    for second in 0..32 {
        match second {
            2 => pc.set_percent(Some(75)),
            4 => pc.set_percent(None),
            6 => calls[0].0[1].control.request(Command::UploadLimit(8))?,
            8 => pc.set_percent(Some(50)),
            _ => {}
        }
        pc.observe(Some(if (8..10).contains(&second) {
            2_000
        } else {
            40_000
        }));
        let mut voice = [[0; 4]; 2];
        let mut video = [[0; 4]; 2];
        let started = Instant::now();
        for tick in 0..100 {
            for (which, (nodes, _)) in calls.iter().enumerate() {
                if tick % 5 < 3 {
                    ensure!(
                        nodes[0]
                            .tx
                            .send(Packet::Video(sample(tick % 15 == 0, STREAM)))
                            .is_ok()
                    );
                }
                ensure!(
                    nodes[1]
                        .tx
                        .send(Packet::Audio(Audio::pcm(0, 0, vec![1; 960].into())))
                        .is_ok()
                );
                for (i, node) in nodes.iter().enumerate() {
                    for packet in node.rx.try_iter() {
                        match packet {
                            Packet::Audio(a) if a.stream == 0 => voice[which][i] += 1,
                            Packet::Video(v) if v.stream == STREAM => video[which][i] += 1,
                            _ => {}
                        }
                    }
                }
            }
            std::thread::sleep(
                (started + Duration::from_millis(10 * (tick + 1)))
                    .saturating_duration_since(Instant::now()),
            );
        }
        let total = pc.forwarded_bytes();
        let routes = copies();
        let status = pc.status();
        eprintln!(
            "s={second:02} copies={routes:?} bytes={} voice={voice:?} video={video:?} {status:?}",
            total - last
        );
        for i in 0..2 {
            for j in 0..4 {
                if j != 1 {
                    ensure!(voice[i][j] >= 75, "voice stalled");
                }
                if j != 0 {
                    ensure!(video[i][j] >= 35, "video stalled");
                }
            }
        }
        if let Some(ceiling) = status.ceiling_kbps {
            ensure!(status.forwarding_kbps <= ceiling);
        }
        match second {
            1 => {
                assert_eq!(routes, [1, 1]);
                assert_eq!(status.ceiling_kbps, Some(20_000));
            }
            3 => {
                assert_eq!(routes, [2, 1]);
                assert_eq!(status.ceiling_kbps, Some(30_000));
            }
            5 => {
                assert_eq!(routes, [2, 2]);
                assert_eq!(status.ceiling_kbps, None);
            }
            7 => {
                assert_eq!(routes, [1, 2]);
                before_drop = total;
            }
            9 => {
                assert_eq!(routes, [0, 0]);
                assert!(before_drop > 0);
                assert_eq!(total, last);
            }
            10..=12 => {
                assert!(status.recovering);
                assert_eq!(total, last);
            }
            13..=30 => {
                resumed |= total > last && routes[0] == 1;
            }
            31 => {
                assert_eq!(routes, [1, 1]);
                assert_eq!(status.allowance_kbps, Some(20_000));
                assert!(!status.recovering);
            }
            _ => {}
        }
        last = total;
    }
    assert!(resumed);
    for (nodes, _) in calls {
        assert_eq!(nodes[0].control.view().totals.video_fallbacks, 0);
        assert!(nodes[1].control.view().contributed > 0);
        for node in nodes {
            node.control.shutdown();
        }
    }
    Ok(())
}

#[test]
#[ignore = "supply a dedicated loopback relay credential file in DTALK_TEST_LOOPBACK"]
fn lifting_a_session_quota_resumes_the_same_screen_without_resetting_usage() -> Result<()> {
    std::env::var("DTALK_TEST_LOOPBACK")?;
    configure_relay()?;
    let pc = upload::Control::default();
    let (nodes, room) = room(&pc)?;
    let helper = &nodes[1];
    let view = || helper.control.view();
    let set_quota = |limit| -> Result<()> {
        // Like the desktop monitor, keep the bandwidth estimate fresh
        // across admission and the following media bursts.
        pc.observe(Some(40_000));
        helper.control.request(Command::SessionLimit(limit))?;
        wait(3, || view().info.choices.limit_mib == limit)?;
        assert_eq!(pc.status().ceiling_kbps, Some(20_000));
        assert_eq!(view().info.choices.mbps, 60);
        Ok(())
    };
    set_quota(1)?;
    command(
        &nodes[0],
        Client::Start {
            room,
            stream: STREAM,
            replace: None,
            quality: Quality {
                height: 720,
                fps: 60,
            },
            audio: true,
            demo: true,
        },
    )?;
    for node in &nodes[1..] {
        watch(node, room, STREAM)?;
    }
    let copies = || edges(helper, VideoEdge::ToViewer);
    wait(4, || copies() > 0)?;
    for _ in 0..4 {
        pc.observe(Some(40_000));
        burst(&nodes, None, STREAM)?;
        if view().quota_paused() {
            break;
        }
    }
    wait(3, || view().quota_paused() && copies() == 0)?;
    let used = view().contributed;
    assert!((983_040..=1_048_576).contains(&used));
    set_quota(Choices::UNLIMITED_MIB)?;
    wait(4, || !view().quota_paused() && copies() > 0)?;
    assert_eq!(view().contributed, used);
    burst(&nodes, None, STREAM)?;
    wait(3, || view().contributed > 1_048_576)?;
    let above_cap = view().contributed;
    set_quota(1)?;
    wait(3, || view().quota_paused() && copies() == 0)?;
    burst(&nodes, None, STREAM)?;
    assert_eq!(view().contributed, above_cap);
    helper.control.request(Command::Forwarding(Help::Never))?;
    set_quota(Choices::UNLIMITED_MIB)?;
    assert_eq!(view().info.choices.help, Help::Never);
    assert!(!view().quota_paused());
    burst(&nodes, None, STREAM)?;
    assert_eq!(view().contributed, above_cap);
    assert_eq!(nodes[0].control.view().totals.video_fallbacks, 0);
    converge(&nodes, true, 6)?;
    for node in nodes {
        node.control.shutdown();
    }
    Ok(())
}
