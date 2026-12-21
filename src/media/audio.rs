//! Audio I/O runs on dedicated threads. Opening an input device requires
//! explicit user action. Each block holds 10 ms of samples.
#[cfg(target_os = "macos")]
mod core_audio;
#[cfg(target_os = "macos")]
use core_audio::{Direction, record_device, render};
mod alerts;
mod audition;
pub use alerts::{Sound, SoundPreview, SoundSettings};
pub use audition::{Audition, Playback};
#[cfg(test)]
mod call_test;
mod note;
mod preview;
pub use note::VoiceNote;
mod processing;
mod profile;
pub use processing::{Processing, Reference, VoiceControl};
pub use profile::{VoiceMode, VoiceProfile};
mod voice;
mod wind;
use super::sources::Target;
use crate::core::{Audio, Id};
use anyhow::{Result, ensure};
use crossbeam_channel::{Receiver, Sender, bounded};
use parking_lot::Mutex;
pub use preview::{MicTest, TestPhase};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
};
pub(super) use voice::Listening;
#[cfg(windows)]
use wasapi::{AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};
#[cfg(target_os = "linux")]
mod pulse;
#[cfg(target_os = "linux")]
use pulse::{Direction, record_device, render};

const RATE: usize = 48_000;
const FRAMES: usize = 480;

// A test cannot play through the speakers while this process is sending
// microphone audio, including when global shortcuts bypass the UI.
static MIC_ACCESS: parking_lot::RwLock<()> = parking_lot::RwLock::new(());

// Test binaries share the real, process-wide privacy interlock. Private
// preview fixtures must not mute an unrelated synthetic call running alongside.
#[cfg(test)]
pub(super) static TEST_CALLS: parking_lot::RwLock<()> = parking_lot::RwLock::new(());

pub(super) fn testing() -> bool {
    preview::open() || MIC_ACCESS.is_locked_exclusive()
}

#[cfg(windows)]
struct Com;
#[cfg(windows)]
impl Com {
    fn start() -> Result<Self> {
        wasapi::initialize_mta().ok()?;
        Ok(Self)
    }
}
#[cfg(windows)]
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
    #[cfg(windows)]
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
        Ok(Self::from_list(items, default_id))
    }

    fn from_list(mut items: Vec<Device>, default_id: Option<String>) -> Self {
        // Distinguish multiple devices of the same model.
        items.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        for group in items.chunk_by_mut(|a, b| a.name == b.name) {
            if group.len() > 1 {
                for (i, d) in group.iter_mut().enumerate() {
                    d.name.push_str(&format!(" · {}", i + 1));
                }
            }
        }
        Self { items, default_id }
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
            .name("moxim-dispositivos".into())
            .spawn(move || {
                let _ = tx.send(Self::scan(direction));
            });
        rx
    }
}

#[derive(Clone)]
pub enum Input {
    Mic(String, VoiceControl),
    Game(Target),
    #[cfg(target_os = "macos")]
    Screen(super::sources::screen::Sound),
    #[cfg(all(windows, test))]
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
            let _access = if matches!(input, Input::Mic(..)) {
                let Some(access) = MIC_ACCESS.try_read() else {
                    let _ = tx.send(Event::Error {
                        generation,
                        stream,
                        message: "Encerre o teste de microfone.".into(),
                    });
                    return;
                };
                Some(access)
            } else {
                None
            };
            let mut packets = Packets::new(stream);
            if let Err(e) = record(
                input,
                || active.load(Ordering::Acquire),
                |block, _| {
                    if let Some(packet) = packets.encode(block) {
                        let _ = tx.try_send(Event::Data { generation, packet });
                    }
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

// Silence suppression is for transmission only. A local preview must keep
// every frame, including pauses, so both versions of the sample stay aligned.
struct Packets {
    stream: u64,
    quiet: usize,
    pcm: Vec<u8>,
}

impl Packets {
    fn new(stream: u64) -> Self {
        Self {
            stream,
            quiet: 0,
            pcm: Vec::with_capacity(FRAMES * 4),
        }
    }

    fn encode(&mut self, block: &[f32]) -> Option<Audio> {
        self.pcm.clear();
        for sample in block {
            self.pcm
                .extend(((sample.clamp(-1., 1.) * 32767.) as i16).to_le_bytes());
        }
        if self.pcm.iter().all(|&x| x == 0) {
            self.quiet += 1;
        } else {
            self.quiet = 0;
        }
        (self.quiet < 12).then(|| Audio::pcm(0, self.stream, Arc::from(&self.pcm[..])))
    }
}

#[derive(Default)]
struct BufferFlags {
    data_discontinuity: bool,
    silent: bool,
}

// Assemble fixed 10 ms frames across arbitrary device packet boundaries.
// Only the mono path creates the filter. Game audio remains unmodified stereo.
struct Blocks {
    samples: [f32; FRAMES * 2],
    used: usize,
    mic: Option<processing::Pipeline>,
}

impl Blocks {
    fn new(voice: Option<VoiceControl>) -> Self {
        Self {
            samples: [0.; FRAMES * 2],
            used: 0,
            mic: voice.map(processing::Pipeline::new),
        }
    }

    fn feed(&mut self, data: &[u8], flags: BufferFlags, mut emit: impl FnMut(&[f32], &[f32])) {
        let size = if self.mic.is_some() {
            FRAMES
        } else {
            FRAMES * 2
        };
        if flags.data_discontinuity {
            self.used = 0;
            if let Some(filter) = &mut self.mic {
                filter.reset();
            }
        }
        for b in data.as_chunks::<4>().0 {
            let sample = f32::from_le_bytes(*b);
            self.samples[self.used] = if flags.silent || !sample.is_finite() {
                0.
            } else {
                sample.clamp(-1., 1.)
            };
            self.used += 1;
            if self.used == size {
                if let Some(filter) = &mut self.mic {
                    filter.process(self.samples.first_chunk::<FRAMES>().unwrap(), &mut emit);
                } else {
                    emit(&self.samples, &self.samples);
                }
                self.used = 0;
            }
        }
    }
}

fn record(input: Input, active: impl Fn() -> bool, emit: impl FnMut(&[f32], &[f32])) -> Result<()> {
    if !active() {
        return Ok(());
    }
    #[cfg(any(debug_assertions, test))]
    if let Input::Mic(id, filters) = &input
        && (id == "moxim-test-tone" || id.starts_with("moxim-test-tone:"))
    {
        // Exercise the real capture, packet and generation gates, without
        // allowing these tests to touch a recording endpoint.
        let mut emit = emit;
        let mut blocks = Blocks::new(Some(filters.clone()));
        let tone = std::array::from_fn::<_, FRAMES, _>(|i| {
            (0.2 * (i as f32 * std::f32::consts::TAU / 120.).sin()).to_le_bytes()
        });
        while active() {
            blocks.feed(tone.as_flattened(), Default::default(), &mut emit);
            thread::sleep(std::time::Duration::from_millis(10));
        }
        return Ok(());
    }
    record_device(input, active, emit)
}

#[cfg(windows)]
fn record_device(
    input: Input,
    active: impl Fn() -> bool,
    mut emit: impl FnMut(&[f32], &[f32]),
) -> Result<()> {
    let _com = Com::start()?;
    let mut blocks = Blocks::new(match &input {
        Input::Mic(_, control) => Some(control.clone()),
        _ => None,
    });
    if !active() {
        return Ok(());
    }
    let (mut audio, channels) = match input {
        Input::Mic(id, _) => {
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
    let mut data = vec![0u8; FRAMES * channels * 4 * 4];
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
            let (count, info) = client.read_from_device(&mut data)?;
            blocks.feed(
                &data[..count as usize * channels * 4],
                BufferFlags {
                    data_discontinuity: info.flags.data_discontinuity,
                    silent: info.flags.silent,
                },
                &mut emit,
            );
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

fn bounded_gain(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0., 2.)
    } else {
        0.
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volume {
    pub preview: f32,
    pub game: f32,
    pub voice: f32,
}
impl Default for Volume {
    fn default() -> Self {
        Self {
            preview: 1.,
            game: 0.8,
            voice: 1.0,
        }
    }
}
impl Volume {
    /// Combine the local playback level with the existing track balance.
    pub fn with_output(self, level: f32) -> Self {
        let gain = bounded_gain(level);
        Self {
            preview: self.preview * gain,
            game: self.game * gain,
            voice: self.voice * gain,
        }
    }
}

pub struct Output {
    pub generation: u64,
    tx: Sender<(Audio, f32, u64)>,
    game_epoch: Arc<AtomicU64>,
    // A full packet queue must never discard a volume change, especially 0%.
    volume: Arc<Mutex<Volume>>,
    alerts: Arc<Mutex<alerts::Mixer>>,
    reference: Reference,
}
impl Drop for Output {
    fn drop(&mut self) {
        self.reference.disconnect(self.generation);
    }
}
impl Output {
    pub fn start(id: String, vol: Volume, notify: Sender<Event>, reference: Reference) -> Self {
        let generation = crate::core::random_id();
        let (tx, rx) = bounded(96);
        let volume = Arc::new(Mutex::new(vol));
        let playback = volume.clone();
        let game_epoch = Arc::new(AtomicU64::new(0));
        let epoch = game_epoch.clone();
        let alerts = Arc::new(Mutex::new(alerts::Mixer::default()));
        let local = alerts.clone();
        reference.connect(generation);
        let tap = reference.clone();
        thread::spawn(move || {
            if play(
                &id,
                &playback,
                &local,
                &epoch,
                rx,
                |mix| tap.push(generation, mix),
                || {
                    let _ = notify.send(Event::OutputReady { generation });
                },
            )
            .is_err()
            {
                let _ = notify.send(Event::OutputError { generation });
            }
        });
        Self {
            tx,
            game_epoch,
            volume,
            alerts,
            generation,
            reference,
        }
    }
    pub fn push(&self, p: Audio, gain: f32) {
        let _ = self
            .tx
            .try_send((p, gain, self.game_epoch.load(Ordering::Acquire)));
    }
    // Works even with a saturated packet queue. Never flush voices or alerts.
    pub(super) fn clear_game(&self) {
        self.game_epoch.fetch_add(1, Ordering::AcqRel);
    }
    pub fn volume(&self, v: Volume) {
        *self.volume.lock() = v;
    }
    pub(super) fn audition(&self, playback: Playback) {
        self.alerts.lock().audition(playback);
    }
    pub(super) fn alert(&self, cue: Sound, volume: f32) {
        self.alerts.lock().start(cue, volume);
    }
    pub(super) fn configure_alerts(&self, prefs: &SoundSettings) {
        self.alerts.lock().configure(prefs);
    }
    pub(super) fn playing_alert(&self) -> bool {
        self.alerts.lock().playing()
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
fn play(
    id: &str,
    volume: &Mutex<Volume>,
    alerts: &Mutex<alerts::Mixer>,
    game_epoch: &AtomicU64,
    rx: Receiver<(Audio, f32, u64)>,
    mut played: impl FnMut(&mut [[f32; 2]]),
    ready: impl FnOnce(),
) -> Result<()> {
    let mut tracks = HashMap::<(Id, u64), Track>::new();
    let mut playing_epoch = game_epoch.load(Ordering::Acquire);
    alerts::Mixer::prepare();
    render(id, ready, |mix| {
        let current = game_epoch.load(Ordering::Acquire);
        if current != playing_epoch {
            tracks.retain(|&(_, stream), _| stream == 0);
            playing_epoch = current;
        }
        loop {
            match rx.try_recv() {
                Ok((p, _, epoch)) if p.stream != 0 && epoch != playing_epoch => continue,
                Ok((p, gain, _)) => {
                    let track = tracks.entry((p.user, p.stream)).or_default();
                    track.gain = gain;
                    track.push(p);
                }
                Err(crossbeam_channel::TryRecvError::Disconnected) => return false,
                Err(_) => break,
            }
        }
        if mix.is_empty() {
            return true;
        }
        let vol = *volume.lock();
        tracks.retain(|&(_, stream), t| {
            t.mix(
                &mut *mix,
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
        // Auditions follow master output. Alerts have a separate level.
        // Both must reach the acoustic echo reference.
        alerts.lock().mix(mix, vol.preview);
        played(mix);
        true
    })
}

// The caller owns its samples. Private playback has no sender to a session.
#[cfg(windows)]
fn render(
    id: &str,
    ready: impl FnOnce(),
    mut fill: impl FnMut(&mut [[f32; 2]]) -> bool,
) -> Result<()> {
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
    let mut mix: Vec<[f32; 2]> = vec![];
    let mut pcm = vec![];
    audio.start_stream()?;
    ready();
    loop {
        let _ = handle.wait_for_event(80);
        let frames = audio.get_available_space_in_frames()? as usize;
        mix.clear();
        mix.resize(frames, [0.; 2]);
        if !fill(&mut mix) {
            break;
        }
        if frames == 0 {
            continue;
        }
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
    #[cfg(windows)]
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
    fn mic_level_scales_the_next_block_in_place_without_clipping_or_touching_stereo() {
        let control = VoiceControl::new(Processing::DIRECT, Reference::default());
        let mut blocks = Blocks::new(Some(control.clone()));
        let raw = 0.2f32.to_le_bytes().repeat(FRAMES);
        blocks.feed(&raw, Default::default(), |_, _| {});
        for (gain, expected) in [(0., 0.), (1., 0.2), (2., 0.4), (0.5, 0.1), (f32::NAN, 0.)] {
            control.set_volume(gain);
            let mut count = 0;
            blocks.feed(&raw, Default::default(), |adjusted, dry| {
                assert!(adjusted.iter().all(|s| *s == expected));
                assert!(dry.iter().all(|s| *s == 0.2));
                count += 1;
            });
            assert_eq!(count, 1);
        }
        control.set_volume(2.);
        let loud = (-0.9f32).to_le_bytes().repeat(FRAMES);
        blocks.feed(&loud, Default::default(), |_, _| {});
        blocks.feed(&loud, Default::default(), |adjusted, _| {
            assert!(adjusted.iter().all(|s| *s == -1.));
        });
    }

    #[test]
    fn master_output_scales_both_tracks_without_changing_the_balance() {
        let balance = Volume {
            preview: 1.,
            voice: 0.5,
            game: 0.25,
        };
        assert_eq!(balance.with_output(1.), balance);
        for gain in [0., 0.2, 1., 2.] {
            let vol = balance.with_output(gain);
            assert_eq!(vol.preview, gain);
            let mut mix = [[0.; 2]; FRAMES];
            for (stream, level) in [(0, vol.voice), (1, vol.game)] {
                let mut track = Track::default();
                track.push(block(stream));
                track.push(block(stream));
                track.mix(&mut mix, level);
            }
            // The test voice is +0.5 mono, the game is (+0.5, -0.5).
            for [left, right] in mix {
                assert!((left - 0.375 * gain).abs() < 0.00001);
                assert!((right - 0.125 * gain).abs() < 0.00001);
            }
        }
        assert_eq!(balance.with_output(3.), balance.with_output(2.));
        assert_eq!(balance.with_output(-1.), balance.with_output(0.));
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
    fn stereo_loopback_stays_unfiltered_across_partial_reads() {
        let mut frames = Blocks::new(None);
        let mut packets = Packets::new(13);
        let stereo = [0.25_f32, -0.5]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>()
            .repeat(FRAMES);
        let mut result = vec![];
        for data in stereo.repeat(2).chunks(712) {
            frames.feed(data, Default::default(), |pcm, original| {
                assert_eq!(pcm, original);
                result.push(packets.encode(pcm).unwrap());
            });
        }
        assert_eq!(result.len(), 2);
        for packet in result {
            assert_eq!(packet.stream, 13);
            assert_eq!(packet.data.len(), FRAMES * 4);
            assert!(
                packet
                    .data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| *p == [255, 31, 1, 192])
            );
        }
    }

    #[test]
    fn switches_on_the_existing_mic_and_discards_a_discontinuous_tail() {
        let enabled = VoiceControl::new(Processing::DIRECT, Reference::default());
        let mut frames = Blocks::new(Some(enabled.clone()));
        let mut packets = Packets::new(0);
        let raw = 0.25_f32.to_le_bytes().repeat(FRAMES);
        let mut peaks = vec![];
        let mut send = |data: &[f32], _: &[f32]| {
            let packet = packets.encode(data).unwrap();
            assert_eq!(packet.stream, 0);
            assert_eq!(packet.data.len(), FRAMES * 2);
            peaks.push(peak(&packet));
        };
        for data in raw.repeat(2).chunks(508) {
            frames.feed(data, Default::default(), &mut send);
        }
        enabled.set(Processing {
            isolation: true,
            ..Processing::DIRECT
        });
        frames.feed(&raw.repeat(4), Default::default(), &mut send);
        enabled.set(Processing::DIRECT);
        frames.feed(&raw.repeat(2), Default::default(), &mut send);
        frames.feed(&raw[..48], Default::default(), &mut send);
        frames.feed(
            &raw,
            BufferFlags {
                data_discontinuity: true,
                silent: true,
            },
            &mut send,
        );
        frames.feed(&raw, Default::default(), &mut send);
        assert_eq!(frames.used, 0);
        assert_eq!(peaks.len(), 10);
        assert_eq!(peaks[0], 0.);
        assert_eq!(peaks[1], 8191. / 32768.);
        assert!(peaks.iter().all(|p| p.is_finite()));
        assert_eq!(peaks[7], peaks[1]);
        assert_eq!(peaks[8..], [0., 0.]);
    }

    #[test]
    fn invalid_samples_never_poison_the_filter_and_pauses_resume_immediately() {
        let mut frames = Blocks::new(None);
        let data = [f32::INFINITY, f32::NAN, -1.5, 1.5]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>()
            .repeat(FRAMES / 2);
        frames.feed(&data, Default::default(), |block, _| {
            assert!(
                block
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| *p == [0., 0., -1., 1.])
            );
        });
        let mut packets = Packets::new(0);
        for i in 1..=500 {
            assert_eq!(packets.encode(&[0.; FRAMES]).is_some(), i < 12);
        }
        assert!(packets.encode(&[0.0001; FRAMES]).is_some());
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
    #[cfg(windows)]
    fn wasapi_own_process() {
        own_process(String::new());
    }

    #[test]
    #[ignore = "Precisa da saída do Windows. Volume zero e somente o próprio processo."]
    #[cfg(windows)]
    fn wasapi_pinned_output() {
        let outputs = Devices::outputs()
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        let endpoint = outputs.get("").expect("Nenhuma saída padrão");
        assert!(!endpoint.id.is_empty());
        own_process(endpoint.id.clone());
    }

    #[cfg(windows)]
    fn own_process(id: String) {
        let (tx, rx) = bounded(128);
        let recorder = Recorder::start(Input::SelfTest, 78, tx.clone());
        let output = Output::start(
            id,
            Volume {
                preview: 0.,
                game: 0.,
                voice: 0.,
            },
            tx,
            Reference::default(),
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
