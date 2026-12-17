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

#[test]
#[ignore = "requires FFmpeg with libx264 for synthetic capture and playback"]
fn the_viewer_decodes_the_reduced_stream_without_leaving_voice() -> Result<()> {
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
    let quality = Quality {
        height: 1080,
        fps: 30,
    };
    source.act(Action::Go {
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
