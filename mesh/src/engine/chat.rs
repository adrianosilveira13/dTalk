use super::*;
use crate::{
    history::{Event as Entry, Feedback, MAX_EVENTS, MAX_EXTRAS},
    wire::FeedbackFrame,
};
use room_model::DirectAction;

/// One bounded set of fingerprints per requested channel, no queued copies of
/// the actual messages. Re-check access every time a page leaves the device.
pub(super) struct Page {
    room: Id,
    generation: u64,
    known: HashSet<u64>,
    extra: bool,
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
        if self.peers[&to].feedback {
            self.feedback_inventory(to);
        }
    }
    pub(super) fn feedback_inventory(&mut self, to: PublicKey) {
        let target = &self.peers[&to].permit;
        let requests = self
            .m
            .directory
            .channels
            .iter()
            .filter(|c| self.m.me.allows(c.id) && target.allows(c.id))
            .map(|c| Op::Feedback {
                room: c.id,
                frame: FeedbackFrame::Have {
                    generation: c.generation,
                    fingerprints: self
                        .m
                        .feeds
                        .get(&c.id)
                        .map(Feed::extra_fingerprints)
                        .unwrap_or_default(),
                },
            })
            .collect::<Vec<_>>();
        for op in requests {
            self.send(to, op);
        }
    }

    pub(super) fn receive_feedback(
        &mut self,
        from: PublicKey,
        room: Id,
        frame: FeedbackFrame,
    ) -> Result<()> {
        ensure!(
            self.peers[&from].feedback && self.m.me.allows(room),
            "Unsupported channel metadata"
        );
        match frame {
            FeedbackFrame::Have {
                generation,
                fingerprints,
            } => self.have(from, room, generation, fingerprints, true),
            FeedbackFrame::Update { events } => {
                ensure!(!events.is_empty(), "Empty feedback");
                self.events(from, room, events, false, true)
            }
        }
    }

    pub(super) fn have(
        &mut self,
        from: PublicKey,
        room: Id,
        generation: u64,
        ids: Vec<u64>,
        extra: bool,
    ) -> Result<()> {
        ensure!(
            ids.len() <= if extra { MAX_EXTRAS } else { MAX_EVENTS },
            "Oversize inventory"
        );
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
        peer.pages.retain(|p| p.room != room || p.extra != extra);
        peer.pages.push_back(Page {
            room,
            generation,
            known: ids.into_iter().collect(),
            extra,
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
                || !self.m.me.allows(room)
                || (page.extra && !peer.feedback)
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
            let extra = page.extra;
            let events = feed.page(&mut page.known, &self.m.trust, extra);
            if events.len() == 3 && page.known.len() <= MAX_EVENTS * 2 {
                peer.pages.push_back(page);
            }
            if !events.is_empty() {
                let op = if extra {
                    Op::Feedback {
                        room,
                        frame: FeedbackFrame::Update { events },
                    }
                } else {
                    Op::History {
                        room,
                        events,
                        fresh: false,
                    }
                };
                pages.push((key, op));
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
        extra: bool,
    ) -> Result<()> {
        ensure!(
            events.len() <= 3 && self.m.me.allows(room) && self.peers[&from].permit.allows(room),
            "Invalid delivery"
        );
        let d = &self.m.directory;
        let Some(c) = d.channel(room) else {
            return Ok(());
        };
        let feed = self.m.feeds.entry(room).or_default();
        let before = fresh.then(|| feed.initial_posts(from).collect::<HashSet<_>>());
        let mut changed = false;
        for event in events {
            // Stale generation or a revoked author in an offline peer's history
            // must not tear down a live call during reconciliation.
            changed |= feed
                .merge_visible(event, c, &d.charter, extra, |key| !self.m.trust.paused(key))
                .unwrap_or(false);
        }
        if changed {
            self.dirty = true;
            if let Some(known) = before {
                for message in feed.initial_posts(from).filter(|id| !known.contains(id)) {
                    use room_model::reference::{self, Reference};
                    let Some(text) = feed.post_text(from, message, c.generation) else {
                        continue;
                    };
                    let (reference, silent, body) = reference::contents(text);
                    let local = self.key.public();
                    let mentioned = crate::attachment::Info::mentions(
                        body,
                        &self.info.profile.name,
                        short_id(self.info.server, local),
                    ) || reference
                        .and_then(Reference::ping)
                        .is_some_and(|id| feed.post_text(local, id, c.generation).is_some());
                    let broadcast = from == self.info.server
                        && reference::Audience::parse(body)
                            .is_some_and(|tag| tag.includes(self.away));
                    self.app.emit(Server::Posted {
                        mentioned,
                        broadcast,
                        silent,
                        topic: reference.and_then(Reference::topic),
                        room,
                        author: short_id(self.info.server, from),
                        message,
                    });
                }
            }
            if room == self.focus {
                self.history();
            }
        }
        Ok(())
    }

    pub(super) fn write_feedback(&mut self, room: Id, id: u64, action: Feedback) -> Result<()> {
        ensure!(self.m.me.allows(room), "Canal indisponível.");
        let channel = self
            .m
            .directory
            .channel(room)
            .context("Canal indisponível.")?;
        let feed = self
            .m
            .feeds
            .get_mut(&room)
            .context("Mensagem indisponível.")?;
        let event = feed.feedback(&self.key, &self.m.proof, id, action)?;
        feed.merge_visible(
            event.clone(),
            channel,
            &self.m.directory.charter,
            true,
            |k| !self.m.trust.paused(k),
        )?;
        self.dirty = true;
        if room == self.focus {
            self.history();
        }
        let raw = Op::Feedback {
            room,
            frame: FeedbackFrame::Update {
                events: vec![event],
            },
        }
        .pack()?;
        let recipients = self
            .peers
            .iter()
            .filter_map(|(&k, p)| (p.feedback && p.permit.allows(room)).then_some(k))
            .collect::<Vec<_>>();
        for k in recipients {
            self.offer(k, raw.clone());
        }
        Ok(())
    }

    pub(super) fn write_chat(&mut self, action: DirectAction) -> Result<()> {
        self.write_in(self.focus, action)
    }
    pub(super) fn write_in(&mut self, room: Id, action: DirectAction) -> Result<()> {
        if let DirectAction::React { id, icon } = action
            && icon >= room_model::emoji::BASE_ICONS
        {
            return self.write_feedback(room, id, Feedback::Emoji(icon));
        }
        ensure!(self.m.me.allows(room), "Canal indisponível.");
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
            if room == self.focus {
                self.history();
            }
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
