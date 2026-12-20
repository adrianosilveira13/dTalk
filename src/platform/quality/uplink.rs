//! Estimate free upload from passive interface counters. This worker owns no
//! socket, does not write a history, and stays alive while the UI is hidden.
use super::*;
use peer_rooms::upload::Control;
use std::time::Instant;

const PERIOD: Duration = Duration::from_secs(1);
const FRESH: Duration = Duration::from_secs(15 * 60);

pub struct Monitor(mpsc::Sender<Option<u32>>);

impl Monitor {
    pub fn start(control: Control) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::channel::<Option<u32>>();
        #[cfg(debug_assertions)]
        let demo = std::env::args().any(|a| a == "--qa")
            && std::env::args().any(|a| {
                a.starts_with("--test=p2p-upload") || a.starts_with("--test=p2p-personal")
            });
        std::thread::Builder::new()
            .name("upload-monitor".into())
            .spawn(move || {
                let mut history = History::default();
                loop {
                    let sample = Reading::read(&control);
                    let available = history.available(sample);
                    #[cfg(debug_assertions)]
                    let available = if demo { Some(40_000) } else { available };
                    control.observe(available);
                    let next = Instant::now() + PERIOD;
                    loop {
                        match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                            Ok(rate) => history.test = rate.map(|r| (Instant::now(), r)),
                            Err(mpsc::RecvTimeoutError::Disconnected) => return,
                            Err(mpsc::RecvTimeoutError::Timeout) => break,
                        }
                    }
                }
            })?;
        Ok(Self(tx))
    }

    /// An eligible connection test can lower the local estimate. Never
    /// schedule an external test on behalf of the forwarding controller.
    pub fn tested(&self, mbps: Option<f64>) {
        let _ = self.0.send(kbps(mbps));
    }
}

fn kbps(mbps: Option<f64>) -> Option<u32> {
    mbps.filter(|v| v.is_finite() && *v > 0.)
        .map(|v| (v * 1000.).min(4_000_000.) as u32)
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Route {
    index: u32,
    network: (u32, u16, u16, [u8; 8]),
}

#[derive(Clone, Copy)]
struct Reading {
    at: Instant,
    route: Route,
    estimate: Option<u32>,
    link: Option<u32>,
    octets: Option<u64>,
    forwarded: u64,
}

impl Reading {
    #[cfg(windows)]
    fn read(control: &Control) -> Self {
        let (local, index) = inspect();
        let mut row = MIB_IF_ROW2 {
            InterfaceIndex: index,
            ..Default::default()
        };
        // SAFETY: a nonzero index identifies the selected local interface.
        // GetIfEntry2 fills a caller-owned row synchronously.
        let valid = index != 0 && unsafe { GetIfEntry2(&mut row) } == 0;
        let guid = row.NetworkGuid;
        Self {
            at: Instant::now(),
            route: Route {
                index,
                network: (guid.data1, guid.data2, guid.data3, guid.data4),
            },
            estimate: kbps(local.up),
            link: valid.then(|| kbps(mbps(row.TransmitLinkSpeed))).flatten(),
            octets: valid.then_some(row.OutOctets),
            forwarded: control.forwarded_bytes(),
        }
    }

    #[cfg(target_os = "linux")]
    fn read(control: &Control) -> Self {
        let (name, index, gateway) = route().unwrap_or_default();
        let read = |field: &str| {
            if index == 0 {
                return None;
            }
            std::fs::read_to_string(format!("/sys/class/net/{name}/{field}"))
                .ok()?
                .trim()
                .parse::<u64>()
                .ok()
        };
        Self {
            at: Instant::now(),
            route: Route {
                index,
                network: (gateway, 0, 0, [0; 8]),
            },
            estimate: None,
            link: read("speed").and_then(|mbps| kbps(Some(mbps as f64))),
            octets: read("statistics/tx_bytes"),
            forwarded: control.forwarded_bytes(),
        }
    }

    fn competing(&self, previous: Self) -> Option<u32> {
        let delta = self.octets?.checked_sub(previous.octets?)?;
        let our_copies = self.forwarded.checked_sub(previous.forwarded)?;
        let seconds = self.at.saturating_duration_since(previous.at).as_secs_f64();
        (seconds > 0.)
            .then(|| (delta.saturating_sub(our_copies) as f64 * 0.008 / seconds).ceil() as u32)
    }
}

#[derive(Default)]
struct History {
    previous: Option<Reading>,
    test: Option<(Instant, u32)>,
}

impl History {
    fn available(&mut self, sample: Reading) -> Option<u32> {
        let mut other = 0;
        if let Some(previous) = self.previous.replace(sample) {
            if previous.route != sample.route {
                self.test = None;
            } else {
                other = sample.competing(previous).unwrap_or_default();
            }
        }
        if self
            .test
            .is_some_and(|(at, _)| sample.at.saturating_duration_since(at) > FRESH)
        {
            self.test = None;
        }
        if sample.route.index == 0 {
            return Some(0);
        }
        // Nominal NIC speed alone is not an Internet upload estimate.
        let estimate = sample
            .estimate
            .into_iter()
            .chain(self.test.map(|(_, v)| v))
            .min()?;
        Some(
            estimate
                .min(sample.link.unwrap_or(u32::MAX))
                .saturating_sub(other),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(at: Instant, octets: u64, forwarded: u64) -> Reading {
        Reading {
            at,
            route: Route {
                index: 1,
                ..Default::default()
            },
            estimate: Some(40_000),
            link: Some(1_000_000),
            octets: Some(octets),
            forwarded,
        }
    }

    #[test]
    fn subtracts_other_traffic_without_counting_our_copies_twice() {
        let mut h = History::default();
        let t = Instant::now();
        assert_eq!(h.available(sample(t, 1, 0)), Some(40_000));
        assert_eq!(
            h.available(sample(t + PERIOD, 2_500_001, 1_250_000)),
            Some(30_000)
        );
        assert_eq!(
            h.available(sample(t + PERIOD * 2, 3_750_001, 2_500_000)),
            Some(40_000)
        );
        assert_eq!(
            h.available(sample(t + PERIOD * 3, 9_000_001, 2_500_000)),
            Some(0)
        );
        assert_eq!(
            h.available(sample(t + PERIOD * 4, 1, 2_500_000)),
            Some(40_000)
        );
    }

    #[test]
    fn test_expires_and_cannot_follow_an_adapter_change_or_stand_in_for_a_link() {
        let t = Instant::now();
        let mut h = History {
            test: Some((t, 12_000)),
            ..Default::default()
        };
        let mut s = sample(t, 0, 0);
        assert_eq!(h.available(s), Some(12_000));
        s.route.index = 2;
        assert_eq!(h.available(s), Some(40_000));
        h.test = Some((t, 20_000));
        s.at = t + FRESH + PERIOD;
        assert_eq!(h.available(s), Some(40_000));
        s.estimate = None;
        assert_eq!(h.available(s), None);
        s.route.index = 0;
        assert_eq!(h.available(s), Some(0));
        for invalid in [f64::NAN, f64::INFINITY, 0., -1.] {
            assert_eq!(kbps(Some(invalid)), None);
        }
    }
}

#[cfg(target_os = "macos")]
impl Reading {
    fn read(control: &Control) -> Self {
        let (index, gateway, octets) = route();
        Self {
            at: Instant::now(),
            route: Route {
                index,
                network: (gateway, 0, 0, [0; 8]),
            },
            estimate: None,
            link: None,
            octets,
            forwarded: control.forwarded_bytes(),
        }
    }
}
