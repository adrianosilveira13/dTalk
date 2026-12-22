use super::*;
use tokio::io::{duplex, split};

#[test]
fn disconnects_during_reconnect_do_not_raise_a_device_warning() {
    use std::io::{Error, ErrorKind};
    for kind in [
        ErrorKind::UnexpectedEof,
        ErrorKind::ConnectionReset,
        ErrorKind::BrokenPipe,
    ] {
        let err = anyhow::Error::new(Error::from(kind)).context(Rejected);
        assert!(!Rejected::is_failure(&err));
    }
    assert!(Rejected::is_failure(
        &anyhow::anyhow!("Wrong device").context(Rejected)
    ));
    assert!(Rejected::is_failure(
        &anyhow::Error::new(Error::from(ErrorKind::InvalidData)).context(Rejected)
    ));
}

pub(super) async fn sessions() -> Result<(Session, Session)> {
    let a = SecretKey::generate();
    let b = SecretKey::generate();
    let server = SecretKey::generate().public();
    let initiator = Identity::new(a, server);
    let responder = Identity::new(b, server);
    handshake(
        &initiator,
        &responder,
        Carrier::Quic,
        Carrier::Quic,
        responder.key.public(),
    )
    .await
}

async fn handshake(
    initiator: &Identity,
    responder: &Identity,
    first: Carrier,
    second: Carrier,
    expected: PublicKey,
) -> Result<(Session, Session)> {
    let (tx, rx) = duplex(2048);
    let (mut ar, mut aw) = split(tx);
    let (mut br, mut bw) = split(rx);
    let ((peer_b, a), (peer_a, b)) = tokio::try_join!(
        initiator.authenticate(&mut ar, &mut aw, first, true, Some(expected)),
        responder.authenticate(
            &mut br,
            &mut bw,
            second,
            false,
            Some(initiator.key.public())
        )
    )?;
    assert_eq!(peer_a, initiator.key.public());
    assert_eq!(peer_b, responder.key.public());
    Ok((a, b))
}

#[tokio::test]
async fn devices_server_and_carrier_must_match_before_session_creation() -> Result<()> {
    let server = SecretKey::generate().public();
    let a = Identity::new(SecretKey::generate(), server);
    let b = Identity::new(SecretKey::generate(), server);
    let other = Identity::new((*b.key).clone(), SecretKey::generate().public());
    for (remote, carrier, expected) in [
        (&b, Carrier::Quic, a.key.public()),
        (&b, Carrier::Tcp, b.key.public()),
        (&other, Carrier::Quic, b.key.public()),
        (&a, Carrier::Quic, a.key.public()),
    ] {
        assert!(
            handshake(&a, remote, Carrier::Quic, carrier, expected)
                .await
                .is_err()
        );
    }
    let target = b.key.public();
    let (first, _) = handshake(&a, &b, Carrier::Quic, Carrier::Quic, target).await?;
    let (_, next) = handshake(&a, &b, Carrier::Quic, Carrier::Quic, target).await?;
    let stale = Datagrams::new(first.0).seal(&[1, 7])?;
    assert!(Datagrams::new(next.0).open(&stale).is_err());
    Ok(())
}

#[tokio::test]
async fn no_early_data_missing_target_or_unverified_device_proof() -> Result<()> {
    let a = Identity::new(SecretKey::generate(), SecretKey::generate().public());
    let b = Identity::new(SecretKey::generate(), a.server);
    let proof = b.sign_static(&[5; 32]);
    assert_eq!(a.check_static(None, &[5; 32], &proof)?, b.key.public());
    assert!(a.check_static(None, &[4; 32], &proof).is_err());
    assert!(a.check_static(None, &[5; 32], &proof[..95]).is_err());
    let mut bad = proof;
    bad[95] ^= 1;
    assert!(a.check_static(None, &[5; 32], &bad).is_err());
    let mut sent = Vec::new();
    assert!(
        a.authenticate(&mut &[][..], &mut sent, Carrier::Tcp, true, None)
            .await
            .is_err()
    );
    assert!(sent.is_empty());
    // A legacy greeting, a valid first-message length plus early data, and
    // a truncated first record are rejected without a responder payload.
    for size in [0u16, 33, 32] {
        let mut raw = size.to_be_bytes().to_vec();
        raw.extend_from_slice(&[7; 31]);
        assert!(
            a.authenticate(&mut &raw[..], &mut sent, Carrier::Tcp, false, None)
                .await
                .is_err()
        );
        assert!(sent.is_empty());
    }
    Ok(())
}

#[tokio::test]
async fn voice_replay_window_advances_only_on_authenticated_numbers() -> Result<()> {
    let (a, b) = sessions().await?;
    let mut a = a.multiplex(((), ()), ((), ()));
    let mut b = b.multiplex(((), ()), ((), ()));
    let packets = (0..=130)
        .map(|i| a.sound.seal(&[1, i]))
        .collect::<Result<Vec<_>>>()?;
    let mut forged = packets[0].clone();
    forged[..8].copy_from_slice(&(RANGE - 1).to_be_bytes());
    assert!(b.sound.open(&forged).is_err());
    forged[..8].copy_from_slice(&RANGE.to_be_bytes());
    assert!(b.sound.open(&forged).is_err());
    assert!(b.sound.open(&forged[1..]).is_err());
    for i in [0, 2, 1, 130, 3, 5] {
        assert_eq!(b.sound.open(&packets[i])?.unwrap(), [1, i as u8]);
        assert!(b.sound.open(&packets[i])?.is_none());
    }
    assert!(b.sound.open(&packets[2])?.is_none());
    assert!(a.sound.open(&packets[0]).is_err());
    assert!(b.sound.seal(&[0, 0]).is_err());
    assert!(b.sound.seal(&[1; MAX_AUDIO + 1]).is_err());
    Ok(())
}

#[tokio::test]
async fn ordered_streams_reject_wrong_lane_replays_and_incomplete_records() -> Result<()> {
    let (a, b) = sessions().await?;
    let (mut primary, mut media) = (Vec::new(), Vec::new());
    let mut a = a.multiplex((&mut primary, ()), (&mut media, ()));
    assert!(a.control.1.packet(&[1, 3]).await.is_err());
    assert!(a.video.1.packet(&[0, 4]).await.is_err());
    a.control.1.packet(&[0, 2, 4]).await?;
    let packet = vec![2; 120_500];
    a.video.1.packet(&packet).await?;
    let sound = a.sound.seal(&[1, 5])?;
    drop(a);
    let mut spoofed = sound.clone();
    spoofed.truncate(8);
    spoofed.extend_from_slice(&primary[2..]);
    assert!(Datagrams::new(b.0.clone()).open(&spoofed).is_err());
    assert_eq!(Datagrams::new(b.0.clone()).open(&sound)?.unwrap(), [1, 5]);
    let mut copies = [primary.as_slice(), &primary].concat();
    let (mut reader, _) = records::stream(b.0.clone(), &copies[..], (), Some(0));
    assert_eq!(reader.packet().await?, [0, 2, 4]);
    assert!(reader.packet().await.is_err());
    copies[2] ^= 1;
    for (raw, lane) in [
        (&copies[..], 0),
        (&primary, 2),
        (&media, 0),
        (&media[..media.len() - 1], 2),
        (&[255, 255], 2),
    ] {
        let (mut reader, _) = records::stream(b.0.clone(), raw, (), Some(lane));
        assert!(reader.packet().await.is_err());
    }
    let (mut reader, _) = records::stream(b.0, &media[..], (), Some(2));
    assert_eq!(reader.packet().await?, packet);
    Ok(())
}

#[tokio::test]
#[ignore = "synthetic processing baseline, use --release --ignored --nocapture"]
async fn protected_voice_and_screen_processing_time() -> Result<()> {
    use std::time::Instant;
    let start = Instant::now();
    let (a, b) = sessions().await?;
    let elapsed = start.elapsed();
    let (mut sender, mut receiver) = (Datagrams::new(a.0.clone()), Datagrams::new(b.0.clone()));
    let (tx, rx) = duplex(160_000);
    let (_, mut writer) = records::stream(a.0, (), tx, Some(2));
    let (mut reader, _) = records::stream(b.0, rx, (), Some(2));
    let frame = vec![2; 98_304];
    let mut datagrams = Vec::new();
    let mut frames = Vec::new();
    for i in 0..1_000 {
        let now = Instant::now();
        assert_eq!(receiver.open(&sender.seal(&[1; 256])?)?.unwrap(), [1; 256]);
        datagrams.push(now.elapsed());
        if i % 10 == 0 {
            let now = Instant::now();
            writer.packet(&frame).await?;
            assert_eq!(reader.packet().await?, frame);
            frames.push(now.elapsed());
        }
    }
    eprintln!("Noise XX both sides on in-memory duplex: {elapsed:?}");
    for (name, mut timings) in [("voice 256 B", datagrams), ("video 96 KiB", frames)] {
        timings.sort_unstable();
        eprintln!(
            "{name} encryption + decryption (n={}): median {:?}, p95 {:?}",
            timings.len(),
            timings[timings.len() / 2],
            timings[timings.len() * 95 / 100]
        );
    }
    Ok(())
}
