//! The membership actor is the only owner of links. Recheck all grants
//! immediately before both accepting a job and offering a queued frame.
use super::*;
use crate::{
    GroupLog,
    group::mail::{Frame, Token},
};
use crossbeam_channel::Sender;
use worker::{Commit, Job, Request};

#[derive(Default)]
pub(in crate::engine) struct Link {
    last: Option<Instant>,
    last_receipts: Option<Instant>,
    cursor: usize,
    pending: VecDeque<(GroupId, Token)>,
    queued: HashSet<(GroupId, Token)>,
}

const PAGE: usize = 128;

impl Link {
    fn push(&mut self, id: GroupId, token: Token) {
        if self.pending.len() >= 2 * PAGE {
            // Never let a slow link accumulate stale versions indefinitely.
            // The authoritative records remain in the log for the next pass.
            self.last = None;
            return;
        }
        if self.queued.insert((id, token)) {
            self.pending.push_back((id, token));
        }
    }
    fn pop(&mut self) -> Option<(GroupId, Token)> {
        let item = self.pending.pop_front()?;
        self.queued.remove(&item);
        Some(item)
    }
}

impl Engine<'_> {
    pub(in crate::engine) fn valid_group(&self, group: &PrivateGroup) -> bool {
        let me = self.key.public();
        let charter = &self.m.directory.charter;
        if self.ended
            || !group.contains(me)
            || group.server() != self.info.server
            || !charter.permits(&self.m.me)
        {
            return false;
        }
        let mut permits = vec![&self.m.me];
        for &key in group.members().iter().filter(|&&k| k != me) {
            // Cached contacts carry a verified permit. Display roster entries,
            // aliases and short IDs alone never authorize an offline member.
            let Some(grant) = self
                .peers
                .get(&key)
                .map(|p| &p.permit)
                .or_else(|| self.m.contacts.items.get(&key).map(|c| &c.permit))
            else {
                return false;
            };
            if self.m.trust.paused(key)
                || grant.device != key
                || !charter.permits(grant)
                || permits.iter().any(|p| !p.overlaps(grant))
            {
                return false;
            }
            permits.push(grant);
        }
        true
    }

    fn group_link(&self, who: PublicKey) -> bool {
        self.peers.get(&who).is_some_and(|p| {
            p.groups
                && !p.bad
                && !p.pipe.closed()
                && p.presence.is_some()
                && self.key_for(self.peer_id(who)) == Some(who)
        })
    }

    pub(super) fn queued_group_note(&self, group: &PrivateGroup, note: &Whisper) -> bool {
        let id = match note {
            Whisper::Say { id, .. }
            | Whisper::Edit { id, .. }
            | Whisper::Remove { id }
            | Whisper::React { id, .. } => *id,
            Whisper::Typing => return false,
        };
        self.groups
            .get(&group.id())
            .and_then(|g| g.log.as_ref())
            .is_some_and(|log| log.delivery(id).is_some() || log.removed(id))
    }

    pub(in crate::engine) fn use_delivery(&self, group: &PrivateGroup, note: &Whisper) -> bool {
        if !matches!(note, Whisper::Say { .. }) {
            return self.queued_group_note(group, note);
        }
        !self.live_group(group)
            || group.members().iter().all(|&k| {
                k == self.key.public() || self.peers.get(&k).is_some_and(|p| p.delivery.is_some())
            })
    }

    pub(super) fn group_typing(&mut self, group: &PrivateGroup) {
        if self.valid_group(group) {
            for &k in group.members() {
                if self.group_link(k) {
                    self.send(
                        k,
                        Op::Group {
                            members: group.members().to_vec(),
                            note: Whisper::Typing,
                        },
                    );
                }
            }
        }
    }

    pub(in crate::engine) fn enqueue_group(
        &self,
        group: PrivateGroup,
        note: Whisper,
        reply: Reply,
    ) -> Result<()> {
        ensure!(self.valid_group(&group), UNAVAILABLE);
        self.mail.enqueue(Job::Apply {
            group,
            request: Request::Local(note, self.info.profile.clone()),
            reply,
        })
    }

    pub(in crate::engine) fn submit_group(
        &mut self,
        group: PrivateGroup,
        note: Whisper,
        reply: Sender<Result<()>>,
    ) {
        let result = if self.use_delivery(&group, &note) {
            match self.enqueue_group(group, note, Reply::Text(reply.clone())) {
                Ok(()) => return,
                Err(e) => Err(e),
            }
        } else {
            self.group_update(group, self.key.public(), note)
        };
        let _ = reply.try_send(result);
    }

    pub(in crate::engine) fn receive_mail(
        &mut self,
        who: PublicKey,
        members: Vec<PublicKey>,
        frame: Frame,
    ) -> Result<()> {
        ensure!(
            self.group_link(who) && self.peers[&who].delivery.is_some(),
            UNAVAILABLE
        );
        ensure!(
            members
                .windows(2)
                .all(|p| p[0].as_bytes() < p[1].as_bytes()),
            UNAVAILABLE
        );
        let group = PrivateGroup::new(self.info.server, members)?;
        ensure!(group.contains(who) && self.valid_group(&group), UNAVAILABLE);
        self.mail.enqueue(Job::Apply {
            group,
            request: Request::Receive(who, frame),
            reply: Reply::Remote,
        })
    }

    pub(in crate::engine) fn forget_group(
        &self,
        group: Option<GroupId>,
        message: Option<u64>,
        reply: Sender<Result<crate::attachment::Response>>,
    ) -> Result<()> {
        self.mail.enqueue(Job::Forget {
            group,
            message,
            reply,
        })
    }
    fn failed_group(&mut self, reply: Reply, error: anyhow::Error) {
        match reply {
            Reply::Text(tx) => {
                let _ = tx.try_send(Err(error));
            }
            Reply::File(_, _, tx) => {
                let _ = tx.try_send(Err(error));
            }
            Reply::Action => self.app.error(error.to_string()),
            Reply::Remote => {}
        }
    }

    fn display_log(&mut self, log: Arc<GroupLog>) {
        let mut view = self.app.view.lock().unwrap_or_else(|e| e.into_inner());
        Arc::make_mut(&mut view.group_logs).insert(log.group().id(), log);
    }

    pub(in crate::engine) fn group_commit(&mut self, commit: Commit) {
        let (log, result, from, reply) = match commit {
            Commit::Failed(reply, error) => return self.failed_group(reply, error),
            Commit::EraseFailed {
                removed,
                reply,
                error,
            } => {
                // Each file is atomic. If clearing all groups failed midway,
                // stop offering every copy that was successfully erased.
                for id in removed {
                    self.forget_group_media(Some(id), None);
                    self.groups.remove(&id);
                    let mut view = self.app.view.lock().unwrap_or_else(|e| e.into_inner());
                    Arc::make_mut(&mut view.group_logs).remove(&id);
                }
                let _ = reply.try_send(Err(error));
                return;
            }
            Commit::Forgotten {
                group,
                message,
                log,
                reply,
            } => {
                self.forget_group_media(group, message);
                if let (Some(id), Some(message)) = (group, message) {
                    if let Some(thread) = self.groups.get_mut(&id) {
                        thread.rows.retain(|row| row.id != message);
                        thread.log = log.clone();
                    }
                    if let Some(log) = log
                        && self.valid_group(log.group())
                    {
                        self.display_log(log);
                    }
                } else {
                    self.groups.retain(|id, _| group.is_some_and(|g| g != *id));
                    let mut view = self.app.view.lock().unwrap_or_else(|e| e.into_inner());
                    Arc::make_mut(&mut view.group_logs)
                        .retain(|id, _| group.is_some_and(|g| g != *id));
                }
                let _ = reply.try_send(Ok(crate::attachment::Response::Forgotten));
                return;
            }
            Commit::Loaded(log) => {
                let group = log.group().clone();
                let active = self.valid_group(&group);
                let mut rows = log.messages().collect::<VecDeque<_>>();
                rows.drain(..rows.len().saturating_sub(room_model::MAX_CHAT));
                let id = group.id();
                self.groups.insert(
                    id,
                    GroupThread {
                        group,
                        rows,
                        log: Some(log.clone()),
                    },
                );
                if active {
                    self.display_log(log);
                }
                // A very fast authenticated link may already have sent its first inventory.
                for peer in self.peers.values_mut().filter_map(|p| p.delivery.as_mut()) {
                    peer.last = None;
                    peer.last_receipts = None;
                    peer.cursor = 0;
                }
                return;
            }
            Commit::Ready {
                log,
                result,
                from,
                reply,
            } => (log, result, from, reply),
        };
        let group = log.group().clone();
        let id = group.id();
        let allowed = self.valid_group(&group);
        if allowed && result.changed {
            self.display_log(log.clone());
        }
        let thread = self.groups.entry(id).or_insert_with(|| GroupThread {
            group: group.clone(),
            rows: Default::default(),
            log: None,
        });
        if result.changed {
            // A private package may have scrolled out of the short live
            // window while its message is still in the delivery history.
            if let Some((by, DirectUpdate::Removed(message))) = &result.update
                && *by == self.key.public()
                && let Some(old) = thread.log.as_ref().and_then(|log| log.message(*message))
                && let Some(file) = crate::hub::PrivateFile::parse(&old.text, *message)
            {
                self.hub.retract_file(file.slot);
            }
            thread.log = Some(log.clone());
        }
        if let Some((by, update)) = result.update {
            let _ = direct::apply(&mut thread.rows, &update);
            if allowed {
                self.app.emit(Server::Group {
                    id,
                    members: group.keys(),
                    author: short_id(self.info.server, by),
                    update,
                });
            }
        }
        if allowed && (result.changed || result.answer) {
            for &k in group.members() {
                if (result.changed || Some(k) == from)
                    && let Some(link) = self.peers.get_mut(&k).and_then(|p| p.delivery.as_mut())
                {
                    link.push(id, result.token);
                }
            }
        }
        if !allowed {
            self.failed_group(reply, anyhow::anyhow!(UNAVAILABLE));
            return;
        }
        use crate::attachment::Response;
        match reply {
            Reply::Text(tx) => {
                let _ = tx.try_send(Ok(()));
            }
            Reply::File(message, file, tx) => {
                self.publish_group_file(group, message, *file);
                let _ = tx.try_send(Ok(Response::Published(message)));
            }
            Reply::Action | Reply::Remote => {}
        }
    }

    pub(in crate::engine) fn flush_mail(&mut self) {
        let keys: Vec<_> = self
            .peers
            .iter()
            .filter_map(|(&k, p)| {
                (p.delivery.is_some() && p.presence.is_some() && p.bulk_ready()).then_some(k)
            })
            .collect();
        for to in keys {
            let link = self.peers.get_mut(&to).unwrap().delivery.as_mut().unwrap();
            if link.pending.len() < PAGE / 4
                && link
                    .last
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(15))
            {
                // On reconnect also ask devices that already hold the post
                // for any confirmations we missed. Routine retries target
                // missing copies only, with a slower receipt reconciliation.
                let receipts = link
                    .last_receipts
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(120));
                let inventory = self
                    .groups
                    .iter()
                    .filter_map(|(&id, g)| {
                        let log = g.log.as_ref()?;
                        g.group.contains(to).then_some((id, log))
                    })
                    .flat_map(|(id, log)| {
                        log.inventory(to, receipts).map(move |token| (id, token))
                    });
                for (id, token) in inventory.skip(link.cursor) {
                    link.cursor += 1;
                    if let Some(token) = token {
                        link.push(id, token);
                    }
                    if link.pending.len() >= PAGE {
                        break;
                    }
                }
                if link.pending.len() < PAGE {
                    link.cursor = 0;
                    link.last = Some(Instant::now());
                    if receipts {
                        link.last_receipts = link.last;
                    }
                }
            }
            // Bound catch-up per link, yielding to calls and current traffic.
            for _ in 0..2 {
                let Some((id, token)) = self
                    .peers
                    .get_mut(&to)
                    .and_then(|p| p.delivery.as_mut()?.pop())
                else {
                    break;
                };
                let Some(g) = self.groups.get(&id) else {
                    continue;
                };
                if g.group.contains(to)
                    && self.valid_group(&g.group)
                    && let Some(frame) = g.log.as_ref().and_then(|log| log.frame(token, to))
                {
                    self.send(
                        to,
                        Op::GroupSync {
                            members: g.group.members().to_vec(),
                            frame,
                        },
                    );
                }
            }
        }
    }
}
