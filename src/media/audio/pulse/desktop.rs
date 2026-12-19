//! Per-application loopback for the opt-in screen audio track. Never record
//! the complete sink: it also contains the call and the private soundboard.
use super::*;
use libpulse_binding::{
    callbacks::ListResult,
    context::{self, Context as Pulse, introspect::SinkInputInfo, subscribe::InterestMaskSet},
    mainloop::standard::{IterateResult, Mainloop},
    proplist::properties,
    stream::{self, PeekResult, Stream as Capture},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

const TICK: Duration = Duration::from_millis(10);
const CHANNELS: usize = 2;
const BLOCK: usize = FRAMES * CHANNELS;

#[derive(Default)]
struct Routes {
    sink: Option<String>,
    outputs: HashMap<String, (u32, String)>,
    inputs: HashMap<u32, u32>,
    replies: u8,
}

fn eligible(info: &SinkInputInfo<'_>) -> bool {
    let prop = |name| info.proplist.get_str(name);
    !info.mute
        && !info.corked
        && !prop(properties::APPLICATION_PROCESS_ID)
            .is_some_and(|pid| pid.parse() == Ok(std::process::id()))
        && !prop(properties::APPLICATION_NAME)
            .is_some_and(|name| name.eq_ignore_ascii_case("Manga"))
        && !prop(properties::APPLICATION_PROCESS_BINARY).is_some_and(|bin| {
            bin.eq_ignore_ascii_case("moxim") || bin.eq_ignore_ascii_case("Manga")
        })
}

fn inspect(ctx: &Pulse) -> Rc<RefCell<Routes>> {
    let routes = Rc::new(RefCell::new(Routes::default()));
    let output = routes.clone();
    ctx.introspect().get_server_info(move |server| {
        let mut data = output.borrow_mut();
        data.sink = server.default_sink_name.as_deref().map(str::to_owned);
        data.replies += 1;
    });
    let output = routes.clone();
    ctx.introspect().get_sink_info_list(move |reply| {
        let mut data = output.borrow_mut();
        match reply {
            ListResult::Item(sink) => {
                if let (Some(name), Some(monitor)) = (&sink.name, &sink.monitor_source_name) {
                    data.outputs
                        .insert(name.to_string(), (sink.index, monitor.to_string()));
                }
            }
            _ => data.replies += 1,
        }
    });
    let output = routes.clone();
    ctx.introspect().get_sink_input_info_list(move |reply| {
        let mut data = output.borrow_mut();
        match reply {
            ListResult::Item(info) => {
                if eligible(info) {
                    data.inputs.insert(info.index, info.sink);
                }
            }
            _ => data.replies += 1,
        }
    });
    routes
}

struct Track {
    capture: Capture,
    monitor: String,
    queue: VecDeque<f32>,
}

impl Track {
    fn open(ctx: &mut Pulse, monitor: &str, id: u32) -> Result<Self> {
        let spec = Spec {
            format: Format::F32le,
            channels: CHANNELS as u8,
            rate: RATE as u32,
        };
        let attr = BufferAttr {
            maxlength: (8 * BLOCK * 4) as u32,
            fragsize: (BLOCK * 4) as u32,
            ..BufferAttr::default()
        };
        let mut capture = Capture::new(ctx, "Som da tela", &spec, None)
            .context("Não foi possível iniciar o áudio da tela.")?;
        // Fail closed when per-stream monitoring is unavailable. Falling
        // back to sink.monitor without a stream ID would expose previews.
        capture.set_monitor_stream(id).map_err(|_| {
            anyhow::anyhow!("O servidor de áudio não permite separar os aplicativos.")
        })?;
        ensure!(
            capture.get_monitor_stream() == Some(id),
            "Aplicativo de áudio indisponível."
        );
        capture
            .connect_record(
                Some(monitor),
                Some(&attr),
                stream::FlagSet::ADJUST_LATENCY | stream::FlagSet::DONT_MOVE,
            )
            .map_err(|_| anyhow::anyhow!("Não foi possível obter o som do aplicativo."))?;
        Ok(Self {
            capture,
            monitor: monitor.to_owned(),
            queue: VecDeque::with_capacity(8 * BLOCK),
        })
    }

    fn receive(&mut self) -> bool {
        match self.capture.get_state() {
            stream::State::Creating => return true,
            stream::State::Ready => (),
            _ => return false,
        }
        while self.capture.readable_size().is_some_and(|size| size > 0) {
            match self.capture.peek() {
                Ok(PeekResult::Empty) => break,
                Ok(PeekResult::Hole(bytes)) => {
                    self.queue
                        .extend(std::iter::repeat_n(0., (bytes / 4).min(BLOCK * 8)));
                }
                Ok(PeekResult::Data(bytes)) => {
                    self.queue
                        .extend(bytes.as_chunks::<4>().0.iter().map(|raw| {
                            let v = f32::from_le_bytes(*raw);
                            if v.is_finite() { v } else { 0. }
                        }));
                }
                Err(_) => return false,
            }
            if self.capture.discard().is_err() {
                return false;
            }
            if self.queue.len() > BLOCK * 8 {
                self.queue.drain(..self.queue.len() - BLOCK * 3);
            }
        }
        true
    }
}

impl Drop for Track {
    fn drop(&mut self) {
        let _ = self.capture.disconnect();
    }
}

fn reconcile(ctx: &mut Pulse, tracks: &mut HashMap<u32, Track>, routes: &Routes) -> Result<()> {
    let Some((sink, monitor)) = routes
        .sink
        .as_ref()
        .and_then(|name| routes.outputs.get(name))
    else {
        tracks.clear();
        return Ok(());
    };
    tracks.retain(|id, track| track.monitor == *monitor && routes.inputs.get(id) == Some(sink));
    for (&id, output) in &routes.inputs {
        if output == sink
            && let std::collections::hash_map::Entry::Vacant(entry) = tracks.entry(id)
        {
            entry.insert(Track::open(ctx, monitor, id)?);
        }
    }
    Ok(())
}

pub(super) fn record(
    active: impl Fn() -> bool,
    mut emit: impl FnMut(&[f32], &[f32]),
) -> Result<()> {
    let mut mainloop = Mainloop::new().context("Falha ao iniciar o áudio do PC.")?;
    let mut ctx = Pulse::new(&mainloop, "Manga").context("Servidor de áudio indisponível.")?;
    ctx.connect(None, context::FlagSet::NOAUTOSPAWN, None)
        .map_err(|_| anyhow::anyhow!("Servidor de áudio indisponível."))?;
    let start = Instant::now();
    while active() && ctx.get_state() != context::State::Ready {
        ensure!(
            ctx.get_state().is_good() && start.elapsed() < Duration::from_secs(4),
            "A saída de áudio não respondeu."
        );
        mainloop.iterate(false);
        thread::sleep(Duration::from_millis(2));
    }
    if !active() {
        return Ok(());
    }
    let dirty = Rc::new(Cell::new(true));
    let changed = dirty.clone();
    ctx.set_subscribe_callback(Some(Box::new(move |_, _, _| changed.set(true))));
    ctx.subscribe(
        InterestMaskSet::SERVER | InterestMaskSet::SINK_INPUT | InterestMaskSet::SINK,
        |_| {},
    );
    let mut tracks = HashMap::new();
    let mut reading: Option<Rc<RefCell<Routes>>> = None;
    let mut checked = Instant::now();
    let mut tick = Instant::now();
    while active() {
        ensure!(
            matches!(mainloop.iterate(false), IterateResult::Success(_))
                && ctx.get_state() == context::State::Ready,
            "O áudio do PC foi desconectado."
        );
        if let Some(routes) = &reading {
            if routes.borrow().replies == 3 {
                reconcile(&mut ctx, &mut tracks, &routes.borrow())?;
                reading = None;
            } else {
                ensure!(
                    checked.elapsed() < Duration::from_secs(4),
                    "O servidor de áudio não respondeu."
                );
            }
        }
        if reading.is_none() && (dirty.replace(false) || checked.elapsed() > Duration::from_secs(2))
        {
            reading = Some(inspect(&ctx));
            checked = Instant::now();
        }
        tracks.retain(|_, track| track.receive());
        if tick <= Instant::now() {
            let mut mix = [0.; BLOCK];
            for track in tracks.values_mut() {
                if track.queue.len() >= BLOCK {
                    for (sample, value) in mix.iter_mut().zip(track.queue.drain(..BLOCK)) {
                        *sample += value;
                    }
                }
            }
            for sample in &mut mix {
                *sample = sample.clamp(-1., 1.);
            }
            if active() {
                emit(&mix, &mix);
            }
            tick += TICK;
            if tick.elapsed() > 3 * TICK {
                tick = Instant::now() + TICK;
            }
        }
        thread::sleep(
            tick.saturating_duration_since(Instant::now())
                .min(Duration::from_millis(3)),
        );
    }
    drop(tracks);
    ctx.disconnect();
    Ok(())
}
