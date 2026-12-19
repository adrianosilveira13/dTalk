//! PulseAudio's simple API also talks to the PipeWire Pulse server on Bazzite.
//! Enumeration uses pactl metadata only. Opening a stream stays on its worker.
use super::*;
use anyhow::Context;
use libpulse_binding::{
    def::BufferAttr,
    sample::{Format, Spec},
    stream::Direction as Stream,
};
use libpulse_simple_binding::Simple;
use std::process::Command;

mod desktop;
mod pinned;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Direction {
    Capture,
    Render,
}

fn pactl(args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("pactl")
        .args(args)
        .output()
        .context("Instale o pactl para listar os dispositivos de áudio.")?;
    ensure!(
        output.status.success(),
        "Não foi possível consultar o servidor de áudio."
    );
    Ok(output.stdout)
}

impl Devices {
    pub(super) fn scan(direction: Direction) -> Result<Self> {
        let (list, default) = match direction {
            Direction::Capture => ("sources", "get-default-source"),
            Direction::Render => ("sinks", "get-default-sink"),
        };
        let raw = pactl(&["--format=json", "list", list])?;
        let id = pactl(&[default])
            .ok()
            .and_then(|b| String::from_utf8(b).ok());
        parse(&raw, id.as_deref())
    }
}

fn parse(raw: &[u8], default: Option<&str>) -> Result<Devices> {
    #[derive(serde::Deserialize)]
    struct Endpoint {
        name: String,
        description: Option<String>,
    }
    let list: Vec<Endpoint> = serde_json::from_slice(raw)?;
    let items: Vec<_> = list
        .into_iter()
        // A monitor is desktop sound, never an automatic microphone choice.
        .filter(|e| !e.name.is_empty() && !e.name.ends_with(".monitor"))
        .map(|e| Device {
            name: e
                .description
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| e.name.clone()),
            id: e.name,
        })
        .collect();
    let default_id = default
        .map(str::trim)
        .filter(|id| items.iter().any(|d| &d.id == id))
        .map(str::to_owned);
    Ok(Devices::from_list(items, default_id))
}

fn format(channels: u8) -> (Spec, BufferAttr) {
    let spec = Spec {
        format: Format::F32le,
        channels,
        rate: RATE as u32,
    };
    let block = (FRAMES * 4) as u32 * u32::from(channels);
    let attr = BufferAttr {
        maxlength: block * 8,
        tlength: block * 3,
        prebuf: u32::MAX,
        minreq: block,
        fragsize: block,
    };
    (spec, attr)
}

fn connect(direction: Stream, id: &str, name: &str, channels: u8) -> Result<Simple> {
    ensure!(!id.contains('\0'), "Identificador de áudio inválido.");
    let (spec, attr) = format(channels);
    Simple::new(
        None,
        "Manga",
        direction,
        (!id.is_empty()).then_some(id),
        name,
        &spec,
        None,
        Some(&attr),
    )
    .map_err(|e| anyhow::anyhow!("Dispositivo de áudio indisponível ({e})."))
}

pub(super) fn record_device(
    input: Input,
    active: impl Fn() -> bool,
    mut emit: impl FnMut(&[f32], &[f32]),
) -> Result<()> {
    let (id, control, channels, name) = match input {
        Input::Mic(id, control) => {
            let devices = Devices::scan(Direction::Capture)?;
            let mic = devices
                .get(&id)
                .context("Entrada de microfone indisponível.")?;
            (mic.id.clone(), Some(control), 1, "Microfone")
        }
        Input::Game(Target::Monitor { .. }) => return desktop::record(active, emit),
        Input::Game(Target::Window { .. }) => {
            anyhow::bail!("O portal não fornece áudio por janela.")
        }
        Input::Game(Target::Demo) => return Ok(()),
    };
    let mut blocks = Blocks::new(control);
    if !active() {
        return Ok(());
    }
    let stream = connect(Stream::Record, &id, name, channels)?;
    let mut data = vec![0; FRAMES * usize::from(channels) * 4];
    while active() {
        stream
            .read(&mut data)
            .map_err(|_| anyhow::anyhow!("A entrada de áudio foi desconectada."))?;
        if active() {
            blocks.feed(&data, BufferFlags::default(), &mut emit);
        }
    }
    Ok(())
}

pub(super) fn render(
    id: &str,
    ready: impl FnOnce(),
    fill: impl FnMut(&mut [[f32; 2]]) -> bool,
) -> Result<()> {
    if id.is_empty() {
        let stream = connect(Stream::Playback, id, "Chamada e sons", 2)?;
        render_pcm(ready, fill, |pcm| {
            stream
                .write(pcm)
                .map_err(|_| anyhow::anyhow!("A saída de áudio foi desconectada."))
        })
    } else {
        let mut output = pinned::Output::open(id)?;
        render_pcm(ready, fill, |pcm| output.write(pcm))
    }
}

fn render_pcm(
    ready: impl FnOnce(),
    mut fill: impl FnMut(&mut [[f32; 2]]) -> bool,
    mut write: impl FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    let mut mix = [[0.; 2]; FRAMES];
    let mut pcm = [0u8; FRAMES * 8];
    ready();
    loop {
        mix.fill([0.; 2]);
        if !fill(&mut mix) {
            break;
        }
        for (dst, sample) in pcm
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(mix.iter().flatten())
        {
            dst.copy_from_slice(&sample.clamp(-1., 1.).to_le_bytes());
        }
        write(&pcm)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monitors_are_never_mics_and_duplicate_descriptions_are_distinct() -> Result<()> {
        let raw = br#"[{"name":"speaker.monitor"},{"name":"mic-2","description":"USB"},
                    {"name":"mic-1","description":"USB"}]"#;
        let list = parse(raw, Some("mic-2\n"))?;
        assert_eq!(list.items.len(), 2);
        assert_eq!(list.get("").unwrap().name, "USB · 2");
        assert!(parse(raw, Some("speaker.monitor"))?.get("").is_none());
        Ok(())
    }

    #[test]
    #[ignore = "Requires a PulseAudio or PipeWire server with a default sink"]
    fn devices_and_silent_playback() -> Result<()> {
        let _ = Devices::scan(Direction::Capture)?;
        let outputs = Devices::scan(Direction::Render)?;
        let device = outputs.get("").context("No default output")?;
        let mut blocks = 0;
        render(
            &device.id,
            || {},
            |mix| {
                assert!(mix.iter().all(|s| *s == [0.; 2]));
                blocks += 1;
                blocks < 12
            },
        )?;
        assert_eq!(blocks, 12);
        Ok(())
    }

    #[test]
    #[ignore = "Needs a private Pulse server with a null sink and a remapped source"]
    fn virtual_microphone_and_screen_audio_isolate_manga_playback() -> Result<()> {
        use std::{
            cell::Cell,
            time::{Duration, Instant},
        };

        ensure!(
            std::env::var("MANGA_TEST_AUDIO").as_deref() == Ok("disposable")
                && std::env::var("PULSE_SERVER").is_ok_and(|s| s.starts_with("unix:/")),
            "Use an isolated audio server"
        );
        let outputs = Devices::scan(Direction::Render)?;
        let inputs = Devices::scan(Direction::Capture)?;
        ensure!(
            outputs.items.len() == 1
                && outputs.default_id.as_deref() == Some("manga_test")
                && inputs.items.len() == 1
                && inputs.get("manga_mic").is_some(),
            "Expected only the virtual Manga test devices"
        );
        let finished = Arc::new(AtomicBool::new(false));
        let stop = finished.clone();
        let speaker = thread::spawn(move || {
            let start = Instant::now();
            render(
                "manga_test",
                || {},
                |out| {
                    for (i, frame) in out.iter_mut().enumerate() {
                        *frame = [0.2 * (std::f32::consts::TAU * i as f32 / 120.).sin(); 2];
                    }
                    !stop.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(6)
                },
            )
        });
        let mic = VoiceControl::new(Processing::DIRECT, Reference::default());
        // Another process plays 1500 Hz while Manga plays 400 Hz to the
        // same virtual output. The remapped microphone hears both. Only
        // the external process should be present in stereo screen audio.
        let mut other = Command::new("ffmpeg")
            .args([
                "-loglevel",
                "error",
                "-nostdin",
                "-re",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=1500:sample_rate=48000:duration=4",
                "-f",
                "pulse",
                "-device",
                "manga_test",
                "manga-test-fixture",
            ])
            .spawn()?;
        let energy = |stereo: &[f32], hz: f32| {
            let (mut re, mut im) = (0., 0.);
            for (i, &v) in stereo.iter().step_by(2).enumerate() {
                let phase = std::f32::consts::TAU * hz * i as f32 / RATE as f32;
                re += v * phase.cos();
                im += v * phase.sin();
            }
            re.hypot(im) / FRAMES as f32
        };
        for (input, channels) in [
            (Input::Mic("manga_mic".into(), mic), 1),
            (Input::Game(Target::Monitor { handle: 0 }), 2),
        ] {
            let received = Cell::new(0);
            let start = Instant::now();
            record_device(
                input,
                || received.get() < 10 && start.elapsed() < Duration::from_secs(2),
                |samples, _| {
                    assert_eq!(samples.len(), FRAMES * channels);
                    if channels == 2 {
                        let private = energy(samples, 400.);
                        let external = energy(samples, 1500.);
                        assert!(private < 0.005, "Manga loopback level {private}");
                        if external > 0.04 {
                            received.set(received.get() + 1);
                        }
                        return;
                    }
                    if samples.iter().any(|s| s.abs() > 0.05) {
                        received.set(received.get() + 1);
                    }
                },
            )?;
            assert_eq!(received.get(), 10);
        }
        finished.store(true, Ordering::Relaxed);
        let _ = other.kill();
        let _ = other.wait();
        speaker.join().unwrap()
    }
}
