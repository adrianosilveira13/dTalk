use super::*;
use crate::{
    Help, Policy,
    distribution::{self, Budget, Candidate, Tree},
    identity::{bytes, encode},
    metrics::{VideoContext, VideoRole},
    video::{Frame, Source},
    wire::Assignment,
};
use room_model::Video;
use zeroize::Zeroize;
mod early;
use early::Early;

struct Sending {
    stream: u64,
    tree: Tree,
    cipher: Source,
    stalled: HashSet<PublicKey>,
    backlogs: HashMap<PublicKey, crate::adaptation::Backlog>,
}

/// Control can overtake frames on the video lane. Preserve the old
/// assignment only for a short, strictly bounded overlap.
struct Prior {
    epoch: u64,
    first_seq: u64,
    via: PublicKey,
    forward: Vec<PublicKey>,
    key: Option<[u8; 32]>,
    until: Instant,
}
impl Prior {
    fn accepts(&self, from: PublicKey, epoch: u64, seq: u64, end: u64, now: Instant) -> bool {
        self.via == from
            && self.epoch == epoch
            && (self.first_seq..end).contains(&seq)
            && now <= self.until
    }
    fn continuing(&self, current: &[PublicKey]) -> Vec<PublicKey> {
        // Recompute the intersection at use time. A current path may
        // already have been withdrawn after the most recent rotation.
        self.forward
            .iter()
            .filter(|p| current.contains(p))
            .copied()
            .collect()
    }
}
impl Drop for Prior {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}
struct Receiving {
    early: Early,
    prior: Option<Prior>,
    missing_since: Option<Instant>,
    first_seq: u64,
    origin: PublicKey,
    via: PublicKey,
    forward: Vec<PublicKey>,
    stream: u64,
    epoch: u64,
    secret: Option<[u8; 32]>,
    last_seq: u64,
    key_needed: bool,
    last: Instant,
}

impl Drop for Receiving {
    fn drop(&mut self) {
        self.secret.zeroize();
    }
}
impl Receiving {
    fn prior_for(&mut self, first_seq: u64, now: Instant) -> Option<Prior> {
        if self.first_seq == first_seq {
            // Two membership changes before the next encoded frame. The
            // intervening epoch has no packets. Do not extend the original
            // deadline or reintroduce a viewer lost at either boundary.
            let mut prior = self.prior.take().filter(|p| p.until >= now)?;
            prior.forward.retain(|peer| self.forward.contains(peer));
            return Some(prior);
        }
        Some(Prior {
            epoch: self.epoch,
            first_seq: self.first_seq,
            via: self.via,
            forward: self.forward.clone(),
            key: self.secret,
            until: now + Duration::from_millis(250),
        })
    }
}

#[derive(Default)]
pub(super) struct Distribution {
    sending: Option<Sending>,
    receiving: Option<Receiving>,
    budget: Budget,
    pub(super) retry_at: Option<Instant>,
    excluded: HashSet<PublicKey>,
}

impl Engine<'_> {
    pub(super) fn video_edge(&self, peer: &PublicKey) -> Option<crate::VideoEdge> {
        self.receiving_edge(peer)
            .or_else(|| self.sending_edge(peer))
    }

    pub(super) fn sending_edge(&self, peer: &PublicKey) -> Option<crate::VideoEdge> {
        use crate::VideoEdge::*;
        let edge = self.distribution.sending.as_ref()?.tree.get(peer)?;
        (edge.via == self.key.public()).then_some(if edge.forward.is_empty() {
            ToViewer
        } else {
            ToHelper
        })
    }

    pub(super) fn receiving_edge(&self, peer: &PublicKey) -> Option<crate::VideoEdge> {
        use crate::VideoEdge::*;
        let rx = self.distribution.receiving.as_ref()?;
        if peer == &rx.via {
            Some(if rx.origin == rx.via {
                FromSource
            } else {
                FromHelper
            })
        } else {
            rx.forward.contains(peer).then_some(ToViewer)
        }
    }

    pub(super) fn source_pressure(&self, now: Instant) -> Option<crate::VideoPressure> {
        let tx = self.distribution.sending.as_ref()?;
        if tx.backlogs.is_empty() {
            return None;
        }
        let roots = tx
            .tree
            .values()
            .filter(|step| step.via == self.key.public())
            .count();
        let rates = tx
            .backlogs
            .iter()
            .filter_map(|(k, b)| b.estimate(now, self.peers.get(k)?.last))
            .collect();
        crate::adaptation::majority(tx.stream, roots, rates)
    }

    pub(super) fn video_context(&self) -> Option<VideoContext> {
        let live = self.presence.live.as_ref().or_else(|| self.incoming())?;
        let (role, viewers, helpers) = if live.user == self.me() {
            let plan = &self.distribution.sending.as_ref()?.tree;
            (
                VideoRole::Source,
                Some(plan.values().filter(|s| s.watches).count() as u8),
                Some(plan.values().filter(|s| !s.forward.is_empty()).count() as u8),
            )
        } else if self.presence.watching {
            (VideoRole::Viewer, None, None)
        } else if self
            .distribution
            .receiving
            .as_ref()
            .is_some_and(|r| !r.forward.is_empty())
        {
            (VideoRole::Helper, None, None)
        } else {
            return None;
        };
        Some(VideoContext {
            role,
            height: live.quality.height,
            target_fps: live.quality.fps,
            viewers,
            helpers,
        })
    }

    pub(super) fn expire_media_key(&mut self, now: Instant) {
        if let Some(rx) = self.distribution.receiving.as_mut() {
            rx.early.expire(now);
            if rx.prior.as_ref().is_some_and(|p| now > p.until) {
                rx.prior = None;
            }
        }
        // A watcher can leave the helper before the publisher sees its
        // updated presence. Stop that copy immediately. Allow the publisher
        // to rotate the plan before requesting a broader fallback.
        if let Some(rx) = self.distribution.receiving.as_mut()
            && rx
                .missing_since
                .is_some_and(|t| now.duration_since(t) >= Duration::from_millis(250))
        {
            rx.missing_since = None;
            let (to, stream, epoch) = (rx.origin, rx.stream, rx.epoch);
            self.send(to, Op::Fallback { stream, epoch });
        }
    }

    /// The desktop has one incoming video pipeline and an independent
    /// outgoing pipeline. Blind forwarding is only for explicit volunteers.
    pub(super) fn incoming(&self) -> Option<&Broadcast> {
        if self.presence.watching {
            self.selected()
        } else if self.info.policy == Policy::Community && self.info.choices.help == Help::Blind {
            self.default_screen(Some(self.me()))
        } else {
            None
        }
    }

    pub(super) fn replan(&mut self) {
        let room = self.presence.room;
        if let Some(rx) = &self.distribution.receiving
            && (!self
                .incoming()
                .is_some_and(|l| l.stream == rx.stream && l.user == self.peer_id(rx.origin))
                || rx.secret.is_some() != self.presence.watching)
        {
            self.distribution.receiving = None;
        }
        let Some(live) = &self.presence.live else {
            self.distribution.sending = None;
            self.distribution.excluded.clear();
            return;
        };
        let stream = live.stream;
        if self
            .distribution
            .sending
            .as_ref()
            .is_some_and(|s| s.stream != stream)
        {
            self.distribution.excluded.clear();
        }
        let candidates = self
            .peers
            .iter()
            .filter_map(|(key, p)| {
                let v = p.presence.as_ref()?;
                let watches = self.watches(p, live.screen());
                let blind = v.help == Help::Blind
                    && !v.watching
                    && self.info.policy == Policy::Community
                    && self
                        .default_screen(Some(self.peer_id(*key)))
                        .is_some_and(|b| b.screen() == live.screen());
                let help = if !p.selective
                    || self.distribution.excluded.contains(key)
                    || (!watches && !blind)
                {
                    Help::Never
                } else {
                    v.help
                };
                (v.room == room && p.permit.allows(room)).then_some(Candidate {
                    key: *key,
                    watches,
                    help,
                    mbps: v.mbps,
                })
            })
            .collect();
        let tree = distribution::plan(
            self.key.public(),
            self.info.policy,
            live.quality.max_mbps(),
            candidates,
            self.distribution
                .sending
                .as_ref()
                .filter(|s| s.stream == stream)
                .map(|s| &s.tree),
        );
        if self
            .distribution
            .sending
            .as_ref()
            .is_some_and(|s| s.stream == stream && s.tree == tree)
        {
            return;
        }
        let previous = self
            .distribution
            .sending
            .as_ref()
            .filter(|s| s.stream == stream);
        let cipher = previous.map_or_else(Source::new, |p| p.cipher.rotate());
        let stalled = tree
            .keys()
            .copied()
            .filter(|k| tree[k].via == self.key.public())
            .filter(|k| !previous.is_some_and(|p| p.tree.contains_key(k) && !p.stalled.contains(k)))
            .collect();
        for (&to, step) in &tree {
            self.send(
                to,
                Op::Plan {
                    assignment: Assignment {
                        room,
                        stream,
                        epoch: cipher.epoch,
                        first_seq: cipher.next_seq(),
                        via: step.via,
                        forward: step.forward.clone(),
                        secret: step.watches.then(|| encode(cipher.secret)),
                    },
                },
            );
        }
        self.distribution.sending = Some(Sending {
            stream,
            tree,
            cipher,
            stalled,
            backlogs: HashMap::new(),
        });
        self.meter.totals.rekeys += 1;
    }
    fn active_neighbor(&self, k: &PublicKey, room: Id, watch: Option<Screen>) -> bool {
        self.peers.get(k).is_some_and(|p| {
            p.permit.allows(room)
                && p.presence.as_ref().is_some_and(|v| {
                    v.room == room && watch.is_none_or(|screen| self.watches(p, screen))
                })
        })
    }
    pub(super) fn can_forward(&self) -> bool {
        self.info.policy != Policy::Isolated
            && self.info.choices.help != Help::Never
            && (self.presence.watching
                || (self.info.policy == Policy::Community && self.info.choices.help == Help::Blind))
    }
    pub(super) fn assignment(&mut self, from: PublicKey, a: Assignment) -> Result<()> {
        if self.presence.room != a.room
            || a.room == 0
            || a.epoch == 0
            || a.first_seq == 0
            || !self
                .incoming()
                .is_some_and(|l| l.stream == a.stream && l.user == self.peer_id(from))
        {
            return Ok(());
        }
        if self.presence.watching != a.secret.is_some() {
            return Ok(());
        }
        let via = a.via;
        let mut unique = HashSet::new();
        let valid = if via != from {
            self.info.policy != Policy::Isolated
                && a.forward.is_empty()
                && self.active_neighbor(&via, a.room, None)
        } else {
            a.forward.is_empty()
                || (self.can_forward()
                    && Budget::accepting(self.info.choices, self.contributed)
                    && a.forward.len() <= 3
                    && a.forward.iter().all(|k| {
                        *k != from
                            && unique.insert(*k)
                            && self.active_neighbor(
                                k,
                                a.room,
                                Some(Screen {
                                    user: self.peer_id(from),
                                    stream: a.stream,
                                }),
                            )
                    }))
        };
        if !valid {
            self.send(
                from,
                Op::Fallback {
                    stream: a.stream,
                    epoch: a.epoch,
                },
            );
            return Ok(());
        }
        let previous = self.distribution.receiving.as_mut().filter(|p| {
            p.origin == from && p.stream == a.stream && p.secret.is_some() == a.secret.is_some()
        });
        let now = Instant::now();
        let (last_seq, key_needed, prior, mut early) = if let Some(p) = previous {
            if a.first_seq < p.first_seq || a.first_seq <= p.last_seq || a.epoch == p.epoch {
                return Ok(());
            }
            (
                p.last_seq,
                p.key_needed,
                p.prior_for(a.first_seq, now),
                std::mem::take(&mut p.early),
            )
        } else {
            (0, true, None, Early::default())
        };
        let buffered = self
            .peers
            .get(&via)
            .map(|p| early.release(via, p.pipe.id, a.epoch, a.first_seq, now))
            .unwrap_or_default();
        self.distribution.receiving = Some(Receiving {
            early,
            first_seq: a.first_seq,
            prior,
            missing_since: None,
            origin: from,
            via,
            forward: a.forward,
            stream: a.stream,
            epoch: a.epoch,
            secret: a.secret.as_deref().map(bytes).transpose()?,
            last_seq,
            key_needed,
            last: now,
        });
        for raw in buffered {
            // Recheck the current assignment, consent and forwarding limits.
            // A bad media packet must not kill the control link.
            if self.active_neighbor(&via, a.room, None)
                && self.render_packet(via, &raw, true).is_err()
            {
                self.meter.totals.video_dropped += 1;
            }
        }
        Ok(())
    }
    pub(super) fn fallback(&mut self, from: PublicKey, stream: u64, epoch: u64) {
        if let Some(sender) = &self.distribution.sending
            && sender.stream == stream
            && sender.cipher.epoch == epoch
            && let Some(step) = sender.tree.get(&from)
        {
            let parent = if step.via != self.key.public() {
                step.via
            } else if !step.forward.is_empty() {
                from
            } else {
                return;
            };
            self.meter.totals.video_fallbacks += 1;
            self.distribution.excluded.insert(parent);
            self.replan();
        }
    }
    pub(super) fn check_parent(&mut self) {
        if let Some(rx) = &self.distribution.receiving
            && rx.via != rx.origin
            && (!self.peers.contains_key(&rx.via)
                || rx.last.elapsed() > Duration::from_millis(1600))
        {
            let target = rx.origin;
            let op = Op::Fallback {
                stream: rx.stream,
                epoch: rx.epoch,
            };
            self.distribution.receiving = None;
            self.send(target, op);
        }
    }

    pub(super) fn publish(&mut self, v: Video) -> Result<()> {
        let Some(tx) = &mut self.distribution.sending else {
            return Ok(());
        };
        if tx.stream != v.stream {
            return Ok(());
        }
        self.meter.totals.video_encoded += 1;
        let origin = self.key.public();
        let roots: Vec<_> = tx
            .tree
            .iter()
            .filter(|(k, s)| s.via == origin && (v.key || !tx.stalled.contains(*k)))
            .map(|(k, _)| *k)
            .collect();
        if roots.is_empty() {
            return Ok(());
        }
        let bytes = tx
            .cipher
            .seal(self.info.server, &self.key, self.presence.room, &v)?;
        for k in roots {
            let sent = self.offer(k, bytes.clone());
            let tx = self.distribution.sending.as_mut().unwrap();
            if sent {
                // Compare only the copies actually queued. A non-viewing
                // helper costs one extra source copy to reach its viewers.
                let step = &tx.tree[&k];
                let saved = step
                    .forward
                    .len()
                    .saturating_sub(usize::from(!step.watches));
                self.meter.totals.video_source_bytes += bytes.len() as u64;
                self.meter.totals.video_avoided_bytes += (bytes.len() * saved) as u64;
                tx.stalled.remove(&k);
                if let Some(backlog) = tx.backlogs.get_mut(&k) {
                    backlog.queued(bytes.len());
                }
            } else {
                tx.stalled.insert(k);
                tx.backlogs.entry(k).or_default().missed(Instant::now());
                self.meter.totals.video_dropped += 1;
            }
        }
        Ok(())
    }
}

impl Engine<'_> {
    pub(super) fn render(&mut self, from: PublicKey, raw: &[u8]) -> Result<()> {
        self.render_packet(from, raw, false)
    }
    fn render_packet(&mut self, from: PublicKey, raw: &[u8], buffered: bool) -> Result<()> {
        let Some(rx) = self.distribution.receiving.as_ref() else {
            return Ok(());
        };
        let packet = Frame::parse(raw)?;
        if packet.room != self.presence.room
            || packet.stream != rx.stream
            || packet.seq <= rx.last_seq
        {
            return Ok(());
        }
        let (forward, secret) =
            if packet.epoch == rx.epoch && packet.seq >= rx.first_seq && from == rx.via {
                (rx.forward.clone(), rx.secret)
            } else if let Some(prior) = &rx.prior
                && prior.accepts(from, packet.epoch, packet.seq, rx.first_seq, Instant::now())
            {
                (prior.continuing(&rx.forward), prior.key)
            } else {
                // A helper may already have received a rotation while this
                // viewer is still waiting for it on the control stream.
                if !buffered
                    && packet.epoch != 0
                    && packet.epoch != rx.epoch
                    && packet.seq >= rx.first_seq
                    && (from == rx.via || from == rx.origin)
                    && self.active_neighbor(&from, packet.room, None)
                    && let Some(peer) = self.peers.get_mut(&from)
                    && peer.allow(1)
                {
                    packet.authenticate(self.info.server, rx.origin)?;
                    self.distribution.receiving.as_mut().unwrap().early.hold(
                        from,
                        peer.pipe.id,
                        &packet,
                        raw,
                        Instant::now(),
                    );
                }
                return Ok(());
            };
        let origin = rx.origin;
        if !buffered && !self.peers.get_mut(&from).is_some_and(|p| p.allow(1)) {
            return Ok(());
        }
        packet.authenticate(self.info.server, origin)?;
        let rx = self.distribution.receiving.as_mut().unwrap();
        if rx.last_seq != 0 && packet.seq != rx.last_seq + 1 {
            self.meter.totals.video_dropped += (packet.seq - rx.last_seq - 1).min(3600);
            rx.key_needed = true;
        }
        if packet.seq >= rx.first_seq {
            rx.prior = None;
        }
        if rx.last_seq != 0 && secret.is_some() && rx.last.elapsed() > Duration::from_millis(500) {
            self.meter.totals.video_gaps += 1;
        }
        rx.last_seq = packet.seq;
        rx.last = Instant::now();

        if !forward.is_empty() {
            let bytes: Arc<[u8]> = raw.into();
            let mut stopped = false;
            for k in forward {
                if !self.active_neighbor(
                    &k,
                    packet.room,
                    Some(Screen {
                        user: self.peer_id(origin),
                        stream: packet.stream,
                    }),
                ) {
                    let rx = self.distribution.receiving.as_mut().unwrap();
                    rx.forward.retain(|peer| *peer != k);
                    rx.missing_since.get_or_insert_with(Instant::now);
                    continue;
                }
                if !self.can_forward()
                    || !self.distribution.budget.spend(
                        self.info.choices,
                        self.contributed,
                        bytes.len(),
                    )
                    || self
                        .app
                        .contribution
                        .as_ref()
                        .is_some_and(|s| !s.charge(bytes.len()))
                {
                    self.distribution
                        .receiving
                        .as_mut()
                        .unwrap()
                        .forward
                        .clear();
                    stopped = true;
                    break;
                }
                if !self.offer(k, bytes.clone()) {
                    if let Some(session) = &self.app.contribution {
                        session.pressure(false);
                    }
                    // Drain each independent path. A full queue at one
                    // neighbor must not withhold the frame from the others.
                    self.distribution
                        .receiving
                        .as_mut()
                        .unwrap()
                        .forward
                        .retain(|peer| *peer != k);
                    stopped = true;
                    continue;
                }
                self.contributed += bytes.len() as u64;
                self.meter.totals.forwarded_bytes += bytes.len() as u64;
            }
            // Ask for a replacement while there is still room to forward
            // in-flight data. The per-copy hard limit always applies.
            let retiring = self.presence.help != Help::Never
                && !Budget::accepting(self.info.choices, self.contributed);
            if (stopped || retiring) && self.app.contribution.is_some() {
                // A local cap can fall below bytes already sent in the
                // rolling second. Withdraw this offer while they expire.
                // Fallback would blacklist this helper for the broadcast.
                if stopped {
                    self.distribution.retry_at = Some(Instant::now() + Duration::from_secs(1));
                }
                if self.refresh_offer() {
                    self.announce_presence();
                }
            } else if stopped || retiring {
                let rx = self.distribution.receiving.as_mut().unwrap();
                rx.missing_since = None;
                let epoch = rx.epoch;
                self.send(
                    origin,
                    Op::Fallback {
                        stream: packet.stream,
                        epoch,
                    },
                );
                if retiring {
                    self.changed();
                }
            }
        }
        if let Some(key) = secret
            && self.presence.watching
        {
            let frame = packet.open(&key)?;
            let rx = self.distribution.receiving.as_mut().unwrap();
            if frame.key {
                rx.key_needed = false;
            }
            if rx.key_needed || self.app.output.try_send(Packet::Video(frame)).is_err() {
                rx.key_needed = true;
                self.meter.totals.video_dropped += 1;
            } else {
                self.meter.totals.video_received += 1;
                if let Some(p) = self.peers.get(&origin)
                    && p.rtt.is_some()
                {
                    let estimate = now() as i128 + p.offset as i128 - packet.sent as i128;
                    if (0..=60_000).contains(&estimate) {
                        self.meter.transit(estimate as u32);
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_epochs_preserve_neither_a_removed_path_nor_a_renewed_deadline() {
        let [origin, stable, removed] = std::array::from_fn(|_| SecretKey::generate().public());
        let now = Instant::now();
        let mut rx = Receiving {
            early: Early::default(),
            origin,
            via: origin,
            stream: 3,
            epoch: 71,
            first_seq: 3,
            last_seq: 6,
            key_needed: false,
            last: now,
            secret: None,
            prior: None,
            missing_since: None,
            forward: vec![stable, removed],
        };
        rx.prior = rx.prior_for(8, now);
        rx.first_seq = 8;
        rx.epoch = 99;
        rx.forward = vec![stable];
        let prior = rx.prior_for(8, now + Duration::from_millis(200)).unwrap();
        assert_eq!(prior.epoch, 71);
        assert_eq!(prior.continuing(&[stable, removed]), vec![stable]);
        assert_eq!(prior.until, now + Duration::from_millis(250));
        rx.prior = Some(prior);
        assert!(rx.prior_for(8, now + Duration::from_millis(251)).is_none());
    }

    #[test]
    fn only_the_same_helper_and_continuing_viewers_may_finish_an_old_epoch() {
        let [sender, departed, stable, arriving] =
            std::array::from_fn(|_| SecretKey::generate().public());
        let now = Instant::now();
        let prior = Prior {
            epoch: 91,
            first_seq: 50,
            via: sender,
            forward: vec![departed, stable],
            key: None, // A non-viewing volunteer still has no key.
            until: now + Duration::from_millis(250),
        };
        assert!(prior.accepts(sender, 91, 50, 53, now));
        assert!(prior.accepts(sender, 91, 52, 53, now));
        assert!(!prior.accepts(departed, 91, 52, 53, now));
        assert!(!prior.accepts(sender, 92, 52, 53, now));
        assert!(!prior.accepts(sender, 91, 49, 53, now));
        assert!(!prior.accepts(sender, 91, 53, 53, now));
        assert!(!prior.accepts(sender, 91, 52, 53, now + Duration::from_millis(251)));
        assert_eq!(prior.continuing(&[stable, arriving]), vec![stable]);
        assert!(prior.continuing(&[arriving]).is_empty());
        assert!(prior.continuing(&[]).is_empty());
    }
}
