use super::*;
use crate::{Channel, Policy};
use room_model::Profile;

fn call() -> Result<(App, Node)> {
    let device = Device::create(
        "Ensaio".into(),
        0,
        Policy::Hybrid,
        vec![Channel::new("Conversa", Kind::Voice, 0)],
        Profile {
            name: "Voz".into(),
            avatar: 0,
        },
    )?;
    Ok(App::channels(device.summary().clone(), device.public_key()))
}

fn tone(n: u64, game: bool, encoder: &mut Codec) -> Result<Vec<u8>> {
    let mut pcm = Vec::with_capacity(1920);
    for t in 0..480 {
        let theta = (n * 480 + t) as f32 * 0.057;
        pcm.extend(((theta.sin() * 13000.) as i16).to_le_bytes());
        if game {
            pcm.extend(((theta.cos() * 12000.) as i16).to_le_bytes());
        }
    }
    let mut raw = vec![0; 29];
    encoder.encode(
        Audio::pcm(3, if game { 7 } else { 0 }, pcm.into()),
        &mut raw,
    )?;
    Ok(raw)
}

fn stamp(seq: u64, at: Instant, game: bool) -> Arrival {
    Arrival {
        seq,
        at,
        room: 8,
        stream: if game { 7 } else { 0 },
        sent: seq * 10,
    }
}

#[test]
fn exchanged_datagrams_produce_identical_decoded_voice_and_stereo() -> Result<()> {
    let (app, node) = call()?;
    for game in [false, true] {
        let mut source = Codec::default();
        let mut expected = Codec::default();
        let mut rx = Track::default();
        let mut meter = Meter::default();
        let mut arrivals = vec![];
        let mut original = vec![];
        let start = Instant::now();
        for n in 1..=1000 {
            let packet = tone(n, game, &mut source)?;
            // The first exchange opens the wider wait. The next packet
            // trails its successor by 18 ms, beyond the initial hold.
            let extra = match n % 40 {
                9 => 16,
                29 => 28,
                _ => 0,
            };
            let header = stamp(n, start + Duration::from_millis(n * 10 + extra), game);
            original.push(expected.decode(3, header.stream, &packet[29..])?.data);
            arrivals.push((header, packet));
        }
        arrivals.sort_unstable_by_key(|(h, _)| h.at);
        let mut count = 0;
        for (h, packet) in arrivals {
            if let Some(deadline) = rx.queue.deadline() {
                assert!(h.at < deadline);
            }
            assert!(rx.queue.push(h, packet));
            rx.play(h.at, true, 3, &mut meter, &app);
            while let Ok(Packet::Audio(a)) = node.rx.try_recv() {
                assert_eq!(a.data, original[count], "changed block {count}");
                count += 1;
            }
        }
        assert_eq!(count, 1000);
        let t = meter.totals;
        assert_eq!(t.voice_gap + t.voice_concealed + t.queue_dropped, 0);
        assert_eq!(t.voice_reordered, if game { 0 } else { 50 });
        assert_eq!(
            (t.voice_in, t.game_in),
            if game { (0, 1000) } else { (1000, 0) }
        );
    }
    Ok(())
}

#[test]
fn actual_loss_triggers_at_most_two_concealed_blocks() -> Result<()> {
    let (app, node) = call()?;
    let mut rx = Track::default();
    let mut meter = Meter::default();
    let mut source = Codec::default();
    let start = Instant::now();
    for n in 1..=8 {
        let data = tone(n, false, &mut source)?;
        if !matches!(n, 1 | 3 | 8) {
            continue;
        }
        let at = start + Duration::from_millis(n * 10);
        assert!(rx.queue.push(stamp(n, at, false), data));
        let due = rx.play(at, true, 3, &mut meter, &app);
        if n == 3 {
            assert!(due.is_some());
            assert_eq!(meter.totals.voice_concealed, 0);
            assert!(rx.play(due.unwrap(), true, 3, &mut meter, &app).is_none());
        } else {
            assert!(due.is_none());
        }
    }
    let t = meter.totals;
    assert_eq!((t.voice_in, t.voice_concealed, t.voice_gap), (3, 3, 5));
    let mut count = 0;
    while let Ok(Packet::Audio(packet)) = node.rx.try_recv() {
        assert_eq!(packet.data.len(), 960);
        count += 1;
    }
    assert_eq!(count, 6);
    Ok(())
}
