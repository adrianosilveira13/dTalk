//! Rumble protection before speech enhancement. A low-frequency detector
//! raises the high-pass corner only during gusts. No lookahead or voice gate.
use super::{FRAMES, RATE};
use std::f32::consts::PI;

// Two state-variable sections form a fourth-order Butterworth response.
// The integrator states stay continuous when the cutoff changes.
#[derive(Default)]
struct Section {
    band: f32,
    low: f32,
}

impl Section {
    #[inline]
    fn sample(&mut self, x: f32, g: f32, damping: f32) -> (f32, f32) {
        let high = (x - self.low - (damping + g) * self.band) / (1. + g * (damping + g));
        let band = self.band + g * high;
        let low = self.low + g * band;
        self.band = band + g * high;
        self.low = low + g * band;
        (high, low)
    }
}

const FIRST: f32 = 1.847759;
const SECOND: f32 = 0.76536685;
fn coefficient(hz: f32) -> f32 {
    (PI * hz / RATE as f32).tan()
}

#[derive(Default)]
pub(super) struct Wind {
    detect: [Section; 2],
    reject: [Section; 2],
    bass: f32,
    total: f32,
    strength: f32,
}

impl Wind {
    pub(super) fn process(&mut self, block: &mut [f32; FRAMES]) {
        let g = coefficient(76.);
        let (mut bass, mut total) = (0., 0.);
        for sample in &mut *block {
            if !sample.is_finite() {
                *sample = 0.;
            }
            let low = self.detect[0].sample(*sample, g, FIRST).1;
            let sub = self.detect[1].sample(low, g, SECOND).1;
            bass += sub * sub;
            total += *sample * *sample;
        }
        // Measure across several periods. A low voice still has harmonics
        // above the detector band. Avoid chasing a short pause between words.
        self.bass += 0.25 * (bass - self.bass);
        self.total += 0.25 * (total - self.total);
        let ratio = self.bass / (self.total + FRAMES as f32 * 1e-6);
        let target = ((ratio - 0.14) / 0.48).clamp(0., 1.);
        let rate = if target > self.strength { 0.52 } else { 0.045 };
        let mut corner = coefficient(68. + 132. * self.strength);
        self.strength += rate * (target - self.strength);
        let step = (coefficient(68. + 132. * self.strength) - corner) / FRAMES as f32;
        for sample in block {
            corner += step;
            let high = self.reject[0].sample(*sample, corner, FIRST).0;
            *sample = self.reject[1].sample(high, corner, SECOND).0.clamp(-1., 1.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn measure(freq: f32) -> f32 {
        let mut wind = Wind::default();
        let (mut before, mut after) = (0., 0.);
        for n in 0..100 {
            let mut frame = std::array::from_fn(|i| {
                let t = (n * FRAMES + i) as f32 / RATE as f32;
                0.1 * (TAU * freq * t).sin()
            });
            let input = frame.iter().map(|s| s * s).sum::<f32>();
            wind.process(&mut frame);
            if n > 20 {
                before += input;
                after += frame.iter().map(|s| s * s).sum::<f32>();
            }
        }
        10. * (after / before).log10()
    }

    #[test]
    fn rumble_is_attenuated_without_cutting_clean_speech_harmonics() {
        for hz in [30., 50., 70., 105., 140., 220., 600., 3100.] {
            let db = measure(hz);
            eprintln!("{hz} Hz: {db:.2} dB");
            if hz <= 70. {
                assert!(db < -25.);
            } else {
                assert!(db.abs() < 0.6);
            }
        }
    }

    #[test]
    fn changes_are_bounded_and_recover_from_silence_and_invalid_samples() {
        let mut wind = Wind::default();
        for i in 0..200 {
            let mut block = [if i % 2 == 0 { 1. } else { -1. }; FRAMES];
            block[5] = f32::NAN;
            block[19] = f32::INFINITY;
            wind.process(&mut block);
            assert!(block.iter().all(|s| s.is_finite() && s.abs() <= 1.));
        }
        assert!(wind.strength > 0.6);
        for _ in 0..240 {
            wind.process(&mut [0.; FRAMES]);
        }
        assert!(wind.strength < 0.01);
    }
}
