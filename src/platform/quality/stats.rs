use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Congestion {
    Low,
    Possible,
    High,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Sample {
    pub up: Option<f64>,
    pub down: Option<f64>,
    pub latency: Option<f64>,
    pub jitter: Option<f64>,
    pub loss: Option<f64>,
    pub congestion: Option<Congestion>,
    pub https: bool,
}

pub(super) fn median(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable_by(f64::total_cmp);
    let i = sorted.len() / 2;
    let hi = *sorted.get(i)?;
    Some(if sorted.len().is_multiple_of(2) {
        (hi + sorted[i - 1]) / 2.
    } else {
        hi
    })
}

pub(super) fn throughput(bytes: usize, elapsed: Duration, warm_ms: f64) -> Option<f64> {
    // Only subtract a bounded part of the warm HTTPS round trip. Short
    // transfers are conservative estimates, not the link's nominal speed.
    let seconds = elapsed.as_secs_f64();
    if bytes == 0 || seconds < 0.001 {
        return None;
    }
    let overhead = (warm_ms / 1000.).clamp(0., seconds * 0.65);
    Some(8. * bytes as f64 / ((seconds - overhead) * 1_000_000.))
}

#[derive(Default)]
pub(super) struct Pings {
    pub received: Vec<f64>,
    pub missed: usize,
}

impl Pings {
    pub fn record(&mut self, value: Option<u32>) {
        match value {
            Some(ms) => self.received.push(ms as f64),
            None => self.missed += 1,
        }
    }
}

impl Sample {
    pub(super) fn summarize(&mut self, idle: &Pings, busy: &Pings, warm: &[f64]) {
        self.https = idle.received.len() < 3;
        let times = if self.https { warm } else { &idle.received };
        self.latency = median(times);
        if times.len() > 1 {
            let diffs = times.windows(2).map(|v| (v[0] - v[1]).abs());
            self.jitter = Some(diffs.sum::<f64>() / (times.len() - 1) as f64);
        }
        // Missing ICMP support, a denied socket and a completely filtered
        // route are not evidence of 100% packet loss.
        if self.https {
            return;
        }
        let misses = idle.missed + busy.missed;
        let total = idle.received.len() + busy.received.len() + misses;
        if total >= 10 {
            self.loss = Some(100. * misses as f64 / total as f64);
        }
        if busy.received.len() >= 3 && (self.up.is_some() || self.down.is_some()) {
            let base = self.latency.unwrap_or_default();
            let extra = median(&busy.received).unwrap_or_default() - base;
            self.congestion = Some(if extra >= (base * 0.75).max(75.) {
                Congestion::High
            } else if extra >= (base * 0.35).max(25.) {
                Congestion::Possible
            } else {
                Congestion::Low
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throughput_tracks_fast_and_slow_routes_without_infinite_results() {
        assert_eq!(throughput(1_000_000, Duration::ZERO, 0.), None);
        assert_eq!(throughput(0, Duration::from_secs(1), 5.), None);
        assert_eq!(throughput(1_000_000, Duration::from_secs(4), 0.), Some(2.));
        assert_eq!(
            throughput(1_000_000, Duration::from_millis(125), 0.),
            Some(64.)
        );
        let short = throughput(64_000, Duration::from_millis(10), 25.).unwrap();
        assert!(short > 0. && short < 150.);
    }

    #[test]
    fn only_latency_growth_under_load_indicates_pressure() {
        for (loaded, expected) in [
            (150., Congestion::Low),
            (210., Congestion::Possible),
            (320., Congestion::High),
        ] {
            let mut result = Sample {
                down: Some(12.),
                ..Default::default()
            };
            let idle = Pings {
                received: vec![140., 150., 160., 150., 140., 150., 160.],
                missed: 1,
            };
            let busy = Pings {
                received: vec![loaded; 12],
                missed: 0,
            };
            result.summarize(&idle, &busy, &[]);
            assert_eq!(result.congestion, Some(expected));
            assert_eq!(result.latency, Some(150.));
            assert_eq!(result.jitter, Some(10.));
            assert_eq!(result.loss, Some(5.));
        }
    }

    #[test]
    fn blocked_echo_falls_back_to_https_without_guessing_loss_or_pressure() {
        let mut result = Sample::default();
        let idle = Pings {
            missed: 3,
            ..Default::default()
        };
        result.summarize(&idle, &Pings::default(), &[15., 18., 19., 23.]);
        assert!(result.https);
        assert_eq!(result.latency, Some(18.5));
        assert!(result.loss.is_none() && result.congestion.is_none());
        assert!(median(&[]).is_none());
    }
}
