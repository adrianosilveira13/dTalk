//! The v1 live path remains available to mixed groups. New groups use the
//! same fixed roster with replayable, individually authenticated deliveries.
mod sync;
mod worker;
use super::*;
use crate::{GroupId, MAX_PRIVATE_GROUPS, PrivateGroup, wire::Whisper};
use room_model::{Chat, DirectAction, DirectUpdate};
use std::collections::VecDeque;
pub(super) use sync::Link;
pub(super) use worker::{Delivery, Reply};

const UNAVAILABLE: &str = "Grupo privado indisponível.";
pub(super) struct GroupThread {
    pub group: PrivateGroup,
    pub rows: VecDeque<Chat>,
    pub log: Option<Arc<crate::GroupLog>>,
}

impl Engine<'_> {
    fn live_group(&self, group: &PrivateGroup) -> bool {
        let me = self.key.public();
        let charter = &self.m.directory.charter;
        if self.ended
            || !group.contains(me)
            || group.server() != self.info.server
            || !charter.permits(&self.m.me)
        {
            return false;
        }
        let mut grants = vec![&self.m.me];
        for &key in group.members() {
            if key == me {
                continue;
            }
            let Some(p) = self.peers.get(&key) else {
                return false;
            };
            if !p.groups
                || p.presence.is_none()
                || p.bad
                || p.pipe.closed()
                || self.m.trust.paused(key)
                || self.key_for(self.peer_id(key)) != Some(key)
                || !charter.permits(&p.permit)
                || grants.iter().any(|prior| !prior.overlaps(&p.permit))
            {
                return false;
            }
            grants.push(&p.permit);
        }
        true
    }
    pub(super) fn group_received(
        &mut self,
        from: PublicKey,
        members: Vec<PublicKey>,
        note: Whisper,
    ) -> Result<()> {
        ensure!(
            members
                .windows(2)
                .all(|p| p[0].as_bytes() < p[1].as_bytes()),
            "Invalid group order"
        );
        let group = PrivateGroup::new(self.info.server, members)?;
        ensure!(
            group.contains(from) && from != self.key.public(),
            "Invalid group sender"
        );
        // A legacy live edit must never replace a queued group message.
        ensure!(
            self.live_group(&group)
                || (matches!(note, Whisper::Typing) && self.valid_group(&group)),
            UNAVAILABLE
        );
        ensure!(!self.queued_group_note(&group, &note), UNAVAILABLE);
        self.group_update(group, from, note)
    }
    pub(super) fn group_action(&mut self, group: PrivateGroup, action: DirectAction) -> Result<()> {
        let note = direct::note(action);
        if matches!(note, Whisper::Typing) {
            self.group_typing(&group);
            return Ok(());
        }
        if self.use_delivery(&group, &note) {
            return self.enqueue_group(group, note, Reply::Action);
        }
        self.group_update(group, self.key.public(), note)
    }
    pub(super) fn group_update(
        &mut self,
        group: PrivateGroup,
        from: PublicKey,
        note: Whisper,
    ) -> Result<()> {
        ensure!(
            self.valid_group(&group)
                && (matches!(note, Whisper::Typing) || self.live_group(&group)),
            UNAVAILABLE
        );
        let me = self.key.public();
        let local = from == me;
        let id = group.id();
        let existing = self.groups.get(&id);
        if let Some(g) = existing {
            ensure!(g.group == group, "Invalid group");
        } else if matches!(note, Whisper::Typing) {
            return Ok(());
        } else {
            ensure!(
                self.groups.len() < MAX_PRIVATE_GROUPS && matches!(note, Whisper::Say { .. }),
                "Grupo privado indisponível."
            );
        }
        let profile = if local {
            &self.info.profile
        } else {
            &self.peers[&from]
                .presence
                .as_ref()
                .context(UNAVAILABLE)?
                .profile
        };
        let author = self.peer_id(from);
        let empty = VecDeque::new();
        let update = direct::validate(
            &note,
            author,
            profile,
            existing.map_or(&empty, |g| &g.rows),
            true,
        )?;
        if local {
            let frame = Op::Group {
                members: group.members().to_vec(),
                note,
            }
            .pack()?;
            let mut staged = Vec::new();
            for key in group.members().iter().filter(|&&k| k != me) {
                staged.push(
                    self.peers[key]
                        .pipe
                        .stage_control(frame.clone())
                        .context(UNAVAILABLE)?,
                );
            }
            for send in staged {
                send();
                self.meter.totals.up_bytes += frame.len() as u64;
            }
            if matches!(update, DirectUpdate::Typing) {
                return Ok(());
            }
        }
        let members = group.keys();
        let thread = self.groups.entry(id).or_insert_with(|| GroupThread {
            group,
            rows: VecDeque::new(),
            log: None,
        });
        let withdrawn = direct::removed_file(&update, &thread.rows, local);
        direct::apply(&mut thread.rows, &update)?;
        if let Some(slot) = withdrawn {
            self.hub.retract_file(slot);
        }
        self.app.emit(Server::Group {
            id,
            members,
            author,
            update,
        });
        Ok(())
    }
    pub(super) fn disband(&mut self, peer: PublicKey) {
        let ended: Vec<GroupId> = self
            .groups
            .iter()
            .filter_map(|(&id, g)| (g.group.contains(peer) && g.log.is_none()).then_some(id))
            .collect();
        for id in ended {
            self.groups.remove(&id);
            self.app.emit(Server::GroupEnded { id });
        }
    }
}
