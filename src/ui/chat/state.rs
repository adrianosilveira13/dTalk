//! Per-server state. Channel ids and member ids may share a numeric value.
use super::{model::*, *};
use std::collections::HashMap;

#[derive(Default)]
pub(in crate::ui) struct State {
    pub(super) heights: feed::Heights,
    pub(super) topic_heights: feed::Heights,
    // Retain the right-hand thread while the main composer has focus.
    pub(in crate::ui) docked: Option<u64>,
    pub(in crate::ui) split: bool,
    pub(in crate::ui) anchor: Option<(DraftKey, Rect, Rect)>,
    pub(in crate::ui) card: Option<(DraftKey, &'static str)>,
    #[cfg(debug_assertions)]
    pub(in crate::ui) card_bounds: Option<Rect>,
    pub(in crate::ui) details: Option<Box<details::Details>>,
    pub(super) sending: Option<outgoing::Sending>,
    pub(in crate::ui) files: files::Files,
    pub(in crate::ui) marks: HashMap<Thread, Marks>,
    pub(in crate::ui) replies: HashMap<DraftKey, Reference>,
    pub(in crate::ui) editing_draft: Option<String>,
    pub(in crate::ui) reset_undo: std::collections::HashSet<Thread>,
    pub(in crate::ui) filter: Filter,
    pub(in crate::ui) cursor: Option<keyboard::Cursor>,
    pub(in crate::ui) jump: Option<u64>,
    pub(in crate::ui) flash: Option<(u64, Instant)>,
    pub(in crate::ui) bottom: bool,
    pub(in crate::ui) topic_away: bool,
    #[cfg(debug_assertions)]
    pub(in crate::ui) qa_scroll: f32,
    pub(in crate::ui) focus: bool,
    pub(in crate::ui) input_range: Option<std::ops::Range<usize>>,
    pub(super) selection: Option<(DraftKey, std::ops::Range<usize>)>,
    pub(in crate::ui) format: bool,
    pub(in crate::ui) preview_text: bool,
    pub(in crate::ui) suggestion: usize,
    pub(super) popup: Option<Rect>,
    #[cfg(debug_assertions)]
    pub(in crate::ui) qa_suggestions: (usize, usize, f32),
    pub(in crate::ui) dismissed: bool,
    pub(in crate::ui) suggesting: bool,
    pub(in crate::ui) emoji_tone: usize,
    pub(in crate::ui) recent_emoji: Vec<String>,
    pub(in crate::ui) ascending: bool,
    pub(in crate::ui) limit: usize,
    pub(in crate::ui) expanded: Option<Uid>,
    pub(in crate::ui) revision: u64,
    pub(in crate::ui) alert_pending: bool,
    pub(in crate::ui) last_channel_sound: Option<Instant>,
    pub(in crate::ui) travel: travel::Travel,
    pub(in crate::ui) browse: Option<(Uid, travel::Destination, Instant)>,
}

impl State {
    pub(super) fn heights_for(&mut self, filter: Filter) -> &mut feed::Heights {
        if matches!(filter, Filter::Topic(_)) {
            &mut self.topic_heights
        } else {
            &mut self.heights
        }
    }
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn skipped(&self) -> usize {
        self.heights.skipped
    }
    pub(in crate::ui) fn reset_view(&mut self) {
        self.details = None;
        self.docked = None;
        self.split = false;
        self.anchor = None;
        self.card = None;
        self.filter = Filter::All;
        self.cursor = None;
        self.jump = None;
        self.flash = None;
        self.bottom = false;
        self.topic_away = false;
        self.focus = false;
        self.input_range = None;
        self.selection = None;
        self.format = false;
        self.suggestion = 0;
        self.popup = None;
        self.dismissed = false;
        self.suggesting = false;
        self.ascending = false;
        self.limit = MAX_CHAT;
    }

    pub(in crate::ui) fn forget(&mut self, thread: Thread) {
        self.reset_undo.insert(thread);
        self.travel.forget(thread);
        if self.details.as_ref().is_some_and(|p| p.for_thread(thread)) {
            self.details = None;
        }
        self.files.forget(thread, None);
        if self
            .sending
            .as_ref()
            .is_some_and(|s| s.slot.thread == thread)
        {
            self.sending = None;
        }
        self.replies.retain(|k, _| k.thread != thread);
        self.marks.remove(&thread);
    }
}

impl App {
    pub(in crate::ui) fn draft_key(&self) -> DraftKey {
        DraftKey {
            thread: self.thread(),
            topic: match self.chat_ui.filter {
                Filter::Topic(root) => Some(root),
                _ => None,
            },
        }
    }
    pub(in crate::ui) fn end_search(&mut self) {
        self.chat_ui.docked = None;
        if matches!(self.chat_ui.filter, Filter::Topic(_)) {
            self.cancel_edit();
            self.chat_ui.reset_undo.insert(self.thread());
            self.chat_ui.input_range = None;
        }
        self.chat_ui.cursor = None;
        self.search = None;
        self.search_focus = false;
        self.chat_ui.filter = Filter::All;
        self.chat_ui.ascending = false;
    }
    pub(in crate::ui) fn start_search(&mut self) {
        self.chat_ui.docked = None;
        self.chat_ui.cursor = None;
        self.search.get_or_insert_with(String::new);
        self.search_focus = true;
        self.chat_ui.focus = false;
        if self.inbox.open.is_none() {
            self.chat_open = true;
        }
    }
    pub(in crate::ui) fn change_conversation(&mut self) {
        let current = self.thread();
        if let Some(m) = self.chat_ui.marks.get_mut(&current)
            && !m.away
            && !m.manual_unread
            && m.pending.is_empty()
            && self.search.is_none()
            && self.chat_ui.filter == Filter::All
        {
            m.unread = None;
        }
        self.cancel_edit();
        self.end_search();
        self.chat_ui.reset_view();
        self.last_typing = None;
        if matches!(
            self.dialog,
            Some(Dialog::Message(..) | Dialog::Emoji(_) | Dialog::Conversation { .. })
        ) {
            self.dialog = None;
        }
    }
    pub(in crate::ui) fn begin_edit(&mut self, id: u64) {
        if !self.live_message(id) {
            return;
        }
        let Some(row) = self
            .thread_messages()
            .iter()
            .find(|m| m.author == self.me && m.id == id)
        else {
            return;
        };
        let raw = body(row);
        if peer_rooms::hub::PrivateFile::parse(raw, id).is_some() {
            self.private_files(None, Some((self.me, id)));
            return;
        }
        let text = peer_rooms::attachment::Info::parse(raw)
            .map_or(raw, |(caption, _)| caption)
            .to_string();
        let thread = self.thread();
        if self.editing.is_none() {
            self.chat_ui.editing_draft = self.drafts.remove(&self.draft_key());
        }
        self.chat_ui.reset_undo.insert(thread);
        let end = text.chars().count();
        self.drafts.insert(self.draft_key(), text);
        self.editing = Some(id);
        self.chat_ui.focus = true;
        self.chat_ui.input_range = Some(end..end);
    }
    pub(in crate::ui) fn begin_reply(&mut self, id: u64) {
        self.cancel_edit();
        let root = self.topic_root(id).unwrap_or(id);
        if self.draft_key().topic != Some(root) || self.search.is_some() {
            self.open_topic(root);
        }
        if self.draft_key().topic != Some(root) {
            return;
        }
        let key = self.draft_key();
        self.chat_ui
            .replies
            .insert(key, Reference::TopicReply(root, id, true));
        self.chat_ui.focus = true;
    }
    pub(in crate::ui) fn topic_root(&self, id: u64) -> Option<u64> {
        topics::roots(self.thread_messages()).get(&id).copied()
    }
    pub(in crate::ui) fn open_topic(&mut self, id: u64) {
        let root = self.topic_root(id).unwrap_or(id);
        if !self.thread_messages().iter().any(|m| m.id == root) {
            self.notify(tr("A mensagem original não está mais disponível."));
            return;
        }
        self.cancel_edit();
        self.end_search();
        self.chat_ui.input_range = None;
        self.chat_ui.reset_undo.insert(self.thread());
        self.chat_ui.details = None;
        self.chat_ui.filter = Filter::Topic(root);
        self.chat_ui.topic_away = false;
        self.chat_ui.focus = true;
        self.chat_ui.bottom = true;
    }
    pub(in crate::ui) fn close_filter(&mut self) {
        if self.search.is_some() && matches!(self.chat_ui.filter, Filter::Topic(_)) {
            self.search = None;
            self.search_focus = false;
            self.chat_ui.ascending = false;
        } else if let Filter::Topic(id) = self.chat_ui.filter {
            self.end_search();
            if self.thread_messages().iter().any(|m| m.id == id) {
                self.jump_to(id);
            }
        } else {
            self.end_search();
        }
        self.chat_ui.focus = true;
    }

    pub(in crate::ui) fn mark_inbox(
        &mut self,
        thread: Thread,
        id: u64,
        topic: Option<u64>,
    ) -> bool {
        if self
            .chat_ui
            .marks
            .entry(thread)
            .or_default()
            .incoming(id, topic)
        {
            self.sync_unread(thread);
            self.persist_chat(thread);
            return true;
        }
        false
    }
    pub(in crate::ui) fn activate_chat(&mut self, t: Thread) {
        if let Some(m) = self.chat_ui.marks.get(&t) {
            if m.away {
                return;
            }
            if let Some(first) = m.unread {
                self.chat_ui.jump = Some(first);
                self.chat_ui.limit = platform::peers::chat::LIMIT;
            }
        }
        // The next frame may open a topic, search result or a different room.
        // Only acknowledge once the corresponding timeline is actually visible.
    }
    pub(in crate::ui) fn acknowledge_view(&mut self, t: Thread, topic: Option<u64>) {
        if self.chat_ui.marks.entry(t).or_default().seen(topic) {
            self.sync_unread(t);
            self.persist_chat(t);
        } else if self.unread_count(t) > 0 && self.chat_ui.marks[&t].pending.is_empty() {
            self.sync_unread(t);
        }
    }
    /// Moving to the bottom, including after sending, only exposes this timeline.
    pub(super) fn scroll_to_latest(&mut self) {
        self.chat_ui.bottom = true;
        self.chat_ui.jump = None;
    }

    /// Explicitly marking the conversation as read also covers collapsed topics.
    pub(in crate::ui) fn read_to_end(&mut self) {
        let t = self.thread();
        let marks = self.chat_ui.marks.entry(t).or_default();
        if let Filter::Topic(id) = self.chat_ui.filter {
            if marks
                .pending
                .first()
                .is_some_and(|(_, root)| *root == Some(id))
            {
                marks.manual_unread = false;
            }
            marks.seen(Some(id));
        } else {
            marks.clear();
        }
        self.sync_unread(t);
        self.persist_chat(t);
        self.chat_ui.bottom = true;
    }
    pub(in crate::ui) fn jump_to(&mut self, id: u64) {
        if !self.thread_messages().iter().any(|m| m.id == id) {
            self.notify(tr("A mensagem original não está mais disponível."));
            return;
        }
        if let Some(root) = self.topic_root(id) {
            self.open_topic(root);
        } else {
            self.end_search();
        }
        self.chat_ui.bottom = false;
        self.chat_ui.jump = Some(id);
        self.chat_ui.limit = platform::peers::chat::LIMIT;
        self.chat_ui.flash = Some((id, Instant::now()));
    }
}
