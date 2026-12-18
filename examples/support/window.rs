//! Timing for a synthetic test source on one PC. Measure from the encoded
//! frame to the decoder, plus draw-to-decode time when using a real window.
use super::call::{await_ready, command, invite, person};
use super::check::latency;
use anyhow::{Context, Result, bail, ensure};
use moxim::{
    core::random_id,
    media::{sources::Target, video::*},
};
use peer_rooms::{model::*, *};
use std::{
    collections::VecDeque,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

pub struct Trial {
    owner: Option<Node>,
    source: Node,
    watcher: Node,
    room: Id,
}

impl Trial {
    pub fn new(internet: bool) -> Result<Self> {
        let channel = Channel::new("Screens", Kind::Voice, 0);
        let room = channel.id;
        let policy = if internet {
            Policy::Hybrid
        } else {
            Policy::Isolated
        };
        let owner = Device::create("Trial".into(), 0, policy, vec![channel], person("Owner", 0))?
            .start(Ephemeral)?;
        await_ready(&[&owner], 1, false)?;
        let guest = |name, avatar| -> Result<Node> {
            let offer = Invitation::parse(&invite(&owner, room)?)?;
            Device::join(offer, person(name, avatar))?.start(Ephemeral)
        };
        let source = guest("Publisher", 1)?;
        await_ready(&[&owner, &source], 2, false)?;
        let watcher = guest("Watcher", 2)?;
        let nodes = [&owner, &source, &watcher];
        await_ready(&nodes, 3, false)?;
        for node in &nodes {
            command(node, Client::Join { room })?;
        }
        command(&owner, Client::Watch { enabled: false })?;
        await_ready(&nodes, 3, true)?;
        println!("mode={policy:?} direct_links=3");
        Ok(Self {
            owner: Some(owner),
            source,
            watcher,
            room,
        })
    }

    pub fn measure(mut self, path: &Path, config: Capture) -> Result<()> {
        ensure!(
            matches!(config.source, Target::Window { .. } | Target::Demo)
                && !config.audio
                && !config.cursor
        );
        let window = matches!(config.source, Target::Window { .. });
        let stream = random_id();
        let quality = config.quality;
        let latest = Latest::default();
        let buffer = latest.clone();
        let (tick, ticks) = crossbeam_channel::bounded(120);
        let wake = Arc::new(move || {
            let at = Instant::now();
            let draw = if window {
                buffer.lock().as_deref().map(latency)
            } else {
                None
            };
            let _ = tick.try_send((at, draw));
        });
        let mut decoder = Decoder::new(path, quality, false, latest, wake)?;
        command(
            &self.source,
            Client::Start {
                room: self.room,
                replace: None,
                quality,
                audio: false,
                demo: !window,
                stream,
            },
        )?;
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            if let Packet::Control(Server::State { rooms, .. }) =
                self.watcher.rx.recv_deadline(deadline)?
                && let Some(screen) = rooms
                    .iter()
                    .find(|r| r.id == self.room)
                    .and_then(|r| r.broadcasts.iter().find(|s| s.stream == stream))
            {
                command(
                    &self.watcher,
                    Client::SelectScreen {
                        room: self.room,
                        screen: Some(screen.screen()),
                    },
                )?;
                break;
            }
        }
        while !self
            .source
            .control
            .view()
            .gauges
            .video
            .is_some_and(|v| v.viewers == Some(1))
        {
            ensure!(Instant::now() < deadline, "Viewer did not subscribe");
            std::thread::sleep(Duration::from_millis(10));
        }
        let encoder = Encoder::new(path, config, stream)?;
        let start = Instant::now();
        // No B frames. Verify exact ordering at the network boundary so a
        // missing frame cannot silently shift the remaining timing samples.
        let mut encoded = VecDeque::new();
        let mut decoding = VecDeque::new();
        let mut full = Vec::new();
        let mut before = Vec::new();
        let mut after = Vec::new();
        let mut owner_left = None;
        let mut seen = 0;
        let mut last = start;
        let mut longest = Duration::ZERO;
        let mut checked = start;
        let mut next = Duration::from_secs(4);
        let mut generated = 0;
        while start.elapsed() < Duration::from_secs(24) {
            crossbeam_channel::select! {
                recv(encoder.frames) -> frame => {
                    let v = frame.with_context(|| encoder.details())?;
                    ensure!(encoded.len() < 40, "Missing viewer frames");
                    encoded.push_back((v.clone(), Instant::now()));
                    command(&self.source, Packet::Video(v))?;
                    generated += 1;
                },
                recv(self.watcher.rx) -> packet => match packet? {
                    Packet::Video(v) => {
                        let (original, produced) = encoded.pop_front().context("Unknown frame")?;
                        ensure!(v.stream == stream && v.init == original.init && v.frame == original.frame, "Discontinuous video");
                        ensure!(decoding.len() < 40 && decoder.push(v), "Decoder backlog");
                        decoding.push_back(produced);
                    }
                    Packet::Control(Server::OffAir { .. } | Server::Denied { .. } | Server::Ending) => {
                        bail!("Viewer interrupted")
                    }
                    _ => {}
                },
                recv(ticks) -> sample => {
                    let (at, drawn) = sample?;
                    let produced = decoding.pop_front().context("Decoder sequence mismatch")?;
                    let lag = at.saturating_duration_since(produced).as_micros() as u32;
                    if at.saturating_duration_since(start) >= Duration::from_secs(2) {
                        if seen > 0 {
                            longest = longest.max(at.saturating_duration_since(last));
                        }
                        seen += 1;
                        last = at;
                        if let Some(ms) = drawn.filter(|n| *n < 5000) {
                            full.push(ms * 1000);
                        }
                        if owner_left.is_some_and(|left| at >= left) {
                            after.push(lag);
                        } else {
                            before.push(lag);
                        }
                    }
                },
                default(Duration::from_millis(100)) => {},
            }
            if checked.elapsed() >= Duration::from_millis(150) {
                checked = Instant::now();
                for node in [&self.source, &self.watcher]
                    .into_iter()
                    .chain(self.owner.iter())
                {
                    let s = node.control.view();
                    ensure!(s.ready && s.gauges.relay == 0, "Direct route lost");
                }
                for event in self.source.rx.try_iter() {
                    if matches!(
                        event,
                        Packet::Control(
                            Server::OffAir { .. } | Server::Denied { .. } | Server::Ending
                        )
                    ) {
                        bail!("Source interrupted");
                    }
                }
                ensure!(!decoder.exited(), "Decoder exited. {}", decoder.details());
            }
            if generated == 0 && start.elapsed() >= Duration::from_secs(7) {
                bail!(
                    "No captured frames. Check display power or run without --janela. {}",
                    encoder.details()
                );
            }
            if start.elapsed() >= next {
                let tx = self.source.control.view().totals;
                let rx = self.watcher.control.view().totals;
                println!(
                    "t={} generated={generated} encoded={} sent_bytes={} received={} dropped={} timestamps={seen} valid={}",
                    next.as_secs(),
                    tx.video_encoded,
                    tx.video_source_bytes,
                    rx.video_received,
                    rx.video_dropped,
                    before.len() + after.len()
                );
                next += Duration::from_secs(8);
            }
            if self.owner.is_some() && start.elapsed() >= Duration::from_secs(13) {
                ensure!(
                    self.watcher.control.view().gauges.voice == 3,
                    "Owner left early"
                );
                owner_left = Some(Instant::now());
                drop(self.owner.take());
            }
        }
        let departed = owner_left.context("No owner departure")?;
        let a = self.source.control.view();
        let b = self.watcher.control.view();
        ensure!(a.online == 2 && b.online == 2 && a.gauges.voice == 2 && b.gauges.voice == 2);
        ensure!(a.coordinator == b.coordinator && a.coordinator != 1);
        ensure!(
            encoded.len() + decoding.len() <= 12 && b.totals.video_dropped == 0,
            "Video timing unreliable"
        );
        let warm = Duration::from_secs(2);
        if window {
            ensure!(full.len() >= seen * 9 / 10, "Unreliable timestamps");
            report("draw_to_decode", &mut full, start.elapsed() - warm)?;
        }
        report("before", &mut before, departed - start - warm)?;
        report("after", &mut after, departed.elapsed())?;
        println!(
            "codec={:?} height={} fps={} max_decode_interval_ms={} video_dropped={} queue_dropped={} handovers={}",
            encoder.codec,
            quality.height,
            quality.fps,
            longest.as_millis(),
            b.totals.video_dropped,
            b.totals.queue_dropped,
            b.totals.handovers
        );
        self.source.control.shutdown();
        self.watcher.control.shutdown();
        Ok(())
    }
}

fn report(stage: &str, values: &mut [u32], time: Duration) -> Result<()> {
    let n = values.len();
    ensure!(n > 100, "Too few decoded frames at {stage}");
    values.sort_unstable();
    println!(
        "stage={stage} samples={n} fps={:.2} median_ms={:.2} p95_ms={:.2} max_ms={:.2}",
        n as f64 / time.as_secs_f64(),
        values[n / 2] as f64 / 1000.,
        values[n * 95 / 100] as f64 / 1000.,
        values[n - 1] as f64 / 1000.
    );
    Ok(())
}
