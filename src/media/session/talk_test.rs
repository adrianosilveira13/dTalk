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
    session.act(Action::JoinVoice(room));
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
fn joining_starts_voice_once_and_only_for_a_new_call() -> Result<()> {
    let _calls = audio::TEST_CALLS.read();
    let first = Channel::new("First", Kind::Voice, 0);
    let second = Channel::new("Second", Kind::Voice, 0);
    let chat = Channel::new("Chat", Kind::Text, 0);
    let (one, two, text) = (first.id, second.id, chat.id);
    let host = create(Policy::Isolated, vec![first, second, chat])?.start(Ephemeral)?;
    let guest = Device::join(invite(&host, 0, true)?, profile(1))?.start(Ephemeral)?;
    let (session, control) = Session::peer(guest, Arc::new(|| {}), Volume::default());
    session.act(Action::InputDevice("moxim-test-tone".into()));
    session.act(Action::Processing(audio::Processing::DIRECT));
    wait(10, || {
        control.view().online == 2 && host.control.view().online == 2
    })?;
    command(&host, Client::Join { room: one })?;
    session.send(Client::Join { room: text });
    session.act(Action::JoinVoice(one));
    voice(&host)?;
    session.act(Action::ToggleMic);
    silence(&host)?;
    session.send(Client::Join { room: text });
    session.send(Client::Join { room: one });
    session.act(Action::JoinVoice(one));
    silence(&host)?;
    session.send(Client::LeaveVoice);
    wait(5, || host.control.view().gauges.voice == 1)?;
    session.act(Action::JoinVoice(one));
    voice(&host)?;
    command(&host, Client::Join { room: two })?;
    session.act(Action::JoinVoice(two));
    voice(&host)?;
    session.act(Action::Deafen(true));
    silence(&host)?;
    session.send(Client::LeaveVoice);
    wait(5, || host.control.view().gauges.voice == 1)?;
    session.act(Action::JoinVoice(two));
    wait(5, || host.control.view().gauges.voice == 2)?;
    silence(&host)?;
    session.act(Action::Deafen(false));
    silence(&host)?;
    session.act(Action::ToggleMic);
    voice(&host)?;
    session.send(Client::LeaveVoice);
    wait(5, || host.control.view().gauges.voice == 1)?;
    // Unattended navigation doesn't opt into capture.
    session.send(Client::Join { room: two });
    wait(5, || host.control.view().gauges.voice == 2)?;
    silence(&host)?;
    control.shutdown();
    host.control.shutdown();
    Ok(())
}

#[cfg(debug_assertions)]
#[test]
#[ignore = "Run alone because a private mic comparison blocks all calls in this process."]
fn a_private_microphone_test_cannot_open_the_call_after_it_finishes() -> Result<()> {
    let _exclusive = audio::TEST_CALLS.write();
    let voice = Channel::new("Voice", Kind::Voice, 0);
    let room = voice.id;
    let node = create(Policy::Isolated, vec![voice])?.start(Ephemeral)?;
    let (session, control) = Session::peer(node, Arc::new(|| {}), Volume::default());
    wait(5, || control.view().ready)?;
    session.act(Action::InputDevice("moxim-test-tone".into()));
    session.act(Action::Processing(audio::Processing::DIRECT));
    let preview = audio::MicTest::synthetic(audio::Processing::DIRECT);
    session.act(Action::JoinVoice(room));
    let until = Instant::now() + Duration::from_secs(5);
    let mut warned = false;
    loop {
        match session.updates.recv_deadline(until)? {
            Update::Notice(message) if message.contains("Encerre o teste") => warned = true,
            Update::Server(Server::Pong { time: 0 }) => break,
            _ => {}
        }
    }
    ensure!(warned);
    drop(preview);
    session.act(Action::JoinVoice(room));
    thread::sleep(Duration::from_millis(200));
    ensure!(session.take_input_peak() == 0.);
    session.act(Action::ToggleMic);
    wait(4, || session.take_input_peak() > 0.)?;
    control.shutdown();
    Ok(())
}

#[test]
fn a_failed_input_returns_to_mute_until_the_user_retries() -> Result<()> {
    let _calls = audio::TEST_CALLS.read();
    let voice = Channel::new("Voice", Kind::Voice, 0);
    let room = voice.id;
    let node = create(Policy::Isolated, vec![voice])?.start(Ephemeral)?;
    let (session, control) = Session::peer(node, Arc::new(|| {}), Volume::default());
    wait(5, || control.view().ready)?;
    session.act(Action::InputDevice("nonexistent audio endpoint".into()));
    session.act(Action::JoinVoice(room));
    let until = Instant::now() + Duration::from_secs(5);
    let mut warned = false;
    let mut started = false;
    loop {
        match session.updates.recv_deadline(until)? {
            Update::Notice(message) if message.contains("Microfone silenciado") => {
                ensure!(message.contains("Ctrl+Shift+M"));
                warned = true;
            }
            Update::Server(Server::State {
                room: id, online, ..
            }) if id == room => {
                if online[0].mic {
                    started = true;
                } else if started && warned {
                    break;
                }
            }
            _ => {}
        }
    }
    session.act(Action::TestButton(false));
    session.act(Action::PushToTalk(Some(TalkKey::F6)));
    thread::sleep(Duration::from_millis(100));
    session.act(Action::TestButton(true));
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if let Update::Notice(message) = session.updates.recv_deadline(until)?
            && message.contains("Microfone silenciado")
        {
            ensure!(message.contains("F6") && !message.contains("Ctrl+Shift+M"));
            break;
        }
    }
    session.act(Action::TestButton(false));
    session.act(Action::PushToTalk(None));
    session.act(Action::InputDevice("moxim-test-tone".into()));
    session.act(Action::Processing(audio::Processing::DIRECT));
    session.act(Action::JoinVoice(room));
    thread::sleep(Duration::from_millis(160));
    ensure!(session.take_input_peak() == 0.);
    session.act(Action::ToggleMic);
    wait(4, || session.take_input_peak() > 0.)?;
    control.shutdown();
    Ok(())
}

#[test]
fn live_input_gain_and_the_local_meter_follow_the_outgoing_voice_only() -> Result<()> {
    let _calls = audio::TEST_CALLS.read();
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
    let _calls = audio::TEST_CALLS.read();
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
    let _calls = audio::TEST_CALLS.read();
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
