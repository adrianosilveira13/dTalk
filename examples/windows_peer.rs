//! Opt-in WSL ↔ Windows interoperability check. Reads a synthetic video-only
//! 1080p60 FLV and launches only the matching debug build of the native client.
use anyhow::{Context, Result, bail, ensure};
use peer_rooms::{model::*, *};
use std::{
    fs::File,
    io::{BufReader, Write},
    path::Path,
    process::{Child, Command as Process, Stdio},
    thread,
    time::{Duration, Instant},
};

#[path = "support/call.rs"]
mod call;
use call::{await_ready, command, invite, person};

fn windows(code: String, app: &Path) -> Result<Child> {
    let request = serde_json::json!({
        "action":{"Join":{"code":code}},
        "profile":person("Windows",2),
        "choices":Choices::default(),
        "local":LocalAddress::default(),
    });
    let mut child = Process::new(app)
        .args(["--qa", "--p2p", "--test=p2p-cross"])
        .stdin(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .context("No private pipe")?
        .write_all(&serde_json::to_vec(&request)?)?;
    Ok(child)
}

fn trial(source: &Node, host: Node, child: &mut Child, room: Id, frames: &[Video]) -> Result<()> {
    await_ready(&[source, &host], 3, true)?;
    println!("Both WSL nodes confirmed direct paths to the Windows receiver");
    command(
        source,
        Client::Start {
            room,
            replace: None,
            quality: Quality::default(),
            demo: true,
            audio: false,
            stream: 17,
        },
    )?;
    thread::sleep(Duration::from_millis(500));
    let start = Instant::now();
    let mut owner = Some(host);
    let mut before = 0;
    for i in 0..1800 {
        if let Some(o) = &owner {
            for _ in o.rx.try_iter() {}
        }
        if i % 300 == 0 {
            let s = source.control.view();
            println!(
                "sent={i} direct={} voice={} video_bytes={} dropped={}",
                s.gauges.direct,
                s.gauges.voice,
                s.totals.video_source_bytes,
                s.totals.video_dropped
            );
        }
        if i % 12 == 0 {
            ensure!(child.try_wait()?.is_none(), "Native receiver exited");
            ensure!(
                source.control.view().gauges.relay == 0,
                "Relay detected, stopping media"
            );
        }
        command(source, Packet::Video(frames[i % frames.len()].clone()))?;
        for event in source.rx.try_iter() {
            let Packet::Control(Server::History { messages, .. }) = event else {
                continue;
            };
            for message in messages {
                let fields = message.text.split_whitespace().collect::<Vec<_>>();
                if let ["trial-decoded", size, count, fps] = &fields[..] {
                    let n = size.parse::<u32>()?;
                    let count = count.parse::<u64>()?;
                    let fps = fps.parse::<f32>()?;
                    ensure!(fps.is_finite() && fps >= 45., "Low decode rate");
                    if n == 3 && owner.is_some() {
                        println!("Windows with owner: decoded={count}, fps={fps}");
                        before = count;
                        drop(owner.take());
                    } else if n == 2 && before > 0 && count >= before + 360 {
                        ensure!(
                            source.control.view().gauges.voice == 2,
                            "Unexpected membership"
                        );
                        println!("Windows after owner left: decoded={count}, fps={fps}");
                        return Ok(());
                    }
                }
            }
        }
        let next = start + Duration::from_secs_f64((i + 1) as f64 / 60.);
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    bail!("Missing decoder progress report")
}

fn main() -> Result<()> {
    let path = std::env::args()
        .nth(1)
        .context("Pass a generated 1080p60 source.flv")?;
    let app =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("target/x86_64-pc-windows-gnu/debug/moxim.exe");
    ensure!(app.is_file(), "Build the Windows debug app first");
    let mut input = flv::Reader::open(BufReader::new(File::open(path)?), 17)?;
    let frames: Vec<_> = (0..180)
        .map(|_| input.read_frame())
        .collect::<Result<_>>()?;
    ensure!(frames[0].key, "Missing initial keyframe");
    let channel = Channel::new("Gameplay", Kind::Voice, 0);
    let room = channel.id;
    let host = Device::create(
        "Trial".into(),
        1,
        Policy::Hybrid,
        vec![channel],
        person("Owner", 0),
    )?
    .start(Ephemeral)?;
    await_ready(&[&host], 1, false)?;
    let token = Invitation::parse(&invite(&host, room)?)?;
    let source = Device::join(token, person("WSL", 1))?.start(Ephemeral)?;
    await_ready(&[&host, &source], 2, false)?;
    command(&source, Client::Join { room })?;
    command(&host, Client::Join { room })?;
    let mut child = windows(invite(&host, room)?, &app)?;
    let result = trial(&source, host, &mut child, room, &frames);
    let _ = command(
        &source,
        Client::Say {
            text: "trial-finish".into(),
        },
    );
    // The debug client also closes itself after a fixed timeout on failure.
    let done = child.wait()?;
    source.control.shutdown();
    result?;
    ensure!(done.success(), "Native receiver failed");
    Ok(())
}
