//! Only local QA profiles reach this module. Guests respond through their own
//! authenticated sessions. No demo content is injected into the UI timeline.
use super::*;
use crate::ui::chat::model::{self, BALLOT, Poll, Reference};
use peer_rooms::{ChannelSnapshot, Controller, PrivateGroup, PublicKey};

struct Lookup {
    member: usize,
    room: Uid,
    message: u64,
    snapshot: crossbeam_channel::Receiver<ChannelSnapshot>,
}

enum Welcome {
    Chat(Client),
    Group(PrivateGroup, DirectAction),
}

impl Welcome {
    fn send(self, session: &Session, control: &Controller) {
        match self {
            Self::Chat(c) => session.send(c),
            Self::Group(group, action) => {
                let _ = control.request(peer_rooms::Command::Group { group, action });
            }
        }
    }
}

pub(in crate::ui) struct Demo {
    server: PublicKey,
    offline: bool,
    waiting_source: Option<Instant>,
    replied: std::collections::HashSet<(usize, Thread, Option<u64>)>,
    pending: Vec<(Instant, usize, Welcome)>,
    lookups: Vec<Lookup>,
}

impl Demo {
    pub(super) fn new(control: &Controller, offline: bool, guests: &mut [Controller]) -> Self {
        let info = control.view().info;
        assert_eq!(info.policy, peer_rooms::Policy::Isolated);
        assert!(info.local.ip.is_loopback() && info.network.is_none());
        // The sessions from screens::group are ordered by their room id.
        guests.sort_by_cached_key(|c| peer_rooms::short_id(info.server, c.view().device));
        Self {
            server: info.server,
            offline,
            waiting_source: None,
            replied: Default::default(),
            pending: Vec::new(),
            lookups: Vec::new(),
        }
    }

    fn answer(&mut self, i: usize, thread: Thread, message: &Chat, group: Option<PrivateGroup>) {
        let (reference, silent, body) = model::contents(&message.text);
        if silent || self.pending.len() >= 60 {
            return;
        }
        let id = message.id;
        let topic = reference.and_then(Reference::topic);
        let packet = |action| match thread {
            Thread::Room(room) => Welcome::Chat(Client::ChannelChat { room, action }),
            Thread::Direct(peer) => Welcome::Chat(Client::Direct { peer, action }),
            Thread::Group(_) => Welcome::Group(group.clone().unwrap(), action),
        };
        let at = Instant::now();
        let mut after = |ms, action| {
            self.pending.push((
                at + Duration::from_millis(ms + 480 * i as u64),
                i,
                packet(action),
            ));
        };
        if let Some(poll) = Poll::parse(body) {
            let icon = BALLOT[i % poll.options.len()].1;
            if poll.open(now() + 2000) {
                after(880, DirectAction::React { id, icon });
            }
            return;
        }
        // A single welcome per conversation and topic, even for a batch of files.
        if self.replied.len() >= 256 || !self.replied.insert((i, thread, topic)) {
            return;
        }
        if matches!(thread, Thread::Room(_)) && i != 0 {
            after(650, DirectAction::React { id, icon: 1 });
            return;
        }
        self.pending.push((at, i, packet(DirectAction::Typing)));
        let body = match (thread, topic) {
            (_, Some(_)) => {
                if i == 0 {
                    "Vi aqui no tópico! Pode ser às **20h**?"
                } else {
                    "Por mim, fechado! 🎮"
                }
            }
            (Thread::Group(_), _) => {
                if i == 0 {
                    "Opa! Vamos jogar juntos? 🌿"
                } else {
                    "Eu topo! 🎮"
                }
            }
            (Thread::Room(_), _) => "Combinado! Eu levo os controles 🎮",
            _ => "Tô por aqui! 😄\nMinha escolha é ||Floresta||.",
        };
        let reply = topic.map_or(Reference::Reply(id, true), |root| {
            Reference::TopicReply(root, id, true)
        });
        let text = reply.header() + body;
        let due = at + Duration::from_millis(1350 + 450 * i as u64);
        self.pending
            .push((due, i, packet(DirectAction::Say { text })));
    }

    pub(super) fn reply(
        &mut self,
        ctx: &Context,
        me: Uid,
        guests: &[Session],
        controls: &[Controller],
    ) {
        if self.offline {
            return;
        }
        super::files::return_source(controls, &mut self.waiting_source);
        for (i, guest) in guests.iter().enumerate() {
            let Some(control) = controls.get(i) else {
                continue;
            };
            for event in guest.updates.try_iter() {
                let Update::Server(server) = event else {
                    continue;
                };
                match server {
                    Server::Group {
                        members,
                        author,
                        update: DirectUpdate::Message(m),
                        ..
                    } if author == me && m.author == me => {
                        if let Ok(group) = PrivateGroup::from_keys(self.server, &members) {
                            self.answer(i, Thread::Group(group.id()), &m, Some(group));
                        }
                    }
                    Server::Direct {
                        peer,
                        update: DirectUpdate::Message(m),
                    } if peer == me && m.author == me => {
                        self.answer(i, Thread::Direct(peer), &m, None);
                    }
                    Server::Posted {
                        room,
                        author,
                        message,
                        silent: false,
                        ..
                    } if author == me && self.lookups.len() < 16 => {
                        // Posted deliberately contains no body. Consult only this
                        // guest's own channel history, without blocking the UI.
                        if let Ok(snapshot) = control.chat_history() {
                            self.lookups.push(Lookup {
                                member: i,
                                room,
                                message,
                                snapshot,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        for lookup in std::mem::take(&mut self.lookups) {
            match lookup.snapshot.try_recv() {
                Ok(snapshot) => {
                    if let Some((_, rows)) = snapshot
                        .messages()
                        .into_iter()
                        .find(|(id, _)| *id == lookup.room)
                        && let Some(row) = rows
                            .iter()
                            .find(|m| m.id == lookup.message && m.author == me)
                    {
                        self.answer(lookup.member, Thread::Room(lookup.room), row, None);
                    }
                }
                Err(crossbeam_channel::TryRecvError::Empty) => {
                    self.lookups.push(lookup);
                    ctx.request_repaint_after(Duration::from_millis(35));
                }
                _ => {}
            }
        }
        let now = Instant::now();
        for (at, i, cmd) in std::mem::take(&mut self.pending) {
            if at > now {
                ctx.request_repaint_after(at - now);
                self.pending.push((at, i, cmd));
            } else if let (Some(guest), Some(control)) = (guests.get(i), controls.get(i)) {
                cmd.send(guest, control);
            }
        }
    }
}

impl App {
    pub(super) fn review_private_chat(&mut self) {
        use std::io::Read;
        let mut position = [0; 8];
        let active = std::fs::File::open(self.dir.join("qa-review-position"))
            .and_then(|mut f| f.read_exact(&mut position))
            .ok()
            .and_then(|()| {
                self.local_threads().find_map(|(thread, _, rows, _)| {
                    (!self.hidden_chat(thread)
                        && rows.iter().any(|row| row.id.to_le_bytes() == position))
                    .then_some(thread)
                })
            });
        if let Some(thread) = active {
            self.open_private(thread);
        } else {
            self.open_inbox(None);
        }
    }

    pub(in crate::ui) fn preview_open(&self) -> bool {
        self.checks.demo.as_ref().is_some_and(|demo| {
            self.mesh
                .as_ref()
                .is_some_and(|c| c.view().info.server == demo.server)
        })
    }

    pub(in crate::ui) fn preview_help(&mut self, ui: &Ui, r: Rect) -> bool {
        if !self.preview_open() {
            return true;
        }
        let demo = self.checks.demo.as_ref().unwrap();
        let offline = demo.offline;
        let server = demo.server;
        let top = r.top() + 57.;
        let x = r.left();
        let w = r.width();
        let note = if offline {
            tr(
                "Nina e Caio estão offline. Abra os privados com Ctrl+K. Depois de apagar o histórico local, reabra a prévia para conferir.",
            )
        } else {
            tr(
                "Escolha faixas de Noite na serra no hub e abra Horizonte no privado da Nina. Ao baixar, você vira seed. Use Stop em Meus envios.",
            )
        };
        paragraph(ui, rect(x, top, w, 76.), note, 14., tones().fg);
        let box_ = rect(x, top + 74., w, 101.);
        bg(ui, box_, 10, tones().field);
        let y = box_.top() + 21.;
        glyph(ui, pos2(x + 21., y), ic::LOCK_SIMPLE, 17., accent_ink());
        strong(
            ui,
            pos2(x + 38., y),
            tr("Perfil temporário"),
            14.,
            tones().fg,
        );
        paragraph(
            ui,
            rect(x + 14., y + 18., w - 28., 60.),
            tr(
                "Reabrir mantém o histórico neste teste. Anexos não enviados serão descartados. Fechar a janela pelo X apaga o perfil de teste.",
            ),
            13.,
            tones().sub,
        );
        let y = r.bottom() - 47.;
        if button(
            ui,
            rect(x, y, w * 0.38, 40.),
            "demo-shortcuts",
            ic::KEYBOARD,
            tr("Atalhos do chat"),
            Btn::Soft,
        ) {
            self.chat_panel(chat::Panel::Help);
            return true;
        }
        if button(
            ui,
            rect(x + w * 0.38 + 10., y, w * 0.62 - 10., 40.),
            "demo-reopen",
            ic::ARROW_CLOCKWISE,
            tr("Reabrir offline"),
            Btn::Main,
        ) {
            let write = |file, bytes: &[u8]| std::fs::write(self.dir.join(file), bytes);
            // Keep one message position, never a name or the message text.
            let anchor = self
                .thread_messages()
                .last()
                .filter(|_| self.thread().private())
                .map(|m| m.id.to_le_bytes());
            if write("qa-review-room", server.as_bytes())
                .and_then(|()| write("qa-review-position", anchor.as_slice().as_flattened()))
                .and_then(|()| write("qa-review-request", &[]))
                .is_ok()
            {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                return true;
            }
            self.notify(tr("Não foi possível reabrir a prévia."));
        }
        false
    }
}

pub(super) fn exercise() -> Vec<(f32, Step)> {
    let mut s = conversations::preview();
    s.pop(); // continue with scripted input instead of handing over the window
    s.extend([
        (4.45, Await(Await::Whispers)),
        (4.7, Tap("composer")),
        (4.94, Type("@silent Depois eu vejo.")),
        (5.14, Hit(Key::Enter)),
        (5.36, Await(Await::Chat(5))),
        (5.54, Tap("composer")),
        (5.75, Type("Combinado!")),
        (5.96, Hit(Key::Enter)),
        (6.16, Await(Await::Chat(7))),
        (6.34, Await(Await::Feedback(3))),
        (6.52, Shot("welcome-reply")),
        (6.74, Secondary("visible-message")),
        (6.97, Tap("message-action-4")),
        (7.23, Type("Qual horário?")),
        (7.49, Hit(Key::Enter)),
        (7.72, Await(Await::Chat(9))),
        (7.94, Await(Await::Feedback(4))),
        (8.13, Shot("welcome-topic")),
        (8.42, Hit(Key::Escape)),
        (8.63, Tap("chat-poll")),
        (8.83, Tap("poll-title")),
        (9.11, Type("Quando?")),
        (9.34, Tap("choice-0")),
        (9.57, Type("Hoje")),
        (9.77, Tap("choice-1")),
        (9.99, Type("Amanhã")),
        (10.2, Tap("post-poll")),
        (10.47, Await(Await::Chat(10))),
        (10.69, Await(Await::Feedback(6))),
        (10.9, Shot("welcome-votes")),
        (11.09, Modified(Key::K, Modifiers::CTRL)),
        (11.34, Tap("composer")),
        (11.56, Type("Eu topo!")),
        (11.79, Hit(Key::Enter)),
        (12.03, Await(Await::Chat(3))),
        (12.28, Shot("welcome-direct")),
        (12.49, Tap("group-new")),
        (12.72, Tap("group-member-0")),
        (12.98, Tap("group-member-1")),
        (13.24, Tap("create-group")),
        (13.48, Tap("composer")),
        (13.71, Type("Partida teste")),
        (13.92, Hit(Key::Enter)),
        (14.17, Await(Await::Chat(3))),
        (14.42, Shot("welcome-group")),
        (14.68, Tap("link-status")),
        (14.92, Shot("welcome-panel")),
        (15.16, Tap("demo-reopen")),
        (16., Close),
    ]);
    s
}

pub(super) fn verify() -> Vec<(f32, Step)> {
    let mut s = conversations::review();
    s.pop();
    s.extend([
        (1.42, Shot("welcome-restored")),
        (1.65, Tap("link-status")),
        (1.92, Shot("welcome-offline")),
        (2.15, Tap("demo-shortcuts")),
        (2.45, Shot("welcome-shortcuts")),
        (2.65, Hit(Key::Escape)),
        (2.88, Close),
    ]);
    s
}
