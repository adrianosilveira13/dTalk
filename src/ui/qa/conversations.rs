//! Only loopback guests, generated test images and local disposable profiles.
use super::*;
use crate::ui::chat::model::{BALLOT, Poll};
use peer_rooms::attachment::{Destination, File, Request, Response as FileReply};

pub(super) fn sample() -> ColorImage {
    scene(0)
}

pub(super) fn scene(n: usize) -> ColorImage {
    let data: &[u8] = match n {
        0 => include_bytes!("../../../assets/aurora.png"),
        1 => include_bytes!("../../../assets/farol.png"),
        2 => include_bytes!("../../../assets/sky.png"),
        3 => include_bytes!("../../../assets/vale.png"),
        _ => unreachable!(),
    };
    let pic = image::load_from_memory(data)
        .unwrap()
        .thumbnail(640, 360)
        .into_rgba8();
    ColorImage::from_rgba_unmultiplied([pic.width() as usize, pic.height() as usize], pic.as_raw())
}

pub(super) fn guest_file(app: &App, private: bool) {
    let picture = image::load_from_memory(include_bytes!("../../../assets/aurora.png"))
        .unwrap()
        .thumbnail(900, 500);
    let mut bytes = std::io::Cursor::new(vec![]);
    picture
        .write_to(&mut bytes, image::ImageFormat::Jpeg)
        .unwrap();
    let file = File::new("Aurora.jpg".into(), bytes.into_inner()).unwrap();
    publish_attachment(app, private, file, "Olha o céu de ontem ✨");
}

fn publish_attachment(app: &App, private: bool, file: File, caption: &str) {
    let control = app.checks.sound_guests.first().expect("Guest");
    let to = if private {
        Destination::Direct(app.mesh.as_ref().unwrap().view().device)
    } else {
        Destination::Channel(app.focus)
    };
    let item = control
        .attachment(Request::Publish {
            to,
            file,
            caption: caption.into(),
        })
        .unwrap();
    assert!(matches!(
        item.result
            .recv_timeout(Duration::from_secs(2))
            .unwrap()
            .unwrap(),
        FileReply::Published(_)
    ));
}

pub(super) fn guest_chat(app: &App, n: usize) {
    let post = |idx: usize, text: String| {
        app.checks.guests[idx].send(Client::ChannelChat {
            room: app.focus,
            action: DirectAction::Say { text },
        })
    };
    match n {
        0 => post(
            0,
            "**Noite de jogos** 🎮\nQuem entra hoje no #Gameplay?".into(),
        ),
        1 => post(
            1,
            "@Alex, depois das **20h** estou livre! ||Já escolhi o mapa||".into(),
        ),
        2 => {
            let poll = Poll {
                question: "Qual mapa vamos jogar?",
                options: vec!["Cidade à noite", "Floresta", "Ilha"],
                multiple: false,
                closes: now() + 3600000,
            };
            assert!(poll.options.len() <= BALLOT.len());
            post(1, poll.encode());
        }
        3 => {
            let id = app.messages.last().unwrap().id;
            for (i, guest) in app.checks.guests.iter().enumerate() {
                guest.send(Client::ChannelChat {
                    room: app.focus,
                    action: DirectAction::React { id, icon: i as u8 },
                });
            }
        }
        4 => app.checks.guests[0].send(Client::ChannelChat {
            room: 4,
            action: DirectAction::Say {
                text: "Sala tranquila para estudar.".into(),
            },
        }),
        5 => {
            let root = app.messages[1].id;
            let text = moxim::core::reference::Reference::Thread(root).header() + "Eu também vou!";
            post(0, text)
        }
        6 => {
            let Thread::Group(id) = app.thread() else {
                panic!("Not in a group")
            };
            let group = app.group(id).unwrap().clone();
            app.checks.sound_guests[0]
                .submit_text(
                    Destination::Group(group),
                    None,
                    "Também estou por aqui! 🌿".into(),
                )
                .unwrap()
                .recv_timeout(Duration::from_secs(2))
                .unwrap()
                .unwrap();
        }
        7 => {
            let root = app.messages[0].id;
            post(
                1,
                moxim::core::reference::Reference::Thread(root).header()
                    + "Vamos combinar o horário aqui.",
            );
        }
        14 => app.checks.guests[0].send(Client::ChannelChat {
            room: app.voice,
            action: DirectAction::Say {
                text: "Quem escolhe o mapa da próxima partida?".into(),
            },
        }),
        13 => {
            let id = app.messages.last().unwrap().id;
            app.checks.guests[0].send(Client::ChannelChat {
                room: app.focus,
                action: DirectAction::React { id, icon: 48 },
            });
        }
        9 => publish_attachment(
            app,
            false,
            File::new(
                "Clipe de teste.mp4".into(),
                include_bytes!("../../../tests/data/chat.mp4").to_vec(),
            )
            .unwrap(),
            "Clipe de teste",
        ),
        8 => publish_attachment(
            app,
            false,
            File::new("Lembrete.ogg".into(), audio::VoiceNote::example()).unwrap(),
            "Som da partida 🎧",
        ),
        10 => post(0, "@silent @Alex, leia mais tarde".into()),
        11 => app.checks.guests[0].send(Client::ChannelChat {
            room: 4,
            action: DirectAction::Say {
                text: app.message_link(Thread::Room(app.focus), app.messages[0].id),
            },
        }),
        12 => post(
            0,
            "manga://channel/00000000000000000000000000000000/00000004/0000000000000001".into(),
        ),
        _ => post(0, format!("linha de histórico {n}")),
    }
}

fn start_pair() -> Vec<(f32, Step)> {
    vec![
        (0.42, Await(Await::Ready)),
        (0.57, JoinVoice),
        (0.8, EnrollPair),
        (1., Await(Await::Invite)),
        (1.15, OpenGroup(2, 0)),
        (1.45, Await(Await::Three)),
        (1.73, Tap("channel-Text-0")),
        (1.99, GuestChat(0)),
    ]
}

fn setup() -> Vec<(f32, Step)> {
    let mut s = start_pair();
    s.extend([(2.19, GuestChat(1)), (2.35, Await(Await::Chat(2)))]);
    s
}

pub(super) fn preview() -> Vec<(f32, Step)> {
    let mut s = start_pair();
    s.extend([
        (2.19, Await(Await::Chat(1))),
        (2.35, GuestFile(false)),
        (2.48, Await(Await::Chat(2))),
        (2.63, Tap("chat-file")),
        (2.83, Await(Await::FilePicture)),
        (3., GuestChat(1)),
        (3.15, Await(Await::Chat(3))),
        (3.33, GuestChat(2)),
        (3.5, Await(Await::Chat(4))),
        (3.72, GuestChat(3)),
        (3.88, Introductions),
        (4.1, Hover(470., 26.)),
        (4.12, PreviewSession(false)),
        (4.25, Interactive),
    ]);
    s
}

pub(super) fn review() -> Vec<(f32, Step)> {
    vec![
        (0.49, Await(Await::Ready)),
        (0.67, Await(Await::HistoryReady)),
        (0.9, PreviewSession(true)),
        (1.38, Interactive),
    ]
}

pub(super) fn group() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.6, Resize(930., 610.)),
        (2.84, Tap("members-tab")),
        (3.18, Tap("group-new")),
        (3.43, Tap("group-member-0")),
        (3.68, Tap("group-member-1")),
        (3.94, Shot("group-selected")),
        (4.16, Tap("create-group")),
        (4.34, Tap("favorite-chat")),
        (4.51, Shot("group-open")),
        (4.59, Tap("composer")),
        (4.7, Type("Grupo teste 2709")),
        (4.92, Hit(Key::Enter)),
        (5.13, Await(Await::Chat(1))),
        (5.35, GuestChat(6)),
        (5.61, Await(Await::Chat(2))),
        (5.83, Secondary("visible-message")),
        (6.07, Tap("message-action-1")),
        (6.29, Type("Combinado!")),
        (6.48, Hit(Key::Enter)),
        (6.69, Await(Await::Chat(3))),
        (6.86, Secondary("visible-message")),
        (7.07, Tap("message-action-6")),
        (7.3, Shot("group-saved")),
        (7.44, Tap("group-details")),
        (7.66, Tap("group-name")),
        (7.85, Type("Clube lunar")),
        (8.01, Shot("group-details")),
        (8.14, Tap("close-group")),
        (8.24, Tap("close-filter")),
        (8.32, Tap("composer")),
        (8.55, PastePicture),
        (8.77, Await(Await::Attachments(1))),
        (8.98, Tap("send")),
        (9.18, Await(Await::Chat(4))),
        (9.46, Shot("group-picture")),
        (9.59, Tap("keep-attachment")),
        (9.71, Await(Await::Retained(1))),
        (9.83, Await(Await::LastDelivery(2, 2))),
        (9.94, DropOneGuest),
        (10.15, Await(Await::OneGuest)),
        (10.26, Tap("composer")),
        (10.47, Type("Saímos às oito. Até já!")),
        (10.69, Hit(Key::Enter)),
        (10.85, Await(Await::Chat(5))),
        (11.08, Await(Await::LastDelivery(1, 2))),
        (11.16, Await(Await::ToastGone)),
        (11.33, Shot("group-partial")),
        (11.59, DropGuests),
        (11.77, Await(Await::Alone)),
        (11.90, Tap("composer")),
        (12.13, Type("Primeira volta")),
        (12.35, Hit(Key::Enter)),
        (12.53, Await(Await::Chat(6))),
        (12.65, Await(Await::LastDelivery(0, 2))),
        (12.81, Shot("group-offline")),
        (12.89, Tap("chat-details")),
        (13.16, Shot("group-offline-people")),
        (13.39, Tap("details-tab-1")),
        (13.66, Shot("group-offline-files")),
        (13.94, Tap("detail-jump-0")),
        (14.30, Shot("group-offline-jump")),
        (14.55, Close),
    ]);
    s
}
pub(super) fn group_restore() -> Vec<(f32, Step)> {
    vec![
        (0.65, Tap("server-1")),
        (1.15, Await(Await::Ready)),
        (1.38, Await(Await::HistoryReady)),
        (1.62, Modified(Key::K, Modifiers::CTRL)),
        (1.96, Shot("group-reopen")),
        (2.17, Tap("chat-file")),
        (2.34, Await(Await::FilePicture)),
        (2.51, Shot("group-restored-file")),
        (2.72, Tap("keep-attachment")),
        (2.87, Await(Await::Retained(0))),
        (3.04, Shot("group-file-removed")),
        (3.23, Tap("chat-tools")),
        (3.46, Tap("chat-option-8")),
        (3.71, Shot("group-confirm")),
        (3.91, Tap("confirm")),
        (4.15, Shot("group-erased")),
        (4.35, Close),
    ]
}

pub(super) fn topics() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.57, Resize(930., 610.)),
        (2.88, Tap("composer")),
        (3.07, Type("Legenda do canal")),
        (3.3, PastePicture),
        (3.56, Await(Await::Attachments(1))),
        (3.82, Secondary("visible-message")),
        (4.06, Tap("message-action-4")),
        (4.32, Shot("topic-clean")),
        (4.54, Type("A primeira partida vai ser do meu time!")),
        (4.65, Shot("topic-typed")),
        (4.76, Hit(Key::Enter)),
        (4.88, Shot("topic-submit")),
        (4.94, Await(Await::Chat(3))),
        (5.14, Secondary("visible-message")),
        (5.39, Tap("message-action-1")),
        (5.62, Tap("reply-mention")),
        (5.83, Type("A segunda também.")),
        (6.05, Hit(Key::Enter)),
        (6.23, Await(Await::Chat(4))),
        (6.45, Shot("topic-reply")),
        (6.62, Type("Texto do tópico")),
        (6.84, Hit(Key::Escape)),
        (7.07, Shot("topic-parent")),
        (7.28, Tap("open-topic")),
        (7.55, Shot("topic-return")),
        (7.76, Tap("close-filter")),
        (7.94, GuestChat(5)),
        (8.15, Await(Await::Chat(5))),
        (8.35, Shot("topic-fresh")),
        (8.59, Tap("new-messages")),
        (8.83, Shot("topic-first")),
        (9.06, Hit(Key::Escape)),
        (9.32, Modified(Key::F, Modifiers::CTRL | Modifiers::SHIFT)),
        (9.63, Tap("find-filter-5")),
        (9.9, Shot("topic-find")),
        (10.13, Hit(Key::Enter)),
        (10.4, Shot("topic-opened")),
        (10.67, Hit(Key::Escape)),
        (10.93, Tap("chat-tools")),
        (11.2, Shot("topic-options")),
        (11.43, Tap("chat-option-10")),
        (11.65, Whisper),
        (11.91, Await(Await::Whispers)),
        (12.15, Modified(Key::K, Modifiers::CTRL)),
        (12.36, GuestChat(0)),
        (12.81, Shot("room-quiet")),
        (13.05, GuestChat(1)),
        (13.53, Shot("room-mention")),
        (13.74, Hit(Key::Escape)),
        (14., Shot("room-remember")),
        (14.25, Close),
    ]);
    s
}

pub(super) fn long_clipboard() -> String {
    (0..80)
        .map(|i| {
            format!(
                "Linha {i:03} · Apoio técnico 🌍 {}",
                if i % 10 == 0 { "buscável" } else { "Teste" }
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}
pub(super) fn text_attachment() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.6, Tap("composer")),
        (2.82, Type("Relatório")),
        (3.06, PasteLong),
        (3.39, Shot("long-paste")),
        (3.62, Tap("paste-cancel")),
        (3.93, Shot("long-cancel")),
        (4.19, PasteLong),
        (4.55, Tap("paste-file")),
        (4.87, Await(Await::Attachments(1))),
        (5.12, Shot("long-attach")),
        (5.34, Hit(Key::Enter)),
        (5.58, Await(Await::Chat(3))),
        (5.84, Shot("long-posted")),
        (6.06, Tap("chat-file")),
        (6.37, Shot("long-read")),
        (6.67, Tap("text-search")),
        (6.93, Type("BUSCÁVEL")),
        (7.18, Tap("text-next")),
        (7.43, Tap("text-next")),
        (7.69, Shot("long-finding")),
        (7.94, Tap("text-prev")),
        (8.2, Tap("text-copy")),
        (8.51, Shot("long-copy")),
        (8.74, Close),
    ]);
    s
}
pub(super) fn schedule() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.52,Tap("composer")),
        (2.76,Type("/time")),
        (3.02,Hit(Key::Enter)),
        (3.29,Tap("stamp-date")),
        (3.51,Modified(Key::A,Modifiers::CTRL)),
        (3.77,Type("2027-02-29")),
        (4.02,Tap("stamp-submit")),
        (4.28,Shot("stamp-invalid")),
        (4.52,Tap("stamp-half-hour")),
        (4.75,Shot("stamp-local")),
        (5.01,Tap("stamp-submit")),
        (5.28,Shot("stamp-draft")),
        (5.48,Hit(Key::Enter)),
        (5.78,Await(Await::Chat(3))),
        (6.09,Shot("stamp-sent")),
        (6.31,Tap("timestamp")),
        (6.63,Shot("stamp-reminder")),
        (6.85,Tap("stamp-submit")),
        (7.19,Shot("stamp-saved")),
        (7.35,Tap("composer")),
        (7.63,Type("Começa <t:1797804000:F> e termina <t:1797807600:t>.\n<t:1797804000:R> • <t:1797804000:T> • <t:1797804000:D>")),
        (7.91,Hit(Key::Enter)),
        (8.21,Await(Await::Chat(4))),
        (8.47,Shot("stamp-types")),
        (8.75,Close),
    ]);
    s
}
pub(super) fn silent() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.63, Tap("chat-tools")),
        (2.94, Tap("chat-option-13")),
        (3.25, Shot("silent-channel")),
        (3.52, Tap("composer")),
        (3.82, Type("@sil")),
        (4.06, Hit(Key::Tab)),
        (4.31, Type("Bom descanso")),
        (4.52, Shot("silent-compose")),
        (4.75, Hit(Key::Enter)),
        (4.97, Await(Await::Chat(3))),
        (5.13, Shot("silent-post")),
        (5.31, Hit(Key::ArrowUp)),
        (5.52, Modified(Key::A, Modifiers::CTRL)),
        (5.74, Type("Boa noite")),
        (5.93, Hit(Key::Enter)),
        (6.27, Shot("silent-edit")),
        (6.52, Secondary("send")),
        (6.75, PastePicture),
        (6.97, Await(Await::Attachments(1))),
        (7.21, PastePicture),
        (7.49, Await(Await::Attachments(2))),
        (7.71, Hit(Key::Enter)),
        (7.94, Await(Await::Chat(5))),
        (8.23, Shot("silent-files")),
        (8.5, Whisper),
        (8.74, Await(Await::Whispers)),
        (8.99, Modified(Key::K, Modifiers::CTRL)),
        (9.24, Tap("chat-tools")),
        (9.50, Tap("chat-option-12")),
        (9.76, Tap("chat-desktop-alerts")),
        (10., Tap("prefs-done")),
        (10.31, GuestChat(10)),
        (10.56, Await(Await::RoomUnread(1))),
        (10.87, Shot("silent-dm")),
        (11.1, GuestChat(1)),
        (11.34, Await(Await::RoomUnread(2))),
        (11.65, Shot("alert-dm")),
        (11.96, Hit(Key::F6)),
        (12.2, Hit(Key::R)),
        (12.41, Type("Volto mais tarde")),
        (12.67, Secondary("send")),
        (12.94, Hit(Key::Enter)),
        (13.35, Shot("silent-dm-reply")),
        (13.65, Close),
    ]);
    s
}

pub(super) fn polls() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.6, Tap("chat-poll")),
        (2.79, Tap("poll-title")),
        (2.96, Type("Quais dias funcionam?")),
        (3.15, Tap("choice-0")),
        (3.36, Type("Hoje")),
        (3.55, Tap("choice-1")),
        (3.77, Type("Amanhã")),
    ]);
    for (i, answer) in [
        "Sexta",
        "Sábado",
        "Domingo",
        "Segunda",
        "Terça",
        "Quarta",
        "Quinta",
        "Outra semana",
    ]
    .into_iter()
    .enumerate()
    {
        let at = 4. + i as f32 * 0.55;
        s.extend([(at, Tap("add-option")), (at + 0.32, Type(answer))]);
    }
    s.extend([
        (8.48, Tap("poll-multiple")),
        (8.73, Tap(r#"("poll-duration", 1)"#)),
        (8.95, Shot("poll-ten")),
        (9.19, Tap("post-poll")),
        (9.48, Await(Await::Chat(3))),
        (9.72, Tap("vote-0")),
        (10., Tap("vote-9")),
        (10.32, Shot("poll-multiple")),
        (10.62, Tap("view-votes")),
        (10.85, Shot("poll-people")),
        (11.12, Tap("clear-votes")),
        (11.48, Shot("poll-removed")),
        (11.73, Tap("vote-9")),
        (12.01, Hit(Key::F6)),
        (12.36, Hit(Key::Enter)),
        (12.64, Tap("message-action-15")),
        (12.94, Shot("poll-confirm")),
        (13.18, Tap("confirm-poll-end")),
        (13.61, Shot("poll-closed")),
        (13.89, Tap("vote-0")),
        (14.13, Shot("poll-results")),
        (14.38, Close),
    ]);
    s
}

pub(super) fn draft_text() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.58, Tap("composer")),
        (2.76, Type("Texto do canal")),
        (3., Hit(Key::Enter)),
        (3.26, Await(Await::Chat(3))),
        (3.47, Hit(Key::F6)),
        (3.71, Hit(Key::ArrowUp)),
        (3.93, Hit(Key::T)),
        (4.18, Type("Tópico local 3921")),
        (4.4, Hit(Key::Escape)),
        (4.7, Type("Base 8721")),
        (4.96, Modified(Key::S, Modifiers::CTRL)),
        (5.25, Shot("draft-choice")),
        (5.45, Tap("keep-drafts")),
        (5.73, Shot("draft-remember")),
        (5.99, Hit(Key::Escape)),
        (6.25, Whisper),
        (6.45, Await(Await::Whispers)),
        (6.71, Tap("members-tab")),
        (6.97, Tap("away-guest")),
        (7.19, Hit(Key::F6)),
        (7.41, Hit(Key::S)),
        (7.64, Hit(Key::R)),
        (7.86, Type("PV privado 4392")),
        (8.12, PastePicture),
        (8.37, Await(Await::Attachments(1))),
        (8.64, Modified(Key::S, Modifiers::CTRL)),
        (8.92, Tap("keep-drafts")),
        (9.14, Hit(Key::Escape)),
        (9.4, Shot("draft-private")),
        (9.67, Tap("channels-tab")),
        (9.87, Tap("channel-Text-0")),
        (10.13, Hit(Key::F6)),
        (10.38, Hit(Key::E)),
        (10.62, Modified(Key::A, Modifiers::CTRL)),
        (10.87, Type("Edição temporária")),
        (11.16, Shot("draft-interrupted")),
        (11.39, Close),
    ]);
    s
}

pub(super) fn reopened_drafts() -> Vec<(f32, Step)> {
    vec![
        (0.6, Tap("server-1")),
        (1.13, Await(Await::Ready)),
        (1.39, Await(Await::HistoryReady)),
        (1.67, Tap("channel-Text-0")),
        (1.95, Shot("draft-base")),
        (2.18, Modified(Key::S, Modifiers::CTRL)),
        (2.51, Tap(r#"("draft", 1)"#)),
        (2.81, Shot("draft-topic")),
        (3.09, Hit(Key::Escape)),
        (3.34, Tap("chat-plus")),
        (3.64, Tap("add-chat-7")),
        (3.87, Tap("remove-draft-1")),
        (4.12, Shot("draft-confirm")),
        (4.38, Tap("remove-draft-1")),
        (4.63, Shot("draft-removed")),
        (4.87, Tap("keep-drafts")),
        (5.19, Shot("draft-disabled")),
        (5.41, Hit(Key::Escape)),
        (5.63, Tap("members-tab")),
        (5.89, Tap("saved-member")),
        (6.17, Shot("draft-offline-main")),
        (6.39, Modified(Key::S, Modifiers::CTRL)),
        (6.73, Tap(r#"("draft", 0)"#)),
        (6.98, Shot("draft-offline")),
        (7.24, Modified(Key::S, Modifiers::CTRL)),
        (7.52, Tap("remove-draft-0")),
        (7.8, Tap("remove-draft-0")),
        (8.12, Hit(Key::Escape)),
        (8.43, Shot("draft-deleted")),
        (8.65, Close),
    ]
}

pub(super) fn erased_drafts() -> Vec<(f32, Step)> {
    vec![
        (0.6, Tap("server-1")),
        (1.13, Await(Await::Ready)),
        (1.39, Await(Await::HistoryReady)),
        (1.67, Tap("channel-Text-0")),
        (1.95, Shot("draft-room-empty")),
        (2.19, Tap("members-tab")),
        (2.46, Tap("saved-member")),
        (2.72, Shot("draft-private-empty")),
        (2.95, Tap("channels-tab")),
        (3.21, Tap("channel-Text-0")),
        (3.43, Tap("composer")),
        (3.71, Type("Somente uma vez")),
        (3.97, Modified(Key::S, Modifiers::CTRL)),
        (4.2, Tap("keep-drafts")),
        (4.41, Hit(Key::Escape)),
        (4.67, Tap("composer")),
        (4.92, Hit(Key::Enter)),
        (5.12, Await(Await::Chat(4))),
        (5.32, Shot("draft-sent")),
        (5.53, Modified(Key::Z, Modifiers::CTRL)),
        (5.74, Shot("draft-undo")),
        (5.96, Type("Legenda única")),
        (6.17, PastePicture),
        (6.4, Await(Await::Attachments(1))),
        (7.18, Shot("draft-caption")),
        (7.4, Hit(Key::Enter)),
        (7.61, Await(Await::Chat(5))),
        (7.79, Await(Await::Attachments(0))),
        (7.96, Shot("draft-file-sent")),
        (8.17, Close),
    ]
}

pub(super) fn sent_drafts() -> Vec<(f32, Step)> {
    vec![
        (0.6, Tap("server-1")),
        (1.13, Await(Await::Ready)),
        (1.39, Await(Await::HistoryReady)),
        (1.67, Tap("channel-Text-0")),
        (1.95, Shot("draft-unrestored")),
        (2.17, Close),
    ]
}

pub(super) fn reading() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.57, Tap("composer")),
        (2.79, Type("Primeira")),
        (3.03, Modified(Key::Enter, Modifiers::SHIFT)),
        (3.29, Type("Segunda")),
        (3.56, Shot("reading-shift")),
        (3.72, Hit(Key::Enter)),
        (3.95, Await(Await::Chat(3))),
        (4.22, Shot("reading-post")),
        (4.46, Tap("chat-tools")),
        (4.75, Tap("chat-option-12")),
        (5.05, Shot("reading-initial")),
        (5.25, Tap(r#"("chat-size", 4)"#)),
        (5.48, Tap(r#"("chat-gap", 3)"#)),
        (5.69, Tap("chat-compact")),
        (5.92, Tap("chat-small-emoji")),
        (6.13, Tap("chat-multiline")),
        (6.36, Tap("chat-hide-typing")),
        (6.49, Tap("chat-ignore-broadcast")),
        (6.71, Tap("chat-desktop-alerts")),
        (6.95, Shot("reading-next")),
        (7.20, Tap("prefs-done")),
        (7.46, Tap("composer")),
        (7.66, Type("Primeira")),
        (7.91, Hit(Key::Enter)),
        (8.14, Type("Segunda")),
        (8.39, Shot("reading-enter")),
        (8.62, Modified(Key::Enter, Modifiers::CTRL)),
        (8.87, Await(Await::Chat(4))),
        (9.16, Shot("reading-result")),
        (9.33, Whisper),
        (9.55, Await(Await::Whispers)),
        (9.8, Shot("reading-unread")),
        (10.04, Modified(Key::Escape, Modifiers::SHIFT)),
        (10.31, Shot("reading-cleared")),
        (10.5, Resize(930., 610.)),
        (10.87, Shot("reading-narrow")),
        (11.1, Tap("chat-tools")),
        (11.38, Tap("chat-option-12")),
        (11.69, Shot("reading-small")),
        (11.98, Tap("reset-chat")),
        (12.24, Shot("reading-reset")),
        (12.46, Tap("prefs-done")),
        (12.75, Close),
    ]);
    s
}

pub(super) fn list_topics() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.6, GuestChat(5)),
        (2.85, Await(Await::Chat(3))),
        (3.16, Tap("chat-topics")),
        (3.46, Shot("listed-topics")),
        (3.72, Type("zzz")),
        (3.97, Shot("listed-none")),
        (4.18, Modified(Key::A, Modifiers::CTRL)),
        (4.41, Type("depois")),
        (4.76, Hit(Key::Enter)),
        (5., Shot("listed-open")),
        (5.22, Tap("topic-bell")),
        (5.45, Hit(Key::Escape)),
        (5.72, GuestChat(5)),
        (5.98, Await(Await::Chat(4))),
        (6.29, Shot("listed-muted")),
        (6.53, Tap("composer")),
        (6.8, Type("/threads")),
        (7.1, Hit(Key::Enter)),
        (7.39, Shot("listed-again")),
        (7.62, Tap("topic-bell")),
        (7.85, Hit(Key::Escape)),
        (8.09, GuestChat(5)),
        (8.35, Await(Await::Chat(5))),
        (8.6, Shot("listed-resumed")),
        (8.87, Tap("chat-tools")),
        (9.13, Tap("chat-option-6")),
        (9.38, Shot("timed-options")),
        (9.61, Tap("mute-0")),
        (9.89, Shot("muted-always")),
        (10.12, Tap("chat-tools")),
        (10.39, Tap("chat-option-6")),
        (10.68, Shot("muted-never")),
        (10.91, Close),
    ]);
    s
}

pub(super) fn attachments() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.52, Tap("composer")),
        (2.77, Type("Paisagens para escolher")),
        (3., PasteScene(0)),
        (3.21, Await(Await::Attachments(1))),
        (3.41, Tap("draft-preview")),
        (3.73, Shot("queue-one")),
        (3.98, Tap("save-image")),
        (4.23, Tap("composer")),
        (4.44, PasteScene(1)),
        (4.68, Await(Await::Attachments(2))),
        (4.94, Tap("draft-rename")),
        (5.21, Type("../CON")),
        (5.43, Hit(Key::Enter)),
        (5.69, Shot("queue-invalid")),
        (5.91, Modified(Key::A, Modifiers::CTRL)),
        (6.11, Type("Farol à noite")),
        (6.32, Shot("queue-name")),
        (6.56, Tap("draft-name-save")),
        (6.83, Tap("composer")),
        (7., PasteScene(2)),
        (7.23, Await(Await::Attachments(3))),
        (7.52, Tap("draft-spoiler")),
        (7.76, Tap("composer")),
        (7.96, PasteScene(3)),
        (8.21, Await(Await::Attachments(4))),
        (8.46, Shot("queue-before")),
        (8.7, HoldOn(r#"("draft-file", 1)"#)),
        (8.96, PointAt(r#"("draft-file", 2)"#)),
        (9.21, PointAt(r#"("draft-file", 3)"#)),
        (9.49, DropOn(r#"("draft-file", 3)"#)),
        (9.79, Shot("queue-dragged")),
        (10., Tap("draft-earlier")),
        (10.28, Tap("draft-earlier")),
        (10.57, Tap("draft-earlier")),
        (10.84, Shot("queue-first")),
        (11.1, Tap("draft-later")),
        (11.33, Tap("draft-preview")),
        (11.61, Shot("queue-view")),
        (11.88, Tap("picture-next")),
        (12.17, Shot("queue-skip")),
        (12.46, Hit(Key::Escape)),
        (12.69, Resize(930., 610.)),
        (13., Shot("queue-small")),
        (13.28, Tap("draft-remove")),
        (13.56, Tap(r#"("draft-file", 1)"#)),
        (13.86, Tap("draft-earlier")),
        (14.18, Shot("queue-final")),
        (14.48, Tap("send")),
        (14.72, Await(Await::Chat(5))),
        (14.95, Await(Await::Attachments(0))),
        (15.22, Shot("queue-sent")),
        (15.45, GuestChat(4)),
        (15.71, PointAt("channel-Voice-1")),
        (15.97, Tap("sidebar-chat-4")),
        (16.23, Await(Await::Chat(1))),
        (16.5, Tap("voice-chat-minimize")),
        (16.77, Tap("composer")),
        (17.02, PasteScene(0)),
        (17.25, Await(Await::Attachments(1))),
        (17.49, PasteScene(1)),
        (17.7, Await(Await::Attachments(2))),
        (17.97, PasteScene(2)),
        (18.2, Await(Await::Attachments(3))),
        (18.51, PasteScene(3)),
        (18.74, Await(Await::Attachments(4))),
        (19.01, Tap(r#"("draft-file", 1)"#)),
        (19.33, Shot("queue-side")),
        (19.55, Tap("draft-rename")),
        (19.82, Type("Praia de Itapuã")),
        (20.08, Hit(Key::Enter)),
        (20.34, Tap("composer")),
        (
            20.59,
            Type("Hora de escolher uma paisagem para a partida desta noite. Qual vai ser?"),
        ),
        (20.85, Shot("queue-side-name")),
        (21.1, Tap("channel-Text-0")),
        (21.38, Shot("queue-separate")),
        (21.63, Close),
    ]);
    s
}

pub(super) fn gallery() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.55, GuestFile(false)),
        (2.8, Await(Await::Chat(3))),
        (3.1, Tap("chat-file")),
        (3.4, Await(Await::FilePicture)),
        (3.64, Tap("composer")),
        (3.86, PastePicture),
        (4.1, Await(Await::Attachments(1))),
        (4.35, Tap("draft-spoiler")),
        (4.6, Tap("send")),
        (4.88, Await(Await::Chat(4))),
        (5.1, Tap("composer")),
        (5.37, PastePicture),
        (5.66, Await(Await::Attachments(1))),
        (5.9, Tap("send")),
        (6.18, Await(Await::Chat(5))),
        (6.49, Shot("picture-before")),
        (6.73, Tap("preview-image")),
        (7.04, Shot("picture-open")),
        (7.28, Tap("picture-in")),
        (7.57, Tap("picture-expand")),
        (7.92, Shot("picture-large")),
        (8.15, Hit(Key::ArrowLeft)),
        (8.46, Shot("picture-first")),
        (8.71, Tap("picture-next")),
        (8.94, Hit(Key::Equals)),
        (9.22, Tap("picture-fit")),
        (9.49, Hit(Key::F)),
        (9.8, Shot("picture-last")),
        (10.09, Hit(Key::Escape)),
        (10.4, Shot("picture-back")),
        (10.63, Close),
    ]);
    s
}

pub(super) fn keyboard_rows() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.54, Tap("composer")),
        (2.76, Type("rascunho")),
        (3.04, Hit(Key::F6)),
        (3.36, Shot("row-focus")),
        (3.56, Hit(Key::ArrowUp)),
        (3.8, Hit(Key::S)),
        (4.05, Hit(Key::P)),
        (4.32, Shot("row-save")),
        (4.54, Hit(Key::ArrowDown)),
        (4.77, Hit(Key::Q)),
        (5.04, Shot("row-quote")),
        (5.25, Modified(Key::A, Modifiers::CTRL)),
        (5.5, Type("Minha mensagem")),
        (5.75, Hit(Key::Enter)),
        (5.99, Await(Await::Chat(3))),
        (6.22, Hit(Key::F6)),
        (6.47, Hit(Key::E)),
        (6.75, Shot("row-edit")),
        (6.96, Hit(Key::Escape)),
        (7.23, Hit(Key::F6)),
        (7.45, Hit(Key::ArrowUp)),
        (7.7, Hit(Key::R)),
        (7.96, Shot("row-reply")),
        (8.12, Hit(Key::Escape)), // Dismiss the reply-to strip.
        (8.29, Hit(Key::Escape)), // Back to the main timeline.
        (8.44, Hit(Key::F6)),
        (8.68, Hit(Key::Plus)),
        (9., Shot("row-reaction")),
        (9.24, Hit(Key::Escape)),
        (9.46, Modified(Key::F, Modifiers::CTRL)),
        (9.7, Type("jogos")),
        (9.95, Hit(Key::ArrowDown)),
        (10.25, Shot("row-result")),
        (10.5, Hit(Key::Enter)),
        (10.8, Shot("row-jump")),
        (11., Close),
    ]);
    s
}

pub(super) fn emoji() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.6, Resize(930., 610.)),
        (2.89, Modified(Key::E, Modifiers::CTRL)),
        (3.16, Tap("emoji-category-3")),
        (3.5, Shot("emoji-animals")),
        (3.72, Tap("emoji-tones")),
        (4.04, Shot("emoji-shades")),
        (4.27, Tap("emoji-tone-4")),
        (4.5, Tap("emoji-category-2")),
        (4.83, Shot("emoji-gestures")),
        (5.12, Type("wave")),
        (5.41, Hit(Key::Enter)),
        (5.72, Shot("emoji-tone-insert")),
        (5.96, Type(" :octopus")),
        (6.2, Shot("emoji-complete")),
        (6.44, Hit(Key::Tab)),
        (6.76, Shot("emoji-text")),
        (6.99, Hit(Key::Enter)),
        (7.21, Await(Await::Chat(3))),
        (7.5, Shot("emoji-sent")),
        (7.73, Modified(Key::E, Modifiers::CTRL)),
        (8., Shot("emoji-recent")),
        (8.21, Type("octopus")),
        (8.43, Shot("emoji-octopus")),
        (8.72, Hit(Key::Enter)),
        (8.96, Shot("emoji-choice")),
        (9.25, Close),
    ]);
    s
}

pub(super) fn keys() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.55, Tap("composer")),
        (2.78, Type("remover")),
        (2.95, Modified(Key::A, Modifiers::CTRL)),
        (3.19, Modified(Key::E, Modifiers::CTRL)),
        (3.54, Shot("key-emoji")),
        (3.74, Type("rocket")),
        (4.02, Modified(Key::Enter, Modifiers::SHIFT)),
        (4.23, Shot("key-multiple")),
        (4.52, Type("fire")),
        (4.81, Hit(Key::Enter)),
        (5.12, Shot("key-insert")),
        (5.38, Hit(Key::Enter)),
        (5.58, Await(Await::Chat(3))),
        (5.84, Modified(Key::E, Modifiers::CTRL)),
        (6.1, Hit(Key::ArrowRight)),
        (6.34, Hit(Key::ArrowDown)),
        (6.59, Shot("key-navigate")),
        (6.84, Hit(Key::Enter)),
        (7.09, Shot("key-second")),
        (7.31, Modified(Key::A, Modifiers::CTRL)),
        (7.53, Type("/shrug")),
        (7.76, Hit(Key::Enter)),
        (8.02, Shot("key-shrug")),
        (8.32, Type("/quote Olá, mundo")),
        (8.53, Hit(Key::Enter)),
        (8.82, Shot("key-quote")),
        (9.09, Modified(Key::Slash, Modifiers::CTRL)),
        (9.38, Shot("key-help")),
        (9.55, Hit(Key::Escape)),
        (9.78, Modified(Key::G, Modifiers::CTRL)),
        (10.12, Shot("key-gifs")),
        (10.33, Hit(Key::Escape)),
        (10.57, Tap("composer")),
        (10.79, Type("/mentions")),
        (11.08, Hit(Key::Enter)),
        (11.41, Shot("key-mentions")),
        (11.74, Close),
    ]);
    s
}
pub(super) fn stickers() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.58, Resize(930., 610.)),
        (2.98, Tap("chat-stickers")),
        (3.18, Await(Await::Stickers(0, 0, false))),
        (3.43, Shot("stickers-sheet")),
        (3.72, Tap("sticker-pick-2")),
        (4.01, Shot("sticker-staged")),
        (4.27, Hit(Key::Enter)),
        (4.54, Await(Await::Chat(3))),
        (4.78, Shot("sticker-sent")),
        (5.09, Tap("chat-stickers")),
        (5.32, Await(Await::Stickers(0, 0, false))),
        (5.61, PastePicture),
        (5.94, Await(Await::Stickers(0, 0, true))),
        (6.17, Tap("sticker-name")),
        (6.36, Modified(Key::A, Modifiers::CTRL)),
        (6.56, Type("Montanha")),
        (6.81, Shot("sticker-import")),
        (7.02, Tap("sticker-save")),
        (7.42, Await(Await::Stickers(1, 0, false))),
        (7.68, Tap("sticker-star-0")),
        (7.95, Await(Await::Stickers(1, 1, false))),
        (8.21, Shot("sticker-starred")),
        (8.44, Hit(Key::Escape)),
        (8.68, Tap("chat-stickers")),
        (8.94, Await(Await::Stickers(1, 1, false))),
        (9.22, Tap("sticker-search")),
        (9.45, Type("montan")),
        (9.77, Shot("sticker-find")),
        (10.01, Tap("sticker-pick-8")),
        (10.34, Await(Await::Attachments(1))),
        (10.59, Shot("sticker-attached")),
        (10.81, Hit(Key::Enter)),
        (11.14, Await(Await::Chat(4))),
        (11.4, Shot("sticker-custom")),
        (11.64, Tap("chat-stickers")),
        (11.88, Await(Await::Stickers(1, 1, false))),
        (12.14, Tap("sticker-search")),
        (12.35, Type("montan")),
        (12.59, Tap("sticker-remove-0")),
        (12.82, Shot("sticker-removing")),
        (13.04, Tap("sticker-delete")),
        (13.33, Await(Await::Stickers(0, 0, false))),
        (13.55, Shot("sticker-cleared")),
        (13.74, Hit(Key::Escape)),
        (14.02, Modified(Key::F, Modifiers::CTRL)),
        (14.31, Type("tem:figurinha")),
        (14.57, Shot("sticker-results")),
        (14.82, Close),
    ]);
    s
}

pub(super) fn record() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.55, Tap("chat-note")),
        (2.97, Shot("note-recording")),
        (3.16, Hit(Key::Escape)),
        (3.39, Shot("note-cancelled")),
        (3.64, Tap("chat-plus")),
        (3.92, Tap("add-chat-4")),
        (4.52, Shot("note-again")),
        (5.65, Tap("finish-note")),
        (5.97, Await(Await::Attachments(1))),
        (6.2, Shot("note-draft")),
        (6.39, Tap("listen-draft")),
        (6.61, Await(Await::ChatAudio)),
        (6.76, Shot("note-preview")),
        (7.03, Tap("composer")),
        (7.24, Type("Meu recado")),
        (7.45, Hit(Key::Enter)),
        (7.65, Await(Await::Chat(3))),
        (7.76, GuestChat(13)),
        (7.94, PointAt("visible-message")),
        (8.04, Shot("note-sent")),
        (8.11, Modified(Key::F, Modifiers::CTRL)),
        (8.37, Type("tem:áudio")),
        (8.61, Shot("note-search")),
        (8.86, Hit(Key::Escape)),
        (9.04, Whisper),
        (9.26, Await(Await::Whispers)),
        (9.48, Modified(Key::K, Modifiers::CTRL)),
        (9.83, Tap("chat-note")),
        (10.38, Shot("note-private")),
        (10.55, Tap("channels-tab")),
        (10.77, Tap("channel-Text-0")),
        (11., Shot("note-switched")),
        (11.12, Modified(Key::K, Modifiers::CTRL)),
        (11.46, Shot("note-returned")),
        (11.74, Close),
    ]);
    s
}
pub(super) fn video() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.55, Resize(930., 610.)),
        (2.76, GuestChat(9)),
        (3., Await(Await::Chat(3))),
        (3.23, Tap("chat-file")),
        (3.48, Await(Await::FileReady)),
        (3.71, Shot("movie-ready")),
        (3.98, Tap("chat-file")),
        (4.31, Await(Await::Movie)),
        (4.9, Shot("movie-playback")),
        (5.13, Tap("movie-play")),
        (5.41, Tap("movie-seek")),
        (5.73, Shot("movie-paused")),
        (5.97, Tap("movie-mute")),
        (6.18, Tap("movie-expand")),
        (6.52, Hit(Key::Space)),
        (6.97, Shot("movie-expanded")),
        (7.19, Hit(Key::Home)),
        (7.64, Shot("movie-rewound")),
        (7.82, Hit(Key::Escape)),
        (8.12, Shot("movie-finished")),
        (8.38, Tap("chat-file")),
        (8.48, Hit(Key::Escape)),
        (8.85, Shot("movie-cancel")),
        (9.1, Close),
    ]);
    s
}
pub(super) fn listen() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.55, GuestChat(8)),
        (2.86, Await(Await::Chat(3))),
        (3.05, Tap("chat-file")),
        (3.35, Await(Await::FileReady)),
        (3.63, Shot("audio-received")),
        (3.88, Tap("listen-file")),
        (4.23, Await(Await::ChatAudio)),
        (4.66, Shot("audio-playing")),
        (4.87, Tap("listen-file")),
        (5.07, Tap("chat-seek")),
        (5.35, Shot("audio-paused")),
        (5.59, Tap("listen-file")),
        (5.87, Shot("audio-resumed")),
        (6.11, Whisper),
        (6.36, Await(Await::Whispers)),
        (6.61, Modified(Key::K, Modifiers::CTRL)),
        (7.01, Shot("audio-stopped")),
        (7.32, Close),
    ]);
    s
}

pub(super) fn markup() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.55,Tap("composer")),
        (2.81,Type("Olá 🌎")),
        (3.03,Modified(Key::A,Modifiers::CTRL)),
        (3.26,Modified(Key::B,Modifiers::CTRL)),
        (3.52,Shot("format-bold")),
        (3.78,Modified(Key::B,Modifiers::CTRL)),
        (4.,Shot("format-plain")),
        (4.23,Tap("chat-format")),
        (4.44,Tap("format-2")),
        (4.65,Tap("toggle-chat-preview")),
        (4.87,Shot("format-preview")),
        (5.08,Hit(Key::Enter)),
        (5.3,Await(Await::Chat(3))),
        (5.47,Tap("hide-format")),
        (5.73,Type("Dois exemplos\n```rs\nlet mapa = \"Floresta\"; // mapa de hoje\n```\nE mais um…\n```py\nprint('Olá 🌍')\n```")),
        (6.01,Hit(Key::Enter)),
        (6.26,Await(Await::Chat(4))),
        (6.48,Shot("format-code")),
        (6.68,Tap("copy-block")),
        (6.96,Tap("composer")),
        (7.16,Type("🎮 🔥 😄")),
        (7.44,Hit(Key::Enter)),
        (7.68,Await(Await::Chat(5))),
        (7.92,Shot("format-emoji")),
        (8.21,Resize(930.,610.)),
        (8.65,Shot("format-small")),
        (8.95,Close),
    ]);
    s
}

pub(super) fn broadcast() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.58, Resize(930., 610.)),
        (2.82, Tap("composer")),
        (3.06, Type("@ever")),
        (3.32, Shot("broadcast-pick")),
        (3.54, Hit(Key::Tab)),
        (3.76, Type("A partida começa já!")),
        (4.02, Hit(Key::Enter)),
        (4.27, Shot("broadcast-verify")),
        (4.51, Tap("broadcast-back")),
        (4.78, Shot("broadcast-cancel")),
        (5.02, Hit(Key::Enter)),
        (5.31, Tap("broadcast-send")),
        (5.61, Await(Await::Chat(3))),
        (5.83, Shot("broadcast-sent")),
        (6.03, Tap("composer")),
        (6.29, Type("@silent @here aviso breve")),
        (6.54, Hit(Key::Enter)),
        (6.75, Tap("broadcast-send")),
        (7.01, Await(Await::Chat(4))),
        (7.27, Shot("broadcast-quiet")),
        (7.55, Whisper),
        (7.8, Await(Await::Whispers)),
        (8.03, Modified(Key::K, Modifiers::CTRL)),
        (8.27, Tap("composer")),
        (8.55, Type("@everyone só no privado")),
        (8.76, Hit(Key::Enter)),
        (9.02, Await(Await::Chat(2))),
        (9.36, Shot("broadcast-dm")),
        (9.65, Close),
    ]);
    s
}

pub(super) fn forwarding() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.55, Resize(930., 610.)),
        (2.76, GuestFile(true)),
        (3.11, Modified(Key::K, Modifiers::CTRL)),
        (3.41, Await(Await::Chat(1))),
        (3.64, Tap("chat-file")),
        (3.95, Await(Await::FilePicture)),
        (4.25, Secondary("visible-message")),
        (4.53, Tap("message-action-5")),
        (4.76, Tap("forward-room-2")),
        (4.99, Tap("forward-add")),
        (5.23, Tap("forward-room-3")),
        (5.5, Tap("forward-add")),
        (5.76, Tap("forward-room-4")),
        (6.03, Tap("forward-add")),
        (6.24, Tap("forward-direct")),
        (6.54, Shot("forward-four")),
        (6.84, Tap("forward-remove-3")),
        (7.07, Tap("forward-remove-1")),
        (7.32, Tap("forward-note")),
        (7.55, Type("Olha que legal!")),
        (7.81, Shot("forward-review")),
        (8.07, Tap("forward-send")),
        (8.44, Shot("forward-sent")),
        (8.68, Tap("dm-close")),
        (8.95, Shot("forward-first")),
        (9.23, Modified(Key::K, Modifiers::CTRL | Modifiers::SHIFT)),
        (9.48, Type("#lounge")),
        (9.72, Hit(Key::Enter)),
        (9.99, Await(Await::Chat(1))),
        (10.21, Shot("forward-second")),
        (10.54, Modified(Key::K, Modifiers::CTRL | Modifiers::SHIFT)),
        (10.81, Type("#Gameplay")),
        (11.06, Hit(Key::Enter)),
        (11.34, Shot("forward-removed")),
        (11.63, Close),
    ]);
    s
}

pub(super) fn details() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.57, Resize(1240., 835.)),
        (2.8, GuestFile(false)),
        (3.1, Await(Await::Chat(3))),
        (3.27, Tap("chat-file")),
        (3.47, Await(Await::FilePicture)),
        (3.7, Tap("composer")),
        (
            3.95,
            Type("Veja [o mapa](https://example.org/Mapa_(Norte)) ||https://example.org/privado||"),
        ),
        (4.21, Hit(Key::Enter)),
        (4.45, Await(Await::Chat(4))),
        (4.68, Tap("chat-details")),
        (4.98, Shot("details-people")),
        (5.15, Tap("details-tab-1")),
        (5.4, Shot("details-files")),
        (5.65, Tap("detail-open-0")),
        (5.94, Shot("details-picture")),
        (6.16, Hit(Key::Escape)),
        (6.45, Tap("details-tab-2")),
        (6.71, Shot("details-links")),
        (6.94, Tap("detail-open-0")),
        (7.18, Shot("details-confirm")),
        (7.42, Hit(Key::Escape)),
        (7.66, Tap("details-query")),
        (7.88, Type("privado")),
        (8.14, Shot("details-miss")),
        (8.37, Tap("details-tab-0")),
        (8.64, Tap("details-dm")),
        (8.96, Shot("details-private")),
        (9.28, Tap("conversation-title")),
        (9.55, Shot("details-two")),
        (9.88, Resize(930., 610.)),
        (10.25, Shot("details-narrow")),
        (10.52, Hit(Key::Escape)),
        (10.81, Shot("details-closed")),
        (11.12, Modified(Key::F, Modifiers::CTRL | Modifiers::SHIFT)),
        (11.35, Type("privado")),
        (11.74, Shot("details-protected")),
        (11.90, Modified(Key::A, Modifiers::CTRL)),
        (12.14, Type("has:link mapa")),
        (12.44, Shot("details-public")),
        (12.68, Close),
    ]);
    s
}

pub(super) fn web() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.61, Tap("composer")),
        (2.84, Type("O mapa da ilha")),
        (3.03, Modified(Key::A, Modifiers::CTRL)),
        (3.22, PasteWeb),
        (3.48, Shot("web-title")),
        (3.71, Hit(Key::Enter)),
        (3.9, Await(Await::Chat(3))),
        (4.19, Shot("web-ready")),
        (4.42, Tap("web-destination")),
        (4.68, Shot("web-review")),
        (4.95, Hit(Key::Escape)),
        (5.17, Tap("composer")),
        (5.34, PasteWeb),
        (5.62, Shot("web-plain")),
        (5.9, Close),
    ]);
    s
}

pub(super) fn spoilers() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.54, Resize(1130., 805.)),
        (2.81, Tap("composer")),
        (3.02, PastePicture),
        (3.23, Await(Await::Attachments(1))),
        (3.4, Tap("draft-spoiler")),
        (3.6, Tap("composer")),
        (3.8, Type("Partida ||Azul|| e **código ||107||**")),
        (4.05, Hit(Key::Enter)),
        (4.26, Await(Await::Chat(3))),
        (4.52, Shot("spoilers-closed")),
        (4.82, Tap("text-spoiler-1")),
        (5.17, Shot("spoilers-last")),
    ]);
    // Only copy on a disposable desktop explicitly configured for a
    // system-clipboard integration test.
    let check_clipboard = std::env::var("MANGA_TEST_CLIPBOARD").as_deref() == Ok("disposable");
    if check_clipboard {
        s.extend([
            (5.46, Hit(Key::F8)),
            (5.73, Modified(Key::C, Modifiers::COMMAND)),
            (6.04, Shot("spoilers-copied")),
            (6.37, Hit(Key::Escape)),
        ]);
    }
    let from = s.len();
    s.extend([
        (5.54, Tap("text-spoiler-0")),
        (5.84, Shot("spoilers-both")),
        (6.17, Tap("chat-file")),
        (6.53, Shot("spoilers-file")),
        (6.9, Tap("composer")),
        (7.14, Hit(Key::ArrowUp)),
        (7.44, Hit(Key::End)),
        (7.63, Type(" agora")),
        (7.84, Hit(Key::Enter)),
        (8.21, Shot("spoilers-edited")),
        (8.52, Close),
    ]);
    if check_clipboard {
        for (time, _) in &mut s[from..] {
            *time += 1.65;
        }
    }
    s
}

pub(super) fn travel() -> Vec<(f32, Step)> {
    let mut s = setup();
    let back = if cfg!(target_os = "macos") {
        Modified(Key::OpenBracket, Modifiers::COMMAND)
    } else {
        Modified(Key::ArrowLeft, Modifiers::ALT)
    };
    s.extend([
        (2.54, Resize(1240., 808.)),
        (2.81, Tap("composer")),
        (3., Type("Canal")),
        (3.2, Secondary("visible-message")),
        (3.44, Tap("message-action-4")),
        (3.72, Type("Assunto")),
        (3.93, Shot("travel-topic")),
        (4.11, Whisper),
        (4.24, Await(Await::Whispers)),
        (4.38, Modified(Key::K, Modifiers::CTRL)),
        (4.6, Tap("composer")),
        (4.81, Type("Particular")),
        (5., Shot("travel-private")),
        (5.23, Modified(Key::K, Modifiers::CTRL | Modifiers::SHIFT)),
        (5.46, Type("#lounge")),
        (5.65, Hit(Key::Enter)),
        (5.96, Shot("travel-other")),
        (6.16, Tap("chat-back")),
        (6.45, Shot("travel-back")),
        (6.67, back),
        (6.95, Shot("travel-original")),
        (7.16, Hit(Key::BrowserBack)),
        (7.42, Shot("travel-parent")),
        (7.6, Tap("chat-forward")),
        (7.89, Shot("travel-forward")),
        (8.08, Hit(Key::BrowserForward)),
        (8.34, Shot("travel-direct")),
        (8.56, Tap("chat-tools")),
        (8.79, Tap("chat-option-14")),
        (9.02, Hit(Key::BrowserBack)),
        (9.35, Shot("travel-hidden")),
        (9.57, Hit(Key::BrowserForward)),
        (9.83, Shot("travel-safe")),
        (10., Tap("bar-find")),
        (10.34, Shot("travel-find")),
        (10.62, Close),
    ]);
    s
}

pub(super) fn permalinks() -> Vec<(f32, Step)> {
    let mut s = setup();
    let mods = Modifiers::CTRL | Modifiers::SHIFT;
    s.extend([
        (2.51, GuestChat(11)),
        (2.78, Modified(Key::K, mods)),
        (3.06, Type("#lounge")),
        (3.31, Hit(Key::Enter)),
        (3.63, Await(Await::Chat(1))),
        (3.94, Shot("link-preview")),
        (4.18, Tap("message-link")),
        (4.5, Shot("link-direct")),
        (4.78, Modified(Key::K, mods)),
        (5.06, Type("#lounge")),
        (5.33, Hit(Key::Enter)),
        (5.63, Await(Await::Chat(1))),
        (5.73, RememberLink),
        (5.86, Modified(Key::K, mods)),
        (6.16, PasteMessageLink),
        (6.44, Shot("link-paste")),
        (6.72, Hit(Key::Enter)),
        (7.02, Shot("link-pasted")),
        (7.26, GuestChat(12)),
        (7.56, Await(Await::Chat(3))),
        (7.82, Tap("message-link")),
        (8.18, Shot("link-elsewhere")),
        (8.51, Close),
    ]);
    s
}

pub(super) fn hidden() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.51, Resize(930., 610.)),
        (2.77, Whisper),
        (3., Await(Await::Whispers)),
        (3.26, Modified(Key::K, Modifiers::CTRL)),
        (3.5, Tap("chat-tools")),
        (3.76, Shot("hide-options")),
        (4., Tap("chat-option-14")),
        (4.32, Shot("hide-empty")),
        (4.55, Tap("hidden-chats")),
        (4.82, Shot("hide-list")),
        (5.05, Tap("hidden-member")),
        (5.31, Shot("hide-open")),
        (5.53, Tap("chat-tools")),
        (5.77, Tap("chat-option-14")),
        (6., Modified(Key::Escape, Modifiers::SHIFT)),
        (6.27, Whisper),
        (6.58, Await(Await::Whispers)),
        (6.83, Shot("hide-return")),
        (7.06, Modified(Key::K, Modifiers::CTRL)),
        (7.37, Tap("favorite-chat")),
        (7.62, Tap("chat-tools")),
        (7.86, Tap("chat-option-14")),
        (8.17, Shot("hide-rest")),
        (8.47, Close),
    ]);
    s
}

pub(super) fn restored_hidden() -> Vec<(f32, Step)> {
    vec![
        (0.6, Tap("server-1")),
        (1.1, Await(Await::Ready)),
        (1.36, Await(Await::HistoryReady)),
        (1.6, Modified(Key::K, Modifiers::CTRL)),
        (1.9, Shot("hide-restart")),
        (2.14, Tap("hidden-chats")),
        (2.41, Tap("hidden-member")),
        (2.7, Shot("hide-offline")),
        (3., Close),
    ]
}

pub(super) fn unread() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.55, Whisper),
        (2.78, Await(Await::Whispers)),
        (3.01, Modified(Key::K, Modifiers::CTRL)),
        (3.32, GuestChat(0)),
        (3.59, GuestChat(5)),
        (3.87, GuestChat(7)),
        (4.25, Shot("pending-gathered")),
        (4.47, Modified(Key::I, Modifiers::CTRL | Modifiers::SHIFT)),
        (4.89, Shot("pending-all")),
        (5.04, Tap("find-private")),
        (5.27, Shot("pending-public")),
        (5.49, Hit(Key::Enter)),
        (5.84, Shot("pending-one")),
        (6.04, Tap("chat-unread")),
        (6.38, Shot("pending-rest")),
        (6.64, Hit(Key::Enter)),
        (6.98, Shot("pending-two")),
        (7.15, Hit(Key::Escape)),
        (7.46, Shot("pending-main")),
        (7.66, GuestChat(5)),
        (7.93, Await(Await::Chat(6))),
        (8.13, Tap("composer")),
        (8.37, Type("Mensagem fora do tópico")),
        (8.59, Hit(Key::Enter)),
        (8.89, Await(Await::Chat(7))),
        (9.14, Shot("pending-after-post")),
        (9.4, Modified(Key::Escape, Modifiers::SHIFT)),
        (9.67, Shot("pending-end")),
        (10., Close),
    ]);
    s
}

pub(super) fn long_history() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.62, Whisper),
        (2.9, Await(Await::Whispers)),
        (3.1, Modified(Key::K, Modifiers::CTRL)),
        (3.33, Await(Await::HistoryReady)),
        (3.58, LongChat),
        (3.93, Shot("long-end")),
        (4.22, Modified(Key::F, Modifiers::CTRL)),
        (4.5, Type("0014")),
        (4.88, Shot("long-search")),
        (5.1, Hit(Key::Enter)),
        (5.6, Shot("long-jump")),
        (5.86, Resize(930., 610.)),
        (6.30, Shot("long-small")),
        (6.55, Tap("last-message")),
        (7., Shot("long-back")),
        (7.23, Tap("composer")),
        (7.41, Hit(Key::PageUp)),
        (7.7, Shot("long-page-up")),
        (7.91, Hit(Key::PageDown)),
        (8.24, Shot("long-page-down")),
        (8.45, Modified(Key::Home, Modifiers::CTRL)),
        (8.94, Shot("long-home")),
        (9.16, Modified(Key::End, Modifiers::CTRL)),
        (9.59, Shot("long-key-end")),
        (9.84, Close),
    ]);
    s
}
pub(super) fn filters() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.5, Resize(930., 610.)),
        (2.74, GuestChat(4)),
        (2.95, Modified(Key::F, Modifiers::CTRL)),
        (3.16, Tap("chat-filters")),
        (3.41, Tap("(\"filter-polarity\", 1)")),
        (3.64, Tap("(\"content\", 14)")),
        (3.9, Shot("filter-content")),
        (4.15, Tap("apply-filters")),
        (4.43, Shot("filter-negative")),
        (4.6, Tap("chat-filters")),
        (4.8, Tap("reset-filters")),
        (5.04, Tap("(\"filter-tab\", 1)")),
        (5.27, Tap("(\"people-filter\", 0, 1)")),
        (5.54, Shot("filter-people")),
        (5.79, Tap("(\"filter-tab\", 2)")),
        (6.06, Tap("filter-month-0")),
        (6.31, Tap("filter-date-1")),
        (6.53, Tap("(\"calendar\", 1)")),
        (6.77, Shot("filter-calendar")),
        (7., Tap("filter-date-0")),
        (7.25, Tap("filter-today")),
        (7.51, Shot("filter-date")),
        (7.77, Tap("apply-filters")),
        (8.05, Shot("filter-hits")),
        (8.28, Tap("find-server")),
        (8.58, Tap("find-filters")),
        (8.84, Tap("reset-filters")),
        (9.07, Tap("(\"filter-tab\", 3)")),
        (9.29, Tap("filter-name")),
        (9.5, Type("lou")),
        (9.77, Tap("(\"room-filter\", 2)")),
        (10.04, Shot("filter-rooms")),
        (10.27, Tap("apply-filters")),
        (10.52, Shot("filter-lounge")),
        (10.8, Hit(Key::Enter)),
        (11.18, Shot("filter-arrival")),
        (11.38, Close),
    ]);
    s
}
pub(super) fn find() -> Vec<(f32, Step)> {
    let mut s = setup();
    let mods = Modifiers::CTRL | Modifiers::SHIFT;
    s.extend([
        (2.5, Resize(930., 610.)),
        (2.75, GuestChat(4)),
        (3., Whisper),
        (3.24, Await(Await::Whispers)),
        (3.5, Modified(Key::F, mods)),
        (3.75, Shot("find-all")),
        (3.95, Type("em:#lounge tranquila")),
        (4.2, Shot("find-voice")),
        (4.4, Hit(Key::Enter)),
        (4.8, Shot("find-browse")),
        (5., Tap("voice-chat-minimize")),
        (5.2, Shot("find-minimized")),
        (5.4, Tap("voice-chat-expand")),
        (5.6, Modified(Key::K, mods)),
        (5.81, Type("#general")),
        (6.03, Shot("find-quick")),
        (6.23, Hit(Key::Enter)),
        (6.5, Shot("find-switched")),
        (6.75, Modified(Key::F, Modifiers::CTRL)),
        (6.98, Type("pronto para jogar")),
        (7.2, Tap("find-server")),
        (7.5, Shot("find-default")),
        (7.7, Tap("find-private")),
        (7.93, Shot("find-opt-in")),
        (8.1, Hit(Key::ArrowDown)),
        (8.36, Hit(Key::Enter)),
        (8.58, Shot("find-dm")),
        (8.8, Modified(Key::F, mods)),
        (9.08, Shot("find-reopened")),
        (9.31, Tap("find-filter-3")),
        (9.54, Shot("find-mentions")),
        (9.78, Hit(Key::Enter)),
        (10., Shot("find-jump")),
        (
            10.2,
            Modified(Key::ArrowDown, Modifiers::ALT | Modifiers::SHIFT),
        ),
        (10.47, Shot("next-unread")),
        (10.7, Secondary("visible-message")),
        (10.93, Shot("private-options")),
        (11.1, Tap("message-action-5")),
        (11.32, Tap("forward-room-2")),
        (11.55, Shot("forward-warning")),
        (11.7, Tap("forward-note")),
        (11.87, Type("Em equipe!")),
        (12.09, Tap("forward-send")),
        (12.35, Hit(Key::Escape)),
        (12.58, Shot("forward-public")),
        (12.8, Secondary("visible-message")),
        (13.01, Tap("message-action-8")),
        (13.2, Tap("remind-0")),
        (13.4, Shot("reminder-set")),
        (13.56, Secondary("visible-message")),
        (13.77, Tap("message-action-9")),
        (14.03, Shot("manual-unread")),
        (14.25, Modified(Key::Escape, Modifiers::SHIFT)),
        (14.5, Shot("read-all")),
        (14.75, Modified(Key::ArrowUp, Modifiers::ALT)),
        (14.98, Shot("cycle-voice")),
        (15.15, Tap("channel-Text-0")),
        (15.38, PointAt("channel-Voice-1")),
        (15.63, Tap("sidebar-chat-4")),
        (15.96, Shot("sidebar-voice-chat")),
        (16.24, Secondary("visible-message")),
        (16.46, Tap("add-reaction")),
        (16.7, Shot("react-emoji")),
        (16.9, Tap("emoji-search")),
        (17.1, Type("rocket")),
        (17.32, Hit(Key::Enter)),
        (17.65, Secondary("visible-message")),
        (17.88, Tap("message-action-13")),
        (18.14, Shot("shared-pin")),
        (18.3, Tap("chat-pinned")),
        (18.52, Shot("shared-pins")),
        (18.74, Hit(Key::Escape)),
        (18.97, Modified(Key::K, Modifiers::CTRL)),
        (19.21, Secondary("visible-message")),
        (19.42, Tap("add-reaction")),
        (19.65, Tap("emoji-search")),
        (19.88, Type("gamepad")),
        (20.09, Hit(Key::Enter)),
        (20.36, Shot("extra-direct")),
        (20.57, Tap("composer")),
        (20.76, PastePicture),
        (20.93, Await(Await::Attachments(1))),
        (21.14, PastePicture),
        (21.31, Await(Await::Attachments(2))),
        (21.53, Tap("draft-spoiler")),
        (21.72, Shot("draft-multiple")),
        (21.95, Tap("composer")),
        (22.1, Type("Dois anexos")),
        (22.32, Hit(Key::Enter)),
        (22.54, Await(Await::Chat(3))),
        (22.75, Await(Await::Attachments(0))),
        (22.9, Shot("direct-multiple")),
        (23.1, Close),
    ]);
    s
}

pub(super) fn messages() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.6, Shot("chat-new")),
        (2.85, Secondary("visible-message")),
        (3.12, Tap("message-action-1")),
        (3.34, Type("Combinado! Vou abrir uma sala.")),
        (3.56, Shot("chat-reply")),
        (3.74, Hit(Key::Enter)),
        (3.91, Await(Await::Chat(3))),
        (4.1, Secondary("visible-message")),
        (4.3, Tap("message-action-6")),
        (4.52, Tap("chat-saved")),
        (4.77, Shot("chat-saved")),
        (4.9, Hit(Key::Escape)),
        (5.08, Secondary("visible-message")),
        (5.31, Tap("message-action-7")),
        (5.48, Tap("chat-pinned")),
        (5.74, Shot("chat-pinned")),
        (5.9, Tap("close-filter")),
        (6.07, Tap("open-topic")),
        (6.27, Hit(Key::ArrowUp)),
        (6.47, Shot("chat-inline-edit")),
        (6.6, Type(" 🚀")),
        (6.82, Hit(Key::Enter)),
        (7., Modified(Key::F, Modifiers::CTRL)),
        (7.24, Type("de:eu tem:resposta")),
        (7.45, Shot("chat-search")),
        (7.64, Hit(Key::Enter)),
        (7.85, Shot("chat-jump")),
        (7.96, Tap("close-filter")),
        (8.09, Tap("composer")),
        (8.22, Type("@Ni")),
        (8.5, Shot("chat-completion")),
        (8.69, Hit(Key::Tab)),
        (8.86, Type("vamos?")),
        (9.02, Hit(Key::Enter)),
        (9.22, Await(Await::Chat(4))),
        (9.49, Secondary("visible-message")),
        (9.7, Tap("message-action-4")),
        (9.92, Type("Tem espaço para mais um.")),
        (10.11, Hit(Key::Enter)),
        (10.31, Await(Await::Chat(5))),
        (10.55, Shot("chat-topic")),
        (10.72, Hit(Key::Escape)),
        (10.94, Tap("chat-poll")),
        (11.13, Tap("poll-title")),
        (11.31, Type("Qual mapa vamos jogar?")),
        (11.47, Tap("choice-0")),
        (11.61, Type("Cidade à noite")),
        (11.83, Tap("choice-1")),
        (12., Type("Floresta")),
        (12.2, Shot("chat-poll-form")),
        (12.44, Tap("post-poll")),
        (12.62, Await(Await::Chat(6))),
        (12.84, Tap("vote-0")),
        (13.09, Tap("vote-1")),
        (13.47, Shot("chat-voted")),
        (13.72, GuestFile(false)),
        (13.9, Await(Await::Chat(7))),
        (14.12, Shot("chat-remote-file")),
        (14.32, Tap("chat-file")),
        (14.5, Await(Await::FilePicture)),
        (14.75, Shot("chat-image")),
        (14.98, Tap("preview-image")),
        (15.22, Shot("chat-zoom")),
        (15.45, Hit(Key::Escape)),
        (15.67, Whisper),
        (15.86, Await(Await::Whispers)),
        (16.07, Tap("members-tab")),
        (16.31, Tap("away-guest")),
        (16.54, Tap("composer")),
        (16.75, PastePicture),
        (16.95, Await(Await::Attachments(1))),
        (17.17, Tap("draft-spoiler")),
        (17.39, Type("Uma surpresa")),
        (17.66, Shot("chat-draft-file")),
        (17.82, Tap("send")),
        (18., Await(Await::Chat(2))),
        (18.26, Shot("chat-dm-spoiler")),
        (18.5, Tap("chat-file")),
        (18.77, Shot("chat-dm-image")),
        (18.96, Secondary("visible-message")),
        (19.17, Tap("message-action-6")),
        (19.49, Tap("chat-tools")),
        (19.72, Tap("chat-option-6")),
        (19.94, Tap("mute-15")),
        (20.06, Tap("composer")),
        (20.18, Type("Rascunho local")),
        (20.44, DropGuests),
        (20.69, Await(Await::Alone)),
        (20.9, Shot("chat-kept")),
        (21.23, Close),
    ]);
    s
}

pub(super) fn restored() -> Vec<(f32, Step)> {
    vec![
        (0.6, Tap("server-1")),
        (1.1, Await(Await::Ready)),
        (1.34, Await(Await::HistoryReady)),
        (1.48, Shot("restored-unread")),
        (1.58, Tap("members-tab")),
        (1.8, Tap("saved-member")),
        (2.02, Shot("restored-private")),
        (2.17, Modified(Key::F, Modifiers::CTRL)),
        (2.4, Type("surpresa")),
        (2.64, Shot("restored-search")),
        (2.83, Hit(Key::Escape)),
        (3.15, Tap("chat-tools")),
        (3.41, Tap("chat-option-8")),
        (3.61, Shot("restored-confirm")),
        (3.85, Tap("back")),
        (4.03, Shot("restored-cancelled")),
        (4.1, Tap("composer")),
        (4.25, Type("Rascunho para apagar")),
        (4.45, Tap("chat-tools")),
        (4.67, Tap("chat-option-8")),
        (4.89, Tap("confirm")),
        (5.12, Shot("restored-cleared")),
        (5.27, Tap("composer")),
        (5.52, Modified(Key::Z, Modifiers::COMMAND)),
        (5.8, Shot("restored-no-undo")),
        (6.05, Close),
    ]
}

pub(super) fn erased() -> Vec<(f32, Step)> {
    vec![
        (0.6, Tap("server-1")),
        (1.13, Await(Await::Ready)),
        (1.41, Await(Await::HistoryReady)),
        (1.77, Modified(Key::K, Modifiers::CTRL)),
        (2.07, Shot("remaining-private")),
        (2.35, Tap("member-search")),
        (2.53, Type("Nina")),
        (2.84, Shot("erased-absent")),
        (3.11, Tap("privacy-hub")),
        (3.5, Tap("privacy-local")),
        (3.7, PointAt("privacy-body")),
        (3.89, Scroll(-27.)),
        (4.5, Shot("private-clear-option")),
        (4.73, Tap("privacy-erase")),
        (4.98, Shot("private-confirm-all")),
        (5.2, Tap("privacy-back")),
        (5.48, Shot("private-cancel-all")),
        (5.66, PointAt("privacy-body")),
        (5.83, Scroll(-27.)),
        (6.5, Tap("privacy-erase")),
        (6.72, Tap("privacy-erase-confirm")),
        (7., Shot("private-cleared-all")),
        (7.23, Tap("prefs-close")),
        (7.48, Shot("private-closed")),
        (7.72, Close),
    ]
}

pub(super) fn reminders() -> Vec<(f32, Step)> {
    let mut s = setup();
    let mods = Modifiers::CTRL | Modifiers::SHIFT;
    s.extend([
        (2.6, Secondary("visible-message")),
        (2.87, Tap("message-action-8")),
        (3.13, Tap("remind-0")),
        (3.39, Shot("later-set")),
        (3.51, Tap("reminder-marker")),
        (3.72, Shot("later-edit")),
        (3.88, Tap("remind-1")),
        (4.05, ExpireReminder),
        (4.1, Await(Await::Due(1))),
        (4.16, Modified(Key::Escape, Modifiers::SHIFT)),
        (4.44, Shot("later-due")),
        (4.70, Modified(Key::R, mods)),
        (5.15, Shot("later-list")),
        (5.42, Tap("reminder-later-0")),
        (5.7, Shot("later-snoozed")),
        (5.96, Hit(Key::Escape)),
        (6.25, Whisper),
        (6.5, Await(Await::Whispers)),
        (6.75, Modified(Key::K, Modifiers::CTRL)),
        (7., Secondary("visible-message")),
        (7.27, Tap("message-action-8")),
        (7.55, Tap("remind-0")),
        (7.83, ExpireReminder),
        (8.09, Await(Await::Due(1))),
        (8.3, Modified(Key::Escape, Modifiers::SHIFT)),
        (8.55, Hit(Key::Escape)),
        (8.83, Tap("chat-unread")),
        (9.13, Shot("later-public")),
        (9.37, Tap("find-private")),
        (9.65, Shot("later-all")),
        (9.91, Hit(Key::Enter)),
        (10.3, Shot("later-private")),
        (10.56, Close),
    ]);
    s
}

pub(super) fn reopened_reminders() -> Vec<(f32, Step)> {
    vec![
        (0.6, Tap("server-1")),
        (1.12, Await(Await::Ready)),
        (1.38, Await(Await::HistoryReady)),
        (1.6, Tap("channel-Text-0")),
        (1.86, Await(Await::Due(1))),
        (2.1, Modified(Key::R, Modifiers::CTRL | Modifiers::SHIFT)),
        (2.45, Tap("find-private")),
        (2.69, Shot("later-restart")),
        (2.95, Tap("reminder-done-0")),
        (3.21, Shot("later-cleared")),
        (3.49, Tap("reminder-done-0")),
        (3.78, Shot("later-empty")),
        (4.01, Hit(Key::Escape)),
        (4.34, Shot("later-kept")),
        (4.63, MissingReminder),
        (4.86, Await(Await::Due(1))),
        (5.09, Modified(Key::R, Modifiers::CTRL | Modifiers::SHIFT)),
        (5.45, Shot("later-unavailable")),
        (5.71, Tap("reminder-done-0")),
        (6., Shot("later-dismissed")),
        (6.27, Close),
    ]
}

pub(super) fn suggestions() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.6, Tap("composer")),
        (2.85, Type("@")),
        (3.15, Shot("menu-people")),
        (3.42, Type("Ni")),
        (3.73, Tap(r#"("suggest", 0)"#)),
        (3.97, Shot("menu-mention")),
        (4.21, Modified(Key::A, Modifiers::CTRL)),
        (4.47, Type("/")),
        (4.73, Shot("menu-all")),
        (4.97, Hit(Key::PageDown)),
        (5.28, Shot("menu-down")),
        (5.49, Hit(Key::PageUp)),
        (5.75, Hit(Key::ArrowUp)),
        (6.01, Shot("menu-last")),
        (6.22, Hit(Key::Tab)),
        (6.53, Shot("menu-reminders")),
        (6.77, Hit(Key::Escape)),
        (7.07, Tap("composer")),
        (7.35, Type("/details")),
        (7.61, Hit(Key::Enter)),
        (7.87, Shot("menu-details")),
        (8.11, Modified(Key::L, Modifiers::CTRL | Modifiers::SHIFT)),
        (8.37, Whisper),
        (8.59, Await(Await::Whispers)),
        (8.87, Modified(Key::K, Modifiers::CTRL)),
        (9.04, Await(Await::HistoryReady)),
        (9.31, LongChat),
        (9.67, Resize(930., 610.)),
        (10., Tap("composer")),
        (10.22, Type("@")),
        (10.51, Shot("menu-private")),
        (10.78, Modified(Key::A, Modifiers::CTRL)),
        (11., Type(":")),
        (11.26, Shot("menu-emoji")),
        (11.46, Hit(Key::PageDown)),
        (11.7, Hit(Key::PageDown)),
        (12.01, Shot("menu-page")),
        (12.22, PointAt(r#"("suggest", 12)"#)),
        (12.5, Scroll(3.)),
        (13.18, Shot("menu-wheel")),
        (13.43, Hit(Key::Tab)),
        (13.77, Shot("menu-pick")),
        (14., Close),
    ]);
    s
}

pub(super) fn panes() -> Vec<(f32, Step)> {
    let mut s = setup();
    s.extend([
        (2.57, Resize(1240., 835.)),
        (2.91, Tap("composer")),
        (3.1, Type("Vamos jogar!")),
        (3.3, PointAt("visible-message")),
        (3.55, Shot("pane-highlight")),
        (3.78, Secondary("visible-message")),
        (4.03, Tap("message-action-1")),
        (4.26, Type("Pode contar comigo.")),
        (4.44, Shot("pane-reply")),
        (4.67, Hit(Key::Enter)),
        (4.87, Await(Await::Chat(3))),
        (5.09, Secondary("visible-message")),
        (5.31, Tap("message-action-1")),
        (5.55, Type("Levo os controles!")),
        (5.77, Hit(Key::Enter)),
        (5.98, Await(Await::Chat(4))),
        (6.19, Shot("pane-nested")),
        (6.62, Type("Chego cedo")),
        (6.87, Shot("pane-discussion")),
        (7.12, Tap("activate-composer")),
        (7.42, Shot("pane-main")),
        (7.66, Tap("activate-composer")),
        (7.96, Shot("pane-resumed")),
        (8.16, Tap("emoji")),
        (8.51, Shot("pane-emoji")),
        (8.71, Hit(Key::Escape)),
        (9.00, Tap("chat-plus")),
        (9.34, Shot("pane-menu")),
        (9.56, Hit(Key::Escape)),
        (9.77, Tap("close-filter")),
        (10.06, Shot("pane-closed")),
        (10.33, Tap("open-topic")),
        (10.62, Shot("pane-reopened")),
        (10.79, Tap("close-filter")),
        (11.01, GuestChat(14)),
        (11.25, PointAt("channel-Voice-0")),
        (11.49, Tap("sidebar-chat-3")),
        (11.76, Await(Await::Chat(1))),
        (12.00, Tap("voice-chat-minimize")),
        (12.37, Tap("emoji")),
        (12.76, Shot("pane-call-emoji")),
        (13.02, Tap("chat-plus")),
        (13.42, Shot("pane-call-add")),
        (13.65, Tap("composer")),
        (13.97, Shot("pane-dismissed")),
        (14.22, Secondary("visible-message")),
        (14.45, Tap("message-action-1")),
        (14.74, Shot("pane-call-reply")),
        (14.92, Close),
    ]);
    s
}
