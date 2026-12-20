//! One 10 ms frame of latency in all modes, including bypass. The stage fades
//! between aligned signals and can switch to the smaller RNNoise model if the
//! CPU cannot sustain DeepFilterNet3. Never gate speech on the VAD estimate.
use super::{Audio, FRAMES, wind::Wind};
use sew_noise::{
    Dfn3Layer, Mode, Stage, StageControl,
    dfn3::{Dfn3Model, WEIGHTS_BYTES, WEIGHTS_FILE},
};
use std::{
    path::Path,
    sync::{Arc, OnceLock},
    thread,
};

const _: () = assert!(sew_noise::FRAME == FRAMES && Stage::LATENCY == FRAMES);

fn load(path: &Path) -> Option<Arc<Dfn3Model>> {
    let info = path.symlink_metadata().ok()?;
    if !info.is_file() || info.len() != WEIGHTS_BYTES {
        return None;
    }
    // The loader checks the pinned SHA-256 before parsing and again as it reads.
    Dfn3Model::load(path).ok()
}

pub(super) struct Filter {
    stage: Stage,
    control: StageControl,
    wind: Wind,
}

impl Filter {
    // Start with RNNoise. Reading and warming DeepFilterNet3 must never
    // postpone the first syllable. Only immutable weights are shared across
    // calls, device changes and previews, never audio or model history.
    pub fn new() -> Self {
        static MODEL: OnceLock<Option<Arc<Dfn3Model>>> = OnceLock::new();
        let filter = Self::standard();
        let control = filter.stage.control();
        let _ = thread::Builder::new()
            .name("moxim-filtro".into())
            .spawn(move || {
                let model = MODEL.get_or_init(|| {
                    let path = std::env::current_exe().ok()?.with_file_name(WEIGHTS_FILE);
                    #[cfg(target_os = "macos")]
                    let path = if path.parent()?.ends_with("MacOS") {
                        path.parent()?
                            .parent()?
                            .join("Resources")
                            .join(WEIGHTS_FILE)
                    } else {
                        path
                    };
                    load(&path)
                });
                if let Some(model) = model {
                    // Attaching the model must not override a user's Off choice.
                    let _ = control.attach_dfn3(Dfn3Layer::new(model.clone()));
                }
            });
        filter
    }

    fn standard() -> Self {
        let stage = Stage::new();
        let control = stage.control();
        Self {
            stage,
            control,
            wind: Wind::default(),
        }
    }

    pub fn process(&mut self, block: &mut [f32; FRAMES], enabled: bool) {
        let target = if !enabled {
            Mode::Off
        } else if self.control.strong_available() {
            Mode::Strong
        } else {
            Mode::Standard
        };
        if self.stage.mode() != target {
            // If the stronger mode is unavailable, retain the running stage.
            let _ = self.stage.set_mode(target);
        }
        if enabled {
            self.wind.process(block);
        } else {
            self.wind = Wind::default();
        }
        self.stage.process(block);
    }

    pub fn reset(&mut self) {
        self.wind = Wind::default();
        self.stage.reset();
    }
}

/// Optional cleanup of a single decoded microphone. The smaller model
/// keeps the work bounded when several different people need filtering.
#[derive(Default)]
pub(in crate::media) struct Listening {
    active: Option<(Box<Filter>, std::time::Instant)>,
}

impl Listening {
    pub(in crate::media) fn reset(&mut self) {
        self.active = None;
    }

    pub(in crate::media) fn clean(&mut self, packet: &mut Audio) {
        if packet.stream != 0 || packet.data.len() != 2 * FRAMES {
            return;
        }
        let (filter, last) = self
            .active
            .get_or_insert_with(|| (Box::new(Filter::standard()), std::time::Instant::now()));
        if last.elapsed() > std::time::Duration::from_millis(100) {
            filter.reset();
        }
        *last = std::time::Instant::now();
        let pcm = Arc::make_mut(&mut packet.data).as_chunks_mut::<2>().0;
        let mut block = std::array::from_fn(|i| i16::from_le_bytes(pcm[i]) as f32 / 32768.);
        filter.process(&mut block, true);
        for (out, sample) in pcm.iter_mut().zip(block) {
            *out = ((sample * 32768.).round() as i16).to_le_bytes();
        }
        // These samples are exclusively for playback on this device.
        packet.opus = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(seed: &mut u32) -> [f32; FRAMES] {
        std::array::from_fn(|_| {
            *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *seed as i32 as f32 / i32::MAX as f32 * 0.05
        })
    }

    fn check_filter(filter: &mut Filter) {
        let mut seed = 42;
        let (mut input, mut output) = (0., 0.);
        for i in 0..150 {
            let raw = noise(&mut seed);
            let mut block = raw;
            filter.process(&mut block, true);
            assert!(block.iter().all(|x| x.is_finite()));
            if i > 50 {
                input += raw.iter().map(|x| x * x).sum::<f32>();
                output += block.iter().map(|x| x * x).sum::<f32>();
            }
        }
        assert!(output < input * 0.25, "input {input}, output {output}");
        let raw = noise(&mut seed);
        let mut block = raw;
        filter.process(&mut block, false);
        let mut silence = [0.; FRAMES];
        filter.process(&mut silence, false);
        assert_eq!(silence, raw);
        filter.process(&mut block, true);
        filter.reset();
        let mut clean = [0.; FRAMES];
        filter.process(&mut clean, true);
        assert!(clean.iter().all(|x| *x == 0.));
    }

    #[test]
    fn rnnoise_is_local_and_bypass_is_sample_aligned() {
        let mut filter = Filter::standard();
        assert_eq!(filter.stage.mode(), Mode::Standard);
        check_filter(&mut filter);
    }

    #[test]
    #[ignore = "Place the verified DeepFilterNet3 model next to the Windows test binary"]
    fn packaged_model_filters_and_resets() {
        use std::time::{Duration, Instant};
        let mut filter = Filter::new();
        let raw = noise(&mut 1);
        let mut input = raw;
        filter.process(&mut input, false);
        let start = Instant::now();
        while !filter.control.strong_available() {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "model unavailable"
            );
            thread::sleep(Duration::from_millis(5));
        }
        let mut block = [0.; FRAMES];
        filter.process(&mut block, false);
        assert_eq!(filter.stage.mode(), Mode::Off);
        assert_eq!(block, raw);
        filter.reset();
        check_filter(&mut filter);
        assert!(filter.stage.stats().model_blocks > 0);
        for _ in 0..5 {
            filter.process(&mut block, true);
        }
        assert_eq!(filter.stage.active(), Mode::Strong);
        filter.control.force_step_down();
        for _ in 0..5 {
            filter.process(&mut block, true);
        }
        assert_eq!(filter.stage.active(), Mode::Standard);
        assert!(filter.stage.stats().step_downs > 0);
    }
}
