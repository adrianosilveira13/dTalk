//! Keep local history, drafts and edits separate
//! from channel messages even when their identifiers happen to match.
mod archive;
mod groups;
mod members;
use peer_rooms::{GroupId, PrivateGroup};
use platform::peers::chat::{Conversation, LIMIT};
use std::collections::{HashSet, VecDeque};

use super::*;
use std::collections::BTreeMap;

#[derive(Debug, Hash, Clone, Copy, Eq, PartialEq)]
pub(super) enum Thread {
    Room(Uid),
    Direct(Uid),
    Group(GroupId),
}
impl Thread {
    pub(super) fn private(self) -> bool {
        !matches!(self, Self::Room(_))
    }
}
struct Contact {
    connected: bool,
    has_transfers: bool,
    device: Option<peer_rooms::PublicKey>,
    group: Option<PrivateGroup>,
    can_queue: bool,
    delivery: Option<Arc<peer_rooms::GroupLog>>,
    live: VecDeque<u64>,
    profile: Profile,
    messages: Vec<Chat>,
    typing: HashMap<Uid, Instant>,
    unread: u32,
}
impl Contact {
    fn is_typing(&self) -> bool {
        self.typing
            .values()
            .any(|t| t.elapsed() < Duration::from_secs(3))
    }
    fn new(profile: Profile) -> Self {
        Self {
            profile,
            device: None,
            group: None,
            can_queue: false,
            delivery: None,
            connected: false,
            has_transfers: false,
            messages: vec![],
            live: VecDeque::new(),
            typing: HashMap::new(),
            unread: 0,
        }
    }
}
#[derive(Default)]
pub(super) struct Inbox {
    loaded: HashMap<Thread, Conversation>,
    failed: HashSet<Thread>,
    dirty: HashSet<Thread>,
    loading: Option<archive::Batch>,
    check_directory: bool,
    /// Zero selects the empty view when nobody is connected.
    pub(super) open: Option<Thread>,
    groups: BTreeMap<GroupId, Contact>,
    scanned_groups: bool,
    security: Option<Arc<peer_rooms::SecurityView>>,
    last_check: Option<Instant>,
    contacts: BTreeMap<Uid, Contact>,
    pub(super) focus_input: bool,
    reveal: bool,
    show_hidden: bool,
}

impl Inbox {
    fn contact(&self, t: Thread) -> Option<&Contact> {
        match t {
            Thread::Direct(id) => self.contacts.get(&id),
            Thread::Group(id) => self.groups.get(&id),
            Thread::Room(_) => None,
        }
    }
    fn contact_mut(&mut self, t: Thread) -> Option<&mut Contact> {
        match t {
            Thread::Direct(id) => self.contacts.get_mut(&id),
            Thread::Group(id) => self.groups.get_mut(&id),
            Thread::Room(_) => None,
        }
    }
    fn threads(&self) -> impl Iterator<Item = (Thread, &Contact)> {
        self.contacts
            .iter()
            .map(|(&id, c)| (Thread::Direct(id), c))
            .chain(self.groups.iter().map(|(&id, c)| (Thread::Group(id), c)))
    }
}
impl App {
    pub(super) fn thread(&self) -> Thread {
        self.inbox.open.unwrap_or(Thread::Room(self.focus))
    }
    pub(super) fn thread_messages(&self) -> &[Chat] {
        match self.inbox.open {
            Some(t) => self.inbox.contact(t).map_or(&[], |c| &c.messages),
            None => &self.messages,
        }
    }
    pub(super) fn local_threads(&self) -> impl Iterator<Item = (Thread, &Profile, &[Chat], u32)> {
        self.inbox
            .threads()
            .filter(|(t, c)| {
                c.connected
                    || c.has_transfers
                    || !c.messages.is_empty()
                    || c.group.is_some()
                    || self.has_draft(*t)
            })
            .map(|(thread, c)| (thread, &c.profile, c.messages.as_slice(), c.unread))
    }
    pub(super) fn typing_status(&self) -> Option<String> {
        let mut people = if let Some(t) = self.inbox.open {
            let c = self.inbox.contact(t)?;
            c.typing
                .iter()
                .filter(|(_, time)| time.elapsed() < Duration::from_secs(3))
                .filter_map(|(id, _)| self.inbox.contacts.get(id).map(|p| &p.profile.name))
                .collect::<Vec<_>>()
        } else {
            self.typing
                .keys()
                .filter_map(|&id| self.person(id).map(|p| &p.profile.name))
                .collect::<Vec<_>>()
        };
        people.sort_unstable();
        match people.as_slice() {
            [] => None,
            [one] => Some(interpolate("{} está digitando…", &[one])),
            [one, two] => Some(interpolate("{a} e {b} estão digitando…", &[one, two])),
            _ => Some(interpolate("{} pessoas estão digitando…", &[&people.len()])),
        }
    }
    pub(super) fn read_server(&mut self) {
        self.unread.clear();
        for c in self
            .inbox
            .contacts
            .values_mut()
            .chain(self.inbox.groups.values_mut())
        {
            c.unread = 0;
        }
        let changed = self
            .chat_ui
            .marks
            .iter()
            .filter_map(|(&t, m)| (!m.pending.is_empty() || m.unread.is_some()).then_some(t))
            .collect::<Vec<_>>();
        for t in changed {
            self.clear_unread(t);
        }
        self.notify(tr(
            "Todas as conversas deste servidor foram marcadas como lidas.",
        ));
    }
    pub(super) fn has_draft(&self, t: Thread) -> bool {
        self.drafts
            .iter()
            .any(|(k, s)| k.thread == t && !s.trim().is_empty())
            || self.chat_ui.files.has_draft(t)
            || self.chat_ui.replies.keys().any(|k| k.thread == t)
    }
    pub(super) fn chat_action(&self, action: DirectAction) {
        self.send_to(self.thread(), action);
    }
    pub(super) fn send_to(&self, target: Thread, action: DirectAction) {
        if !self.can_send_to(target) {
            return;
        }
        self.send(match target {
            Thread::Group(id) => {
                if let Some(group) = self.group(id)
                    && let Some(mesh) = &self.mesh
                {
                    let _ = mesh.request(peer_rooms::Command::Group {
                        group: group.clone(),
                        action,
                    });
                }
                return;
            }
            Thread::Direct(peer) => Client::Direct { peer, action },
            Thread::Room(room) => Client::ChannelChat { room, action },
        });
    }
    pub(super) fn unread_count(&self, t: Thread) -> u32 {
        match t {
            Thread::Room(id) => self.unread.get(&id).copied().unwrap_or_default(),
            _ => self.inbox.contact(t).map_or(0, |c| c.unread),
        }
    }
    pub(super) fn direct_unread(&self) -> u32 {
        self.inbox
            .contacts
            .values()
            .chain(self.inbox.groups.values())
            .fold(0u32, |count, c| count.saturating_add(c.unread))
    }
    pub(super) fn cancel_edit(&mut self) {
        if self.editing.take().is_some() {
            let t = self.thread();
            self.chat_ui.reset_undo.insert(t);
            let slot = self.draft_key();
            self.drafts.remove(&slot);
            if let Some(previous) = self.chat_ui.editing_draft.take() {
                self.drafts.insert(slot, previous);
            }
            self.chat_ui.focus = true;
        }
    }
    pub(super) fn end_session(&mut self) {
        self.finish_chat();
        self.connected = false;
        self.close_inbox();
        self.online.clear();
        self.inbox = Inbox::default();
        self.drafts
            .retain(|key, _| matches!(key.thread, Thread::Room(_)));
    }
    pub(super) fn sync_contacts(&mut self, contacts: Vec<(Uid, Profile)>) {
        self.inbox.check_directory = true;
        for (&id, c) in &mut self.inbox.contacts {
            if c.connected && !contacts.iter().any(|(k, _)| *k == id) {
                c.connected = false;
                c.live.clear();
                c.typing.clear();
            }
        }
        self.drafts.retain(|key, _| match &key.thread {
            Thread::Direct(id) => self.inbox.contacts.contains_key(id),
            Thread::Group(id) => self.inbox.groups.contains_key(id),
            Thread::Room(id) => self.rooms.iter().any(|r| r.id == *id),
        });
        for (id, profile) in contacts {
            let c = self
                .inbox
                .contacts
                .entry(id)
                .or_insert_with(|| Contact::new(profile.clone()));
            c.profile = profile;
            c.connected = true;
        }
        if let Some(peer) = self.inbox.open
            && peer != Thread::Direct(0)
            && !self.can_send_to(peer)
        {
            self.cancel_edit();
            self.inbox.focus_input = false;
        }
    }

    pub(super) fn chat_visible(&self) -> bool {
        !self.fullscreen
            && !self.hub.open
            && (self.inbox.open.is_some()
                || self.chat_ui.expanded == Some(self.focus)
                || self.chat_open
                || self
                    .channel(self.focus)
                    .is_some_and(|c| c.kind == Kind::Text))
    }
    pub(super) fn reading_chat(&self, t: Thread, topic: Option<u64>) -> bool {
        self.foreground
            && self.window_focused
            && self.thread() == t
            && self.search.is_none()
            && self.dialog.is_none()
            && self.chat_ui.filter
                == topic.map_or(chat::model::Filter::All, chat::model::Filter::Topic)
            && !if topic.is_some() {
                self.chat_ui.topic_away
            } else {
                self.chat_ui.marks.get(&t).is_some_and(|m| m.away)
            }
            && self.chat_visible()
    }
    pub(super) fn receive_direct(&mut self, peer: Uid, update: DirectUpdate) {
        self.receive_private(Thread::Direct(peer), peer, update);
    }
    fn receive_private(&mut self, t: Thread, author: Uid, update: DirectUpdate) {
        let topic = if let DirectUpdate::Message(m) = &update {
            chat::model::split(&m.text)
                .0
                .and_then(chat::model::Reference::topic)
        } else {
            None
        };
        let reading = self.reading_chat(t, topic);
        let active = self.inbox.open == Some(t);
        let Some(c) = self.inbox.contact_mut(t) else {
            return;
        };
        let marks = self.chat_ui.marks.entry(t).or_default();
        match update {
            DirectUpdate::Typing => {
                c.typing.insert(author, Instant::now());
                return;
            }
            DirectUpdate::Message(m) => {
                // The periodic view refresh can install a committed group
                // row before its live event is drained. Process that event
                // once for unread state, without inserting an older copy.
                let group = matches!(t, Thread::Group(_));
                let visible = c.messages.iter().any(|old| old.id == m.id);
                if !group && (!c.connected || visible)
                    || group
                        && (c.live.contains(&m.id)
                            || c.delivery.as_ref().is_some_and(|log| log.removed(m.id)))
                {
                    return;
                }
                marks.hidden = false;
                if m.author != self.me {
                    if !reading && marks.incoming(m.id, topic) {
                        let (_, silent, _) = chat::model::contents(&m.text);
                        self.chat_ui.alert_pending |= !silent;
                    }
                    c.typing.remove(&m.author);
                }
                c.live.push_back(m.id);
                if c.live.len() > MAX_CHAT {
                    c.live.pop_front();
                }
                if !visible {
                    if group {
                        let at = c
                            .messages
                            .partition_point(|row| (row.time, row.id) < (m.time, m.id));
                        c.messages.insert(at, m);
                    } else {
                        c.messages.push(m);
                    }
                }
                if c.messages.len() > LIMIT {
                    let oldest = c.messages.remove(0);
                    self.chat_ui.files.forget(t, Some(oldest.id));
                }
            }
            DirectUpdate::Changed(m) => {
                if !matches!(t, Thread::Group(_)) && !c.live.contains(&m.id) {
                    return;
                }
                if let Some(item) = c.messages.iter_mut().find(|x| x.id == m.id) {
                    if item.text != m.text {
                        marks.revealed.remove(&m.id);
                        let attachment = |row: &Chat| {
                            peer_rooms::attachment::Info::parse(&row.text).map(|(_, i)| i)
                        };
                        if attachment(item) != attachment(&m) {
                            marks.kept.remove(&m.id);
                            self.chat_ui.files.forget(t, Some(m.id));
                        }
                    }
                    *item = m;
                }
            }
            DirectUpdate::Removed(id) => {
                if !matches!(t, Thread::Group(_)) && !c.live.contains(&id) {
                    return;
                }
                c.live.retain(|k| *k != id);
                c.messages.retain(|x| x.id != id);
                self.chat_ui.files.forget(t, Some(id));
            }
        }
        self.chat_ui.revision = self.chat_ui.revision.wrapping_add(1);
        let previous_topics = marks.muted_topics.len();
        marks.prune(&c.messages);
        c.unread = marks.pending.len() as u32;
        let end_edit = active
            && self
                .editing
                .is_some_and(|id| !c.messages.iter().any(|m| m.id == id));
        if previous_topics != marks.muted_topics.len() {
            self.set_chat_alert(t);
        }
        if end_edit {
            self.cancel_edit();
        }
        self.persist_chat(t);
    }
    pub(super) fn open_inbox(&mut self, id: Option<Uid>) {
        let next = id.map(Thread::Direct).unwrap_or_else(|| {
            self.inbox
                .threads()
                .filter(|(t, _)| !self.hidden_chat(*t))
                .filter(|(t, c)| {
                    c.unread > 0
                        || !c.messages.is_empty()
                        || self.is_favorite(*t)
                        || self.has_draft(*t)
                })
                .max_by_key(|(t, c)| {
                    (
                        c.unread > 0,
                        self.is_favorite(*t),
                        c.messages.last().map_or(0, |m| m.time),
                    )
                })
                .map_or(Thread::Direct(0), |(t, _)| t)
        });
        self.open_private(next);
    }
    pub(super) fn open_private(&mut self, next: Thread) {
        self.hub.open = false;
        if next != Thread::Direct(0) && self.inbox.contact(next).is_none() {
            return;
        }
        self.chat_ui.browse = None;
        if self.inbox.open != Some(next) {
            self.change_conversation();
        }
        self.inbox.show_hidden = false;
        if self.hidden_chat(next) {
            self.chat_ui.marks.entry(next).or_default().hidden = false;
            self.persist_chat(next);
        }
        self.inbox.reveal = next != Thread::Direct(0);
        self.inbox.focus_input =
            next != Thread::Direct(0) && self.search.is_none() && self.can_send_to(next);
        self.inbox.open = Some(next);
        self.compact = false;
        self.members_open = true;
        self.member_filter.clear();
        self.activate_chat(next);
    }
    pub(super) fn close_inbox(&mut self) {
        if self.inbox.open.is_some() {
            self.change_conversation();
            self.inbox.open = None;
            self.inbox.focus_input = false;
            if self.chat_open
                || self
                    .channel(self.focus)
                    .is_some_and(|r| r.kind == Kind::Text)
            {
                self.activate_chat(Thread::Room(self.focus));
            }
        }
    }
    pub(super) fn direct_profile(&self) -> Option<&Profile> {
        self.inbox.contact(self.inbox.open?).map(|c| &c.profile)
    }
    pub(super) fn hidden_chat(&self, t: Thread) -> bool {
        t.private() && self.chat_ui.marks.get(&t).is_some_and(|m| m.hidden)
    }
    pub(super) fn hide_private(&mut self, t: Thread) {
        if self.inbox.open != Some(t) || self.inbox.contact(t).is_none() {
            return;
        }
        self.chat_ui.travel.forget(t);
        self.chat_ui.marks.entry(t).or_default().hidden = true;
        self.persist_chat(t);
        self.open_private(Thread::Direct(0));
        self.notify(tr(
            "Conversa oculta. Ela retorna quando você a abrir ou chegar uma mensagem.",
        ));
    }
    pub(super) fn is_favorite(&self, t: Thread) -> bool {
        self.chat_ui.marks.get(&t).is_some_and(|m| m.favorite)
    }
    pub(super) fn inbox_main(&mut self, ui: &mut Ui, header: Rect, body: Rect) {
        let x = header.left() + 24.;
        let y = header.center().y;
        let me = self.direct_profile().cloned();
        if let Some(profile) = &me {
            let mut edge = self.chat_tools(ui, header.right() - 84., y, header.width() >= 555.);
            let t = self.thread();
            let favorite = self.is_favorite(t);
            let center = pos2(edge - 17., y);
            let hit = action(ui, square(center, 30.), "favorite-chat");
            if hit.hovered() {
                bg(ui, hit.rect, 8, tones().over);
            }
            let hint = if favorite {
                tr("Remover dos favoritos")
            } else {
                tr("Favoritar conversa neste dispositivo")
            };
            hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, hint));
            if favorite {
                solid(ui, center, ic::STAR, 18., GOLD);
            } else {
                glyph(ui, center, ic::STAR, 18., tones().sub);
            }
            if tip(hit, hint).clicked() {
                self.chat_ui.marks.entry(t).or_default().favorite = !favorite;
                self.persist_chat(t);
                self.inbox.reveal = true;
            }
            edge -= 34.;
            let name = fit(ui, &profile.name, (edge - x - 49.).max(38.), BOLD, 16.);
            let server = self.guild().map_or("", |g| g.name.as_str());
            let subtitle = fit(
                ui,
                &self.private_subtitle(server),
                (edge - x - 67.).max(40.),
                NORMAL,
                12.,
            );
            let name_width = width(ui, &name, BOLD, 16.);
            let content_right =
                (x + 39. + name_width).max(x + 57. + width(ui, &subtitle, NORMAL, 12.));
            let profile_area = rect(
                if matches!(t, Thread::Direct(_)) {
                    x - 10.
                } else {
                    x + 31.
                },
                y - 21.,
                0.,
                42.,
            )
            .with_max_x((content_right + 10.).min(edge));
            let details = action(ui, profile_area, "conversation-title");
            #[cfg(debug_assertions)]
            qa::target(
                "conversation-title",
                pos2(x + 39. + name_width * 0.5, y - 9.),
            );
            let hovered = details.hovered() || details.has_focus();
            if hovered {
                bg(ui, profile_area, 9, glass(tones().over, 142));
            }
            let hint = tr("Detalhes da conversa");
            details.widget_info(|| {
                WidgetInfo::labeled(
                    Role::Button,
                    ui.is_enabled(),
                    format!("{} · {hint}", profile.name),
                )
            });
            if tip(details.on_hover_cursor(CursorIcon::PointingHand), hint).clicked()
                && self.chat_ui.details.is_none()
            {
                self.toggle_details();
            }
            self.private_avatar(ui, pos2(x + 10., y), 32., profile.avatar);
            if let Some(Thread::Direct(id)) = self.inbox.open {
                status_dot(
                    ui,
                    pos2(x + 21., y + 11.),
                    tones().body,
                    self.availability(id),
                );
            } else if let Some(Thread::Group(id)) = self.inbox.open
                && tip(
                    action(ui, square(pos2(x + 10., y), 34.), "group-details"),
                    tr("Participantes do grupo"),
                )
                .clicked()
            {
                self.show_group(id);
            }
            strong(
                ui,
                pos2(x + 39., y - 9.),
                &name,
                16.,
                if hovered { accent_ink() } else { tones().fg },
            );
            glyph(
                ui,
                pos2(x + 45., y + 11.),
                ic::LOCK_SIMPLE,
                13.,
                tones().muted,
            );
            label(ui, pos2(x + 57., y + 11.), &subtitle, 12., tones().muted);
            if icon_btn(
                ui,
                square(header.right_center() - vec2(65., 0.), 32.),
                "dm-search",
                ic::MAGNIFYING_GLASS,
                tr("Pesquisar   Ctrl+F"),
                tones().sub,
            ) {
                self.start_search();
            }
        } else {
            glyph(ui, pos2(x + 7., y), ic::CHATS_CIRCLE, 22., tones().sub);
            strong(
                ui,
                pos2(x + 30., y),
                tr("Mensagens diretas"),
                16.,
                tones().fg,
            );
        }
        line(
            ui,
            header.left_bottom(),
            header.right_bottom(),
            tones().line,
        );
        if icon_btn(
            ui,
            square(header.right_center() - vec2(27., 0.), 32.),
            "dm-close",
            ic::X,
            tr("Voltar ao canal   Esc"),
            tones().sub,
        ) {
            self.close_inbox();
            return;
        }
        if me.is_some() {
            self.chat(ui, body, false);
        } else {
            let c = body.center() - vec2(0., 23.);
            super::chat::chat_art(ui, c - vec2(0., 60.));
            let empty = self.inbox.contacts.is_empty();
            middle(
                ui,
                c + vec2(0., 29.),
                if empty {
                    tr("Nenhum outro membro online")
                } else {
                    tr("Escolha uma pessoa")
                },
                HEAVY,
                21.,
                tones().fg,
            );
            middle(
                ui,
                c + vec2(0., 62.),
                if empty {
                    tr("Para conversar, espere alguém ficar online.")
                } else {
                    tr("Clique em um nome em Membros para iniciar um PV.")
                },
                NORMAL,
                14.,
                tones().muted,
            );
            if empty
                && self.admin()
                && button(
                    ui,
                    Rect::from_center_size(c + vec2(0., 118.), vec2(182., 40.)),
                    "dm-invite",
                    ic::USER_PLUS,
                    tr("Convidar amigos"),
                    Btn::Main,
                )
            {
                self.invite_dialog();
            }
        }
    }
}

pub(super) fn unread_dot(ui: &Ui, c: Pos2, n: u32) {
    ui.painter().circle_filled(c, 12., tones().base);
    ui.painter().circle_filled(c, 10., RED);
    middle(
        ui,
        c,
        &if n > 99 { "99+".into() } else { n.to_string() },
        HEAVY,
        10.,
        tones().fg,
    );
}
