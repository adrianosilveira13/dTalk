//! Local microphone comparison. The audio stays on one short-lived worker.
//! Only commands, numeric levels and completion status cross the UI boundary.
use super::{
    FRAMES, Input, MIC_ACCESS, Processing, RATE, Reference, VoiceControl, processing::Gain, record,
    render,
};
use crossbeam_channel::{Receiver, Sender, TryRecvError, bounded};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

// Pause push-to-talk for the entire private comparison, including the gap
// between recording and playback. The device lock remains authoritative.
static TESTS: AtomicUsize = AtomicUsize::new(0);
pub(super) fn open() -> bool {
    TESTS.load(Relaxed) != 0
}

const LIMIT: usize = 8 * RATE;
const MAX_TIME: Duration = Duration::from_secs(8);
const BUSY: &str = "Silencie o microfone da chamada antes de testar.";
type Completion = Result<(), &'static str>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TestPhase {
    Recording,
    Ready,
    Playing,
}

struct Control {
    alive: AtomicBool,
    stop: AtomicBool,
    isolation: AtomicBool,
    volumes: parking_lot::Mutex<(f32, f32)>,
    peak: AtomicU32,
    position: AtomicUsize,
}

impl Control {
    fn active(&self) -> bool {
        self.alive.load(Relaxed) && !self.stop.load(Relaxed)
    }

    fn meter(&self, peak: f32, position: usize) {
        let input = self.volumes.lock().0;
        self.peak
            .fetch_max((peak.abs() * input).min(1.).to_bits(), Relaxed);
        self.position.store(position, Relaxed);
    }

    // Keep a single unscaled A/B sample. The level display measures input
    // only. Headphone volume affects playback, never the stored voice.
    fn adjust_playback(&self, mix: &mut [[f32; 2]]) {
        let (input, output) = *self.volumes.lock();
        for frame in mix {
            let mic = (frame[0] * input).clamp(-1., 1.);
            *frame = [(mic * output).clamp(-1., 1.); 2];
        }
    }
}

pub struct MicTest {
    control: Arc<Control>,
    listen: Sender<()>,
    result: Receiver<Completion>,
    phase: TestPhase,
}

impl Drop for MicTest {
    fn drop(&mut self) {
        // Disconnecting the command sender also wakes an idle sample.
        self.control.alive.store(false, Relaxed);
        TESTS.fetch_sub(1, Relaxed);
    }
}

impl MicTest {
    pub fn start(
        input: String,
        output: String,
        settings: Processing,
        reference: Reference,
    ) -> Self {
        Self::spawn(
            settings.isolation,
            move |sample, control| sample.capture(input, control, settings, reference),
            move |sample, control| sample.play(&output, control),
        )
    }

    fn spawn(
        isolation: bool,
        capture: impl FnOnce(&mut Sample, &Control) -> Completion + Send + 'static,
        playback: impl Fn(&Sample, &Control) -> Completion + Send + 'static,
    ) -> Self {
        TESTS.fetch_add(1, Relaxed);
        let control = Arc::new(Control {
            alive: AtomicBool::new(true),
            stop: AtomicBool::new(false),
            isolation: AtomicBool::new(isolation),
            volumes: parking_lot::Mutex::new((1., 1.)),
            peak: AtomicU32::new(0),
            position: AtomicUsize::new(0),
        });
        let (listen, commands) = bounded(1);
        let (finished, result) = bounded(1);
        let worker = control.clone();
        let _ = thread::Builder::new()
            .name("moxim-teste-microfone".into())
            .spawn(move || {
                let mut sample = Sample::new();
                let captured = capture(&mut sample, &worker);
                if finished.send(captured).is_err() || captured.is_err() {
                    return;
                }
                while commands.recv().is_ok() && worker.alive.load(Relaxed) {
                    let played = playback(&sample, &worker);
                    if finished.send(played).is_err() || played.is_err() {
                        break;
                    }
                }
            });
        Self {
            control,
            listen,
            result,
            phase: TestPhase::Recording,
        }
    }

    // Exercise the dialog, the real filter and the same sample worker in QA.
    // No audio endpoint is opened and the output is discarded.
    #[cfg(debug_assertions)]
    pub fn synthetic(settings: Processing) -> Self {
        Self::spawn(
            settings.isolation,
            move |sample, control| {
                let mut filter = super::processing::Pipeline::new(VoiceControl::new(
                    Processing {
                        isolation: true,
                        ..settings
                    },
                    Reference::default(),
                ));
                let mut gain = Gain::default();
                for n in 0..LIMIT / FRAMES {
                    if !control.active() {
                        break;
                    }
                    let raw =
                        std::array::from_fn(|i| ((n * FRAMES + i) as f32 * 0.038).sin() * 0.25);
                    filter.process(&raw, |clean, dry| {
                        sample.compare(control, clean, dry, &mut gain, settings.gain)
                    });
                    thread::sleep(Duration::from_millis(10));
                }
                Ok(())
            },
            |sample, control| {
                let mut pos = 0;
                let mut gain = f32::from(control.isolation.load(Relaxed));
                while control.active() && pos + FRAMES < sample.0.len() {
                    let peak = sample.fill(
                        &mut [[0.; 2]; FRAMES],
                        &mut pos,
                        &mut gain,
                        control.isolation.load(Relaxed),
                    );
                    control.meter(peak, pos);
                    thread::sleep(Duration::from_millis(10));
                }
                Ok(())
            },
        )
    }

    #[cfg(debug_assertions)]
    pub fn phase(&self) -> TestPhase {
        self.phase
    }

    pub fn poll(&mut self, isolation: bool) -> Result<(TestPhase, f32, f32), &'static str> {
        self.control.isolation.store(isolation, Relaxed);
        match self.result.try_recv() {
            Ok(done) => {
                done?;
                self.phase = TestPhase::Ready;
            }
            Err(TryRecvError::Disconnected) => return Err("Não foi possível testar o microfone."),
            Err(TryRecvError::Empty) => {}
        }
        let level = f32::from_bits(self.control.peak.swap(0, Relaxed));
        let seconds = self.control.position.load(Relaxed) as f32 / RATE as f32;
        Ok((self.phase, level, seconds))
    }

    pub fn set_volumes(&self, input: f32, output: f32) {
        *self.control.volumes.lock() = (super::bounded_gain(input), super::bounded_gain(output));
    }

    pub fn finish_or_listen(&mut self) {
        if self.phase == TestPhase::Ready {
            self.control.position.store(0, Relaxed);
            self.control.stop.store(false, Relaxed);
            if self.listen.try_send(()).is_ok() {
                self.phase = TestPhase::Playing;
            }
        } else {
            self.control.stop.store(true, Relaxed);
        }
    }
}

// The signal in the second column trails the original by one frame.
// Align them before toggling to avoid repeating or skipping speech.
struct Sample(Zeroizing<Vec<[f32; 2]>>);
impl Sample {
    fn new() -> Self {
        Self(Zeroizing::new(Vec::with_capacity(LIMIT)))
    }

    fn append(&mut self, raw: &[f32], clean: &[f32]) {
        let remaining = LIMIT.saturating_sub(self.0.len());
        self.0
            .extend(raw.iter().zip(clean).take(remaining).map(|(&a, &b)| [a, b]));
    }

    fn store(&mut self, control: &Control, clean: &[f32], raw: &[f32]) {
        self.append(raw, clean);
        let data = if control.isolation.load(Relaxed) {
            clean
        } else {
            raw
        };
        let peak = data.iter().fold(0f32, |v, s| v.max(s.abs()));
        control.meter(peak, self.0.len());
    }

    fn compare(
        &mut self,
        control: &Control,
        clean: &[f32],
        dry: &[f32],
        gain: &mut Gain,
        enabled: bool,
    ) {
        // Keep the same gain policy on both paths without sharing AGC history.
        let mut block = *dry.first_chunk::<FRAMES>().unwrap();
        gain.apply(&mut block, enabled);
        self.store(control, clean, &block);
    }

    fn capture(
        &mut self,
        input: String,
        control: &Control,
        settings: Processing,
        reference: Reference,
    ) -> Completion {
        let _access = MIC_ACCESS
            .try_write_for(Duration::from_millis(200))
            .ok_or(BUSY)?;
        let until = Instant::now() + MAX_TIME;
        // Keep both versions even if the switch starts off. Neither one is sent.
        let source = Input::Mic(
            input,
            VoiceControl::new(
                Processing {
                    isolation: true,
                    ..settings
                },
                reference,
            ),
        );
        let mut gain = Gain::default();
        record(
            source,
            || control.active() && control.position.load(Relaxed) < LIMIT && Instant::now() < until,
            |clean, dry| self.compare(control, clean, dry, &mut gain, settings.gain),
        )
        .map_err(|_| "Confira a entrada e as permissões do sistema.")?;
        if self.0.len() <= FRAMES {
            return Err("Amostra curta demais. Tente falar por alguns segundos.");
        }
        Ok(())
    }

    fn play(&self, output: &str, control: &Control) -> Completion {
        let _access = MIC_ACCESS.try_write().ok_or(BUSY)?;
        let mut pos = 0;
        let mut blend = f32::from(control.isolation.load(Relaxed));
        let until = Instant::now() + MAX_TIME + Duration::from_secs(2);
        let mut drain = None;
        render(
            output,
            || {},
            |mix| {
                if !control.active() || Instant::now() >= until {
                    return false;
                }
                if let Some(deadline) = drain {
                    return Instant::now() < deadline;
                }
                let enabled = control.isolation.load(Relaxed);
                let peak = self.fill(mix, &mut pos, &mut blend, enabled);
                control.adjust_playback(mix);
                control.meter(peak, pos);
                if pos + FRAMES >= self.0.len() {
                    // Let the endpoint finish its last buffer before closing.
                    drain = Some(Instant::now() + Duration::from_millis(80));
                }
                true
            },
        )
        .map_err(|_| "Confira a saída de áudio selecionada.")
    }

    fn fill(&self, mix: &mut [[f32; 2]], pos: &mut usize, blend: &mut f32, enabled: bool) -> f32 {
        let mut peak = 0f32;
        let step = if enabled { 1. } else { -1. } / FRAMES as f32;
        for frame in mix {
            let Some(wet) = self.0.get(*pos + FRAMES) else {
                break;
            };
            *blend = (*blend + step).clamp(0., 1.);
            let dry = self.0[*pos][0];
            let value = dry * (1. - *blend) + wet[1] * *blend;
            *frame = [value; 2];
            peak = peak.max(value.abs());
            *pos += 1;
        }
        peak
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_keeps_silence_aligns_both_versions_and_fades() {
        let mut sample = Sample::new();
        let zero = [0.; FRAMES];
        let one = [1.; FRAMES];
        sample.append(&one, &zero);
        sample.append(&zero, &[0.25; FRAMES]);
        sample.append(&one, &zero);
        sample.append(&zero, &[0.5; FRAMES]);
        let mut pos = 0;
        let mut gain = 1.;
        let mut out = [[0.; 2]; FRAMES];
        assert_eq!(sample.fill(&mut out, &mut pos, &mut gain, true), 0.25);
        assert!(out.iter().all(|v| *v == [0.25; 2]));
        assert_eq!(sample.fill(&mut out, &mut pos, &mut gain, true), 0.);
        sample.fill(&mut out, &mut pos, &mut gain, false);
        assert!(out[0][0] > 0.5 && out[0][0] < 0.51 && out[FRAMES - 1][0] > 0.99);
        assert_eq!(pos, 3 * FRAMES);
        let mut dry = [[0.; 2]; FRAMES + 5];
        sample.fill(&mut dry, &mut 0, &mut 0., false);
        assert!(dry[..FRAMES].iter().all(|v| *v == [1.; 2]));
        assert!(dry[FRAMES..].iter().all(|v| *v == [0.; 2]));
    }

    #[test]
    fn call_and_private_test_cannot_share_the_microphone() {
        let _exclusive = super::super::TEST_CALLS.write();
        let _live = MIC_ACCESS.read();
        let mut test = MicTest::start(
            "invalid-test-device".into(),
            String::new(),
            Processing::FOCUSED,
            Reference::default(),
        );
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match test.poll(true) {
                Ok((TestPhase::Recording, ..)) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(10))
                }
                result => {
                    assert_eq!(result, Err(BUSY));
                    break;
                }
            }
        }
    }

    #[test]
    fn meter_responds_to_stop_and_replay_and_closing_ends_the_worker() {
        let _exclusive = super::super::TEST_CALLS.write();
        let mut test = MicTest::spawn(
            true,
            |sample, control| {
                sample.store(control, &[0.5; FRAMES], &[1.; FRAMES]);
                while control.active() {
                    thread::yield_now()
                }
                Ok(())
            },
            |_, control| {
                while control.active() {
                    thread::yield_now()
                }
                Ok(())
            },
        );
        let control = test.control.clone();
        let deadline = Instant::now() + Duration::from_secs(3);
        while control.position.load(Relaxed) == 0 {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        assert_eq!(test.poll(true), Ok((TestPhase::Recording, 0.5, 0.01)));
        test.finish_or_listen();
        while test.poll(true).unwrap().0 != TestPhase::Ready {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        test.finish_or_listen();
        assert_eq!(test.poll(false).unwrap().0, TestPhase::Playing);
        assert!(!control.isolation.load(Relaxed));
        drop(test);
        assert!(!control.active());
        while Arc::strong_count(&control) > 1 {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
    }

    #[test]
    #[ignore = "Requires the default audio output, plays silence only"]
    fn wasapi_preview_plays_the_whole_sample_twice() {
        let _exclusive = super::super::TEST_CALLS.write();
        let mut test = MicTest::spawn(
            false,
            |sample, _| {
                for _ in 0..25 {
                    sample.append(&[0.; FRAMES], &[0.; FRAMES]);
                }
                Ok(())
            },
            |sample, control| sample.play("", control),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        for isolation in [false, true] {
            while test.poll(isolation).unwrap().0 != TestPhase::Ready {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(10));
            }
            test.finish_or_listen();
            let mut locked = false;
            while test.poll(isolation).unwrap().0 == TestPhase::Playing {
                assert!(Instant::now() < deadline);
                locked |= super::super::testing();
                thread::sleep(Duration::from_millis(10));
            }
            assert!(locked);
            assert_eq!(test.control.position.load(Relaxed), 24 * FRAMES);
        }
    }

    #[test]
    fn preview_meter_is_independent_of_playback_and_keeps_the_original_sample() {
        let _exclusive = super::super::TEST_CALLS.write();
        let mut test = MicTest::spawn(false, |_, _| Ok(()), |_, _| Ok(()));
        let mut sample = Sample::new();
        sample.append(&[0.75; FRAMES], &[0.25; FRAMES]);
        sample.append(&[0.75; FRAMES], &[0.25; FRAMES]);
        for (filtered, input, output, expected_peak, expected_output) in [
            (true, 0., 2., 0., 0.),
            (true, 1., 0., 0.25, 0.),
            (true, 2., 0.5, 0.5, 0.25),
            (true, 2., 2., 0.5, 1.),
            (false, 2., 0.5, 1., 0.5),
            (true, 1., 1., 0.25, 0.25),
        ] {
            test.set_volumes(input, output);
            let mut mix = [[0.; 2]; FRAMES];
            let mut blend = f32::from(filtered);
            let peak = sample.fill(&mut mix, &mut 0, &mut blend, filtered);
            test.control.adjust_playback(&mut mix);
            test.control.meter(peak, FRAMES);
            assert_eq!(test.poll(filtered).unwrap().1, expected_peak);
            assert!(mix.iter().all(|frame| *frame == [expected_output; 2]));
        }
    }

    #[test]
    fn sample_is_bounded_even_if_the_ui_stalls() {
        let mut sample = Sample::new();
        for _ in 0..810 {
            sample.append(&[0.; FRAMES], &[0.; FRAMES]);
        }
        assert_eq!(sample.0.len(), LIMIT);
    }
}
