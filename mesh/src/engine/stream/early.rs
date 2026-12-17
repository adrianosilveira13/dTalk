//! A video lane can lead its next control assignment. Retain only signed
//! ciphertext for an established stream and a bounded amount of time.
use super::*;
use crate::transport::MAX_FRAME;

const MAX_PACKETS: usize = 8;
const WAIT: Duration = Duration::from_millis(125);

struct Held {
    at: Instant,
    via: PublicKey,
    link: u64,
    epoch: u64,
    seq: u64,
    bytes: Vec<u8>,
}

#[derive(Default)]
pub(super) struct Early(Vec<Held>);

impl Early {
    pub fn expire(&mut self, now: Instant) {
        self.0
            .retain(|p| now.saturating_duration_since(p.at) < WAIT);
    }

    pub fn hold(
        &mut self,
        via: PublicKey,
        link: u64,
        packet: &Frame<'_>,
        raw: &[u8],
        now: Instant,
    ) {
        self.expire(now);
        if self.0.len() >= MAX_PACKETS
            || self.0.iter().map(|p| p.bytes.len()).sum::<usize>() + raw.len() > MAX_FRAME
            || self.0.iter().any(|p| {
                p.via == via && p.link == link && p.epoch == packet.epoch && p.seq == packet.seq
            })
        {
            return;
        }
        self.0.push(Held {
            at: now,
            via,
            link,
            epoch: packet.epoch,
            seq: packet.seq,
            bytes: raw.to_vec(),
        });
    }

    pub fn release(
        &mut self,
        via: PublicKey,
        link: u64,
        epoch: u64,
        first_seq: u64,
        now: Instant,
    ) -> Vec<Vec<u8>> {
        self.expire(now);
        self.0.sort_unstable_by_key(|p| p.seq);
        let mut ready = Vec::new();
        self.0.retain_mut(|p| {
            if p.seq < first_seq {
                return false;
            }
            if p.epoch != epoch {
                return true;
            }
            if p.via == via && p.link == link {
                ready.push(std::mem::take(&mut p.bytes));
            }
            false
        });
        ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn insert(q: &mut Early, peer: PublicKey, at: Instant, seq: u64, size: usize) {
        // Admission and the signature check happen in Engine before this queue.
        let mut frame = vec![0_u8; size];
        frame[0] = 2;
        frame[13..21].copy_from_slice(&7u64.to_be_bytes());
        frame[21..29].copy_from_slice(&seq.to_be_bytes());
        q.hold(peer, 5, &Frame::parse(&frame).unwrap(), &frame, at);
    }

    #[test]
    fn a_plan_cannot_release_duplicates_or_earlier_connections() {
        let peer = SecretKey::generate().public();
        let replacement = SecretKey::generate().public();
        let at = Instant::now();
        for (via, link) in [(peer, 5), (peer, 6), (replacement, 5)] {
            let mut q = Early::default();
            for id in [9, 4, 4, 5, 5] {
                insert(&mut q, peer, at, id, 220);
            }
            assert_eq!(q.0.len(), 3);
            assert!(q.release(peer, 5, 6, 4, at).is_empty());
            let packets = q.release(via, link, 7, 5, at);
            if (via, link) == (peer, 5) {
                let seq: Vec<_> = packets
                    .iter()
                    .map(|b| Frame::parse(b).unwrap().seq)
                    .collect();
                assert_eq!(seq, [5, 9]);
            } else {
                assert!(packets.is_empty());
            }
            assert!(q.release(peer, 5, 7, 5, at).is_empty());
        }
    }

    #[test]
    fn packet_byte_and_time_limits_are_independent() {
        let mut q = Early::default();
        let at = Instant::now();
        let key = SecretKey::generate().public();
        for seq in 1..=20 {
            insert(&mut q, key, at, seq, 200);
        }
        assert_eq!(q.0.len(), MAX_PACKETS);
        assert!(q.release(key, 5, 7, 1, at + WAIT).is_empty());
        insert(&mut q, key, at + WAIT, 25, MAX_FRAME);
        insert(&mut q, key, at + WAIT, 26, 200);
        assert_eq!(q.0.len(), 1);
        assert_eq!(q.0[0].seq, 25);
        q.expire(at + WAIT + WAIT);
        assert!(q.0.is_empty());
    }
}
