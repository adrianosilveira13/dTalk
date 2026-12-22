use super::{markup::Target, model::*, *};
use crate::ui::dialogs::Confirm;

#[derive(Debug, Clone)]
pub(in crate::ui) enum Intent {
    File(u64),
    PrivateFile(Uid, u64),
    Listen(u64),
    Watch(u64),
    Read(u64),
    KeepFile(u64),
    Preview(u64),
    Menu(u64),
    Edit(u64),
    Reply(u64),
    Quote(u64),
    Forward(u64),
    Save(u64),
    Pin(u64),
    SharedPin(u64, bool),
    ChooseReaction(u64),
    Remind(u64),
    Mark(u64),
    Copy(u64),
    CopyCode(String),
    Link(u64),
    Delete(u64),
    EraseLocal(u64),
    Topic(u64),
    Jump(u64),
    React(u64, u8),
    Follow(u64, Target),
    Reactors(u64),
    EndPoll(u64),
}

impl App {
    pub(in crate::ui) fn more_reactions(&self) -> bool {
        self.inbox.open.is_none_or(|t| {
            let Thread::Direct(peer) = t else {
                return true;
            };
            self.mesh
                .as_ref()
                .is_some_and(|mesh| mesh.view().links.iter().any(|l| l.id == peer && l.feedback))
        })
    }
    pub(in crate::ui) fn chat_intent(&mut self, ctx: &Context, action: Intent) {
        let t = self.thread();
        match action {
            Intent::Listen(id) => self.listen(ctx, Some(id)),
            Intent::Watch(id) => self.watch_attachment(id),
            Intent::Read(id) => self.read_attachment(id),
            Intent::File(id) => self.open_file(ctx, id),
            Intent::PrivateFile(author, id) => self.private_files(None, Some((author, id))),
            Intent::KeepFile(id) => self.keep_file(ctx, id),
            Intent::Preview(id) => self.chat_panel(Panel::Preview(files::Gallery::new(id))),
            Intent::Menu(id) => self.dialog = Some(Dialog::Message(id, ctx.pointer_latest_pos())),
            Intent::Edit(id) => self.begin_edit(id),
            Intent::Quote(id) => self.quote_message(ctx, id),
            Intent::Reply(id) => self.begin_reply(id),
            Intent::Jump(id) => self.jump_to(id),
            Intent::Topic(id) => self.open_topic(id),
            Intent::Follow(id, target) => match target {
                Target::Link(url) => self.chat_panel(Panel::External(url)),
                Target::User(peer) => self.dialog = Some(Dialog::Person(peer)),
                Target::Channel(id) => self.browse_chat(Thread::Room(id), None),
                Target::Jump(link) => link.follow(self),
                Target::Time(at, _) => {
                    self.chat_panel(Panel::Time(timestamp::Form::new(Some(id), Some(at))))
                }
                Target::Reveal(part) => {
                    self.chat_ui
                        .marks
                        .entry(t)
                        .or_default()
                        .revealed
                        .entry(id)
                        .or_default()
                        .insert(part);
                }
                Target::Hide => {
                    self.chat_ui
                        .marks
                        .entry(t)
                        .or_default()
                        .revealed
                        .remove(&id);
                }
            },
            Intent::SharedPin(id, pinned) => {
                if let Thread::Room(room) = t
                    && self.admin()
                {
                    self.send(Client::PinMessage { room, id, pinned });
                }
            }
            Intent::ChooseReaction(id) => {
                if self.live_message(id) && self.more_reactions() {
                    self.emoji_picker(Some(id));
                }
            }
            Intent::React(id, icon) => {
                if !self.live_message(id) {
                    return;
                }
                let Some(m) = self.thread_messages().iter().find(|m| m.id == id) else {
                    return;
                };
                if moxim::core::emoji::extra_icon(icon) {
                    if !self.more_reactions() {
                        self.notify(tr("Esta pessoa ainda usa as seis reações básicas."));
                        return;
                    }
                    let mut mine = m.reactions.iter().filter(|r| {
                        moxim::core::emoji::extra_icon(r.icon) && r.users.contains(&self.me)
                    });
                    if mine.clone().count() >= moxim::core::emoji::EXTRA_PER_USER
                        && !mine.any(|r| r.icon == icon)
                    {
                        self.notify(tr("Remova uma das suas reações antes de adicionar outra."));
                        return;
                    }
                }
                if let Some(poll) = Poll::parse(body(m)) {
                    if !poll.open(now()) || poll.answer(icon).is_none() {
                        return;
                    }
                    if !poll.multiple {
                        for r in &m.reactions {
                            if r.icon != icon
                                && poll.answer(r.icon).is_some()
                                && r.users.contains(&self.me)
                            {
                                self.chat_action(DirectAction::React { id, icon: r.icon });
                            }
                        }
                    }
                }
                self.chat_action(DirectAction::React { id, icon });
            }
            Intent::CopyCode(source) => {
                ctx.copy_text(source);
                self.notify(tr("Texto copiado."));
            }
            Intent::Copy(id) => {
                if let Some(m) = self.thread_messages().iter().find(|m| m.id == id) {
                    let reveal = self
                        .chat_ui
                        .marks
                        .get(&self.thread())
                        .map_or(Disclosure::Hidden, |marks| marks.disclosure(id));
                    ctx.copy_text(readable(m, reveal));
                    self.notify(tr("Texto copiado."));
                }
            }
            Intent::Link(id) => {
                ctx.copy_text(self.message_link(t, id));
                self.notify(if t.private() {
                    tr("Link copiado. Abra na mesma conversa.")
                } else {
                    tr("Link copiado. Abra neste servidor.")
                });
            }
            Intent::Delete(id) => {
                if self.live_message(id) {
                    self.dialog = Some(Dialog::Confirm(Confirm::DeleteMessage { thread: t, id }));
                }
            }
            Intent::EraseLocal(id) => {
                if let Some(peer) = self.inbox.open {
                    self.dialog = Some(Dialog::Confirm(Confirm::EraseLocal { peer, id: Some(id) }));
                }
            }
            Intent::Mark(id) => {
                self.end_search();
                let topic = self.topic_root(id);
                let marks = self.chat_ui.marks.entry(t).or_default();
                marks.mark(id, topic);
                self.sync_unread(t);
                self.persist_chat(t);
                self.jump_to(id);
            }
            Intent::Save(id) => {
                let marks = self.chat_ui.marks.entry(t).or_default();
                marks.save(id);
                let adding = marks.saved.contains(&id);
                self.persist_chat(t);
                self.notify(if adding {
                    tr("Mensagem salva neste dispositivo.")
                } else {
                    tr("Mensagem removida dos salvos.")
                });
            }
            Intent::Pin(id) => {
                let marks = self.chat_ui.marks.entry(t).or_default();
                marks.pin(id);
                let adding = marks.pinned.contains(&id);
                self.persist_chat(t);
                self.notify(if adding {
                    tr("Mensagem fixada para você.")
                } else {
                    tr("Mensagem desafixada.")
                });
            }
            Intent::Remind(id) => self.chat_panel(Panel::Reminder(id)),
            Intent::Forward(id) => {
                if self.thread_messages().iter().any(|m| {
                    m.id == id && peer_rooms::hub::PrivateFile::parse(body(m), id).is_some()
                }) {
                    self.notify(tr("Para compartilhar em outra conversa, selecione os arquivos locais novamente."));
                    return;
                }
                self.chat_panel(Panel::Forward(Box::new(forward::Form::new(id))))
            }
            Intent::Reactors(id) => {
                let votes = self
                    .thread_messages()
                    .iter()
                    .find(|m| m.id == id)
                    .is_some_and(|m| Poll::parse(body(m)).is_some());
                self.chat_panel(Panel::Reactions(id, votes));
            }
            Intent::EndPoll(id) => self.chat_panel(Panel::EndPoll(id, None)),
        }
    }
    pub(in crate::ui) fn chat_panel(&mut self, panel: Panel) {
        self.dialog = Some(Dialog::Conversation {
            thread: self.thread(),
            panel: Box::new(panel),
        });
    }
    pub(in crate::ui) fn filter_messages(&mut self, filter: Filter) {
        let close = self.chat_ui.filter == filter;
        self.end_search();
        if !close {
            self.chat_ui.filter = filter;
        }
    }
    pub(super) fn mute_conversation(&mut self, t: Thread, minutes: Option<u64>) {
        let marks = self.chat_ui.marks.entry(t).or_default();
        marks.muted = minutes.is_some();
        marks.mute_until = minutes
            .filter(|v| *v != 0)
            .map_or(0, |v| now().saturating_add(v * 60_000));
        self.set_chat_alert(t);
        if minutes.is_some() {
            self.clear_unread(t);
        } else {
            self.persist_chat(t);
        }
    }
    pub(in crate::ui) fn chat_tools(&mut self, ui: &Ui, right: f32, y: f32, wide: bool) -> f32 {
        let mut right = right;
        let current = self.chat_ui.filter;
        let marks = self.chat_ui.marks.get(&self.thread());
        let muted = marks.is_some_and(|m| m.muted);
        let mut options = tr("Opções da conversa").to_owned();
        if muted {
            let until = marks.and_then(|m| timestamp::deadline(m.mute_until));
            let state = until.map_or_else(
                || tr("Até eu reativar").to_string(),
                |v| interpolate("Até {}", &[&v]),
            );
            options = format!(
                "{}  ·  {}  ·  {}",
                options,
                tr("Conversa silenciada"),
                state
            );
        }
        for (id, icon, name, filter) in [
            (
                "chat-tools",
                if muted {
                    ic::BELL_SLASH
                } else {
                    ic::DOTS_THREE
                },
                options.as_str(),
                None,
            ),
            (
                "chat-saved",
                ic::BOOKMARK_SIMPLE,
                tr("Mensagens salvas"),
                Some(Filter::Saved),
            ),
            (
                "chat-pinned",
                ic::PUSH_PIN,
                tr("Mensagens fixadas"),
                Some(Filter::Pinned),
            ),
            (
                "chat-mentions",
                ic::AT,
                tr("Minhas menções"),
                Some(Filter::Mentions),
            ),
        ] {
            if !wide && filter.is_some() {
                break;
            }
            let size = if wide { 35. } else { 30. };
            let pos = pos2(right - size * 0.5, y);
            if filter == Some(current) {
                bg(ui, square(pos, 30.), 8, accent_surface());
            }
            if icon_btn(
                ui,
                square(pos, 30.),
                id,
                icon,
                name,
                if filter == Some(current) {
                    accent_ink()
                } else {
                    tones().sub
                },
            ) {
                if let Some(f) = filter {
                    self.filter_messages(f)
                } else {
                    self.chat_panel(Panel::Options);
                }
            }
            right -= size;
        }
        let size = if wide { 35. } else { 30. };
        let center = pos2(right - size * 0.5, y);
        let open = self.chat_ui.details.is_some();
        if open {
            bg(ui, square(center, 30.), 8, accent_surface());
        }
        if icon_btn(
            ui,
            square(center, 30.),
            "chat-details",
            if matches!(self.thread(), Thread::Direct(_)) {
                ic::IDENTIFICATION_CARD
            } else if self.compact {
                ic::ADDRESS_BOOK
            } else {
                ic::USERS
            },
            tr("Detalhes da conversa   Ctrl+Shift+L"),
            if open { accent_ink() } else { tones().sub },
        ) {
            self.toggle_details();
        }
        right -= size;
        if wide {
            let center = pos2(right - 17.5, y);
            let due = self.due_reminders() > 0;
            let unread = !self.unread.is_empty() || self.direct_unread() > 0;
            if icon_btn(
                ui,
                square(center, 30.),
                "chat-unread",
                if due { ic::CLOCK } else { ic::TRAY },
                if due {
                    tr("Lembretes pendentes   Ctrl+Shift+R")
                } else {
                    tr("Mensagens não lidas   Ctrl+Shift+I")
                },
                if due { GOLD } else { tones().sub },
            ) {
                if due {
                    self.open_reminders(ui.ctx());
                } else {
                    self.open_unread(ui.ctx());
                }
            }
            if unread {
                ui.painter()
                    .circle_filled(center + vec2(8., -7.), 3.5, CORAL);
            }
            right -= 35.;
            let center = pos2(right - 17.5, y);
            if icon_btn(
                ui,
                square(center, 30.),
                "chat-topics",
                ic::CHATS_CIRCLE,
                tr("Tópicos"),
                tones().sub,
            ) {
                self.show_topics();
            }
            if self
                .chat_ui
                .marks
                .get(&self.thread())
                .is_some_and(|m| !m.activity.is_empty())
            {
                ui.painter()
                    .circle_filled(center + vec2(8., -7.), 3.5, CORAL);
            }
            right -= 35.;
        }
        right
    }
}
