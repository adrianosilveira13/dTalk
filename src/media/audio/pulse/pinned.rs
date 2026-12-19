//! Keep an explicitly selected output on that device. The Pulse simple
//! API cannot prohibit a move when a headset becomes the default or vanishes.
use super::*;
use libpulse_binding::{
    context::{self, Context as Pulse},
    mainloop::standard::{IterateResult, Mainloop},
    proplist::Proplist,
    stream::{self, SeekMode, Stream as Playback},
};
use std::time::{Duration, Instant};

pub(super) struct Output {
    stream: Playback,
    context: Pulse,
    events: Mainloop,
    id: String,
}

fn wait(events: &mut Mainloop, start: Instant) -> Result<()> {
    ensure!(
        start.elapsed() < Duration::from_secs(3),
        "A saída de áudio não respondeu."
    );
    match events.iterate(false) {
        IterateResult::Success(0) => thread::sleep(Duration::from_millis(2)),
        IterateResult::Success(_) => {}
        _ => anyhow::bail!("A saída de áudio foi desconectada."),
    }
    Ok(())
}

impl Output {
    pub(super) fn open(id: &str) -> Result<Self> {
        ensure!(
            !id.contains('\0') && Devices::scan(Direction::Render)?.get(id).is_some(),
            "Saída de áudio indisponível."
        );
        let mut events = Mainloop::new().context("Falha ao iniciar o áudio.")?;
        let mut context =
            Pulse::new(&events, "Manga").context("Servidor de áudio indisponível.")?;
        context
            .connect(None, context::FlagSet::NOAUTOSPAWN, None)
            .map_err(|_| anyhow::anyhow!("Servidor de áudio indisponível."))?;
        let start = Instant::now();
        while context.get_state() != context::State::Ready {
            ensure!(
                context.get_state().is_good(),
                "Servidor de áudio indisponível."
            );
            wait(&mut events, start)?;
        }
        // WirePlumber follows a new default even for a named sink if the
        // old default matched it. Do not reconnect or fall back in that case.
        let mut props = Proplist::new().context("Falha ao iniciar o áudio.")?;
        for key in [
            "node.dont-move",
            "node.dont-reconnect",
            "node.dont-fallback",
        ] {
            ensure!(
                props.set_str(key, "true").is_ok(),
                "Falha ao configurar a saída de áudio."
            );
        }
        let (spec, attr) = format(2);
        let mut stream =
            Playback::new_with_proplist(&mut context, "Chamada e sons", &spec, None, &mut props)
                .context("Saída de áudio indisponível.")?;
        stream
            .connect_playback(
                Some(id),
                Some(&attr),
                stream::FlagSet::ADJUST_LATENCY | stream::FlagSet::DONT_MOVE,
                None,
                None,
            )
            .map_err(|_| anyhow::anyhow!("Saída de áudio indisponível."))?;
        while stream.get_state() != stream::State::Ready {
            ensure!(stream.get_state().is_good(), "Saída de áudio indisponível.");
            wait(&mut events, start)?;
        }
        let output = Self {
            stream,
            context,
            events,
            id: id.into(),
        };
        output.verify()?;
        Ok(output)
    }

    fn verify(&self) -> Result<()> {
        ensure!(
            self.context.get_state() == context::State::Ready
                && self.stream.get_state() == stream::State::Ready
                && self.stream.get_device_name().as_deref() == Some(self.id.as_str()),
            "A saída de áudio foi desconectada."
        );
        Ok(())
    }

    pub(super) fn write(&mut self, mut pcm: &[u8]) -> Result<()> {
        let start = Instant::now();
        while !pcm.is_empty() {
            self.verify()?;
            let n = self
                .stream
                .writable_size()
                .context("Saída de áudio indisponível.")?
                .min(pcm.len());
            if n == 0 {
                wait(&mut self.events, start)?;
                continue;
            }
            self.stream
                .write_copy(&pcm[..n], 0, SeekMode::Relative)
                .map_err(|_| anyhow::anyhow!("A saída de áudio foi desconectada."))?;
            pcm = &pcm[n..];
        }
        Ok(())
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = self.stream.disconnect();
        self.context.disconnect();
    }
}

#[test]
#[ignore = "Requires a disposable Pulse server with only the manga_test null sink"]
fn selected_device_stays_fixed_and_removal_stops_playback() -> Result<()> {
    ensure!(
        std::env::var("MANGA_TEST_AUDIO").as_deref() == Ok("disposable")
            && std::env::var("PULSE_SERVER").is_ok_and(|s| s.starts_with("unix:/")),
        "Use an isolated audio server"
    );
    let devices = Devices::scan(Direction::Render)?;
    ensure!(
        devices.items.len() == 1 && devices.default_id.as_deref() == Some("manga_test"),
        "Use the virtual Manga test output"
    );
    let module = String::from_utf8(pactl(&[
        "load-module",
        "module-null-sink",
        "sink_name=manga_headset",
        "rate=48000",
    ])?)?;
    let mut output = Output::open("manga_headset")?;
    let silence = [0; FRAMES * 8];
    for sink in ["manga_headset", "manga_test"] {
        pactl(&["set-default-sink", sink])?;
        for _ in 0..25 {
            output.write(&silence)?;
        }
        assert_eq!(
            output.stream.get_device_name().as_deref(),
            Some("manga_headset")
        );
    }
    pactl(&["unload-module", module.trim()])?;
    assert!((0..100).any(|_| output.write(&silence).is_err()));
    assert!(Output::open("manga_headset").is_err());
    Ok(())
}
