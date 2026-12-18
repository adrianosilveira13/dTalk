//! Capture-only effects. The echo reference is the mix that Manga renders,
//! after all per-track gains. No Windows loopback or other apps are involved.
use super::{FRAMES, RATE, voice};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sonora::{
    AudioProcessing, Config, StreamConfig,
    config::{AdaptiveDigital, GainController2},
};
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicU8, AtomicU32, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

type Block = [f32; FRAMES];

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Processing {
    pub isolation: bool,
    pub echo: bool,
    pub gain: bool,
}

impl Processing {
    pub const FOCUSED: Self = Self {
        isolation: true,
        echo: true,
        gain: true,
    };
    pub const DIRECT: Self = Self {
        isolation: false,
        echo: false,
        gain: false,
    };

    fn bits(self) -> u8 {
        u8::from(self.isolation) | (u8::from(self.echo) << 1) | (u8::from(self.gain) << 2)
    }
}

// Apply a complete profile atomically at the next frame boundary. The worker
// that processes the samples owns all DSP state, including during a preview.
#[derive(Clone)]
pub struct VoiceControl {
    current: Arc<CaptureSettings>,
    pub reference: Reference,
}

struct CaptureSettings {
    flags: AtomicU8,
    volume: AtomicU32,
}

impl VoiceControl {
    pub fn new(settings: Processing, reference: Reference) -> Self {
        Self {
            current: Arc::new(CaptureSettings {
                flags: AtomicU8::new(settings.bits()),
                volume: AtomicU32::new(1f32.to_bits()),
            }),
            reference,
        }
    }

    pub fn set(&self, settings: Processing) {
        self.current.flags.store(settings.bits(), Relaxed);
    }

    pub fn set_volume(&self, gain: f32) {
        self.current
            .volume
            .store(super::bounded_gain(gain).to_bits(), Relaxed);
    }

    pub(crate) fn volume(&self) -> f32 {
        f32::from_bits(self.current.volume.load(Relaxed))
    }

    fn settings(&self) -> Processing {
        let flags = self.current.flags.load(Relaxed);
        Processing {
            isolation: flags & 1 != 0,
            echo: flags & 2 != 0,
            gain: flags & 4 != 0,
        }
    }
}

// One short queue per call. Render callbacks need not be multiples of 10 ms.
// Neither thread waits for the other to perform DSP or access the device.
#[derive(Default, Clone)]
pub struct Reference(Arc<Mutex<Buffer>>);

#[derive(Default)]
struct Buffer {
    output: Option<u64>,
    reader: Option<u64>,
    samples: VecDeque<f32>,
    updated: Option<Instant>,
}

const CAPACITY: usize = 6 * FRAMES;

impl Reference {
    pub(super) fn connect(&self, generation: u64) {
        let mut buffer = self.0.lock();
        buffer.samples.clear();
        buffer.output = Some(generation);
        buffer.updated = None;
    }

    pub(super) fn disconnect(&self, generation: u64) {
        let mut buffer = self.0.lock();
        if buffer.output == Some(generation) {
            buffer.output = None;
            buffer.samples.clear();
        }
    }

    // A new recorder must not start behind audio played while muted.
    // Invalidate the old reader even if its WASAPI thread is still exiting.
    fn subscribe(&self) -> Reader {
        let generation = crate::core::random_id();
        let mut buffer = self.0.lock();
        buffer.samples = VecDeque::with_capacity(CAPACITY);
        buffer.reader = Some(generation);
        Reader {
            reference: self.clone(),
            generation,
        }
    }

    pub(super) fn push(&self, generation: u64, mix: &[[f32; 2]]) {
        let mut buffer = self.0.lock();
        if buffer.output != Some(generation) || buffer.reader.is_none() || mix.is_empty() {
            return;
        }
        buffer.expire();
        let mix = &mix[mix.len().saturating_sub(CAPACITY)..];
        let overflow = (buffer.samples.len() + mix.len()).saturating_sub(CAPACITY);
        buffer.samples.drain(..overflow);
        buffer.samples.extend(
            mix.iter()
                .map(|[l, r]| 0.5 * (l.clamp(-1., 1.) + r.clamp(-1., 1.))),
        );
        buffer.updated = Some(Instant::now());
    }
}

struct Reader {
    reference: Reference,
    generation: u64,
}

impl Drop for Reader {
    fn drop(&mut self) {
        let mut buffer = self.reference.0.lock();
        if buffer.reader == Some(self.generation) {
            buffer.reader = None;
            buffer.samples = VecDeque::new();
        }
    }
}

impl Reader {
    fn read(&self, block: &mut Block) -> Option<u64> {
        let mut buffer = self.reference.0.lock();
        if buffer.reader != Some(self.generation) {
            block.fill(0.);
            return None;
        }
        buffer.expire();
        if buffer.samples.len() >= FRAMES {
            for (out, sample) in block.iter_mut().zip(buffer.samples.drain(..FRAMES)) {
                *out = sample;
            }
        } else {
            block.fill(0.);
        }
        buffer.output
    }
}

impl Buffer {
    fn expire(&mut self) {
        if self
            .updated
            .is_some_and(|t| t.elapsed() > Duration::from_millis(100))
        {
            self.samples.clear();
            self.updated = None;
        }
    }
}

fn processor(config: Config) -> AudioProcessing {
    let mono = StreamConfig::new(RATE as u32, 1);
    AudioProcessing::builder()
        .config(config)
        .capture_config(mono)
        .render_config(mono)
        .build()
}

fn capture(apm: &mut AudioProcessing, block: &mut Block) {
    let mut dest = [0.; FRAMES];
    if apm.process_capture_f32(&[block], &mut [&mut dest]).is_ok()
        && dest.iter().all(|s| s.is_finite())
    {
        *block = dest;
    }
}

#[derive(Default)]
pub(super) struct Gain(Option<AudioProcessing>);

impl Gain {
    pub fn apply(&mut self, block: &mut Block, enabled: bool) {
        if !enabled {
            self.0 = None;
            return;
        }
        // No changes to the Windows microphone level. Keep startup gain low
        // and leave headroom for people who speak close to the microphone.
        let agc = self.0.get_or_insert_with(|| {
            processor(Config {
                gain_controller2: Some(GainController2 {
                    adaptive_digital: Some(AdaptiveDigital {
                        initial_gain_db: 3.,
                        max_gain_db: 18.,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            })
        });
        capture(agc, block);
    }
}

#[derive(Default)]
struct Echo {
    reader: Option<Reader>,
    output: Option<u64>,
    apm: Option<AudioProcessing>,
}

impl Echo {
    fn apply(&mut self, block: &mut Block, reference: &Reference, enabled: bool) {
        let mut render = [0.; FRAMES];
        let output = if enabled {
            self.reader
                .get_or_insert_with(|| reference.subscribe())
                .read(&mut render)
        } else {
            self.reader = None;
            None
        };
        if self.output != output {
            self.output = output;
            self.apm = output.map(|_| {
                processor(Config {
                    echo_canceller: Some(Default::default()),
                    ..Default::default()
                })
            });
        }
        if let Some(apm) = &mut self.apm
            && apm
                .process_render_f32(&[&render], &mut [&mut [0.; FRAMES]])
                .is_ok()
        {
            capture(apm, block);
        }
    }
}

pub(super) struct Pipeline {
    control: VoiceControl,
    echo: Echo,
    noise: Option<voice::Filter>,
    delay: Block,
    gain: Gain,
}

impl Pipeline {
    pub fn new(control: VoiceControl) -> Self {
        Self {
            control,
            echo: Echo::default(),
            noise: None,
            delay: [0.; FRAMES],
            gain: Gain::default(),
        }
    }

    pub fn reset(&mut self) {
        self.echo = Echo::default();
        if let Some(filter) = &mut self.noise {
            filter.reset();
        }
        self.delay.fill(0.);
        self.gain = Gain::default();
    }

    // The second signal is for private A/B comparison only. It has the same
    // echo path, without the noise stage's single frame of latency.
    pub fn process(&mut self, input: &Block, mut emit: impl FnMut(&[f32], &[f32])) {
        let settings = self.control.settings();
        let mut dry = *input;
        self.echo
            .apply(&mut dry, &self.control.reference, settings.echo);
        let mut block = dry;
        if settings.isolation && self.noise.is_none() {
            let mut filter = voice::Filter::new();
            filter.process(&mut self.delay, false);
            self.noise = Some(filter);
        }
        if let Some(filter) = &mut self.noise {
            filter.process(&mut block, settings.isolation);
        } else {
            // Preserve alignment even when the call starts in direct mode.
            std::mem::swap(&mut block, &mut self.delay);
        }
        self.gain.apply(&mut block, settings.gain);
        // Manual level comes last so AGC cannot compensate for the user's choice.
        let volume = self.control.volume();
        for sample in &mut block {
            *sample = (*sample * volume).clamp(-1., 1.);
        }
        emit(&block, &dry);
    }
}
