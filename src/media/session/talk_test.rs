//! End-to-end voice gating, including queued audio, the actual media tick,
//! Opus and the receiving peer. No UI refresh or physical microphone.
use super::*;
use crate::media::call_test_utils::{command, create, invite, profile, wait};
use anyhow::{Result, ensure};
use peer_rooms::{Channel, Device, Ephemeral, Node, Policy};

fn call(mock: bool) -> Result<(Session, Node)> {
    let channel = Channel::new("Voice", Kind::Voice, 0);
    let room = channel.id;
    let host = create(Policy::Isolated, vec![channel])?.start(Ephemeral)?;
    let other = Device::join(invite(&host, room, true)?, profile(1))?.start(Ephemeral)?;
    let (session, control) = Session::peer(host, Arc::new(|| {}), Volume::default());
    wait(10, || {
        control.view().online == 2 && other.control.view().online == 2
    })?;
    // Capture must never be opened before choosing the synthetic input.
    session.act(Action::InputDevice("moxim-test-tone".into()));
    session.act(Action::Processing(audio::Processing::DIRECT));
    if mock {
        session.act(Action::TestButton(true));
    }
    session.act(Action::PushToTalk(Some(TalkKey::F6)));
    session.send(Client::Join { room });
    command(&other, Client::Join { room })?;
    wait(10, || {
        control.view().gauges.voice == 2 && other.control.view().gauges.voice == 2
    })?;
    Ok((session, other))
}

fn nonzero_frames(node: &Node) -> usize {
    node.rx
        .try_iter()
        .filter(
            |p| matches!(p, Packet::Audio(a) if a.stream == 0 && a.data.iter().any(|&s| s != 0)),
        )
        .count()
}

fn silence(node: &Node) -> Result<()> {
    // Give the receiver time to consume any frames already in flight.
    thread::sleep(Duration::from_millis(110));
    nonzero_frames(node);
    thread::sleep(Duration::from_millis(180));
    ensure!(
        nonzero_frames(node) == 0,
        "Received a voice frame after mute"
    );
    let view = node.control.view();
    ensure!(view.gauges.voice == 2 && view.totals.reconnects == 0);
    Ok(())
}

fn voice(node: &Node) -> Result<()> {
    let mut count = 0;
    wait(4, || {
        count += nonzero_frames(node);
        count >= 12
    })?;
    eprintln!("Decoded {count} voice frames");
    Ok(())
}

#[test]
fn live_input_gain_and_the_local_meter_follow_the_outgoing_voice_only() -> Result<()> {
    let (session, peer) = call(true)?;
    session.act(Action::TestButton(false));
    thread::sleep(Duration::from_millis(60));
    session.act(Action::TestButton(true));
    voice(&peer)?;
    for (input, output) in [(0., 2.), (1., 0.), (2., 0.5), (0., 1.)] {
        session.act(Action::Volume(Volume::default().with_output(output)));
        session.act(Action::InputVolume(input));
        thread::sleep(Duration::from_millis(150));
        nonzero_frames(&peer);
        session.take_input_peak();
        if input == 0. {
            silence(&peer)?;
        } else {
            voice(&peer)?;
        }
        let level = session.take_input_peak();
        ensure!(
            (level - 0.2 * input).abs() < 0.001,
            "input={input} peak={level}"
        );
        ensure!(session.take_input_peak() <= 0.2 * input);
    }
    session.act(Action::TestButton(false));
    peer.control.shutdown();
    Ok(())
}

#[test]
fn key_release_pause_deafen_and_rebinding_stop_the_remote_voice() -> Result<()> {
    let (session, peer) = call(true)?;
    let press = || {
        session.act(Action::TestButton(false));
        thread::sleep(Duration::from_millis(60));
        session.act(Action::TestButton(true));
        voice(&peer)
    };
    silence(&peer)?;
    press()?;
    session.act(Action::TestButton(false));
    silence(&peer)?;
    press()?;
    session.act(Action::ToggleMic);
    silence(&peer)?;
    session.act(Action::ToggleMic);
    silence(&peer)?;
    press()?;
    session.act(Action::Deafen(true));
    session.act(Action::Deafen(false));
    silence(&peer)?;
    press()?;
    session.act(Action::PushToTalk(Some(TalkKey::F7)));
    silence(&peer)?;
    press()?;
    session.act(Action::PushToTalk(None));
    silence(&peer)?;
    peer.control.shutdown();
    Ok(())
}

#[test]
#[ignore = "Interactive isolated desktop. Hold F6 at the prompt, then release it."]
fn game_in_foreground() -> Result<()> {
    let (_session, peer) = call(false)?;
    silence(&peer)?;
    eprintln!("Press F6");
    voice(&peer)?;
    eprintln!("Release F6");
    thread::sleep(Duration::from_millis(400));
    silence(&peer)?;
    peer.control.shutdown();
    Ok(())
}
