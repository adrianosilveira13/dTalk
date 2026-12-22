use super::*;
use crate::platform::peers::chat::{Conversation, LIMIT, Record};
use std::collections::HashSet;

pub(super) type Batch = std::thread::JoinHandle<Vec<(Thread, Conversation, Result<Record>)>>;

impl App {
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn qa_long_history(&mut self) {
        let Thread::Direct(id) = self.inbox.open.unwrap() else {
            unreachable!()
        };
        let contact = self.inbox.contacts.get_mut(&id).unwrap();
        let mut template = contact.messages[0].clone();
        let time = template.time;
        let mut older = Vec::new();
        for i in 1..LIMIT {
            template.time = time.saturating_sub((LIMIT - i) as u64 * 79_000);
            template.id = 25_000 + i as u64;
            template.text = format!(
                "**Histórico {i:04}** · Nesta partida vamos testar o modo em grupo com @Alex.\n||Resultado oculto||"
            );
            template.author = if i % 3 == 0 { self.me } else { id };
            template.profile = if i % 3 == 0 {
                self.prefs.profile.clone()
            } else {
                contact.profile.clone()
            };
            older.push(template.clone());
        }
        older.append(&mut contact.messages);
        contact.messages = older;
        self.chat_ui.bottom = true;
        self.persist_chat(Thread::Direct(id));
    }
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn qa_history_ready(&self) -> bool {
        self.inbox.loading.is_none() && !self.inbox.check_directory && !self.inbox.loaded.is_empty()
    }
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn qa_private_count(&self) -> usize {
        self.inbox.threads().map(|(_, c)| c.messages.len()).sum()
    }
    pub(in crate::ui) fn chat_device(&self, id: Uid) -> Option<peer_rooms::PublicKey> {
        self.inbox.contacts.get(&id)?.device
    }
    // The local archive already flushes synchronously on explicit erasure.
    // Include the ordered delivery writer in that barrier, even on startup.
    // No network round trip or acknowledgement from a peer is involved.
    fn erase_deliveries(&self, group: Option<GroupId>, message: Option<u64>) -> Result<()> {
        use peer_rooms::attachment::{Request, Response};
        let mesh = self
            .mesh
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Arquivo indisponível."))?;
        let request = match group {
            Some(group) => Request::ForgetGroup { group, message },
            None => Request::ForgetAllGroups,
        };
        let task = mesh.attachment(request)?;
        let result = task.result.recv_timeout(Duration::from_secs(3))??;
        anyhow::ensure!(
            matches!(result, Response::Forgotten),
            "Não foi possível apagar a cópia local."
        );
        Ok(())
    }
    fn clear_local_media(&mut self, t: Thread, message: Option<u64>) {
        use peer_rooms::attachment::Request;
        self.chat_ui.files.forget(t, message);
        if let Some(mesh) = &self.mesh {
            let request = match t {
                Thread::Direct(id) => self
                    .chat_device(id)
                    .map(|peer| Request::Forget { peer, message }),
                Thread::Group(_) | Thread::Room(_) => None,
            };
            if let Some(req) = request {
                let _ = mesh.attachment(req);
            }
        }
    }
    pub(in crate::ui) fn live_message(&self, id: u64) -> bool {
        self.inbox.open.is_none_or(|t| {
            self.inbox.contact(t).is_some_and(|c| {
                (c.connected && c.live.contains(&id))
                    || c.can_queue
                        && c.delivery
                            .as_ref()
                            .is_some_and(|log| log.delivery(id).is_some())
            })
        })
    }

    // A queued post can be edited or reacted to when offline. Inline media
    // still requires the original author, even when a relay carried the post.
    pub(in crate::ui) fn live_attachment(&self, message: &Chat) -> bool {
        let Some(Thread::Group(group)) = self.inbox.open else {
            return self.live_message(message.id);
        };
        if message.author == self.me {
            return self
                .inbox
                .groups
                .get(&group)
                .is_some_and(|c| c.live.contains(&message.id));
        }
        self.live_message(message.id)
            && self
                .inbox
                .contacts
                .get(&message.author)
                .is_some_and(|c| c.connected)
    }

    pub(in crate::ui) fn can_send_to(&self, t: Thread) -> bool {
        self.connected
            && match t {
                Thread::Room(id) => self.channel(id).is_some(),
                Thread::Group(_) => self.inbox.contact(t).is_some_and(|c| c.can_queue),
                Thread::Direct(_) => self.inbox.contact(t).is_some_and(|c| c.connected),
            }
    }
    pub(in crate::ui) fn add_unread(&mut self, t: Thread) {
        let count = match t {
            Thread::Room(id) => self.unread.entry(id).or_default(),
            _ => {
                let Some(c) = self.inbox.contact_mut(t) else {
                    return;
                };
                &mut c.unread
            }
        };
        *count = count.saturating_add(1);
    }
    pub(in crate::ui) fn sync_unread(&mut self, t: Thread) {
        let count = self
            .chat_ui
            .marks
            .get(&t)
            .map_or(0, |m| m.pending.len() as u32);
        if count != self.unread_count(t) {
            self.chat_ui.revision = self.chat_ui.revision.wrapping_add(1);
        }
        match t {
            Thread::Room(id) => {
                if count > 0 {
                    self.unread.insert(id, count);
                } else {
                    self.unread.remove(&id);
                }
            }
            _ => {
                if let Some(c) = self.inbox.contact_mut(t) {
                    c.unread = count;
                }
            }
        }
    }
    pub(in crate::ui) fn clear_unread(&mut self, t: Thread) {
        self.chat_ui.marks.entry(t).or_default().clear();
        self.sync_unread(t);
        self.persist_chat(t);
    }

    pub(in crate::ui) fn local_key(&self, t: Thread) -> Option<Conversation> {
        self.inbox.loaded.get(&t).copied()
    }
    pub(in crate::ui) fn set_chat_alert(&mut self, t: Thread) {
        let Some(marks) = self.chat_ui.marks.get(&t) else {
            return;
        };
        let topics = marks.muted_topics.iter().copied().collect();
        match t {
            Thread::Direct(id) => self.act(Action::MuteConversation(id, marks.muted, topics)),
            Thread::Group(id) => self.act(Action::MuteGroup(id, marks.muted, topics)),
            Thread::Room(_) => {}
        }
    }
    pub(in crate::ui) fn persist_chat(&mut self, t: Thread) {
        let (drafts, draft_hash) = if self
            .chat_ui
            .marks
            .get(&t)
            .is_some_and(|m| m.remember_drafts)
        {
            (self.text_drafts(t), self.draft_hash(t))
        } else {
            (vec![], 0)
        };
        let Some(archive) = self.archive.as_mut() else {
            return;
        };
        let Some(&key) = self.inbox.loaded.get(&t) else {
            self.inbox.dirty.insert(t);
            return;
        };
        let marks = self.chat_ui.marks.entry(t).or_default();
        let mut participants = vec![];
        let messages = match t {
            Thread::Group(id) => {
                let Some(c) = self.inbox.groups.get(&id) else {
                    return;
                };
                let Some(group) = &c.group else { return };
                if group.id() != id || key != Conversation::Group(id) {
                    return;
                }
                participants = group.keys();
                c.messages.clone()
            }
            Thread::Room(_) => vec![],
            Thread::Direct(id) => {
                let Some(c) = self.inbox.contacts.get(&id) else {
                    return;
                };
                if c.device.map(Conversation::Pair) != Some(key) {
                    return;
                }
                c.messages.clone()
            }
        };
        marks.draft_hash = draft_hash;
        marks.draft_changed = None;
        let record = Record {
            remember_drafts: marks.remember_drafts,
            drafts,
            kept: vec![],
            participants,
            messages,
            saved: marks.saved.iter().copied().collect(),
            pinned: marks.pinned.clone(),
            reminders: marks.reminders.iter().map(|(&k, &v)| (k, v)).collect(),
            pending: marks.pending.clone(),
            manual_unread: marks.manual_unread,
            favorite: marks.favorite,
            hidden: marks.hidden,
            group_name: marks.group_name.clone(),
            muted: marks.muted,
            mute_until: marks.mute_until,
            muted_topics: marks.muted_topics.iter().copied().collect(),
            mentions_only: marks.mentions_only,
            channel_sound: marks.channel_sound,
        };
        archive.queue(key, record);
    }

    fn restore_chat(&mut self, t: Thread, key: Conversation, result: Result<Record>) {
        self.chat_ui.revision = self.chat_ui.revision.wrapping_add(1);
        // A clear, device change or block may have raced this read.
        if self.inbox.loaded.contains_key(&t) {
            return;
        }
        if let Thread::Direct(id) = t
            && self
                .inbox
                .contacts
                .get(&id)
                .and_then(|c| c.device)
                .map(Conversation::Pair)
                != Some(key)
        {
            return;
        }
        let Ok(mut old) = result else {
            self.inbox.failed.insert(t);
            self.notify(tr(
                "Não foi possível abrir o histórico local. A cópia anterior foi preservada.",
            ));
            return;
        };
        if let Thread::Group(id) = t
            && !self.inbox.groups.contains_key(&id)
            && !self.restore_group(id, &old.participants)
        {
            return;
        }
        if old.remember_drafts {
            self.restore_text_drafts(t, old.drafts);
        }
        let marks = self.chat_ui.marks.entry(t).or_default();
        let open = self.inbox.open == Some(t);
        if let Some(c) = self.inbox.contact_mut(t) {
            // An explicit open or a fresh message wins over a slow disk read.
            if old.hidden && c.messages.is_empty() && !open {
                marks.hidden = true;
            }
            let pending = c.messages.iter().map(|m| m.id).collect::<HashSet<_>>();
            old.messages.retain(|m| !pending.contains(&m.id));
            old.messages.append(&mut c.messages);
            old.messages
                .drain(..old.messages.len().saturating_sub(LIMIT));
            c.messages = old.messages;
            if let Some(log) = c.delivery.clone() {
                c.reconcile(&log);
            }
            if matches!(t, Thread::Group(_))
                && marks.group_name.is_empty()
                && !old.group_name.is_empty()
            {
                marks.group_name = old.group_name;
                c.profile.name.clone_from(&marks.group_name);
            }
        }
        marks.favorite |= old.favorite;
        if !old.pending.is_empty() && !marks.manual_unread {
            let mut seen = HashSet::new();
            old.pending.append(&mut marks.pending);
            old.pending.retain(|(id, _)| seen.insert(*id));
            old.pending.drain(..old.pending.len().saturating_sub(LIMIT));
            marks.pending = old.pending;
            marks.manual_unread = old.manual_unread;
            marks.update_pending();
        }
        if !marks.muted && old.muted {
            marks.muted = true;
            marks.mute_until = old.mute_until;
        }
        marks.muted_topics.extend(old.muted_topics);
        marks.mentions_only |= old.mentions_only;
        marks.channel_sound |= old.channel_sound;
        marks.saved.extend(old.saved);
        marks.kept.extend(old.kept);
        for id in old.pinned {
            if !marks.pinned.contains(&id) {
                marks.pinned.push(id);
            }
        }
        for (id, at) in old.reminders {
            marks.reminders.entry(id).or_insert(at);
        }
        if let Some(c) = self.inbox.contact(t) {
            marks.prune(&c.messages);
        }
        self.set_chat_alert(t);
        self.sync_unread(t);
        self.inbox.loaded.insert(t, key);
        if self.inbox.dirty.remove(&t) {
            self.persist_chat(t)
        }
    }

    // Keep the last messages even if shutdown races the initial disk read.
    // Resolve full, verified device keys before writing any new conversation.
    pub(in crate::ui) fn finish_chat(&mut self) {
        self.finish_loading_chat();
        if self.inbox.check_directory && !self.inbox.dirty.is_empty() {
            self.load_contacts(None);
            self.finish_loading_chat();
        }
        self.check_text_drafts(None);
    }

    fn finish_loading_chat(&mut self) {
        if let Some(job) = self.inbox.loading.take() {
            match job.join() {
                Ok(results) => {
                    for (t, key, result) in results {
                        self.restore_chat(t, key, result)
                    }
                }
                Err(_) => self.notify(tr(
                    "Não foi possível abrir o histórico local. A cópia anterior foi preservada.",
                )),
            }
        }
    }

    pub(in crate::ui) fn poll_chat(&mut self, ctx: &Context) {
        if !self.connected || self.mesh.is_none() {
            return;
        }
        if self
            .chat_ui
            .browse
            .is_some_and(|(_, _, time)| time.elapsed() > Duration::from_secs(4))
        {
            self.chat_ui.browse = None;
            self.notify(tr("A mensagem original não está mais disponível."));
        }
        if self.archive.as_mut().is_some_and(|archive| !archive.poll()) {
            self.notify(tr("Não foi possível salvar o histórico neste dispositivo."));
        }
        if self
            .inbox
            .loading
            .as_ref()
            .is_some_and(|job| job.is_finished())
        {
            self.finish_loading_chat();
        }
        // A pause or an optional capability ping can change private access
        // without a join/leave event. Revisit the live view at most once a second.
        if self
            .inbox
            .last_check
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
            && let Some(view) = self.mesh.as_ref().map(|m| m.view()).filter(|v| v.ready)
        {
            self.inbox.last_check = Some(Instant::now());
            if self.inbox.security.as_ref().is_none_or(|s| {
                s.blocked != view.security.blocked || s.changes != view.security.changes
            }) {
                self.inbox.scanned_groups = false;
                self.inbox.check_directory = true;
            } else {
                self.refresh_groups(&view);
            }
        }
        if self.inbox.loading.is_none() && self.inbox.check_directory {
            self.load_contacts(Some(ctx));
        }
        self.check_text_drafts(Some(ctx));
        let time = now();
        let mut fired = false;
        let mut next = None;
        let mut unmute = vec![];
        for (&t, m) in &mut self.chat_ui.marks {
            if m.expire_mute(time) {
                unmute.push(t);
            } else if m.mute_until > time {
                ctx.request_repaint_after(Duration::from_millis((m.mute_until - time).min(60_000)));
            }
            fired |= m.tick_reminders(time, &mut next);
        }
        if let Some(at) = next {
            ctx.request_repaint_after(Duration::from_millis((at - time).min(60_000)));
        }
        for t in unmute {
            self.set_chat_alert(t);
            self.persist_chat(t);
        }
        if fired {
            self.chat_ui.revision = self.chat_ui.revision.wrapping_add(1);
            self.notify(tr("Há lembretes pendentes. Abra com Ctrl+Shift+R."));
        }
    }

    pub(in crate::ui) fn due_reminders(&self) -> u32 {
        self.chat_ui
            .marks
            .iter()
            .filter(|(thread, marks)| {
                !marks.due.is_empty()
                    && match thread {
                        Thread::Room(id) => self.channel(*id).is_some(),
                        _ => self.inbox.contact(**thread).is_some(),
                    }
            })
            .map(|(_, marks)| marks.due.len() as u32)
            .sum()
    }

    fn load_contacts(&mut self, ctx: Option<&Context>) {
        let Some(mesh) = self.mesh.as_ref() else {
            return;
        };
        let view = mesh.view();
        if !view.ready {
            return;
        }
        if self.inbox.security.as_ref().is_none_or(|s| {
            s.blocked != view.security.blocked || s.changes != view.security.changes
        }) {
            self.inbox.scanned_groups = false;
        }
        self.inbox.security = Some(view.security.clone());
        self.inbox.last_check = Some(Instant::now());
        let mut tasks = vec![];
        let mut known = HashSet::new();
        for p in view
            .roster
            .iter()
            .filter(|p| p.device != view.device && !view.security.paused(p.device))
        {
            let id = p.id;
            if id == 0 || id == self.me || !known.insert(id) {
                continue;
            }
            let t = Thread::Direct(id);
            if self
                .inbox
                .contacts
                .get(&id)
                .and_then(|c| c.device)
                .is_some_and(|key| key != p.device)
            {
                self.forget_contact(id);
            }
            let c = self
                .inbox
                .contacts
                .entry(id)
                .or_insert_with(|| Contact::new(p.profile.clone()));
            c.device = Some(p.device);
            c.profile = p.profile.clone();
            tasks.push((t, Conversation::Pair(p.device)));
        }
        let removed = self
            .inbox
            .contacts
            .iter()
            .filter_map(|(&id, c)| {
                let blocked = c.device.is_some_and(|d| view.security.paused(d));
                (blocked || (!known.contains(&id) && !c.connected)).then_some(id)
            })
            .collect::<Vec<_>>();
        for id in removed {
            self.forget_contact(id);
        }
        self.inbox.check_directory = self
            .inbox
            .contacts
            .values()
            .any(|c| c.connected && c.device.is_none());
        self.refresh_groups(&view);
        if !self.inbox.scanned_groups
            && let Some(archive) = &self.archive
        {
            match archive.groups() {
                Ok(ids) => tasks.extend(
                    ids.into_iter()
                        .map(|id| (Thread::Group(id), Conversation::Group(id))),
                ),
                Err(_) => self.notify(tr(
                    "Não foi possível abrir o histórico local. A cópia anterior foi preservada.",
                )),
            }
            self.inbox.scanned_groups = true;
        }
        for &id in self.inbox.groups.keys() {
            let t = Thread::Group(id);
            if !tasks.iter().any(|(existing, _)| *existing == t) {
                tasks.push((t, Conversation::Group(id)));
            }
        }
        tasks.extend(
            self.rooms
                .iter()
                .map(|r| (Thread::Room(r.id), Conversation::Channel(r.id))),
        );
        tasks.retain(|(t, _)| !self.inbox.loaded.contains_key(t) && !self.inbox.failed.contains(t));
        if !tasks.is_empty()
            && let Some(archive) = self.archive.as_ref()
        {
            let load = archive.loader();
            let wake = ctx.cloned();
            self.inbox.loading = Some(std::thread::spawn(move || {
                let records = tasks
                    .into_iter()
                    .map(|(t, key)| (t, key, load(key)))
                    .collect();
                if let Some(wake) = wake {
                    wake.request_repaint();
                }
                records
            }));
        }
    }

    fn forget_contact(&mut self, id: Uid) {
        self.chat_ui.revision = self.chat_ui.revision.wrapping_add(1);
        if self.inbox.open == Some(Thread::Direct(id)) {
            self.change_conversation();
            self.inbox.open = Some(Thread::Direct(0));
        }
        let thread = Thread::Direct(id);
        self.act(Action::MuteConversation(id, false, vec![]));
        self.inbox.contacts.remove(&id);
        self.inbox.loaded.remove(&thread);
        self.inbox.failed.remove(&thread);
        self.inbox.dirty.remove(&thread);
        self.drafts.retain(|k, _| k.thread != thread);
        self.chat_ui.forget(thread);
    }

    pub(in crate::ui) fn destinations(&self) -> Vec<(Thread, String)> {
        let mut choices = self
            .rooms
            .iter()
            .map(|r| (Thread::Room(r.id), r.name.clone()))
            .collect::<Vec<_>>();
        choices.extend(
            self.inbox
                .contacts
                .iter()
                .filter(|(_, c)| c.connected)
                .map(|(&k, c)| (Thread::Direct(k), format!("@{}", c.profile.name))),
        );
        choices.extend(
            self.inbox
                .groups
                .iter()
                .filter(|(_, c)| c.connected || c.can_queue)
                .map(|(&id, c)| {
                    (
                        Thread::Group(id),
                        format!("{} · {}", tr("Grupo"), c.profile.name),
                    )
                }),
        );
        choices
    }
    pub(in crate::ui) fn remove_local_row(&mut self, peer: Thread, id: u64) {
        if self.inbox.open != Some(peer) {
            return;
        }
        self.finish_loading_chat();
        let t = peer;
        if let Thread::Group(group) = t
            && self.erase_deliveries(Some(group), Some(id)).is_err()
        {
            self.notify(tr("Não foi possível apagar a cópia local."));
            return;
        }
        self.chat_ui.reset_undo.insert(t);
        self.clear_local_media(peer, Some(id));
        if let Some(c) = self.inbox.contact_mut(peer) {
            c.messages.retain(|m| m.id != id);
            c.live.retain(|i| *i != id);
            self.chat_ui.marks.entry(t).or_default().prune(&c.messages);
            self.set_chat_alert(t);
            self.sync_unread(t);
            if self.editing == Some(id) {
                self.cancel_edit();
            }
            self.persist_chat(t);
        }
    }
    pub(in crate::ui) fn erase_direct_copy(&mut self, id: Thread) {
        if self.inbox.open != Some(id) {
            return;
        }
        self.finish_loading_chat();
        let target = match id {
            Thread::Group(group) => {
                if self.erase_deliveries(Some(group), None).is_err() {
                    self.notify(tr("Não foi possível apagar a cópia local."));
                    return;
                }
                Conversation::Group(group)
            }
            Thread::Direct(peer) => {
                let Some(key) = self.chat_device(peer) else {
                    return;
                };
                Conversation::Pair(key)
            }
            _ => return,
        };
        if let Some(archive) = self.archive.as_mut()
            && archive.erase(target).is_err()
        {
            self.notify(tr("Não foi possível apagar a cópia local."));
            return;
        }
        self.drop_private_copy(id);
        self.notify(tr("Histórico apagado deste dispositivo."));
    }

    pub(in crate::ui) fn erase_all_private(&mut self) -> Result<()> {
        self.finish_loading_chat();
        self.erase_deliveries(None, None)?;
        let Some(archive) = self.archive.as_mut() else {
            anyhow::bail!("Arquivo indisponível.")
        };
        archive.erase_private()?;
        for id in self.inbox.threads().map(|(t, _)| t).collect::<Vec<_>>() {
            self.drop_private_copy(id);
        }
        Ok(())
    }
    fn drop_private_copy(&mut self, t: Thread) {
        self.chat_ui.revision = self.chat_ui.revision.wrapping_add(1);
        self.clear_local_media(t, None);
        if self.inbox.open == Some(t) {
            self.change_conversation();
        }
        if let Some(c) = self.inbox.contact_mut(t) {
            c.messages.clear();
            c.live.clear();
            c.unread = 0;
            if let Some(device) = c.device {
                self.inbox.loaded.insert(t, Conversation::Pair(device));
            }
        }
        self.inbox.failed.remove(&t);
        self.inbox.dirty.remove(&t);
        self.chat_ui.forget(t);
        match t {
            Thread::Direct(id) => self.act(Action::MuteConversation(id, false, vec![])),
            Thread::Group(id) => {
                self.act(Action::MuteGroup(id, false, vec![]));
                self.inbox.groups.remove(&id);
                self.inbox.loaded.remove(&t);
                if self.inbox.open == Some(t) {
                    self.inbox.open = Some(Thread::Direct(0));
                }
            }
            _ => {}
        }
        self.drafts.retain(|k, _| k.thread != t);
    }
}
