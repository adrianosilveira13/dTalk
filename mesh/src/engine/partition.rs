//! Inject a link outage between two running clients. Both keep their own
//! timers, signed histories, real Noise sockets and independently held keys.
use super::*;
use crate::{Channel, Ephemeral, Invitation, Policy};
use room_model::{Audio, Profile, Quality};

pub(super) fn drive(
    pair: &mut [Engine<'_>; 2],
    disconnected: bool,
    until: impl Fn(&[Engine<'_>; 2]) -> bool,
) -> Result<()> {
    let start = Instant::now();
    let mut tick = start;
    while !until(pair) {
        ensure!(start.elapsed() < Duration::from_secs(12), "No convergence");
        let maintain = tick.elapsed() >= Duration::from_millis(100);
        if maintain {
            tick = Instant::now();
        }
        for peer in pair.iter_mut() {
            while let Ok(event) = peer.network.rx.try_recv() {
                match event {
                    Event::Opened(pipe) if disconnected => {
                        if pipe.outgoing {
                            peer.event(Event::DialFailed(pipe.peer))?;
                        }
                    }
                    other => peer.event(other)?,
                }
            }
            if maintain {
                peer.maintain();
            }
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    Ok(())
}

pub(super) fn exchange(pair: &mut [Engine<'_>; 2], receivers: &[Node; 2]) -> Result<()> {
    let before = pair.each_ref().map(|p| p.meter.totals.voice_in);
    let tone: Vec<u8> = (0..480)
        .flat_map(|i| (((i as f32 * 0.05).sin() * 12000.) as i16).to_le_bytes())
        .collect();
    for peer in pair.iter_mut() {
        peer.client(Packet::Audio(Audio::pcm(0, 0, tone.clone().into())))?;
    }
    drive(pair, false, |p| {
        (0..2).all(|i| p[i].meter.totals.voice_in > before[i])
    })?;
    for (i, node) in receivers.iter().enumerate() {
        let audio = node
            .rx
            .try_iter()
            .find_map(|event| match event {
                Packet::Audio(block) => Some(block),
                _ => None,
            })
            .context("No audio after Opus decode")?;
        assert_eq!(audio.user, pair[1 - i].me());
        assert_eq!(audio.data.len(), 960);
        assert!(
            audio
                .data
                .as_chunks::<2>()
                .0
                .iter()
                .any(|v| i16::from_le_bytes(*v).unsigned_abs() > 1000)
        );
    }
    Ok(())
}

fn guests(check: impl FnOnce([Engine<'_>; 2], [Node; 2], Id) -> Result<()>) -> Result<()> {
    with_owner(|pair, nodes, room, _| check(pair, nodes, room))
}

pub(super) fn with_owner(
    check: impl FnOnce([Engine<'_>; 2], [Node; 2], Id, SecretKey) -> Result<()>,
) -> Result<()> {
    let channel = Channel::new("Arcade", Kind::Voice, 1);
    let room = channel.id;
    let profile = |name: &str| Profile {
        name: name.into(),
        avatar: 1,
    };
    let owner = Device::create(
        "Session".into(),
        1,
        Policy::Isolated,
        vec![channel],
        profile("Owner"),
    )?;
    let signing = owner.key.clone();
    let owner = owner.start(Ephemeral)?;
    let start = Instant::now();
    while !owner.control.view().ready {
        ensure!(start.elapsed() < Duration::from_secs(12), "Owner not ready");
        std::thread::sleep(Duration::from_millis(10));
    }
    owner.control.request(Command::Invite {
        scope: 0,
        single: false,
        lifetime_secs: 600,
    })?;
    let Notice::Invitation(code) = owner.control.notices.recv_timeout(Duration::from_secs(4))?
    else {
        bail!("Invitation failed")
    };
    let guest = |name: &str| -> Result<_> {
        let d = Device::join(Invitation::parse(&code)?, profile(name))?;
        let (app, node) = App::channels(d.summary().clone(), d.public_key());
        let online = bootstrap::connect(d, &app, &mut Ephemeral)?;
        Ok((online, app, node))
    };
    let (one, a, n1) = guest("A")?;
    let (two, b, n2) = guest("B")?;
    let (mut va, mut vb) = (Ephemeral, Ephemeral);
    let nodes = [n1, n2];
    let mut pair = [
        Engine::attach(one, &a, &mut va)?,
        Engine::attach(two, &b, &mut vb)?,
    ];
    owner.tx.send(Client::Join { room }.into()).unwrap();
    for peer in &mut pair {
        peer.client(Client::Join { room }.into())?;
        peer.client(
            Client::Status {
                room,
                mic: true,
                deaf: false,
            }
            .into(),
        )?;
    }
    drive(&mut pair, false, |p| {
        p.iter().all(|e| e.meter.gauges.voice == 3)
    })?;
    owner.control.shutdown();
    drive(&mut pair, false, |p| {
        p.iter()
            .all(|e| e.peers.len() == 1 && e.meter.gauges.voice == 2)
    })?;
    check(pair, nodes, room, signing)
}

#[test]
fn two_guests_recover_from_partition_without_owner_or_rejoin() -> Result<()> {
    guests(partition)
}

fn partition(mut pair: [Engine<'_>; 2], nodes: [Node; 2], room: Id) -> Result<()> {
    exchange(&mut pair, &nodes)?;

    let key = pair[1].key.public();
    pair[0].gone(key);
    let cut = Instant::now();
    drive(&mut pair, true, |p| {
        cut.elapsed() >= Duration::from_millis(1200) && p.iter().all(|e| e.peers.is_empty())
    })?;
    for (i, peer) in pair.iter_mut().enumerate() {
        assert_eq!(peer.coordinator, peer.me());
        assert_eq!(peer.meter.gauges.voice, 1);
        peer.client(
            Client::Start {
                room,
                replace: None,
                quality: Quality::default(),
                audio: false,
                demo: true,
                stream: 100 + i as u64,
            }
            .into(),
        )?;
        assert_eq!(peer.default_screen(None).unwrap().user, peer.me());
        // More than one page in each direction.
        for j in 0..5 {
            peer.client(
                Client::Say {
                    text: format!("guest {i} post {j}"),
                }
                .into(),
            )?;
        }
        assert_eq!(peer.m.feeds[&room].messages().len(), 5);
    }
    let leader = pair[0].me().min(pair[1].me());
    drive(&mut pair, false, |p| {
        p.iter().all(|e| {
            e.meter.gauges.voice == 2
                && e.coordinator == leader
                && e.screens(room).count() == 2
                && e.presence.live.is_some()
                && e.selected().is_none()
                && e.m.feeds[&room].messages().len() == 10
        })
    })?;
    let histories = pair.each_ref().map(|e| {
        assert!(!e.info.owner);
        assert!(e.meter.totals.reconnects > 0);
        e.m.feeds[&room]
            .messages()
            .into_iter()
            .map(|m| (m.id, m.author, m.text))
            .collect::<Vec<_>>()
    });
    assert_eq!(histories[0], histories[1]);
    for node in &nodes {
        let stopped: Vec<_> = node
            .rx
            .try_iter()
            .filter_map(|event| match event {
                Packet::Control(Server::OffAir { stream, .. }) => Some(stream),
                _ => None,
            })
            .collect();
        assert!(stopped.is_empty());
    }
    exchange(&mut pair, &nodes)
}

#[test]
fn signed_video_waits_for_the_correct_plan_and_stops_on_opt_out() -> Result<()> {
    use crate::{identity::encode, video::Source, wire::Assignment};
    use room_model::Video;

    fn sample(key: bool) -> Video {
        let tag = |kind, avc| {
            [
                9, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, kind, avc, 0, 0, 0, 0, 0, 0, 16,
            ]
        };
        let mut init = vec![];
        if key {
            init.extend_from_slice(b"FLV\x01\x01\0\0\0\x09\0\0\0\0");
            init.extend_from_slice(&tag(0x17, 0));
        }
        Video {
            stream: 31,
            key,
            init: init.into(),
            frame: tag(if key { 0x17 } else { 0x27 }, 1).into(),
        }
    }

    guests(|mut pair, nodes, room| {
        pair[0].client(
            Client::Start {
                room,
                replace: None,
                quality: Quality::default(),
                audio: false,
                demo: true,
                stream: 31,
            }
            .into(),
        )?;
        drive(&mut pair, false, |p| p[1].screens(room).next().is_some())?;
        pair[1].client(Client::Watch { enabled: true }.into())?;
        let [tx, rx] = &mut pair;
        let origin = tx.key.public();
        let server = tx.info.server;
        let plan = |c: &Source| Assignment {
            room,
            stream: 31,
            epoch: c.epoch,
            first_seq: c.next_seq(),
            via: origin,
            forward: vec![],
            secret: Some(encode(c.secret)),
        };
        let count = || {
            nodes[1]
                .rx
                .try_iter()
                .filter(|p| matches!(p, Packet::Video(_)))
                .count()
        };
        let mut sender = Source::new();
        rx.assignment(origin, plan(&sender))?;
        rx.render(origin, &sender.seal(server, &tx.key, room, &sample(true))?)?;
        assert_eq!(count(), 1);

        let mut next = sender.rotate();
        let change = plan(&next);
        let one = next.seal(server, &tx.key, room, &sample(false))?;
        let two = next.seal(server, &tx.key, room, &sample(false))?;
        let mut modified = one.to_vec();
        modified[37] ^= 1;
        assert!(rx.render(origin, &modified).is_err());
        rx.render(origin, &two)?;
        rx.render(origin, &one)?;
        rx.render(origin, &one)?;
        assert_eq!(count(), 0);
        rx.assignment(origin, change)?;
        assert_eq!(count(), 2);
        assert_eq!(rx.meter.totals.video_dropped, 0);

        let mut third = next.rotate();
        let plan = plan(&third);
        rx.render(origin, &third.seal(server, &tx.key, room, &sample(true))?)?;
        rx.client(Client::Watch { enabled: false }.into())?;
        rx.assignment(origin, plan)?;
        assert_eq!(count(), 0);
        assert_eq!(rx.meter.totals.video_received, 3);
        Ok(())
    })
}

#[test]
fn display_lists_cannot_be_injected_by_another_guest_or_enabled_by_pong() -> Result<()> {
    guests(|mut pair, _, _| {
        let other = pair[1].m.me.device;
        let first = &mut pair[0];
        let before = first.roster();
        assert!(
            first
                .receive(
                    other,
                    Op::Roster {
                        members: Vec::new()
                    }
                )
                .is_err()
        );
        first.peers.get_mut(&other).unwrap().roster = None;
        first.receive(
            other,
            Op::Pong {
                nonce: crate::wire::ROSTER_OFFER,
                clock: now(),
            },
        )?;
        assert!(first.peers[&other].roster.is_none());
        assert!(first.receive(other, Op::Away { away: true }).is_err());
        assert_eq!(first.roster(), before);
        first.receive(
            other,
            Op::Ping {
                nonce: crate::wire::ROSTER_OFFER,
            },
        )?;
        first.receive(other, Op::Away { away: true })?;
        assert!(
            first
                .roster()
                .iter()
                .any(|m| m.id == first.peer_id(other) && m.status == crate::Availability::Away)
        );
        Ok(())
    })
}

#[test]
fn photo_signatures_tampering_and_stale_replies_on_authenticated_links() -> Result<()> {
    use crate::{Photo, identity::encode, photo::Record};
    guests(|mut pair, nodes, _| {
        let [tx, rx] = &mut pair;
        let from = tx.key.public();
        let server = tx.info.server;
        let mut data = vec![];
        let mut encoder = png::Encoder::new(&mut data, 128, 128);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&[161; 65536])?;
        let image = Photo::from_png(data)?;
        let post = Record::create(server, &tx.key, 1, Some(&image))?.signed;
        for forged in [
            Record::create(server, &rx.key, 2, Some(&image))?.signed,
            Record::create(SecretKey::generate().public(), &tx.key, 2, Some(&image))?.signed,
            Record::create(server, &tx.key, 0, None)?.signed,
            {
                let mut broken = post.clone();
                broken.sig = encode([0; 64]);
                broken
            },
        ] {
            assert!(rx.receive_photo_update(from, forged).is_err());
        }
        assert!(!rx.m.photos.contains_key(&from));
        rx.receive_photo_update(from, post.clone())?;
        rx.receive_photo(from, 1, &encode(image.png()))?;
        assert!(rx.member_photo(from).is_none(), "unsolicited data");
        rx.poll_photos();
        let mut broken = image.png().to_vec();
        broken[50] ^= 1;
        assert!(rx.receive_photo(from, 1, &encode(broken)).is_err());
        assert!(rx.member_photo(from).is_none());
        rx.receive_photo(from, 1, &encode(image.png()))?;
        assert_eq!(rx.member_photo(from).as_ref(), Some(&image));
        assert!(
            rx.receive_photo_update(from, Record::create(server, &tx.key, 1, None)?.signed)
                .is_err()
        );
        let removal = Record::create(server, &tx.key, 2, None)?.signed;
        rx.download_photos(false);
        rx.receive_photo_update(from, removal)?;
        rx.download_photos(true);
        rx.receive_photo_update(from, post.clone())?;
        rx.receive_photo(from, 1, &encode(image.png()))?;
        assert_eq!(rx.m.photos[&from].version, 2);
        assert!(rx.member_photo(from).is_none());
        let fresh = Record::create(server, &tx.key, 3, Some(&image))?.signed;
        rx.peers.get_mut(&from).unwrap().photo = Default::default();
        rx.receive(
            from,
            Op::Pong {
                nonce: crate::wire::PHOTO_OFFER,
                clock: now(),
            },
        )?;
        assert!(rx.receive_photo_update(from, fresh.clone()).is_err());
        assert!(rx.serve_photo(from, 1).is_err());
        rx.negotiate_photos(from);
        rx.receive_photo_update(from, fresh)?;
        rx.poll_photos();
        rx.receive_photo_update(from, Record::create(server, &tx.key, 4, None)?.signed)?;
        rx.receive_photo(from, 3, &encode(image.png()))?;
        assert!(
            rx.member_photo(from).is_none(),
            "late response after removal"
        );
        exchange(&mut pair, &nodes)
    })
}

#[test]
fn crossing_hellos_and_late_dials_keep_one_ready_private_chat() -> Result<()> {
    // Hold the two real sockets at the application handshake. Driving the
    // engines in a chosen order makes the race independent of OS scheduling.
    fn next_pipe(e: &mut Engine<'_>, key: PublicKey, outgoing: bool) -> Result<Pipe> {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            match e.network.rx.recv_deadline(until)? {
                Event::Opened(p) if p.peer == key && p.outgoing == outgoing => return Ok(p),
                other => e.event(other)?,
            }
        }
    }
    fn dial(a: &mut Engine<'_>, b: &mut Engine<'_>) -> Result<(Pipe, Pipe)> {
        let key = b.key.public();
        a.network
            .dial(key, a.m.contacts.items[&key].route.clone())?;
        Ok((
            next_pipe(a, key, true)?,
            next_pipe(b, a.key.public(), false)?,
        ))
    }
    guests(|mut pair, mut nodes, _| {
        if pair[0].key.public() > pair[1].key.public() {
            pair.swap(0, 1);
            nodes.swap(0, 1);
        }
        let [small, large] = &mut pair;
        let x = small.key.public();
        let y = large.key.public();
        let (out_x, in_y) = dial(small, large)?;
        let (out_y, in_x) = dial(large, small)?;
        small.gone(y);
        large.gone(x);
        let chosen = out_x.id;
        let competing = in_x.id;
        small.open(out_x);
        small.open(in_x);
        large.open(out_y);
        // Deliver the nonpreferred Hello first, holding back the peer's
        // Welcome on the winning connection until it has been processed.
        let until = Instant::now() + Duration::from_secs(5);
        while small.pending.contains_key(&competing) {
            small.event(small.network.rx.recv_deadline(until)?)?;
        }
        assert!(!small.peers.contains_key(&y));
        assert!(small.pending.contains_key(&chosen));
        large.open(in_y);
        drive(&mut pair, false, |both| {
            both.iter().all(|e| {
                e.peers.values().any(|p| {
                    p.presence.is_some() && p.attachments.offered && p.groups && p.feedback
                })
            })
        })?;
        assert_eq!(pair[0].peers[&y].pipe.id, chosen);
        let id = pair[0].peer_id(y);
        pair[0].whisper(
            id,
            room_model::DirectAction::Say {
                text: "one chat".into(),
            },
        )?;
        drive(&mut pair, false, |both| {
            !both[1].peers[&x].thread.is_empty()
        })?;
        let [small, large] = &mut pair;
        let (late, other) = dial(small, large)?;
        let late_id = late.id;
        large.open(other);
        small.open(late);
        assert!(!small.pending.contains_key(&late_id));
        exchange(&mut pair, &nodes)?;
        assert_eq!(pair[0].peers[&y].pipe.id, chosen);
        for e in &pair {
            let p = e.peers.values().next().unwrap();
            assert!(p.attachments.offered);
            assert_eq!(p.thread.len(), 1);
            assert_eq!(p.thread[0].text, "one chat");
        }
        Ok(())
    })
}
