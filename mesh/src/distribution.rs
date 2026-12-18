//! A depth-one tree bounds extra latency. An uncooperative helper can lose
//! its route without affecting voice, permissions or any other stream.
use crate::{Choices, Help, Policy};
use iroh::PublicKey;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Instant,
};

pub(crate) struct Candidate {
    pub key: PublicKey,
    pub watches: bool,
    pub help: Help,
    pub mbps: u32,
}

#[derive(PartialEq, Eq, Clone)]
pub(crate) struct Step {
    pub via: PublicKey,
    pub forward: Vec<PublicKey>,
    pub watches: bool,
}

pub(crate) type Tree = BTreeMap<PublicKey, Step>;

pub(crate) fn plan(
    origin: PublicKey,
    policy: Policy,
    rate: u32,
    peers: Vec<Candidate>,
    previous: Option<&Tree>,
) -> Tree {
    let mut waiting: BTreeSet<_> = peers.iter().filter(|p| p.watches).map(|p| p.key).collect();
    let mut tree = Tree::new();
    let mut capacity = Vec::new();
    if policy != Policy::Isolated {
        for p in &peers {
            if p.help == Help::Never
                || (!p.watches && (policy != Policy::Community || p.help != Help::Blind))
            {
                continue;
            }
            let slots = (p.mbps / rate.max(1)).min(3) as usize;
            if slots < if p.watches { 1 } else { 2 } {
                continue;
            }
            capacity.push((p.key, slots, p.watches));
        }
    }
    // Keep the most useful viewers free to become parents next.
    capacity.sort_by_key(|&(key, slots, watches)| {
        (std::cmp::Reverse(slots + usize::from(watches)), key)
    });
    for &(key, slots, watches) in &capacity {
        if (watches && !waiting.contains(&key)) || waiting.len() < 2 {
            continue;
        }
        waiting.remove(&key);
        let mut choices: Vec<_> = waiting.iter().copied().collect();
        // Keep an existing path on a tie. A joining viewer should not
        // displace an equally eligible viewer mid-GOP. Only the current
        // candidate set is authoritative for membership and consent.
        choices.sort_by_key(|k| {
            let slots = capacity.iter().find(|c| c.0 == *k).map_or(0, |c| c.1);
            let continuing = previous
                .and_then(|t| t.get(k))
                .is_some_and(|step| step.via == key);
            (slots, !continuing)
        });
        choices.truncate(slots);
        choices.sort_unstable();
        for &child in &choices {
            waiting.remove(&child);
            tree.insert(
                child,
                Step {
                    via: key,
                    watches: true,
                    forward: vec![],
                },
            );
        }
        tree.insert(
            key,
            Step {
                via: origin,
                forward: choices,
                watches,
            },
        );
    }
    for key in waiting {
        tree.insert(
            key,
            Step {
                via: origin,
                watches: true,
                forward: vec![],
            },
        );
    }
    tree
}

#[derive(Default)]
pub(crate) struct Budget(crate::upload::Window);
impl Budget {
    /// Reserve up to 250 ms of upload (at most 1/16 of this session's
    /// allowance) for packets already on the way during a handover.
    pub fn accepting(c: Choices, used: u64) -> bool {
        c.help != Help::Never
            && c.mbps > 0
            && c.session_limit_bytes().is_none_or(|total| {
                let reserve = (u64::from(c.advertised_mbps()) * 31_250).min(total / 16);
                used < total - reserve
            })
    }

    pub fn spend(&mut self, c: Choices, used: u64, bytes: usize) -> bool {
        if c.help == Help::Never
            || c.mbps == 0
            || c.session_limit_bytes()
                .is_some_and(|total| used.saturating_add(bytes as u64) > total)
        {
            return false;
        }
        let kbps = if c.mbps == Choices::FOLLOW_PC {
            crate::upload::UNLIMITED
        } else {
            c.advertised_mbps() * 1000
        };
        self.0.charge(Instant::now(), kbps, bytes as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::SecretKey;
    #[test]
    fn automatic_speed_preserves_manual_200_and_the_session_quota() {
        let auto = Choices {
            help: Help::Viewing,
            mbps: Choices::FOLLOW_PC,
            limit_mib: 64,
            ..Default::default()
        }
        .effective(Policy::Hybrid);
        let manual = Choices { mbps: 200, ..auto }.effective(Policy::Hybrid);
        assert_ne!(auto, manual);
        assert_eq!(auto.advertised_mbps(), 200);
        let mut budget = Budget::default();
        assert!(!budget.spend(manual, 0, 25_000_001));
        assert!(budget.spend(auto, 0, 25_000_001));
        assert!(!budget.spend(manual, 25_000_001, 1));
        assert!(!budget.spend(auto, 64 * 1_048_576, 1));
        assert!(!budget.spend(auto.effective(Policy::Isolated), 0, 1));
    }
    #[test]
    fn unlimited_volume_never_bypasses_rate_consent_or_isolation() {
        let willing = Choices {
            help: Help::Viewing,
            limit_mib: Choices::UNLIMITED_MIB,
            mbps: 1,
            ..Choices::default()
        };
        let mut budget = Budget::default();
        let used = 101 * 1024 * 1_048_576;
        for policy in [Policy::Hybrid, Policy::Community] {
            let c = willing.effective(policy);
            assert_eq!(c.session_limit_bytes(), None);
            assert!(Budget::accepting(c, used));
            assert!(!budget.spend(c, used, 125_001));
            assert!(budget.spend(c, used, 1024));
            let finite = Choices {
                limit_mib: Choices::UNLIMITED_MIB - 1,
                ..c
            }
            .effective(policy);
            assert_eq!(finite.limit_mib, 100 * 1024);
            assert!(!Budget::accepting(finite, used));
            assert!(!budget.spend(finite, used, 1));
        }
        for c in [
            willing.effective(Policy::Isolated),
            Choices {
                help: Help::Never,
                ..willing
            },
            Choices { mbps: 0, ..willing },
            Choices {
                limit_mib: 0,
                ..willing
            },
        ] {
            assert!(!Budget::accepting(c, 0));
            assert!(!budget.spend(c, 0, 1));
        }
    }

    #[test]
    fn handover_reserve_never_relaxes_the_hard_cap() {
        let mut c = Choices {
            help: Help::Viewing,
            mbps: 60,
            limit_mib: 1,
            ..Default::default()
        };
        let mut budget = Budget::default();
        let cap = 1_048_576;
        let reserve = cap / 16;
        assert!(Budget::accepting(c, cap - reserve - 1));
        assert!(!Budget::accepting(c, cap - reserve));
        assert!(budget.spend(c, cap - reserve, reserve as usize));
        assert!(!budget.spend(c, cap, 1));
        assert!(!Budget::accepting(c, cap));
        c.limit_mib = 1024;
        let near = 1024 * cap - 60 * 31_250;
        assert!(Budget::accepting(c, near - 1));
        assert!(!Budget::accepting(c, near));
        c.limit_mib = 0;
        assert!(!Budget::accepting(c, 0));
    }

    #[test]
    fn an_arriving_viewer_cannot_displace_an_equally_eligible_viewer() {
        let mut keys: [PublicKey; 6] = std::array::from_fn(|_| SecretKey::generate().public());
        keys.sort_unstable();
        let [new, a, b, c, helper, source] = keys;
        let allocate = |viewers: &[PublicKey], willing: bool, old: Option<&Tree>| {
            let mut members = viewers
                .iter()
                .map(|&key| Candidate {
                    key,
                    watches: true,
                    help: Help::Never,
                    mbps: 0,
                })
                .collect::<Vec<_>>();
            members.push(Candidate {
                key: helper,
                watches: true,
                help: if willing { Help::Viewing } else { Help::Never },
                mbps: 60,
            });
            plan(source, Policy::Hybrid, 18, members, old)
        };
        let first = allocate(&[a, b, c], true, None);
        let joined = allocate(&[a, b, c, new], true, Some(&first));
        assert_eq!(joined[&helper].forward, [a, b, c]);
        assert_eq!(joined[&new].via, source);
        let left = allocate(&[new, b, c], true, Some(&joined));
        assert!(!left.contains_key(&a));
        assert_eq!(left[&helper].forward, [new, b, c]);
        assert!(left == allocate(&[new, c, b], true, Some(&left)));
        let refused = allocate(&[new, b, c], false, Some(&left));
        assert!(
            refused
                .values()
                .all(|s| s.via == source && s.forward.is_empty())
        );
    }

    #[test]
    fn only_consented_helpers_with_enough_upload_and_no_chains() {
        let keys: Vec<_> = (0..6).map(|_| SecretKey::generate().public()).collect();
        for mode in [Policy::Isolated, Policy::Hybrid, Policy::Community] {
            let candidates = (1..6)
                .map(|i| Candidate {
                    key: keys[i],
                    watches: i != 1,
                    help: match i {
                        1 => Help::Blind,
                        2 | 3 => Help::Viewing,
                        _ => Help::Never,
                    },
                    mbps: match i {
                        1 => 60,
                        2 => 19,
                        _ => 10,
                    },
                })
                .collect();
            let t = plan(keys[0], mode, 18, candidates, None);
            assert_eq!(t.values().filter(|s| s.watches).count(), 4);
            for (&k, s) in &t {
                if s.via != keys[0] {
                    assert!(s.forward.is_empty() && t[&s.via].forward.contains(&k));
                }
            }
            assert_eq!(t.contains_key(&keys[1]), mode == Policy::Community);
            let sources = t.values().filter(|s| s.via == keys[0]).count();
            assert_eq!(
                sources,
                match mode {
                    Policy::Isolated => 4,
                    Policy::Hybrid => 3,
                    Policy::Community => 2,
                }
            );
        }
        let mut b = Budget::default();
        let c = Choices {
            help: Help::Viewing,
            limit_mib: 1,
            ..Default::default()
        };
        assert!(!b.spend(c, 1_048_575, 2));
        assert!(b.spend(c, 0, 2000));
        assert!(!b.spend(Choices::default(), 0, 1));
    }
}
