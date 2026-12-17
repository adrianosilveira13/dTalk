//! Optional local advice for encoders. No remote request or identity is
//! included. A single slow recipient cannot force a group quality change.
use room_model::Quality;
use std::time::{Duration, Instant};

/// Estimate for one copy of a broadcast, valid only for the named stream.
/// The application decides if and when to replace the encoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoPressure {
    pub stream: u64,
    pub admitted_kbps: u32,
}

impl VideoPressure {
    /// Step down conservatively. Leave headroom for voice, acknowledgements,
    /// control, retransmissions and keyframe peaks. Never raise a user limit.
    pub fn lower_target(
        self,
        stream: u64,
        mut quality: Quality,
        current_kbps: u32,
    ) -> Option<(Quality, u32)> {
        if self.stream != stream || !quality.valid() || current_kbps <= 750 {
            return None;
        }
        let cap = self
            .admitted_kbps
            .min(current_kbps)
            .min(quality.max_mbps() * 1000)
            * 3
            / 4;
        let kbps = [
            12_000, 9000, 7000, 6000, 5000, 4000, 3200, 2500, 1800, 1300, 950,
        ]
        .into_iter()
        .find(|&value| value <= cap)
        .unwrap_or(750);
        if kbps < 8500 {
            quality.height = quality.height.min(1080);
        }
        if kbps < 4800 {
            quality.height = 720;
        }
        if kbps < 2500 {
            quality.fps = 30;
        }
        Some((quality, kbps))
    }
}

#[derive(Default)]
pub(crate) struct Backlog {
    first: Option<Instant>,
    last: Option<Instant>,
    misses: u32,
    admitted: u64,
    at_last_miss: u64,
}

impl Backlog {
    pub fn queued(&mut self, size: usize) {
        self.admitted = self.admitted.saturating_add(size as u64);
    }

    pub fn missed(&mut self, now: Instant) {
        if self
            .last
            .is_none_or(|last| now.duration_since(last) > Duration::from_secs(4))
            || self
                .first
                .is_some_and(|first| now.duration_since(first) >= Duration::from_secs(9))
        {
            *self = Self {
                first: Some(now),
                ..Default::default()
            };
        }
        self.at_last_miss = self.admitted;
        self.last = Some(now);
        self.misses += 1;
    }

    pub fn estimate(&self, now: Instant, last_contact: Instant) -> Option<u32> {
        let first = self.first?;
        let last = self.last?;
        let span = last.duration_since(first);
        if self.misses < 3
            || span < Duration::from_millis(1400)
            || now.duration_since(last) > Duration::from_secs(2)
            || last_contact <= first
            || now.duration_since(last_contact) > Duration::from_secs(2)
        {
            return None;
        }
        Some(
            (self.at_last_miss.saturating_mul(8) / span.as_millis() as u64).min(u64::from(u32::MAX))
                as u32,
        )
    }
}

pub(crate) fn majority(stream: u64, roots: usize, mut rates: Vec<u32>) -> Option<VideoPressure> {
    if rates.len() <= roots / 2 {
        return None;
    }
    // Use the middle affected path. One outlier must not set the ceiling.
    rates.sort_unstable();
    Some(VideoPressure {
        stream,
        admitted_kbps: rates[rates.len() / 2],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_departed_or_single_link_pressure_does_not_lower_the_group() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut b = Backlog::default();
        for ms in [0, 1000] {
            b.missed(at(ms));
            b.queued(500_000);
            assert_eq!(b.estimate(at(ms), at(ms)), None);
        }
        b.missed(at(2000));
        assert_eq!(b.estimate(at(2000), start), None);
        assert_eq!(b.estimate(at(2000), at(1900)), Some(4000));
        assert_eq!(b.estimate(at(4800), at(4700)), None);
        b.missed(at(8500));
        assert_eq!(b.estimate(at(8500), at(8500)), None);
        assert_eq!(majority(5, 2, vec![500]), None);
        let hint = majority(5, 3, vec![4000, 500]).unwrap();
        assert_eq!(hint.admitted_kbps, 4000);
    }

    #[test]
    fn one_stream_can_step_down_without_raising_frame_rate_or_resolution() {
        let advice = VideoPressure {
            stream: 13,
            admitted_kbps: 1800,
        };
        let q = Quality::default();
        assert!(advice.lower_target(14, q, 8000).is_none());
        assert_eq!(
            advice.lower_target(13, q, 8000),
            Some((
                Quality {
                    height: 720,
                    fps: 30
                },
                1300
            ))
        );
        let low = Quality {
            height: 720,
            fps: 30,
        };
        let high = VideoPressure {
            stream: 13,
            admitted_kbps: 12000,
        };
        assert_eq!(high.lower_target(13, low, 3000), Some((low, 1800)));
        assert!(high.lower_target(13, low, 750).is_none());
    }
}
