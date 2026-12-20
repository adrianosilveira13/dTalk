use super::*;
use crate::history::{Event as Entry, MAX_EVENTS};
use room_model::DirectAction;

/// One bounded set of fingerprints per requested channel, no queued copies of
/// the actual messages. Re-check access every time a page leaves the device.
pub(super) struct Page {
    room: Id,
    generation: u64,
    known: HashSet<u64>,
}

impl Engine<'_> {
    pub(super) fn inventory(&mut self, to: PublicKey) {
        let target = &self.peers[&to].permit;
        let requests: Vec<_> = self
            .m
            .directory
            .channels
            .iter()
            .filter(|r| target.allows(r.id))
            .map(|r| Op::Have {
                room: r.id,
                generation: r.generation,
                fingerprints: self
                    .m
                    .feeds
                    .get(&r.id)
                    .map(Feed::fingerprints)
                    .unwrap_or_default(),
            })
            .collect();
        for op in requests {
            self.send(to, op);
        }
    }

    pub(super) fn have(
        &mut self,
        from: PublicKey,
        room: Id,
        generation: u64,
        ids: Vec<u64>,
    ) -> Result<()> {
        ensure!(ids.len() <= MAX_EVENTS, "Oversize inventory");
        let peer = self.peers.get_mut(&from).unwrap();
        if !peer.permit.allows(room)
            || !self
                .m
                .directory
                .channel(room)
                .is_some_and(|r| r.generation == generation)
            || !self.m.feeds.contains_key(&room)
        {
            return Ok(());
        }
        peer.pages.retain(|p| p.room != room);
        peer.pages.push_back(Page {
            room,
            generation,
            known: ids.into_iter().collect(),
        });
        Ok(())
    }
    pub(super) fn flush_pages(&mut self) {
        let mut pages = Vec::new();
        for (&key, peer) in &mut self.peers {
            let Some(mut page) = peer.pages.pop_front() else {
                continue;
            };
            let room = page.room;
            if !peer.permit.allows(room)
                || !self
                    .m
                    .directory
                    .channel(room)
                    .is_some_and(|r| r.generation == page.generation)
            {
                continue;
            }
            let Some(feed) = self.m.feeds.get(&room) else {
                continue;
            };
            let events = feed.page(&mut page.known, &self.m.trust);
            if events.len() == 3 && page.known.len() <= MAX_EVENTS * 2 {
                peer.pages.push_back(page);
            }
            if !events.is_empty() {
                pages.push((
                    key,
                    Op::History {
                        room,
                        events,
                        fresh: false,
                    },
                ));
            }
        }
        for (key, op) in pages {
            self.send(key, op);
        }
    }

    pub(super) fn events(
        &mut self,
        from: PublicKey,
        room: Id,
        events: Vec<Entry>,
        fresh: bool,
    ) -> Result<()> {
        ensure!(
            events.len() <= 3 && self.peers[&from].permit.allows(room),
            "Invalid delivery"
        );
        let d = &self.m.directory;
        let Some(c) = d.channel(room) else {
            return Ok(());
        };
        let feed = self.m.feeds.entry(room).or_default();
        let mut changed = false;
        for event in events {
            // Stale generation or a revoked author in an offline peer's history
            // must not tear down a live call during reconciliation.
            changed |= feed
                .merge_visible(event, c, &d.charter, |key| !self.m.trust.paused(key))
                .unwrap_or(false);
        }
        if changed {
            self.dirty = true;
            if room == self.focus {
                self.history();
            } else if fresh {
                self.app.emit(Server::Unread { room });
            }
        }
        Ok(())
    }

    pub(super) fn write_chat(&mut self, action: DirectAction) -> Result<()> {
        let room = self.focus;
        let channel = self
            .m
            .directory
            .channel(room)
            .context("Canal indisponível.")?;
        let op = if matches!(action, DirectAction::Typing) {
            Op::Typing { room }
        } else {
            let feed = self.m.feeds.entry(room).or_default();
            let event = feed.make(
                &self.key,
                &self.m.proof,
                channel,
                self.info.server,
                &self.info.profile,
                action,
            )?;
            feed.merge(event.clone(), channel, &self.m.directory.charter)?;
            self.dirty = true;
            self.history();
            Op::History {
                room,
                events: vec![event],
                fresh: true,
            }
        };
        let raw = op.pack()?;
        let recipients: Vec<_> = self
            .peers
            .iter()
            .filter_map(|(&k, p)| p.permit.allows(room).then_some(k))
            .collect();
        for k in recipients {
            self.offer(k, raw.clone());
        }
        Ok(())
    }
}
