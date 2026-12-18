//! Direct messages live for one session. Keep drafts and edits separate
//! from channel messages even when their identifiers happen to match.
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
        self.inbox.contacts.values().map(|c| c.unread).sum()
    }
    pub(super) fn cancel_edit(&mut self) {
        if self.editing.take().is_some() {
            self.drafts.remove(&self.thread());
        }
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
            self.search = None;
            if matches!(self.dialog, Some(Dialog::Message(_) | Dialog::Emoji)) {
                self.dialog = None;
            }
            self.notify("O participante se desconectou. A conversa foi encerrada.");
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
        let next = id
            .filter(|i| self.inbox.contacts.contains_key(i))
            .or_else(|| {
                self.inbox
                    .contacts
                    .iter()
                    .max_by_key(|(_, c)| (c.unread > 0, c.messages.last().map_or(0, |m| m.time)))
                    .map(|(&id, _)| id)
            })
            .unwrap_or(0);
        if self.inbox.open != Some(next) {
            self.cancel_edit();
            self.search = None;
            self.last_typing = None;
        }
        self.inbox.open = Some(next);
        self.compact = false;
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
    pub(super) fn inbox_list(&mut self, ui: &mut Ui, r: Rect) {
        bg(ui, r, 0, SIDE);
        let x = r.left() + 17.;
        let top = r.top() + 29.;
        glyph(ui, pos2(x + 8., top), ic::CHATS_CIRCLE, 21., LILAC);
        text(
            ui,
            pos2(x + 29., top),
            Align2::LEFT_CENTER,
            "Conversas",
            HEAVY,
            16.,
            FG,
        );
        if icon_btn(
            ui,
            square(pos2(r.right() - 26., top), 29.),
            "back-channel",
            ic::ARROW_LEFT,
            "Voltar ao canal   Esc",
            SUB,
        ) {
            self.close_inbox();
            return;
        }
        line(
            ui,
            pos2(r.left(), top + 29.),
            pos2(r.right(), top + 29.),
            LINE,
        );
        text(
            ui,
            pos2(x, top + 59.),
            Align2::LEFT_CENTER,
            &format!("ONLINE  •  {}", self.inbox.contacts.len()),
            HEAVY,
            11.,
            MUTED,
        );
        let list = rect(
            r.left() + 10.,
            top + 78.,
            r.width() - 20.,
            r.bottom() - top - 84.,
        );
        let mut child = ui.new_child(UiBuilder::new().max_rect(list).id_salt("contact-list"));
        child.shrink_clip_rect(list);
        let mut clicked = None;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let mut y = ui.max_rect().top();
                for (&id, c) in &self.inbox.contacts {
                    let b = rect(list.left(), y, list.width(), 53.);
                    let a = action(ui, b, ("contact", id));
                    let active = self.inbox.open == Some(id);
                    if active || a.hovered() {
                        bg(ui, b, 8, if active { SELECT } else { FIELD });
                    }
                    let p = pos2(b.left() + 24., b.center().y);
                    avatar(ui, p, 32., c.profile.avatar);
                    status_dot(ui, p + vec2(11., 11.), SIDE);
                    let w = b.width() - if c.unread > 0 { 86. } else { 58. };
                    strong(
                        ui,
                        p + vec2(25., -9.),
                        &fit(ui, &c.profile.name, w, BOLD, 13.),
                        13.,
                        if active { LILAC } else { FG },
                    );
                    let sub = if c
                        .typing
                        .is_some_and(|t| t.elapsed() < Duration::from_secs(3))
                    {
                        "Digitando…"
                    } else if let Some(m) = c.messages.last() {
                        m.text.lines().next().unwrap_or("")
                    } else {
                        "Online"
                    };
                    label(
                        ui,
                        p + vec2(25., 10.),
                        &fit(ui, sub, w, NORMAL, 11.5),
                        11.5,
                        if active { SUB } else { MUTED },
                    );
                    if c.unread > 0 {
                        unread_dot(ui, b.right_center() - vec2(17., 0.), c.unread);
                    }
                    if a.clicked() {
                        clicked = Some(id);
                    }
                    y += 56.;
                }
                ui.set_min_height(y - ui.max_rect().top());
            });
        if let Some(id) = clicked {
            self.open_inbox(Some(id));
        }
    }
    pub(super) fn inbox_main(&mut self, ui: &mut Ui, header: Rect, body: Rect) {
        let x = header.left() + 24.;
        let y = header.center().y;
        let me = self.direct_profile().cloned();
        if let Some(profile) = &me {
            avatar(ui, pos2(x + 10., y), 32., profile.avatar);
            status_dot(ui, pos2(x + 21., y + 11.), BODY);
            strong(
                ui,
                pos2(x + 39., y),
                &fit(ui, &profile.name, header.width() - 235., BOLD, 16.),
                16.,
                FG,
            );
            if icon_btn(
                ui,
                square(header.right_center() - vec2(65., 0.), 32.),
                "dm-search",
                ic::MAGNIFYING_GLASS,
                "Pesquisar   Ctrl+F",
                SUB,
            ) {
                self.search = Some(String::new());
                self.search_focus = true;
            }
        } else {
            glyph(ui, pos2(x + 7., y), ic::CHATS_CIRCLE, 22., SUB);
            strong(ui, pos2(x + 30., y), "Mensagens diretas", 16., FG);
        }
        line(ui, header.left_bottom(), header.right_bottom(), LINE);
        if icon_btn(
            ui,
            square(header.right_center() - vec2(27., 0.), 32.),
            "dm-close",
            ic::X,
            "Voltar ao canal   Esc",
            SUB,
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
                    "Ninguém conectado ainda"
                } else {
                    "Escolha uma pessoa"
                },
                HEAVY,
                21.,
                FG,
            );
            middle(
                ui,
                c + vec2(0., 62.),
                if empty {
                    "Quem entrar com o seu convite aparecerá aqui."
                } else {
                    "Abra uma conversa pela lista à esquerda."
                },
                NORMAL,
                14.,
                MUTED,
            );
            if empty
                && self.admin()
                && button(
                    ui,
                    Rect::from_center_size(c + vec2(0., 118.), vec2(182., 40.)),
                    "dm-invite",
                    ic::USER_PLUS,
                    "Convidar amigos",
                    Btn::Main,
                )
            {
                self.invite_dialog();
            }
        }
    }
}

pub(super) fn unread_dot(ui: &Ui, c: Pos2, n: u32) {
    ui.painter().circle_filled(c, 12., BASE);
    ui.painter().circle_filled(c, 10., RED);
    middle(
        ui,
        c,
        &if n > 99 { "99+".into() } else { n.to_string() },
        HEAVY,
        10.,
        FG,
    );
}
