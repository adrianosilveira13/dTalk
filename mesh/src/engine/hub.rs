//! Admission and backpressure stay with the membership actor. The file
//! worker has no transport handle and cannot bypass the live charter.
use super::*;
use crate::hub::{Access, Delivery, Frame};
use std::{collections::VecDeque, sync::atomic::Ordering};

#[derive(Default)]
pub(super) struct Link {
    pub sent: bool,
    pub offered: bool,
    pub packages: bool,
    pending: VecDeque<Delivery>,
    bytes: usize,
    frames: u32,
    announcements: u32,
}
impl Link {
    pub fn refill(&mut self) {
        self.bytes = 96 * 1024 * 1024;
        self.frames = 2048;
        self.announcements = 160;
    }
    pub fn accept(&mut self, frame: &Frame, n: usize) -> bool {
        if !self.offered
            || (frame.needs_packages() && !self.packages)
            || !frame.valid()
            || self.frames == 0
            || self.bytes < n
        {
            return false;
        }
        if matches!(frame, Frame::Announce { .. } | Frame::Package { .. }) {
            if self.announcements == 0 {
                return false;
            }
            self.announcements -= 1;
        }
        self.frames -= 1;
        self.bytes -= n;
        true
    }
}

impl Access {
    pub(super) fn for_member(m: &Membership, profile: &room_model::Profile) -> Self {
        Self {
            me: m.me.clone(),
            charter: m.directory.charter.clone(),
            name: profile.name.clone(),
            trust: m.trust.clone(),
            peers: Default::default(),
            packages: Default::default(),
        }
    }
}

impl Engine<'_> {
    pub(super) fn submit_share(&mut self, share: crate::hub::Share) {
        let result = (|| -> Result<bool> {
            let me = self.key.public();
            let server = self.info.server;
            share.audience.check(server, me)?;
            ensure!(
                crate::hub::PrivateFile::parse(&share.text, share.slot).is_some(),
                "Invalid private file"
            );
            let keys = share.audience.members();
            if keys.len() > 2 {
                let group = crate::PrivateGroup::new(server, keys.to_vec())?;
                ensure!(self.valid_group(&group), "Grupo privado indisponível.");
                self.submit_group(
                    group,
                    crate::wire::Whisper::Say {
                        id: share.slot,
                        text: share.text,
                    },
                    share.result.clone(),
                );
                return Ok(true);
            }
            for &key in keys {
                if key == me {
                    continue;
                }
                ensure!(
                    !self.ended
                        && self.m.directory.charter.permits(&self.m.me)
                        && !self.m.trust.paused(key)
                        && self.key_for(self.peer_id(key)) == Some(key)
                        && self.peers.get(&key).is_some_and(|p| p.hub.sent
                            && p.hub.offered
                            && p.hub.packages
                            && !p.bad
                            && !p.pipe.closed()
                            && p.presence.is_some()
                            && self.m.directory.charter.permits(&p.permit)
                            && self.m.me.overlaps(&p.permit)),
                    crate::hub::PRIVATE_OFFLINE
                );
            }
            let note = crate::wire::Whisper::Say {
                id: share.slot,
                text: share.text,
            };
            let peer = if keys[0] == me { keys[1] } else { keys[0] };
            self.direct(peer, note, true)?;
            Ok(false)
        })();
        if !matches!(result, Ok(true)) {
            let _ = share.result.try_send(result.map(|_| ()));
        }
    }

    pub(super) fn hub_sync(&self) {
        if !self.hub.enabled() {
            return;
        }
        let mut access = Access::for_member(&self.m, &self.info.profile);
        if !self.ended {
            for (&key, p) in &self.peers {
                if p.hub.offered
                    && !p.bad
                    && !p.pipe.closed()
                    && self.m.directory.charter.permits(&p.permit)
                    && self.m.me.overlaps(&p.permit)
                    && !self.m.trust.paused(key)
                {
                    access.peers.insert(key, (p.pipe.id, p.permit.clone()));
                    if p.hub.packages {
                        access.packages.insert(key);
                    }
                }
            }
        }
        self.hub.update(access);
    }

    pub(super) fn hub_frame(&self, from: PublicKey, frame: Frame) -> Result<()> {
        let p = &self.peers[&from];
        ensure!(
            p.hub.offered
                && p.hub.sent
                && (!frame.needs_packages() || p.hub.packages)
                && !self.ended
                && self.m.directory.charter.permits(&self.m.me)
                && self.m.directory.charter.permits(&p.permit)
                && self.m.me.overlaps(&p.permit)
                && !self.m.trust.paused(from)
                && frame.valid(),
            "File hub not negotiated or invalid"
        );
        self.hub.receive(from, p.pipe.id, frame);
        Ok(())
    }

    pub(super) fn hub_delivery(&mut self, delivery: Delivery) {
        let to = delivery.to;
        if let Some(p) = self.peers.get_mut(&to)
            && p.hub.offered
            && p.pipe.id == delivery.link
        {
            p.hub.pending.push_back(delivery);
            self.flush_hub_for(to);
        }
    }

    fn flush_hub_for(&mut self, to: PublicKey) {
        while let Some(peer) = self.peers.get_mut(&to) {
            if !peer.bulk_ready() {
                return;
            }
            let Some(d) = peer.hub.pending.pop_front() else {
                return;
            };
            if d.valid.load(Ordering::Acquire)
                && !self.ended
                && peer.hub.offered
                && peer.hub.sent
                && !self.m.trust.paused(to)
                && self.m.directory.charter.permits(&self.m.me)
                && self.m.directory.charter.permits(&peer.permit)
                && self.m.me.overlaps(&peer.permit)
                && d.link == peer.pipe.id
                && !self.m.trust.paused(d.author.device)
                && self.m.directory.charter.permits(&d.author)
                && self.m.me.overlaps(&d.author)
                && peer.permit.overlaps(&d.author)
            {
                self.offer(to, d.bytes);
            }
        }
    }

    pub(super) fn retry_hub(&mut self) {
        let keys: Vec<_> = self
            .peers
            .iter()
            .filter_map(|(&k, p)| (!p.hub.pending.is_empty()).then_some(k))
            .collect();
        for key in keys {
            self.flush_hub_for(key);
        }
    }
    pub(super) fn hub_pending(&self) -> bool {
        self.peers.values().any(|p| !p.hub.pending.is_empty())
    }
}
