use super::*;

const HELPER: usize = 2;
const SPEAKER: usize = 3;
const OWNER: usize = 4;

fn state(node: &Node, room: Id, count: usize, selected: Option<Id>) -> Result<Vec<Screen>> {
    let mut screens = None;
    wait(6, || {
        for event in node.rx.try_iter() {
            if let Packet::Control(Server::State { rooms, .. }) = event
                && let Some(call) = rooms.iter().find(|c| c.id == room)
            {
                screens = (call.members.len() == 5
                    && call.broadcasts.len() == count
                    && call.selected().map(|s| s.user) == selected)
                    .then(|| call.broadcasts.iter().map(Broadcast::screen).collect());
            }
        }
        screens.is_some()
    })?;
    Ok(screens.unwrap())
}

// Both origins intentionally use the same number. Match the video payload
// marker and the sender of every game packet, not just the stream number.
fn traffic(
    nodes: &[Node],
    origins: &[Screen; 2],
    watching: [Option<usize>; 5],
    publishers: usize,
) -> Result<()> {
    std::thread::sleep(Duration::from_millis(180));
    for n in nodes {
        drain(n);
    }
    let mut voice = [0; 5];
    let mut game = [0; 5];
    let mut video = [0; 5];
    let start = Instant::now();
    for round in 1..=37 {
        if round <= 30 {
            for (i, source) in nodes.iter().take(publishers).enumerate() {
                let mut picture = sample(round % 5 == 1, STREAM);
                Arc::make_mut(&mut picture.frame)[17] = i as u8;
                ensure!(source.tx.send(Packet::Video(picture)).is_ok());
                ensure!(
                    source
                        .tx
                        .send(Packet::Audio(Audio::pcm(
                            0,
                            STREAM,
                            vec![i as u8 + 1; 1920].into()
                        )))
                        .is_ok()
                );
            }
            ensure!(
                nodes[SPEAKER]
                    .tx
                    .send(Packet::Audio(Audio::pcm(0, 0, vec![1; 960].into())))
                    .is_ok()
            );
        }
        std::thread::sleep(
            (start + Duration::from_millis(round * 16)).saturating_duration_since(Instant::now()),
        );
        for (i, node) in nodes.iter().enumerate() {
            for event in node.rx.try_iter() {
                match event {
                    Packet::Video(v) => {
                        assert_eq!(
                            watching[i],
                            Some(v.frame[17] as usize),
                            "wrong video for {i}"
                        );
                        video[i] += 1;
                    }
                    Packet::Audio(a) if a.stream != 0 => {
                        assert_eq!(
                            watching[i].map(|p| origins[p].user),
                            Some(a.user),
                            "wrong game audio for {i}"
                        );
                        game[i] += 1;
                    }
                    Packet::Audio(_) => voice[i] += 1,
                    _ => {}
                }
            }
        }
    }
    eprintln!("screens={watching:?} video={video:?} game={game:?} voice={voice:?}");
    for (i, view) in watching.iter().enumerate() {
        if i != SPEAKER {
            ensure!(voice[i] >= 15, "Voice interrupted on {i}");
        }
        if view.is_some() {
            ensure!(game[i] >= 15 && video[i] >= 15, "Screen interrupted on {i}");
        }
    }
    Ok(())
}

fn simultaneous(policy: Policy) -> Result<()> {
    let channel = Channel::new("Call", Kind::Voice, 1);
    let room = channel.id;
    let host = create(policy, vec![channel])?.start(Ephemeral)?;
    let ticket = invite(&host, room, false)?;
    let mut nodes = vec![];
    for i in 0..OWNER {
        let profile = profile(i + 1);
        let choices = Choices {
            help: if i == HELPER {
                Help::Viewing
            } else {
                Help::Never
            },
            mbps: 60,
            ..Choices::default()
        };
        let device = Device::join(ticket.clone(), profile.clone())?.configure(
            profile,
            LocalAddress::default(),
            choices,
        )?;
        nodes.push(device.start(Ephemeral)?);
        ready(&nodes[i])?;
    }
    nodes.push(host);
    converge(&nodes, false, 30)?;
    for (i, node) in nodes.iter().enumerate() {
        if i != HELPER {
            command(node, Client::Join { room })?;
        }
    }
    let start = |i: usize| {
        command(
            &nodes[i],
            Client::Start {
                room,
                replace: None,
                stream: STREAM,
                quality: Quality::default(),
                audio: true,
                demo: true,
            },
        )
    };
    let choose = |i: usize, screen| command(&nodes[i], Client::SelectScreen { room, screen });
    let screens = |n: &Node, count| -> Result<Vec<Screen>> {
        let mut seen = None;
        wait(8, || {
            for event in n.rx.try_iter() {
                if let Packet::Control(Server::State { rooms, .. }) = event
                    && let Some(call) = rooms
                        .iter()
                        .find(|r| r.id == room && r.broadcasts.len() == count)
                {
                    seen = Some(call.broadcasts.iter().map(Broadcast::screen).collect());
                }
            }
            seen.is_some()
        })?;
        Ok(seen.unwrap())
    };
    command(
        &nodes[SPEAKER],
        Client::Status {
            room,
            mic: true,
            deaf: false,
        },
    )?;
    start(0)?;
    let a = screens(&nodes[1], 1)?[0];
    choose(1, Some(a))?;
    start(1)?;
    let b = screens(&nodes[1], 2)?
        .into_iter()
        .find(|s| *s != a)
        .unwrap();
    assert_ne!(a.user, b.user);
    command(&nodes[HELPER], Client::Join { room })?;
    state(&nodes[HELPER], room, 2, None)?;
    state(&nodes[1], room, 2, Some(a.user))?;
    choose(0, Some(b))?;
    choose(SPEAKER, Some(a))?;
    choose(OWNER, Some(b))?;
    converge(&nodes, true, 12)?;
    let both = [a, b];
    let watch = |selection| {
        traffic(
            &nodes,
            &both,
            [Some(1), Some(0), selection, Some(0), Some(1)],
            2,
        )
    };
    watch(None)?;
    let view = || nodes[HELPER].control.view();
    assert_eq!(view().contributed, 0);
    for (i, screen) in both.iter().enumerate() {
        let before = view().contributed;
        choose(HELPER, Some(*screen))?;
        state(&nodes[HELPER], room, 2, Some(screen.user))?;
        watch(Some(i))?;
        if policy == Policy::Isolated {
            assert_eq!(view().contributed, 0);
        } else {
            wait(4, || view().contributed > before)?;
            let links = view().links;
            assert!(
                links
                    .iter()
                    .any(|l| l.id == screen.user && l.video == Some(VideoEdge::FromSource))
            );
            assert!(
                !links
                    .iter()
                    .any(|l| l.id == both[1 - i].user && l.video == Some(VideoEdge::FromSource))
            );
        }
    }
    choose(HELPER, None)?;
    state(&nodes[HELPER], room, 2, None)?;
    let stopped = view().contributed;
    watch(None)?;
    assert_eq!(view().contributed, stopped);
    assert!(view().links.iter().all(|l| l.video.is_none()));
    choose(HELPER, Some(b))?;
    state(&nodes[HELPER], room, 2, Some(b.user))?;
    command(&nodes[OWNER], Client::StopScreen { screen: b })?;
    assert_eq!(state(&nodes[HELPER], room, 1, None)?, vec![a]);
    choose(HELPER, Some(b))?; // Stale card must never fall back to A.
    traffic(&nodes, &both, [None, Some(0), None, Some(0), None], 1)?;
    converge(&nodes, true, 6)?;
    command(&nodes[0], Client::StopScreen { screen: a })?;
    state(&nodes[1], room, 0, None)?;
    for node in nodes {
        node.control.shutdown();
    }
    Ok(())
}

#[test]
fn concurrent_publication_subscription_and_voice_are_independent() -> Result<()> {
    configure_relay()?;
    simultaneous(Policy::Isolated)
}

#[cfg(feature = "custom-relays")]
#[test]
#[ignore = "supply a dedicated loopback relay credential file in DTALK_TEST_LOOPBACK"]
fn viewing_forwards_only_the_selected_publisher() -> Result<()> {
    std::env::var("DTALK_TEST_LOOPBACK")?;
    configure_relay()?;
    simultaneous(Policy::Hybrid)
}
