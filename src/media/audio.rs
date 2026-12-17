//! WASAPI runs on dedicated threads. Opening an input device requires
//! explicit user action. Each block holds 10 ms of samples.
use super::sources::Target;
use crate::core::{Audio, Id};
use anyhow::{Result, ensure};
use crossbeam_channel::{Receiver, Sender, bounded};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use wasapi::{AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};

const RATE: usize = 48_000;
const FRAMES: usize = 480;

struct Com;
impl Com {
    fn start() -> Result<Self> {
        wasapi::initialize_mta().ok()?;
        Ok(Self)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: each thread has one instance and initialization succeeded.
        unsafe {
            wasapi::deinitialize();
        }
    }
}

#[derive(Clone, Debug)]
pub struct Device {
    pub id: String,
    pub name: String,
}

#[derive(Default, Debug)]
pub struct Devices {
    pub items: Vec<Device>,
    pub default_id: Option<String>,
}

impl Devices {
    pub fn get(&self, id: &str) -> Option<&Device> {
        let id = if id.is_empty() {
            self.default_id.as_deref()?
        } else {
            id
        };
        self.items.iter().find(|d| d.id == id)
    }

    /// Read metadata only. A device removed during enumeration should not
    /// make the remaining entries disappear.
    fn scan(direction: Direction) -> Result<Self> {
        let _com = Com::start()?;
        let api = DeviceEnumerator::new()?;
        let default_id = api
            .get_default_device(direction)
            .and_then(|d| d.get_id())
            .ok();
        let list = api.get_device_collection(direction)?;
        let mut items = vec![];
        for idx in 0..list.get_nbr_devices()? {
            let Ok(dev) = list.get_device_at_index(idx) else {
                continue;
            };
            let Ok(id) = dev.get_id() else { continue };
            if id.is_empty() {
                continue;
            }
            let name = dev
                .get_friendlyname()
                .or_else(|_| dev.get_description())
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Dispositivo de áudio {}", idx + 1));
            items.push(Device { id, name });
        }
        // Distinguish multiple devices of the same model.
        items.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        for group in items.chunk_by_mut(|a, b| a.name == b.name) {
            if group.len() > 1 {
                for (i, d) in group.iter_mut().enumerate() {
                    d.name.push_str(&format!(" · {}", i + 1));
                }
            }
        }
        Ok(Self { items, default_id })
    }
    pub fn request() -> Receiver<Result<Self>> {
        Self::enumerate(Direction::Capture)
    }
    pub fn outputs() -> Receiver<Result<Self>> {
        Self::enumerate(Direction::Render)
    }
    fn enumerate(direction: Direction) -> Receiver<Result<Self>> {
        let (tx, rx) = bounded(1);
        let _ = thread::Builder::new()
            .name("fluxo-dispositivos".into())
            .spawn(move || {
                let _ = tx.send(Self::scan(direction));
            });
        rx
    }
}

#[derive(Clone)]
pub enum Input {
    Mic(String),
    Game(Target),
    #[cfg(test)]
    SelfTest,
}

pub enum Event {
    Data {
        generation: u64,
        packet: Audio,
    },
    Error {
        generation: u64,
        stream: u64,
        message: String,
    },
    OutputReady {
        generation: u64,
    },
    OutputError {
        generation: u64,
    },
}

pub struct Recorder {
    pub generation: u64,
    running: Arc<AtomicBool>,
}
impl Recorder {
    pub fn start(input: Input, stream: u64, tx: Sender<Event>) -> Self {
        let generation = crate::core::random_id();
        let running = Arc::new(AtomicBool::new(true));
        let active = running.clone();
        thread::spawn(move || {
            if let Err(e) = record(
                input,
                stream,
                || active.load(Ordering::Acquire),
                |packet| {
                    let _ = tx.try_send(Event::Data { generation, packet });
                },
            ) && active.load(Ordering::Acquire)
            {
                let _ = tx.send(Event::Error {
                    generation,
                    stream,
                    message: e.to_string(),
                });
            }
        });
        Self {
            generation,
            running,
        }
    }
}
impl Drop for Recorder {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
    }
}

/// Local meter independent of the call. Send only the numeric level to
/// the UI and enforce the timeout here even when minimized.
pub struct MicTest {
    active: Arc<AtomicBool>,
    levels: Receiver<f32>,
    until: Instant,
}
impl Drop for MicTest {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}
impl MicTest {
    pub fn start(id: String) -> Self {
        let (tx, levels) = bounded(16);
        let until = Instant::now() + Duration::from_secs(8);
        let active = Arc::new(AtomicBool::new(true));
        let running = active.clone();
        let _ = thread::Builder::new()
            .name("fluxo-medidor".into())
            .spawn(move || {
                let _ = record(
                    Input::Mic(id),
                    0,
                    || running.load(Ordering::Acquire) && Instant::now() < until,
                    |packet| {
                        let _ = tx.try_send(peak(&packet));
                    },
                );
            });
        Self {
            active,
            levels,
            until,
        }
    }
    pub fn level(&self) -> Result<Option<f32>> {
        if Instant::now() >= self.until {
            return Ok(None);
        }
        let mut peak: f32 = 0.;
        loop {
            match self.levels.try_recv() {
                Ok(v) => peak = peak.max(v),
                Err(crossbeam_channel::TryRecvError::Empty) => return Ok(Some(peak)),
                Err(crossbeam_channel::TryRecvError::Disconnected)
                    if Instant::now() >= self.until =>
                {
                    return Ok(None);
                }
                Err(_) => anyhow::bail!("Confira a entrada e a permissão do Windows."),
            }
        }
    }
}

fn record(
    input: Input,
    stream: u64,
    active: impl Fn() -> bool,
    mut emit: impl FnMut(Audio),
) -> Result<()> {
    if !active() {
        return Ok(());
    }
    let _com = Com::start()?;
    let (mut audio, channels) = match input {
        Input::Mic(id) => {
            let devs = DeviceEnumerator::new()?;
            let device = if id.is_empty() {
                devs.get_default_device(Direction::Capture)?
            } else {
                devs.get_device(&id)?
            };
            ensure!(
                matches!(device.get_direction(), Direction::Capture)
                    && matches!(device.get_state()?, wasapi::DeviceState::Active),
                "Entrada de microfone indisponível."
            );
            (device.get_iaudioclient()?, 1)
        }
        #[cfg(test)]
        Input::SelfTest => (
            AudioClient::new_application_loopback_client(std::process::id(), true)?,
            2,
        ),
        Input::Game(target) => {
            ensure!(target.available(), "A janela selecionada foi fechada.");
            let (pid, include) = match target {
                Target::Window { pid, .. } => (pid, true),
                Target::Monitor { .. } => (std::process::id(), false),
                Target::Demo => return Ok(()),
            };
            (
                AudioClient::new_application_loopback_client(pid, include)?,
                2,
            )
        }
    };
    let format = WaveFormat::new(32, 32, SampleType::Float, RATE, channels, None);
    audio.initialize_client(
        &format,
        Direction::Capture,
        StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: 0,
        },
        None,
    )?;
    let handle = audio.set_get_eventhandle()?;
    let client = audio.get_audiocaptureclient()?;
    if !active() {
        return Ok(());
    }
    audio.start_stream()?;
    let mut packet = Vec::with_capacity(FRAMES * channels * 2);
    let mut data = vec![0u8; FRAMES * channels * 4 * 4];
    let mut quiet = 0usize;
    while active() {
        // Device removal can stop the event stream.
        // Poll the client after a timeout to detect a disconnection.
        let _ = handle.wait_for_event(40);
        while let Some(frames) = client.get_next_packet_size()? {
            if frames == 0 || !active() {
                break;
            }
            ensure!((frames as usize) <= RATE, "Bloco WASAPI fora do limite");
            let n = frames as usize * channels * 4;
            if data.len() < n {
                data.resize(n, 0);
            }
            let (count, _flags) = client.read_from_device(&mut data)?;
            for b in data[..count as usize * channels * 4].as_chunks::<4>().0 {
                let sample = f32::from_le_bytes(*b);
                packet.extend(((sample.clamp(-1., 1.) * 32767.) as i16).to_le_bytes());
                if packet.len() == FRAMES * channels * 2 {
                    let silent = packet.iter().all(|&x| x == 0);
                    if silent {
                        quiet += 1;
                    } else {
                        quiet = 0;
                    }
                    if quiet < 12 {
                        emit(Audio::pcm(0, stream, Arc::from(&packet[..])));
                    }
                    packet.clear();
                }
            }
        }
    }
    audio.stop_stream()?;
    Ok(())
}

pub fn peak(packet: &Audio) -> f32 {
    packet
        .data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|s| i16::from_le_bytes(*s).unsigned_abs())
        .max()
        .unwrap_or(0) as f32
        / 32768.
}

#[derive(Clone, Copy)]
pub struct Volume {
    pub game: f32,
    pub voice: f32,
}
impl Default for Volume {
    fn default() -> Self {
        Self {
            game: 0.8,
            voice: 1.0,
        }
    }
}
enum Mix {
    Packet(Audio, f32),
    Volume(Volume),
}
pub struct Output {
    pub generation: u64,
    tx: Sender<Mix>,
}
impl Output {
    pub fn start(id: String, vol: Volume, notify: Sender<Event>) -> Self {
        let generation = crate::core::random_id();
        let (tx, rx) = bounded(96);
        thread::spawn(move || {
            if play(&id, vol, rx, || {
                let _ = notify.send(Event::OutputReady { generation });
            })
            .is_err()
            {
                let _ = notify.send(Event::OutputError { generation });
            }
        });
        Self { tx, generation }
    }
    pub fn push(&self, p: Audio, gain: f32) {
        let _ = self.tx.try_send(Mix::Packet(p, gain));
    }
    pub fn volume(&self, v: Volume) {
        let _ = self.tx.try_send(Mix::Volume(v));
    }
}

#[derive(Default)]
struct Track {
    samples: VecDeque<[f32; 2]>,
    ready: bool,
    gain: f32,
    updated: Option<std::time::Instant>,
}
impl Track {
    fn push(&mut self, packet: Audio) {
        self.updated = Some(std::time::Instant::now());
        let channels = if packet.stream == 0 { 1 } else { 2 };
        let sample = |x, y| i16::from_le_bytes([x, y]) as f32 / 32768.;
        for b in packet.data.chunks_exact(channels * 2) {
            let a = sample(b[0], b[1]);
            let b = if channels == 1 { a } else { sample(b[2], b[3]) };
            self.samples.push_back([a, b]);
        }
        // Preload 20 ms without building up extra delay during congestion.
        if self.samples.len() >= 2 * FRAMES {
            self.ready = true;
        }
        if self.samples.len() > FRAMES * 9 {
            self.samples.drain(..self.samples.len() - FRAMES * 3);
        }
    }
    fn mix(&mut self, target: &mut [[f32; 2]], gain: f32) {
        if !self.ready {
            return;
        }
        for frame in target {
            let Some(s) = self.samples.pop_front() else {
                self.ready = false;
                break;
            };
            frame[0] += s[0] * gain;
            frame[1] += s[1] * gain;
        }
    }
}
fn play(id: &str, mut vol: Volume, rx: Receiver<Mix>, ready: impl FnOnce()) -> Result<()> {
    let _com = Com::start()?;
    let api = DeviceEnumerator::new()?;
    let device = if id.is_empty() {
        api.get_default_device(Direction::Render)?
    } else {
        api.get_device(id)?
    };
    ensure!(
        device.get_direction() == Direction::Render
            && matches!(device.get_state()?, wasapi::DeviceState::Active),
        "Saída de áudio indisponível."
    );
    let mut audio = device.get_iaudioclient()?;
    let format = WaveFormat::new(32, 32, SampleType::Float, RATE, 2, None);
    let (_, min) = audio.get_device_period()?;
    audio.initialize_client(
        &format,
        Direction::Render,
        StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: min,
        },
        None,
    )?;
    let handle = audio.set_get_eventhandle()?;
    let client = audio.get_audiorenderclient()?;
    let mut tracks = HashMap::<(Id, u64), Track>::new();
    let mut mix: Vec<[f32; 2]> = vec![];
    let mut pcm = vec![];
    audio.start_stream()?;
    ready();
    'main: loop {
        let _ = handle.wait_for_event(80);
        loop {
            match rx.try_recv() {
                Ok(Mix::Packet(p, gain)) => {
                    let track = tracks.entry((p.user, p.stream)).or_default();
                    track.gain = gain;
                    track.push(p);
                }
                Ok(Mix::Volume(v)) => vol = v,
                Err(crossbeam_channel::TryRecvError::Disconnected) => break 'main,
                Err(_) => break,
            }
        }
        let frames = audio.get_available_space_in_frames()? as usize;
        if frames == 0 {
            continue;
        }
        mix.clear();
        mix.resize(frames, [0.; 2]);
        tracks.retain(|&(_, stream), t| {
            t.mix(
                &mut mix,
                if stream == 0 {
                    vol.voice * t.gain
                } else {
                    vol.game
                },
            );
            (!t.samples.is_empty() || t.ready)
                && t.updated
                    .is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(300))
        });
        pcm.clear();
        for sample in mix.iter().flatten() {
            pcm.extend(sample.clamp(-1., 1.).to_le_bytes());
        }
        client.write_to_device(&pcm, None)?;
    }
    audio.stop_stream()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn block(stream: u64) -> Audio {
        let sample = if stream == 0 {
            vec![0, 64]
        } else {
            vec![0, 64, 0, 192]
        };
        Audio::pcm(7, stream, sample.repeat(FRAMES).into())
    }

    #[test]
    fn entrada_ausente_nunca_substitui_escolha_pelo_padrao() {
        let mut inputs = Devices {
            items: vec![
                Device {
                    id: "a".into(),
                    name: "Entrada USB".into(),
                },
                Device {
                    id: "b".into(),
                    name: "Câmera".into(),
                },
            ],
            default_id: Some("b".into()),
        };
        assert_eq!(inputs.get("").unwrap().id, "b");
        assert_eq!(inputs.get("a").unwrap().name, "Entrada USB");
        inputs.items.reverse();
        assert_eq!(inputs.get("a").unwrap().name, "Entrada USB");
        inputs.items.retain(|d| d.id != "a");
        assert!(inputs.get("a").is_none());
        assert_eq!(inputs.get("").unwrap().id, "b");
    }

    #[test]
    fn medidor_local_encerra_e_descarta_amostras() {
        let (tx, levels) = bounded(4);
        let active = Arc::new(AtomicBool::new(true));
        let mut test = MicTest {
            active: active.clone(),
            levels,
            until: Instant::now() + Duration::from_secs(8),
        };
        tx.send(peak(&block(0))).unwrap();
        tx.send(0.15).unwrap();
        assert_eq!(test.level().unwrap(), Some(0.5));
        assert_eq!(test.level().unwrap(), Some(0.));
        test.until = Instant::now();
        assert_eq!(test.level().unwrap(), None);
        drop(test);
        assert!(!active.load(Ordering::Acquire));
        assert!(tx.send(0.2).is_err());
    }

    #[test]
    fn mixer_preserves_stereo_and_limits_latency() {
        let mut track = Track::default();
        let mut mix = vec![[0.; 2]; FRAMES];
        assert_eq!(peak(&block(78)), 0.5);
        track.push(block(78));
        track.mix(&mut mix, 1.);
        assert_eq!(mix[0], [0., 0.]);
        track.push(block(78));
        track.mix(&mut mix, 0.5);
        assert!(mix.iter().all(|f| *f == [0.25, -0.25]));
        let mut voice = Track::default();
        for _ in 0..50 {
            voice.push(block(0));
        }
        assert!(voice.samples.len() <= 9 * FRAMES);
        voice.mix(&mut mix, 1.);
        assert!(mix.iter().all(|f| *f == [0.75, 0.25]));
    }

    #[test]
    #[ignore = "Precisa do dispositivo de saída do Windows. Captura só o teste com volume zero."]
    fn wasapi_own_process() {
        own_process(String::new());
    }

    #[test]
    #[ignore = "Precisa da saída do Windows. Volume zero e somente o próprio processo."]
    fn wasapi_pinned_output() {
        let outputs = Devices::outputs()
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        let endpoint = outputs.get("").expect("Nenhuma saída padrão");
        assert!(!endpoint.id.is_empty());
        own_process(endpoint.id.clone());
    }

    fn own_process(id: String) {
        let (tx, rx) = bounded(128);
        let recorder = Recorder::start(Input::SelfTest, 78, tx.clone());
        let output = Output::start(
            id,
            Volume {
                game: 0.,
                voice: 0.,
            },
            tx,
        );
        let mut ready = false;
        let mut completed = 0;
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(3) {
            output.push(block(78), 1.);
            thread::sleep(Duration::from_millis(10));
            for event in rx.try_iter() {
                match event {
                    Event::Data { generation, packet } => {
                        assert_eq!(generation, recorder.generation);
                        assert_eq!(packet.stream, 78);
                        assert_eq!(packet.data.len(), FRAMES * 4);
                        assert_eq!(peak(&packet), 0.);
                        completed += 1;
                    }
                    Event::OutputReady { generation } => {
                        assert_eq!(generation, output.generation);
                        ready = true;
                    }
                    Event::OutputError { .. } => panic!("saída WASAPI indisponível"),
                    Event::Error { message, .. } => panic!("{message}"),
                }
            }
            if ready && completed >= 6 && started.elapsed() > Duration::from_millis(500) {
                break;
            }
        }
        assert!(ready, "Saída não iniciou a tempo");
        assert!(
            completed >= 6,
            "Nenhum áudio recebido do loopback do próprio processo. Blocos recebidos: {completed}"
        );
        println!("WASAPI: {completed} blocos estéreo de 10 ms verificados.");
    }
}
