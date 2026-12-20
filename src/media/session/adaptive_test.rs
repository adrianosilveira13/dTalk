//! Windows integration. Inject only the bandwidth estimate, leaving the
//! capture, stream replacement, Noise session and decoder running normally.
use super::*;
use anyhow::{Result, bail, ensure};
use peer_rooms::{Channel, Command, Controller, Device, Ephemeral, Invitation, Notice, Policy};
use video::Rate;

fn profile(name: &str) -> Profile {
    Profile {
        name: name.into(),
        avatar: 0,
    }
}

fn wait(mut test: impl FnMut() -> bool) -> Result<()> {
    let start = Instant::now();
    while !test() {
        ensure!(start.elapsed().as_secs() < 15, "Timed out");
        thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

fn open(device: Device) -> Result<(Session, Controller)> {
    let pair = Session::peer(device.start(Ephemeral)?, Arc::new(|| {}), Volume::default());
    wait(|| pair.1.view().ready)?;
    Ok(pair)
}

fn stats(session: &Session, matches: impl Fn(&Stats) -> bool) -> Result<Stats> {
    let start = Instant::now();
    loop {
        ensure!(
            start.elapsed().as_secs() < 20,
            "No matching video statistics"
        );
        match session.updates.recv_timeout(Duration::from_secs(6))? {
            Update::Stats(s) if matches(&s) => return Ok(s),
            Update::Notice(s) => println!("Notice {s}"),
            Update::Closed => bail!("Unexpected session closure"),
            _ => {}
        }
    }
}

fn call() -> Result<(Session, Controller, Session, Controller, Id)> {
    let channel = Channel::new("Demo", Kind::Voice, 0);
    let room = channel.id;
    let (source, a) = open(Device::create(
        "Lab".into(),
        1,
        Policy::Isolated,
        vec![channel],
        profile("A"),
    )?)?;
    a.request(Command::Invite {
        scope: room,
        single: true,
        lifetime_secs: 120,
    })?;
    let Notice::Invitation(code) = a.notices.recv_timeout(Duration::from_secs(5))? else {
        bail!("No invitation")
    };
    let (viewer, b) = open(Device::join(Invitation::parse(&code)?, profile("B"))?)?;
    source.send(Client::Join { room });
    viewer.send(Client::Join { room });
    wait(|| a.view().gauges.voice == 2 && b.view().gauges.voice == 2)?;
    Ok((source, a, viewer, b, room))
}

fn stream(session: &Session, room: Id, height: u16) -> Result<u64> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Update::Server(Server::State { rooms, .. }) =
            session.updates.recv_timeout(Duration::from_secs(4))?
            && let Some(live) = rooms
                .iter()
                .find(|r| r.id == room)
                .and_then(|r| r.broadcasts.first())
            && live.quality.height == height
        {
            return Ok(live.stream);
        }
    }
    bail!("No matching stream")
}

#[test]
#[ignore = "requires FFmpeg with the platform H.264 encoder for synthetic capture and playback"]
fn edits_reach_the_viewer_and_cannot_restart_a_stopped_capture() -> Result<()> {
    let (source, a, viewer, b, room) = call()?;
    let source_cues = source.observe_sounds();
    let viewer_cues = viewer.observe_sounds();
    source.act(Action::Go {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        grant: None,
        room,
        replace: None,
        capture: Capture {
            source: Target::Demo,
            quality: Quality {
                height: 1080,
                fps: 60,
            },
            rate: Rate::Balanced,
            cursor: false,
            audio: false,
            codec: Codec::Cpu,
        },
    });
    let first = stream(&source, room, 1080)?;
    ensure!(stream(&viewer, room, 1080)? == first);
    viewer.send(Client::Watch { enabled: true });
    stats(&viewer, |s| s.decoded_total >= 55)?;
    // Both endpoints stay muted. An audio edit must not turn on a microphone.
    source.act(Action::InputDevice("synthetic input".into()));
    source.act(Action::OutputDevice("synthetic output".into()));
    source.act(Action::Processing(audio::Processing::DIRECT));
    source.act(Action::Volume(Volume {
        preview: 1.,
        game: 0.25,
        voice: 0.5,
    }));
    source.act(Action::Preview(false));
    source.act(Action::VideoPreferences {
        stream: first,
        quality: Some(Quality {
            height: 720,
            fps: 60,
        }),
        codec: None,
        cursor: None,
    });
    source.act(Action::VideoPreferences {
        stream: first,
        quality: Some(Quality {
            height: 720,
            fps: 30,
        }),
        codec: Some(Codec::Cpu),
        cursor: Some(true),
    });
    let second = stream(&source, room, 720)?;
    ensure!(first != second);
    ensure!(stream(&viewer, room, 720)? == second);
    let received = stats(&viewer, |s| s.decoded_total >= 40)?;
    ensure!(
        source.latest.lock().is_none(),
        "The edit re-enabled the preview"
    );
    ensure!(
        b.view()
            .gauges
            .video
            .is_some_and(|v| v.height == 720 && v.target_fps == 30)
    );
    println!(
        "New stream decoded {} frames at 720p30",
        received.decoded_total
    );
    // A delayed edit from the previous stream must be ignored.
    source.act(Action::VideoPreferences {
        stream: first,
        quality: Some(Quality::default()),
        codec: None,
        cursor: None,
    });
    thread::sleep(Duration::from_millis(850));
    ensure!(b.view().gauges.video.is_some_and(|v| v.height == 720));
    source.act(Action::VideoPreferences {
        stream: second,
        quality: Some(Quality::default()),
        codec: None,
        cursor: None,
    });
    source.act(Action::StopOwnStream);
    wait(|| a.view().gauges.video.is_none() && b.view().gauges.video.is_none())?;
    thread::sleep(Duration::from_millis(850));
    for cues in [&source_cues, &viewer_cues] {
        let played: Vec<_> = cues
            .try_iter()
            .filter(|c| matches!(c, audio::Sound::StreamStarted | audio::Sound::StreamEnded))
            .collect();
        assert_eq!(
            played,
            [audio::Sound::StreamStarted, audio::Sound::StreamEnded]
        );
    }
    for c in [&a, &b] {
        let view = c.view();
        ensure!(view.gauges.video.is_none() && view.gauges.voice == 2);
        ensure!(
            view.totals.reconnects == 0 && view.totals.voice_in == 0 && view.totals.game_in == 0
        );
    }
    a.shutdown();
    b.shutdown();
    Ok(())
}

#[test]
#[ignore = "requires FFmpeg with the platform H.264 encoder for synthetic capture and playback"]
fn the_viewer_decodes_the_reduced_stream_without_leaving_voice() -> Result<()> {
    let (source, a, viewer, b, room) = call()?;
    let quality = Quality {
        height: 1080,
        fps: 30,
    };
    source.act(Action::Go {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        grant: None,
        room,
        replace: None,
        capture: Capture {
            source: Target::Demo,
            quality,
            rate: Rate::Adaptive(0),
            cursor: false,
            audio: false,
            codec: Codec::Cpu,
        },
    });
    stream(&viewer, room, 1080)?;
    viewer.send(Client::Watch { enabled: true });
    let first = stats(&source, |s| {
        s.adaptive_kbps == Some(6000) && s.frames >= 100
    })?;
    let before = stats(&viewer, |s| s.decoded_total >= 45)?;
    ensure!(b.view().gauges.video.is_some_and(|v| v.height == 1080));
    while viewer.updates.try_recv().is_ok() {}
    source.act(Action::DemoCapacity(1800));
    let reduced = stats(&source, |s| s.adaptive_kbps == Some(1300) && s.frames >= 70)?;
    let mut reset = false;
    let mut total = 0;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) && total < 50 {
        if let Update::Stats(s) = viewer.updates.recv_timeout(Duration::from_secs(3))? {
            reset |= s.decoded_total == 0;
            if reset {
                total = s.decoded_total;
            }
        }
    }
    ensure!(reset && total >= 50, "Replacement stream never decoded");
    ensure!(
        b.view()
            .gauges
            .video
            .is_some_and(|v| v.height == 720 && v.target_fps == 30)
    );
    println!(
        "1080p30 at 6000 kbps, {} encoded and {} decoded at checkpoints",
        first.frames, before.decoded_total
    );
    println!(
        "720p30 at 1300 kbps, {} encoded and {total} decoded at checkpoints",
        reduced.frames
    );
    // A simultaneous stop must prevent any pending downshift from restarting.
    source.act(Action::DemoCapacity(700));
    source.act(Action::StopOwnStream);
    wait(|| a.view().gauges.video.is_none() && b.view().gauges.video.is_none())?;
    thread::sleep(Duration::from_millis(1200));
    for control in [&a, &b] {
        let v = control.view();
        ensure!(v.gauges.video.is_none() && v.gauges.voice == 2);
        ensure!(v.totals.reconnects == 0);
        ensure!(v.totals.voice_in == 0 && v.totals.game_in == 0);
    }
    a.shutdown();
    b.shutdown();
    Ok(())
}
