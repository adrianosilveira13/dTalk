//! Two isolated dTalk identities and the real media workers. Observe the cues
//! after preference checks without touching a user's speakers or microphone.
use super::*;
use crate::media::call_test_utils::{create, invite, profile, wait};
use anyhow::Result;
use audio::Sound::{self, *};
use peer_rooms::{Channel, Device, Ephemeral, Policy, short_id};

impl Session {
    pub(super) fn observe_sounds(&self) -> Receiver<Sound> {
        let (tx, rx) = unbounded();
        self.act(Action::TestSounds(tx));
        self.act(Action::Sounds(audio::SoundSettings::default()));
        rx
    }
}

fn expect(rx: &Receiver<Sound>, cue: Sound) {
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(cue));
}

fn roster(session: &Session, own_room: Id, count: usize, deaf: bool) -> Result<()> {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if let Update::Server(Server::State { room, rooms, .. }) =
            session.updates.recv_deadline(until)?
            && room == own_room
            && rooms[0].members.len() == count
            && rooms[0].members.iter().any(|m| m.deaf) == deaf
        {
            return Ok(());
        }
    }
}

#[test]
fn two_sessions_distinguish_joiner_listener_mic_and_message_recipient() -> Result<()> {
    let _calls = audio::TEST_CALLS.read();
    let voice = Channel::new("Voice", Kind::Voice, 0);
    let room = voice.id;
    let host = create(Policy::Isolated, vec![voice])?.start(Ephemeral)?;
    let ticket = invite(&host, room, true)?;
    let guest = Device::join(ticket, profile(1))?;
    let peer = short_id(guest.summary().server, guest.public_key());
    let (a, ca) = Session::peer(host, Arc::new(|| {}), Volume::default());
    let (b, cb) = Session::peer(guest.start(Ephemeral)?, Arc::new(|| {}), Volume::default());
    let x = a.observe_sounds();
    let y = b.observe_sounds();
    for client in [&a, &b] {
        client.act(Action::OutputDevice("no physical output".into()));
        client.act(Action::InputDevice("moxim-test-tone".into()));
        client.act(Action::Processing(audio::Processing::DIRECT));
    }
    wait(10, || ca.view().online == 2 && cb.view().online == 2)?;
    let message = || {
        a.send(Client::Direct {
            peer,
            action: DirectAction::Say {
                text: "Test".into(),
            },
        })
    };
    message();
    expect(&y, Message);
    a.send(Client::Direct {
        peer,
        action: DirectAction::Say {
            text: "@silent Keep this quiet".into(),
        },
    });
    loop {
        if let Update::Server(Server::Direct {
            update: DirectUpdate::Message(m),
            ..
        }) = b.updates.recv_timeout(Duration::from_secs(5))?
            && m.text.ends_with("Keep this quiet")
        {
            break;
        }
    }
    assert!(y.try_recv().is_err());
    a.act(Action::JoinVoice(room));
    expect(&x, Join);
    roster(&b, 0, 1, false)?;
    b.act(Action::JoinVoice(room));
    expect(&y, Join);
    expect(&x, PeerJoined);
    // Re-focusing the call, normal chat and typing are all silent.
    a.act(Action::JoinVoice(room));
    a.send(Client::Say {
        text: "Channel".into(),
    });
    a.send(Client::Direct {
        peer,
        action: DirectAction::Typing,
    });
    message();
    expect(&y, Message);
    // Both participants started live. Their first click mutes, and the
    // status acknowledgement for the initial capture never plays MicOn.
    for (session, cues) in [(&a, &x), (&b, &y)] {
        session.act(Action::ToggleMic);
        expect(cues, MicOff);
        session.act(Action::ToggleMic);
        expect(cues, MicOn);
    }
    b.send(Client::LeaveVoice);
    expect(&x, PeerLeft);
    b.updates.try_iter().for_each(drop);
    a.send(Client::LeaveVoice);
    roster(&b, 0, 0, false)?;
    a.updates.try_iter().for_each(drop);
    b.act(Action::JoinVoice(room));
    expect(&y, Join);
    roster(&a, 0, 1, false)?;
    a.act(Action::JoinVoice(room));
    expect(&x, Join);
    expect(&y, PeerJoined);
    a.act(Action::Deafen(true));
    roster(&a, room, 2, true)?;
    b.send(Client::LeaveVoice);
    roster(&a, room, 1, true)?;
    a.act(Action::Deafen(false));
    roster(&a, room, 1, false)?;
    let mut prefs = audio::SoundSettings::default();
    prefs.set_enabled(PeerJoined, false);
    a.act(Action::Sounds(prefs));
    // The ordered action and state queues are both drained before rejoining.
    a.act(Action::LocalSound(MicOff));
    expect(&x, MicOff);
    b.act(Action::JoinVoice(room));
    expect(&y, Join);
    roster(&a, room, 2, false)?;
    b.send(Client::LeaveVoice);
    expect(&x, PeerLeft);
    assert!(x.is_empty() && y.is_empty());
    ca.shutdown();
    cb.shutdown();
    Ok(())
}
