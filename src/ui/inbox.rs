//! Direct messages live for one session. Keep drafts and edits separate
//! from channel messages even when their identifiers happen to match.
mod members;

use super::*;
use std::collections::BTreeMap;

#[derive(Debug, Hash, Clone, Copy, Eq, PartialEq)]
pub(super) enum Thread {
    Room(Uid),
    Direct(Uid),
}
struct Contact {
    profile: Profile,
    messages: Vec<Chat>,
    typing: Option<Instant>,
    unread: u32,
}
#[derive(Default)]
pub(super) struct Inbox {
    /// Zero selects the empty view when nobody is connected.
    pub(super) open: Option<Uid>,
    contacts: BTreeMap<Uid, Contact>,
    pub(super) focus_input: bool,
    reveal: bool,
}

impl App {
    pub(super) fn thread(&self) -> Thread {
        self.inbox
            .open
            .map(Thread::Direct)
            .unwrap_or(Thread::Room(self.focus))
    }
    pub(super) fn thread_messages(&self) -> &[Chat] {
        match self.inbox.open {
            Some(id) => self
                .inbox
                .contacts
                .get(&id)
                .map(|c| c.messages.as_slice())
                .unwrap_or_default(),
            None => &self.messages,
        }
    }
    pub(super) fn typing_profile(&self) -> Option<&Profile> {
        if let Some(peer) = self.inbox.open {
            let c = self.inbox.contacts.get(&peer)?;
            return c
                .typing
                .is_some_and(|time| time.elapsed() < Duration::from_secs(3))
                .then_some(&c.profile);
        }
        self.typing
            .keys()
            .find_map(|&id| self.person(id))
            .map(|p| &p.profile)
    }
    pub(super) fn chat_action(&self, action: DirectAction) {
        let cmd = if let Some(peer) = self.inbox.open {
            Client::Direct { peer, action }
        } else {
            match action {
                DirectAction::Say { text } => Client::Say { text },
                DirectAction::Typing => Client::Typing,
                DirectAction::Edit { id, text } => Client::Edit { id, text },
                DirectAction::React { id, icon } => Client::React { id, icon },
                DirectAction::Remove { id } => Client::Remove { id },
            }
        };
        self.send(cmd);
    }
    pub(super) fn direct_unread(&self) -> u32 {
        self.inbox
            .contacts
            .values()
            .fold(0u32, |count, c| count.saturating_add(c.unread))
    }
    pub(super) fn cancel_edit(&mut self) {
        if self.editing.take().is_some() {
            self.drafts.remove(&self.thread());
        }
    }
    pub(super) fn end_session(&mut self) {
        self.connected = false;
        self.close_inbox();
        self.online.clear();
        self.inbox = Inbox::default();
        self.drafts
            .retain(|thread, _| matches!(thread, Thread::Room(_)));
    }
    pub(super) fn sync_contacts(&mut self, contacts: Vec<(Uid, Profile)>) {
        self.inbox
            .contacts
            .retain(|id, _| contacts.iter().any(|(peer, _)| peer == id));
        self.drafts.retain(|thread, _| match thread {
            Thread::Direct(id) => self.inbox.contacts.contains_key(id),
            Thread::Room(id) => self.rooms.iter().any(|r| r.id == *id),
        });
        for (id, profile) in contacts {
            if let Some(c) = self.inbox.contacts.get_mut(&id) {
                c.profile = profile;
            } else {
                self.inbox.contacts.insert(
                    id,
                    Contact {
                        profile,
                        messages: vec![],
                        typing: None,
                        unread: 0,
                    },
                );
            }
        }
        if let Some(peer) = self.inbox.open
            && peer != 0
            && !self.inbox.contacts.contains_key(&peer)
        {
            self.cancel_edit();
            self.inbox.open = Some(0);
            self.inbox.focus_input = false;
            self.search = None;
            if matches!(self.dialog, Some(Dialog::Message(_) | Dialog::Emoji)) {
                self.dialog = None;
            }
            self.notify(tr(
                "O participante se desconectou. A conversa foi encerrada.",
            ));
        }
    }
    pub(super) fn receive_direct(&mut self, peer: Uid, update: DirectUpdate) {
        let Some(c) = self.inbox.contacts.get_mut(&peer) else {
            return;
        };
        match update {
            DirectUpdate::Message(m) => {
                if m.author != self.me {
                    if !self.foreground || self.inbox.open != Some(peer) || self.fullscreen {
                        c.unread = c.unread.saturating_add(1);
                    }
                    c.typing = None;
                }
                c.messages.push(m);
                if c.messages.len() > MAX_CHAT {
                    c.messages.remove(0);
                }
            }
            DirectUpdate::Changed(m) => {
                if let Some(item) = c.messages.iter_mut().find(|msg| msg.id == m.id) {
                    *item = m;
                }
            }
            DirectUpdate::Removed(id) => c.messages.retain(|m| m.id != id),
            DirectUpdate::Typing => c.typing = Some(Instant::now()),
        }
    }
    pub(super) fn open_inbox(&mut self, id: Option<Uid>) {
        let next = match id {
            // A stale profile or a disconnected member must never redirect
            // the user's next message to a different person.
            Some(peer) if peer != 0 && !self.inbox.contacts.contains_key(&peer) => return,
            Some(peer) => peer,
            None => self
                .inbox
                .contacts
                .iter()
                .max_by_key(|(_, c)| (c.unread > 0, c.messages.last().map_or(0, |m| m.time)))
                .filter(|(_, c)| c.unread > 0 || !c.messages.is_empty())
                .map_or(0, |(&peer, _)| peer),
        };
        if self.inbox.open != Some(next) {
            self.cancel_edit();
            self.search = None;
            self.last_typing = None;
        }
        self.inbox.reveal = next != 0;
        self.inbox.focus_input = next != 0 && self.search.is_none();
        self.inbox.open = Some(next);
        self.compact = false;
        self.members_open = true;
        self.member_filter.clear();
        if let Some(c) = self.inbox.contacts.get_mut(&next) {
            c.unread = 0;
        }
    }
    pub(super) fn close_inbox(&mut self) {
        if self.inbox.open.is_some() {
            self.cancel_edit();
            self.search = None;
            self.last_typing = None;
            self.inbox.open = None;
            self.inbox.focus_input = false;
            if self.chat_open
                || self
                    .channel(self.focus)
                    .is_some_and(|r| r.kind == Kind::Text)
            {
                self.unread.remove(&self.focus);
            }
        }
    }
    pub(super) fn direct_profile(&self) -> Option<&Profile> {
        self.inbox
            .contacts
            .get(&self.inbox.open?)
            .map(|c| &c.profile)
    }
    pub(super) fn inbox_main(&mut self, ui: &mut Ui, header: Rect, body: Rect) {
        let x = header.left() + 24.;
        let y = header.center().y;
        let me = self.direct_profile().cloned();
        if let Some(profile) = &me {
            self.member_avatar(
                ui,
                pos2(x + 10., y),
                32.,
                self.inbox.open.unwrap_or(0),
                profile.avatar,
            );
            status_dot(
                ui,
                pos2(x + 21., y + 11.),
                tones().body,
                self.availability(self.inbox.open.unwrap_or(0)),
            );
            strong(
                ui,
                pos2(x + 39., y - 9.),
                &fit(ui, &profile.name, header.width() - 235., BOLD, 16.),
                16.,
                tones().fg,
            );
            let server = self.guild().map_or("", |g| g.name.as_str());
            glyph(
                ui,
                pos2(x + 45., y + 11.),
                ic::LOCK_SIMPLE,
                13.,
                tones().muted,
            );
            label(
                ui,
                pos2(x + 57., y + 11.),
                &fit(
                    ui,
                    &interpolate("Conversa privada  •  {server}", &[&server]),
                    header.width() - 205.,
                    NORMAL,
                    12.,
                ),
                12.,
                tones().muted,
            );
            if icon_btn(
                ui,
                square(header.right_center() - vec2(65., 0.), 32.),
                "dm-search",
                ic::MAGNIFYING_GLASS,
                tr("Pesquisar   Ctrl+F"),
                tones().sub,
            ) {
                self.search = Some(String::new());
                self.search_focus = true;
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
