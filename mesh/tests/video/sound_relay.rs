//! Run the same synthetic voice and screen feed before and during downloads
//! on one isolated room, with one uploader and three concurrent listeners.
use super::*;
use peer_rooms::soundboard::{Availability, Clip, Icon, Labels, RATE, Request};

#[derive(Clone, Copy, Default, Debug)]
struct Counts {
    voice: usize,
    video: usize,
    stereo: usize,
}

fn sample_call(nodes: &[Node]) -> Result<Vec<Counts>> {
    let mut got = vec![Counts::default(); nodes.len() - 1];
    for n in nodes {
        drain(n);
    }
    let start = Instant::now();
    // 120 x 10ms mono and stereo blocks, 72 x 60fps FLV frames, 120ms tail.
    for step in 0..396 {
        if step < 360 {
            if step % 3 == 0 {
                let pcm = (0..480)
                    .flat_map(|i| {
                        ((((i + step * 160) as f32 * 0.05).sin() * 11000.) as i16).to_le_bytes()
                    })
                    .collect::<Vec<_>>();
                for packet in [
                    Audio::pcm(1, 0, pcm.into()),
                    Audio::pcm(0, STREAM, vec![1; 1920].into()),
                ] {
                    ensure!(nodes[0].tx.send(Packet::Audio(packet)).is_ok());
                }
            }
            if step % 5 == 0 {
                ensure!(
                    nodes[0]
                        .tx
                        .send(Packet::Video(sample(step % 60 == 0, STREAM)))
                        .is_ok()
                );
            }
        }
        let deadline = start + Duration::from_micros((step + 1) * 1_000_000 / 300);
        std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
        for (node, counts) in nodes[1..].iter().zip(&mut got) {
            for packet in node.rx.try_iter() {
                match packet {
                    Packet::Audio(a) if a.stream == 0 && a.data.len() == 960 => counts.voice += 1,
                    Packet::Audio(a) if a.stream == STREAM && a.data.len() == 1920 => {
                        counts.stereo += 1
                    }
                    Packet::Video(v) if v.stream == STREAM => counts.video += 1,
                    _ => {}
                }
            }
        }
    }
    Ok(got)
}

#[test]
fn concurrent_downloads_keep_voice_and_screen_on_the_same_links() -> Result<()> {
    let channel = Channel::new("Arcade", Kind::Voice, 0);
    let room = channel.id;
    let owner = create(Policy::Isolated, vec![channel])?.start(Ephemeral)?;
    let invite = invite(&owner, 0, false)?;
    let mut nodes = vec![owner];
    for i in 1..4 {
        nodes.push(Device::join(invite.clone(), profile(i))?.start(Ephemeral)?);
    }
    converge(&nodes, false, 15)?;
    for n in &nodes {
        command(n, Client::Join { room })?;
    }
    converge(&nodes, true, 10)?;
    command(
        &nodes[0],
        Client::Status {
            room,
            mic: true,
            deaf: false,
        },
    )?;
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
    for n in &nodes[1..] {
        watch(n, room, STREAM)?;
    }
    wait(6, || {
        nodes[1..]
            .iter()
            .all(|n| edges(n, VideoEdge::FromSource) == 1)
    })?;
    let clip = Clip::encode(&vec![[65, -30]; RATE * 11])?;
    let labels = Labels {
        name: "Transmissão".into(),
        category: "Jogos".into(),
        icon: Icon::Emoji(1),
    };
    let baseline = sample_call(&nodes)?;
    // Counter values include initial connection races between peers dialing
    // each other. Compare the established call with the download interval.
    let established: Vec<_> = nodes[1..].iter().map(|n| n.control.view().totals).collect();
    nodes[0]
        .control
        .soundboard(Request::Add(labels, clip.clone()))?
        .recv_timeout(Duration::from_secs(5))??;
    let id = nodes[0].control.view().soundboard.sounds[0].id;
    wait(5, || {
        nodes[1..]
            .iter()
            .all(|n| n.control.view().sound_status.get(&id) == Some(&Availability::Downloading))
    })?;
    let active = sample_call(&nodes)?;
    eprintln!("voice/video/stereo baseline {baseline:?}, downloading {active:?}");
    for (before, during) in baseline.iter().zip(&active) {
        for count in [before, during] {
            ensure!(
                count.voice >= 90 && count.stereo >= 90 && count.video >= 54,
                "Insufficient media: {count:?}"
            );
        }
        ensure!(
            during.voice + 20 >= before.voice
                && during.video + 12 >= before.video
                && during.stereo + 20 >= before.stereo
        );
    }
    wait(10, || {
        nodes[1..]
            .iter()
            .all(|n| n.control.view().sound_status.get(&id) == Some(&Availability::Local))
    })?;
    for (n, before) in nodes[1..].iter().zip(established) {
        let copy = n
            .control
            .soundboard(Request::Local(id))?
            .recv_timeout(Duration::from_secs(3))??
            .unwrap();
        assert_eq!(copy.bytes(), clip.bytes());
        let view = n.control.view();
        eprintln!(
            "voice gaps {}, video gaps {}, queue drops {}",
            view.totals.voice_gap.saturating_sub(before.voice_gap),
            view.totals.video_gaps.saturating_sub(before.video_gaps),
            view.totals
                .queue_dropped
                .saturating_sub(before.queue_dropped)
        );
        assert_eq!(view.online, 4);
        assert_eq!(view.totals.departures, before.departures);
    }
    command(&nodes[0], Client::Stop { stream: STREAM })?;
    for n in nodes {
        n.control.shutdown();
    }
    Ok(())
}
