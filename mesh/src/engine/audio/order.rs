//! Hold only early datagrams. An in-order packet never waits for a timer.
//! A track has at most two waiting packets and one arriving packet.
use super::*;

const HOLD: Duration = Duration::from_millis(12);
// Short, isolated losses need only the normal wait. Once this track
// actually reorders, allow one more 10 ms block for the missing packet.
const REORDER_HOLD: Duration = Duration::from_millis(22);
const HISTORY: Duration = Duration::from_secs(2);
const AHEAD: u64 = 2;

#[derive(Clone, Copy)]
pub(super) struct Arrival {
    pub seq: u64,
    pub room: Id,
    pub stream: u64,
    pub sent: u64,
    pub at: Instant,
}

impl Arrival {
    fn difference(self, previous: Self) -> Option<(u64, u32)> {
        if (self.room, self.stream) != (previous.room, previous.stream) {
            return None;
        }
        let interval = self.sent.checked_sub(previous.sent)?;
        let elapsed = if self.at >= previous.at {
            self.at.duration_since(previous.at).as_millis() as i128
        } else {
            -(previous.at.duration_since(self.at).as_millis() as i128)
        };
        if elapsed.unsigned_abs() >= 500 || interval >= 500 {
            return None;
        }
        let missing = self.seq.saturating_sub(previous.seq).saturating_sub(1);
        Some((missing, elapsed.abs_diff(interval as i128) as u32))
    }
}

pub(super) struct Block {
    pub arrival: Arrival,
    pub data: Vec<u8>,
    pub reordered: bool,
}

pub(super) struct Ready {
    pub block: Block,
    pub missing: u64,
    pub jitter: Option<u32>,
}

#[derive(Default)]
pub(super) struct Queue {
    pub last: Option<Arrival>,
    held: Vec<Block>,
    floor: u64,
    last_reorder: Option<Instant>,
}

impl Queue {
    pub fn clear(&mut self) {
        if let Some(tail) = self.held.last() {
            self.floor = self.floor.max(tail.arrival.seq);
        }
        self.held.clear();
        self.last = None;
        self.last_reorder = None;
    }

    /// The engine drains before and after each insert. Never allocate a
    /// backlog proportional to a peer-provided sequence number.
    pub fn push(&mut self, arrival: Arrival, data: Vec<u8>) -> bool {
        if arrival.seq <= self.floor || self.held.len() > AHEAD as usize {
            return false;
        }
        let Err(idx) = self
            .held
            .binary_search_by_key(&arrival.seq, |v| v.arrival.seq)
        else {
            return false;
        };
        let reordered = idx < self.held.len();
        if reordered {
            self.last_reorder = Some(arrival.at);
        }
        self.held.insert(
            idx,
            Block {
                arrival,
                data,
                reordered,
            },
        );
        true
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.held.iter().map(|b| b.arrival.at).min().map(|at| {
            let recent = self
                .last_reorder
                .is_some_and(|last| at.saturating_duration_since(last) < HISTORY);
            at + if recent { REORDER_HOLD } else { HOLD }
        })
    }

    pub fn pop(&mut self, now: Instant, unordered: bool) -> Option<Ready> {
        let first = self.held.first()?.arrival;
        let diff = self.last.and_then(|p| first.difference(p));
        let gap = diff.map_or(0, |d| d.0);
        if unordered
            && (1..=AHEAD).contains(&gap)
            && self.held.len() <= AHEAD as usize
            && self.deadline().is_some_and(|deadline| now < deadline)
        {
            return None;
        }
        self.last = Some(first);
        self.floor = first.seq;
        Some(Ready {
            block: self.held.remove(0),
            missing: gap.min(50),
            jitter: diff.map(|d| d.1),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(q: &mut Queue, seq: u64, at: Instant) -> bool {
        q.push(
            Arrival {
                seq,
                room: 7,
                stream: 0,
                sent: seq * 10,
                at,
            },
            vec![],
        )
    }

    #[test]
    fn a_single_gap_only_delays_unordered_links_and_releases_on_time() {
        for unordered in [false, true] {
            let mut queue = Queue::default();
            let start = Instant::now();
            assert!(input(&mut queue, 1, start));
            assert_eq!(queue.pop(start, unordered).unwrap().missing, 0);
            assert!(queue.deadline().is_none());
            assert!(!input(&mut queue, 1, start));
            let next = start + Duration::from_millis(20);
            assert!(input(&mut queue, 3, next));
            assert!(!input(&mut queue, 3, next));
            let now = if unordered {
                assert_eq!(queue.deadline(), Some(next + HOLD));
                assert!(
                    queue
                        .pop(next + HOLD - Duration::from_micros(1), true)
                        .is_none()
                );
                next + HOLD
            } else {
                next
            };
            let ready = queue.pop(now, unordered).unwrap();
            assert_eq!((ready.block.arrival.seq, ready.missing), (3, 1));
            assert!(queue.deadline().is_none());
            assert!(!input(&mut queue, 2, now));
        }
    }

    #[test]
    fn bounded_queue_releases_contiguous_blocks_and_forgets_cancelled_data() {
        let at = Instant::now();
        let mut q = Queue::default();
        assert!(input(&mut q, 1, at));
        assert!(q.pop(at, true).is_some());
        for seq in [4, 3] {
            assert!(input(&mut q, seq, at));
            assert!(q.pop(at, true).is_none());
        }
        assert!(input(&mut q, 2, at));
        for seq in 2..=4 {
            let b = q.pop(at, true).unwrap();
            assert_eq!(
                (b.block.arrival.seq, b.missing, b.block.reordered),
                (seq, 0, seq != 4)
            );
        }
        assert!(input(&mut q, 6, at));
        assert!(q.pop(at, true).is_none());
        q.clear();
        assert!(q.deadline().is_none() && q.pop(at + HOLD, true).is_none());
        assert!(!input(&mut q, 5, at));
        assert!(!input(&mut q, 6, at));
        assert!(input(&mut q, 7, at));
        assert!(q.pop(at, true).unwrap().jitter.is_none());
    }

    #[test]
    fn repeated_reordering_buys_one_block_until_the_link_settles() {
        let mut q = Queue::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert!(input(&mut q, 1, start));
        assert!(q.pop(start, true).is_some());
        assert!(input(&mut q, 3, at(20)));
        assert!(q.pop(at(20), true).is_none());
        assert_eq!(q.deadline(), Some(at(32)));
        assert!(input(&mut q, 2, at(26)));
        assert!(q.pop(at(26), true).unwrap().block.reordered);
        assert_eq!(q.pop(at(26), true).unwrap().missing, 0);

        // Now packet 4 trails packet 5 by 18 ms, past the initial window.
        assert!(input(&mut q, 5, at(40)));
        assert!(q.pop(at(52), true).is_none());
        assert_eq!(q.deadline(), Some(at(62)));
        assert!(input(&mut q, 4, at(58)));
        assert_eq!(q.pop(at(58), true).unwrap().missing, 0);
        assert_eq!(q.pop(at(58), true).unwrap().missing, 0);

        // Even the longer window has a deadline. In-order blocks do not wait.
        assert!(input(&mut q, 7, at(70)));
        assert!(q.pop(at(91), true).is_none());
        assert_eq!(q.pop(at(92), true).unwrap().missing, 1);
        for seq in 8..=205 {
            let now = at(seq * 10 + 20);
            assert!(input(&mut q, seq, now));
            assert_eq!(q.pop(now, true).unwrap().missing, 0);
        }
        assert!(input(&mut q, 207, at(2090)));
        assert_eq!(q.deadline(), Some(at(2102)));
        assert_eq!(q.pop(at(2102), true).unwrap().missing, 1);
    }

    #[test]
    fn large_discontinuities_skip_hold_and_bound_gap_estimates() {
        let mut q = Queue::default();
        let at = Instant::now();
        for seq in [1, 70, 2000] {
            assert!(q.push(
                Arrival {
                    seq,
                    room: 7,
                    stream: 0,
                    sent: 10,
                    at
                },
                vec![]
            ));
            assert_eq!(
                q.pop(at, true).unwrap().missing,
                if seq == 1 { 0 } else { 50 }
            );
        }
        let later = at + Duration::from_secs(1);
        assert!(input(&mut q, 2003, later));
        assert_eq!(q.pop(later, true).unwrap().missing, 0);
    }
}
