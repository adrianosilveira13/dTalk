//! A short-lived hint for the person about to leave a call. Both ends of
//! each pair must separately advertise one another. This never grants access,
//! detects a route type between other users, or guarantees future connectivity.
use super::*;
use crate::LinkCheck;

const LIFETIME: Duration = Duration::from_secs(15);
const REQUEST_DELAY: Duration = Duration::from_secs(3);

pub(super) struct Check {
    room: Id,
    started: Instant,
    targets: Vec<(PublicKey, u64)>,
    reported: HashSet<(PublicKey, PublicKey)>,
}

impl Check {
    fn targets(peers: &BTreeMap<PublicKey, Peer>, room: Id) -> Vec<(PublicKey, u64)> {
        peers
            .iter()
            .filter_map(|(k, p)| {
                (room != 0 && p.presence.as_ref().is_some_and(|s| s.room == room))
                    .then_some((*k, p.pipe.id))
            })
            .collect()
    }

    fn start(room: Id, targets: Vec<(PublicKey, u64)>) -> Self {
        Self {
            room,
            started: Instant::now(),
            targets,
            reported: HashSet::new(),
        }
    }

    pub(super) fn includes(&self, key: PublicKey) -> bool {
        self.targets.iter().any(|(k, _)| *k == key)
    }

    pub(super) fn note(&mut self, from: PublicKey, other: PublicKey) {
        if from != other && self.includes(from) && self.includes(other) {
            self.reported.insert((from, other));
        }
    }
    fn describe(&self, room: Id, targets: &[(PublicKey, u64)]) -> Option<LinkCheck> {
        let age = self.started.elapsed();
        if self.room != room || self.targets != targets || age >= LIFETIME {
            return None;
        }
        let n = self.targets.len();
        let both = self
            .reported
            .iter()
            .filter(|(a, b)| a < b && self.reported.contains(&(*b, *a)))
            .count();
        Some(LinkCheck {
            age_secs: age.as_secs() as u8,
            pairs: (n * n.saturating_sub(1) / 2) as u8,
            mutual: both as u8,
        })
    }
}

impl Engine<'_> {
    pub(super) fn check_links(&mut self) -> Result<()> {
        let room = self.presence.room;
        let targets = Check::targets(&self.peers, room);
        ensure!(
            targets.len() >= 2,
            "Entre na voz com mais duas pessoas para conferir os contatos."
        );
        ensure!(
            self.check
                .as_ref()
                .is_none_or(|c| c.started.elapsed() >= REQUEST_DELAY),
            "Aguarde três segundos antes de conferir novamente."
        );
        for (key, _) in &targets {
            self.send(
                *key,
                Op::Find {
                    target: self.key.public(),
                },
            );
        }
        self.check = Some(Check::start(room, targets));
        Ok(())
    }

    pub(super) fn link_check(&mut self) -> Option<LinkCheck> {
        let room = self.presence.room;
        let check = self.check.as_ref()?;
        let status = check.describe(room, &Check::targets(&self.peers, room));
        if status.is_none() {
            self.check = None;
        }
        status
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reports_must_be_mutual_recent_and_bound_to_the_same_links_and_channel() {
        let [a, b, c, d] = std::array::from_fn(|_| SecretKey::generate().public());
        let targets = [(a, 1), (b, 2), (c, 3)];
        let mut check = Check::start(22, targets.to_vec());
        for (from, other) in [(a, b), (a, b), (b, c), (c, d), (d, c), (a, a)] {
            check.note(from, other);
        }
        assert_eq!(check.reported.len(), 2);
        assert_eq!(check.describe(22, &targets).unwrap().mutual, 0);
        check.note(b, a);
        let v = check.describe(22, &targets).unwrap();
        assert_eq!((v.mutual, v.pairs), (1, 3));
        assert!(check.describe(21, &targets).is_none());
        assert!(check.describe(22, &targets[..2]).is_none());
        assert!(check.describe(22, &[(a, 1), (b, 5), (c, 3)]).is_none());
        check.started -= LIFETIME;
        assert!(check.describe(22, &targets).is_none());
    }
}
