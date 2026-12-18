//! Reuse the call's authenticated pings, audio and QUIC counters. No extra
//! probes and no dependency on recording or on a visible settings page.
use super::*;
use crate::{Help, distribution::Budget, metrics::Counters, upload::Demand};

#[derive(Default)]
pub(super) struct Delay {
    base: Option<u32>,
    increase: u32,
}

impl Delay {
    pub fn sample(&mut self, ms: u32) {
        // Compare with this path's own floor. Let a lasting route change
        // replace the old baseline without following short queue spikes.
        let base = self.base.unwrap_or(ms);
        self.increase = ms.saturating_sub(base);
        self.base = Some(ms.min(base + 2));
    }
}

#[derive(Default)]
pub(super) struct Health {
    before: Counters,
    elevated: bool,
}

impl Health {
    fn evaluate(&mut self, totals: Counters, increase: u32, overdue: bool) -> Option<bool> {
        let before = std::mem::replace(&mut self.before, totals);
        let gaps = totals.voice_gap.saturating_sub(before.voice_gap);
        let late = totals.voice_late.saturating_sub(before.voice_late);
        let lost = totals.quic_lost.saturating_sub(before.quic_lost);
        let sent = totals.quic_sent.saturating_sub(before.quic_sent);
        let loss = lost.saturating_mul(100) / sent.max(1);
        let severe =
            overdue || increase >= 180 || gaps >= 5 || late >= 5 || (lost >= 10 && loss >= 10);
        let elevated = increase >= 50 || gaps >= 2 || late >= 2 || (lost >= 3 && loss >= 2);
        let previous = std::mem::replace(&mut self.elevated, elevated);
        if severe || (previous && elevated) {
            Some(true)
        } else if elevated {
            Some(false)
        } else {
            None
        }
    }
}

impl Engine<'_> {
    fn demand(&self, accepting: bool) -> Demand {
        let room = self.presence.room;
        if room == 0 {
            return Demand::default();
        }
        // Even a room that forbids forwarding can share this uplink
        // with a different server. Reserve its voice traffic too.
        let mut demand = Demand {
            voice_peers: self
                .peers
                .values()
                .filter(|p| p.presence.as_ref().is_some_and(|v| v.room == room))
                .count() as u32,
            ..Demand::default()
        };
        if accepting
            && self.can_forward()
            && self
                .distribution
                .retry_at
                .is_none_or(|t| Instant::now() >= t)
            && let Some(live) = self.incoming()
        {
            demand.rate_mbps = live.quality.max_mbps();
            demand.blind = !self.presence.watching;
            let viewers = self
                .peers
                .values()
                .filter(|p| p.permit.allows(room) && self.watches(p, live.screen()))
                .take(3)
                .count() as u32;
            demand.copies = viewers.min(self.info.choices.advertised_mbps() / demand.rate_mbps);
        }
        demand
    }

    /// Only publish a new presence when the number of usable whole copies
    /// changes. A small measurement fluctuation must not rotate media keys.
    pub(super) fn refresh_offer(&mut self) -> bool {
        let choices = self.info.choices;
        let accepting = Budget::accepting(choices, self.contributed);
        let mbps = if let Some(session) = &self.app.contribution {
            session.update(self.demand(accepting))
        } else if accepting {
            choices.advertised_mbps()
        } else {
            0
        };
        let help = if mbps == 0 { Help::Never } else { choices.help };
        let changed = self.presence.help != help || self.presence.mbps != mbps;
        self.presence.help = help;
        self.presence.mbps = mbps;
        changed
    }

    pub(super) fn adjust_upload(&mut self, now: Instant) {
        let Some(session) = &self.app.contribution else {
            return;
        };
        let room = self.presence.room;
        if room == 0 {
            return;
        }
        if now.duration_since(self.last_tick) >= Duration::from_secs(1) {
            let mut increase = 0;
            let mut overdue = false;
            for peer in self.peers.values_mut() {
                if peer.presence.as_ref().is_some_and(|p| p.room == room) {
                    increase = increase.max(std::mem::take(&mut peer.delay.increase));
                    overdue |= peer.ping.is_some_and(|(_, at)| {
                        now.saturating_duration_since(at) >= Duration::from_millis(800)
                    });
                }
            }
            if let Some(severe) = self.health.evaluate(self.meter.totals, increase, overdue) {
                session.pressure(severe);
            }
        }
        if self.refresh_offer() {
            self.announce_presence();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_is_relative_to_the_route_and_only_sustained_or_severe_pressure_pauses() {
        let mut delay = Delay::default();
        let mut health = Health::default();
        let mut counters = Counters::default();
        for (ms, expected) in [
            (180, None),
            (182, None),
            (250, Some(false)),
            (252, Some(true)),
            (183, None),
        ] {
            delay.sample(ms);
            assert_eq!(health.evaluate(counters, delay.increase, false), expected);
        }
        counters.voice_late = 6;
        assert_eq!(health.evaluate(counters, 0, false), Some(true));
        assert_eq!(health.evaluate(counters, 0, false), None);
        counters.quic_sent = 200;
        counters.quic_lost = 5;
        assert_eq!(health.evaluate(counters, 0, false), Some(false));
        assert_eq!(health.evaluate(counters, 0, true), Some(true));
    }
}
