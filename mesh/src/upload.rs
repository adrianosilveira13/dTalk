//! Local, shared allowance for volunteering video. A single desktop owns the
//! link measurement and gives every open membership a handle to this pool.
//! Neither the measurement nor the user's percentage goes on the wire.
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

pub const DEFAULT_PERCENT: u8 = 50;
pub(crate) const UNLIMITED: u32 = u32::MAX;
const STALE: Duration = Duration::from_secs(5);
const HOLD: Duration = Duration::from_secs(3);
const STEP: Duration = Duration::from_secs(2);
const MIN_VIDEO: u32 = 5_000; // 720p30 at the planner's maximum rate
const VOICE_RESERVE: u32 = 256;

/// A snapshot in decimal kbit/s. A missing ceiling means no user speed cap.
/// A missing allowance means no active throttle. Zero means paused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub available_kbps: Option<u32>,
    pub ceiling_kbps: Option<u32>,
    pub allowance_kbps: Option<u32>,
    pub forwarding_kbps: u32,
    pub recovering: bool,
}

/// The shared limit applies to copies of other people's video only.
#[derive(Clone)]
pub struct Control(Arc<Mutex<Pool>>);

impl Default for Control {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Pool::new(Instant::now()))))
    }
}

impl Control {
    fn lock(&self) -> MutexGuard<'_, Pool> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// None is an explicit opt-in to uncapped speed. Invalid numbers must
    /// never be treated as consent to remove the limit.
    pub fn set_percent(&self, percent: Option<u8>) {
        let mut pool = self.lock();
        pool.set_percent(percent, Instant::now());
    }

    /// Refresh once per second, subtracting competing traffic first.
    /// None means no estimate. An observed zero means no capacity.
    pub fn observe(&self, available_kbps: Option<u32>) {
        let mut pool = self.lock();
        pool.observe(available_kbps, Instant::now());
    }

    /// Cumulative encrypted media bytes reserved for all forwarding copies.
    /// A local interface monitor can subtract the delta from total traffic.
    pub fn forwarded_bytes(&self) -> u64 {
        self.lock().reserved
    }

    pub fn status(&self) -> Status {
        let mut pool = self.lock();
        pool.status(Instant::now())
    }

    pub(crate) fn register(&self) -> Session {
        let mut pool = self.lock();
        let id = pool.next;
        pool.next += 1;
        pool.rooms.insert(id, Demand::default());
        Session {
            control: self.clone(),
            id,
        }
    }
}

/// A rolling second, including a full first second after startup or a
/// settings change. Coalesce nearby charges at the later timestamp so a
/// burst never expires early, even with many tiny packets.
#[derive(Default)]
pub(crate) struct Window {
    entries: VecDeque<(Instant, Instant, u64)>,
    bytes: u64,
}

impl Window {
    fn expire(&mut self, now: Instant) {
        while let Some(&(_, stamp, bytes)) = self.entries.front() {
            if now.saturating_duration_since(stamp) < Duration::from_secs(1) {
                break;
            }
            self.entries.pop_front();
            self.bytes -= bytes;
        }
    }

    pub fn charge(&mut self, now: Instant, kbps: u32, bytes: u64) -> bool {
        self.expire(now);
        if kbps != UNLIMITED && self.bytes.saturating_add(bytes) > u64::from(kbps) * 125 {
            return false;
        }
        self.bytes += bytes;
        if let Some((start, stamp, total)) = self.entries.back_mut()
            && now.saturating_duration_since(*start) < Duration::from_millis(5)
        {
            *stamp = now;
            *total += bytes;
        } else {
            self.entries.push_back((now, now, bytes));
        }
        true
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Demand {
    pub rate_mbps: u32,
    pub copies: u32,
    pub blind: bool,
    pub voice_peers: u32,
}

struct Pool {
    percent: Option<u8>,
    sample: Option<(Instant, u32)>,
    initialized: bool,
    allowance: u32,
    next_raise: Instant,
    last_cut: Option<Instant>,
    spent: Window,
    reserved: u64,
    next: u64,
    rooms: BTreeMap<u64, Demand>,
}

impl Pool {
    fn new(now: Instant) -> Self {
        Self {
            percent: Some(DEFAULT_PERCENT),
            sample: None,
            initialized: false,
            allowance: 0,
            next_raise: now,
            last_cut: None,
            spent: Window::default(),
            reserved: 0,
            next: 0,
            rooms: BTreeMap::new(),
        }
    }

    fn available(&self, now: Instant) -> Option<u32> {
        self.sample
            .filter(|(stamp, _)| now.saturating_duration_since(*stamp) < STALE)
            .map(|(_, rate)| rate)
    }

    fn ceiling(&self, now: Instant) -> u32 {
        self.percent.map_or(UNLIMITED, |p| {
            (u64::from(self.available(now).unwrap_or_default()) * u64::from(p) / 100) as u32
        })
    }

    fn target(&self, now: Instant) -> u32 {
        let ceiling = self.ceiling(now);
        let Some(rate) = self.available(now) else {
            return ceiling;
        };
        if rate == 0 {
            return 0;
        }
        let peers: u32 = self.rooms.values().map(|d| d.voice_peers).sum();
        if peers == 0 {
            return ceiling;
        }
        let headroom = rate.saturating_sub(VOICE_RESERVE.max(96 * peers));
        if headroom < MIN_VIDEO {
            return 0;
        }
        // Unlimited removes the user ceiling. Voice headroom, congestion
        // backoff and a lack of capacity still protect an active call.
        if self.percent.is_none() {
            UNLIMITED
        } else {
            ceiling.min(headroom)
        }
    }

    fn set_percent(&mut self, value: Option<u8>, now: Instant) {
        let value = value.map(|p| {
            if (1..=100).contains(&p) {
                p
            } else {
                DEFAULT_PERCENT
            }
        });
        if self.percent == value {
            return;
        }
        self.advance(now);
        let steady = self.allowance == self.target(now) && self.last_cut.is_none();
        self.percent = value;
        if steady {
            self.allowance = self.target(now);
        } else {
            self.advance(now);
        }
    }

    fn observe(&mut self, rate: Option<u32>, now: Instant) {
        if self.initialized {
            self.advance(now);
        }
        self.sample = rate.map(|rate| (now, rate));
        if !self.initialized && rate.is_some() {
            self.initialized = true;
            if self.last_cut.is_none() {
                self.allowance = self.target(now);
            }
        }
        self.advance(now);
    }

    fn advance(&mut self, now: Instant) {
        let target = self.target(now);
        if target < self.allowance {
            if target == 0 || target < self.allowance.saturating_sub(self.allowance / 20) {
                self.next_raise = now + HOLD;
            }
            self.allowance = target;
        } else if now >= self.next_raise {
            if target > self.allowance {
                // Follow small fluctuations in the passive traffic counter
                // without alternating between normal and recovery states.
                if self.last_cut.is_none() && target - self.allowance <= self.allowance / 20 {
                    self.allowance = target;
                    return;
                }
                // A fast LAN estimate must not permit a jump from paused
                // to all three copies in the first step.
                let step = (target / 10).clamp(1_000, 5_000);
                self.allowance = target.min(self.allowance.saturating_add(step));
                if target > 200_000 && self.allowance >= 200_000 {
                    self.allowance = target;
                }
                self.next_raise = now + STEP;
            }
            if self.allowance == target {
                self.last_cut = None;
            }
        }
    }

    fn pressure(&mut self, severe: bool, now: Instant) {
        self.advance(now);
        if severe {
            self.allowance = 0;
        } else if self
            .last_cut
            .is_none_or(|last| now.duration_since(last) >= Duration::from_secs(1))
        {
            let requested: u32 = self
                .rooms
                .values()
                .map(|d| d.rate_mbps * d.copies * 1000)
                .sum();
            self.allowance = self.allowance.min(requested.max(MIN_VIDEO)) / 2;
        }
        self.last_cut = Some(now);
        self.next_raise = now + HOLD;
    }

    fn status(&mut self, now: Instant) -> Status {
        self.advance(now);
        self.spent.expire(now);
        let ceiling = self.ceiling(now);
        Status {
            available_kbps: self.available(now),
            ceiling_kbps: (ceiling != UNLIMITED).then_some(ceiling),
            allowance_kbps: (self.allowance != UNLIMITED).then_some(self.allowance),
            forwarding_kbps: self.spent.bytes.div_ceil(125) as u32,
            recovering: self.allowance < self.target(now),
        }
    }

    /// Allocate whole copies in three rounds. A blind helper needs two
    /// viewers for its first grant. Stable order avoids a new media epoch on
    /// every tick and leaves spare bandwidth available to smaller streams.
    fn offer(&self, id: u64) -> u32 {
        let mut remaining = self.allowance / 1000;
        let mut result = 0;
        let mut allocations = BTreeMap::new();
        for round in 0..3 {
            for (&key, d) in &self.rooms {
                if d.copies <= round || d.rate_mbps == 0 {
                    continue;
                }
                let granted = allocations.entry(key).or_insert(0);
                if *granted != round {
                    continue;
                }
                let count = if d.blind && round == 0 { 2 } else { 1 };
                let cost = d.rate_mbps * count;
                if count <= d.copies && cost <= remaining {
                    remaining -= cost;
                    *granted += count;
                    if key == id {
                        result += cost;
                    }
                }
            }
        }
        result
    }

    fn charge(&mut self, now: Instant, bytes: u64) -> bool {
        self.advance(now);
        if !self.spent.charge(now, self.allowance, bytes) {
            return false;
        }
        self.reserved = self.reserved.saturating_add(bytes);
        true
    }
}

/// A registration belongs to a running engine, never a visible tab.
pub(crate) struct Session {
    control: Control,
    id: u64,
}

impl Session {
    pub fn update(&self, request: Demand) -> u32 {
        let mut pool = self.control.lock();
        pool.rooms.insert(self.id, request);
        pool.advance(Instant::now());
        pool.offer(self.id)
    }

    pub fn pressure(&self, severe: bool) {
        let mut pool = self.control.lock();
        if pool.rooms.values().any(|d| d.copies != 0) {
            pool.pressure(severe, Instant::now());
        }
    }

    pub fn charge(&self, bytes: usize) -> bool {
        let mut pool = self.control.lock();
        pool.charge(Instant::now(), bytes as u64)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.control.lock().rooms.remove(&self.id);
    }
}

#[cfg(test)]
mod tests;
