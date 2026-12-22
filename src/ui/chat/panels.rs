use super::{model::*, *};
use crate::ui::dialogs::{Confirm, menu_row};

pub(in crate::ui) enum Panel {
    Options,
    #[cfg(debug_assertions)]
    Demo,
    Mute,
    Broadcast(Audience, DraftKey, String),
    Drafts(Option<DraftKey>),
    Details(Box<details::Details>),
    Topics(topics::List),
    Group {
        selected: Vec<peer_rooms::PublicKey>,
        name: String,
        existing: Option<peer_rooms::GroupId>,
    },
    Find(Box<navigate::Finder>),
    Filters(Box<filters::Picker>),
    Create(bool),
    Time(timestamp::Form),
    Pasted(String),
    PrivatePaste(peer_rooms::hub::Audience, files::PrivatePaste),
    Read(Box<files::Reader>),
    Watch(Box<files::Watch>),
    Collection(Box<files::Collection>),
    Preview(files::Gallery),
    Rename(files::Rename),
    Poll(polls::Editor),
    EndPoll(u64, Option<outgoing::Receipt>),
    External(String),
    Reminder(u64),
    Reactions(u64, bool),
    Forward(Box<forward::Form>),
    Help,
}

impl Panel {
    pub(in crate::ui) fn poll() -> Self {
        Self::Poll(polls::Editor::default())
    }
    pub(in crate::ui) fn expanded(&self) -> bool {
        match self {
            Self::Preview(p) => p.expanded,
            Self::Watch(m) => m.expanded,
            _ => false,
        }
    }
    pub(in crate::ui) fn frame(&self) -> (&'static str, &'static str, f32, f32) {
        match self {
            Self::Details(_) => (
                "conversation-details",
                tr("Detalhes da conversa"),
                434.,
                482.,
            ),
            Self::Drafts(_) => ("chat-drafts", tr("Rascunhos"), 490., 415.),
            Self::Create(private) => (
                "new-message",
                tr("Adicionar à conversa"),
                342.,
                if *private { 447. } else { 411. },
            ),
            Self::PrivatePaste(..) => (
                "private-paste",
                tr("Salvar para enviar no privado"),
                475.,
                272.,
            ),
            Self::Pasted(_) => ("paste-file", tr("Anexar texto longo?"), 430., 282.),
            Self::Watch(_) => ("movie", tr("Prévia de vídeo"), 700., 492.),
            Self::Read(_) => ("text-file", tr("Arquivo de texto"), 694., 471.),
            Self::Time(form) if form.reminder() => {
                ("timestamp-reminder", tr("Lembrar mais tarde"), 412., 350.)
            }
            Self::Time(_) => ("timestamp", tr("Inserir horário"), 412., 393.),
            Self::Collection(_) => ("chat-stickers", tr("Figurinhas e GIFs"), 510., 467.),
            Self::Preview(_) => ("view-attachment", tr("Imagem"), 680., 484.),
            Self::Rename(_) => ("draft-file-name", tr("Renomear anexo"), 418., 246.),
            Self::Filters(_) => ("filters", tr("Filtros de busca"), 536., 468.),
            Self::Find(f) if f.picking() => {
                ("chat-find-filters", tr("Filtros de busca"), 536., 468.)
            }
            Self::Find(f) if f.reminders() => ("chat-find", tr("Lembretes"), 536., 468.),
            Self::Find(_) => ("chat-find", tr("Buscar no servidor"), 536., 468.),
            Self::Group { existing, .. } => (
                "private-group",
                if existing.is_some() {
                    tr("Participantes do grupo")
                } else {
                    tr("Novo grupo privado")
                },
                435.,
                465.,
            ),
            Self::Topics(_) => ("chat-topics", tr("Tópicos"), 516., 439.),
            Self::Broadcast(..) => ("notify-channel", tr("Enviar menção coletiva?"), 426., 248.),
            Self::Mute => ("mute-chat", tr("Silenciar conversa"), 326., 305.),
            #[cfg(debug_assertions)]
            Self::Demo => ("demo-help", tr("Demonstração local"), 448., 306.),
            Self::Options => ("chat-options", tr("Opções da conversa"), 356., 466.),
            Self::Poll(_) => ("chat-poll", tr("Criar enquete"), 584., 458.),
            Self::EndPoll(..) => ("chat-poll-close", tr("Encerrar enquete?"), 416., 234.),
            Self::External(_) => ("chat-web", tr("Abrir link externo?"), 426., 260.),
            Self::Reminder(_) => ("reminder", tr("Lembrar mais tarde"), 334., 337.),
            Self::Reactions(_, votes) => (
                "chat-reactions",
                if *votes {
                    tr("Ver votos")
                } else {
                    tr("Reações")
                },
                420.,
                376.,
            ),
            Self::Forward(_) => ("chat-forward", tr("Encaminhar mensagem"), 453., 466.),
            Self::Help => ("chat-help", tr("Atalhos do chat"), 495., 463.),
        }
    }
    pub(in crate::ui) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        let x = r.left();
        let w = r.width();
        let y = r.top() + 52.;
        let t = app.thread();
        match self {
            Self::Group {
                selected,
                existing,
                name,
            } => {
                return app.group_picker(ui, r, selected, *existing, name);
            }
            Self::Filters(picker) => {
                if picker.show(ui, r, app) {
                    app.search = Some(std::mem::take(&mut picker.query));
                    app.start_search();
                    return true;
                }
                return false;
            }
            #[cfg(debug_assertions)]
            Self::Demo => return app.preview_help(ui, r),
            Self::Details(panel) => return panel.show(app, ui, r.with_min_y(y)),
            Self::Find(finder) => return finder.show(app, ui, r),
            Self::Collection(picker) => return picker.show(app, ui, r),
            Self::Preview(view) => return view.show(app, ui, r),
            Self::Rename(editor) => return editor.show(app, ui, r),
            Self::PrivatePaste(audience, source) => return source.show(app, ui, r, audience),
            Self::Pasted(value) => return app.large_paste(ui, r, value),
            Self::Watch(view) => return view.show(app, ui, r),
            Self::Read(view) => return view.show(app, ui, r),
            Self::Time(form) => return form.show(app, ui, r),
            Self::Create(_) => {
                for (i, (icon, title)) in [
                    (
                        ic::PAPERCLIP,
                        if t.private() {
                            tr("Enviar arquivos")
                        } else {
                            tr("Anexar arquivo")
                        },
                    ),
                    (ic::CHART_BAR_HORIZONTAL, tr("Criar enquete")),
                    (ic::TEXT_AA, tr("Formatação")),
                    (ic::KEYBOARD, tr("Atalhos do chat")),
                    (ic::MICROPHONE, tr("Gravar mensagem de voz")),
                    (ic::STICKER, tr("Figurinhas e GIFs")),
                    (ic::CLOCK, tr("Inserir horário")),
                    (ic::NOTE_PENCIL, tr("Rascunhos")),
                    (ic::FOLDER_LOCK, tr("Arquivos privados")),
                ]
                .into_iter()
                .take(if t.private() { 9 } else { 8 })
                .enumerate()
                {
                    let b = rect(x, y + 36. * i as f32, w, 34.);
                    #[cfg(debug_assertions)]
                    qa::target(format!("add-chat-{i}"), b.center());
                    if menu_row(ui, b, title, icon, tones().sub) {
                        match i {
                            0 => app.pick_file(ui.ctx()),
                            1 => app.chat_panel(Self::poll()),
                            2 => {
                                app.chat_ui.format = !app.chat_ui.format;
                                app.chat_ui.focus = true;
                            }
                            4 => app.start_note(ui.ctx()),
                            5 => app.open_stickers(ui.ctx()),
                            6 => app.chat_panel(Self::Time(timestamp::Form::new(None, None))),
                            7 => app.open_chat_drafts(),
                            8 => app.private_files(None, None),
                            _ => app.chat_panel(Self::Help),
                        }
                        return true;
                    }
                }
                paragraph(
                    ui,
                    rect(x + 10., r.bottom() - 57., w - 20., 56.),
                    if t.private() {
                        tr(
                            "Envie arquivos de qualquer tamanho ou arraste pastas. Só os participantes da conversa têm acesso.",
                        )
                    } else {
                        tr(
                            "Arraste até 4 arquivos de 10 MiB cada ou cole imagens. Deixe o Manga aberto para que possam baixar.",
                        )
                    },
                    12.5,
                    tones().muted,
                );
            }
            Self::Topics(list) => return list.show(app, ui, r),
            Self::Drafts(armed) => return app.draft_panel(ui, r, armed),
            Self::Broadcast(tag, slot, original) => {
                let Some(room) = app.channel(app.focus) else {
                    return true;
                };
                if t.private()
                    || app.draft_key() != *slot
                    || app.drafts.get(slot) != Some(original)
                    || app.editing.is_some()
                    || !app.admin()
                {
                    return true;
                }
                let header = format!("{}   ·   #{}", tag.token(), room.name);
                strong(
                    ui,
                    pos2(x, y + 11.),
                    &fit(ui, &header, w, BOLD, 15.),
                    15.,
                    accent_ink(),
                );
                let scope = match tag {
                    Audience::Everyone => tr(
                        "A menção inclui quem está conectado ao canal, inclusive quem está ausente.",
                    ),
                    Audience::Here => {
                        tr("A menção inclui quem está conectado ao canal e disponível agora.")
                    }
                };
                paragraph(ui, rect(x, y + 37., w, 91.), scope, 14., tones().fg);
                let footer = r.bottom() - 40.;
                if button(
                    ui,
                    rect(x, footer, 138., 40.),
                    "broadcast-back",
                    ic::ARROW_LEFT,
                    tr("Voltar"),
                    Btn::Sub,
                ) {
                    app.chat_ui.focus = true;
                    return true;
                }
                if button(
                    ui,
                    rect(r.right() - 167., footer, 167., 40.),
                    "broadcast-send",
                    ic::PAPER_PLANE_TILT,
                    tr("Enviar"),
                    Btn::Main,
                ) {
                    app.submit_message(ui.ctx(), true);
                    return true;
                }
            }
            Self::Mute => {
                for (i, (label, minutes)) in [
                    (tr("15 minutos"), 15),
                    (tr("1 hora"), 60),
                    (tr("3 horas"), 180),
                    (tr("8 horas"), 480),
                    (tr("24 horas"), 1440),
                    (tr("Até eu reativar"), 0),
                ]
                .into_iter()
                .enumerate()
                {
                    let b = rect(x, y + i as f32 * 41., w, 39.);
                    #[cfg(debug_assertions)]
                    qa::target(format!("mute-{minutes}"), b.center());
                    if menu_row(
                        ui,
                        b,
                        label,
                        if minutes == 0 {
                            ic::BELL_SLASH
                        } else {
                            ic::CLOCK
                        },
                        tones().sub,
                    ) {
                        app.mute_conversation(t, Some(minutes));
                        return true;
                    }
                }
            }
            Self::Options => {
                let muted = app.chat_ui.marks.get(&t).is_some_and(|m| m.muted);
                let mentions_only = app.chat_ui.marks.get(&t).is_some_and(|m| m.mentions_only);
                let sound = app.chat_ui.marks.get(&t).is_some_and(|m| m.channel_sound);
                for (i, (icon, label)) in [
                    (ic::BOOKMARK_SIMPLE, tr("Mensagens salvas")),
                    (ic::PUSH_PIN, tr("Mensagens fixadas")),
                    (ic::AT, tr("Minhas menções")),
                    (ic::PAPERCLIP, tr("Arquivos e mídia")),
                    (ic::CHART_BAR_HORIZONTAL, tr("Criar enquete")),
                    (ic::CHECKS, tr("Marcar como lida")),
                    (
                        if muted {
                            ic::BELL_RINGING
                        } else {
                            ic::BELL_SLASH
                        },
                        if muted {
                            tr("Reativar notificações")
                        } else {
                            tr("Silenciar conversa")
                        },
                    ),
                    (ic::KEYBOARD, tr("Atalhos do chat")),
                    (ic::TRASH, tr("Apagar histórico local")),
                    (ic::STACK, tr("Buscar no servidor   Ctrl+Shift+F")),
                    (
                        ic::AT,
                        if mentions_only {
                            tr("Notificar todas as mensagens")
                        } else {
                            tr("Notificar só menções e respostas")
                        },
                    ),
                    (ic::CHATS_CIRCLE, tr("Tópicos")),
                    (ic::FADERS, tr("Ajustes do chat")),
                    (
                        if sound {
                            ic::SPEAKER_SLASH
                        } else {
                            ic::SPEAKER_HIGH
                        },
                        if sound {
                            tr("Desativar som deste canal")
                        } else {
                            tr("Ativar som deste canal")
                        },
                    ),
                    (ic::EYE_SLASH, tr("Ocultar conversa")),
                ]
                .into_iter()
                .enumerate()
                {
                    if (matches!(i, 8 | 14) && app.inbox.open.is_none())
                        || (matches!(i, 10 | 13) && app.inbox.open.is_some())
                    {
                        continue;
                    }
                    // Keep the destructive action last in a private conversation.
                    let order = match i {
                        8 => 12,
                        9 => 8,
                        10 | 14 => 9,
                        11..=13 => i - 1,
                        _ => i,
                    };
                    let b = rect(x, y + order as f32 * 31.5, w, 30.5);
                    #[cfg(debug_assertions)]
                    qa::target(format!("chat-option-{i}"), b.center());
                    if menu_row(ui, b, label, icon, if i == 8 { CORAL } else { tones().sub }) {
                        match i {
                            0 => app.filter_messages(Filter::Saved),
                            1 => app.filter_messages(Filter::Pinned),
                            2 => app.filter_messages(Filter::Mentions),
                            3 => app.filter_messages(Filter::Files),
                            4 => app.chat_panel(Self::poll()),
                            5 => app.read_to_end(),
                            6 if muted => app.mute_conversation(t, None),
                            6 => app.chat_panel(Self::Mute),
                            7 => app.chat_panel(Self::Help),
                            9 => app.open_finder(ui.ctx(), false),
                            11 => app.show_topics(),
                            12 => app.chat_settings(),
                            14 => app.hide_private(t),
                            13 => {
                                app.chat_ui.marks.entry(t).or_default().channel_sound = !sound;
                                app.persist_chat(t);
                                if !sound && !app.prefs.sounds.enabled(audio::Sound::Message) {
                                    app.notify(tr("Ative Mensagem recebida em Sons e avisos para ouvir os alertas."));
                                }
                            }
                            10 => {
                                let marks = app.chat_ui.marks.entry(t).or_default();
                                marks.muted = false;
                                marks.mute_until = 0;
                                marks.mentions_only = !mentions_only;
                                app.persist_chat(t);
                            }
                            _ => {
                                if let Some(peer) = app.inbox.open {
                                    app.dialog = Some(Dialog::Confirm(Confirm::EraseLocal {
                                        peer,
                                        id: None,
                                    }));
                                }
                            }
                        }
                        return true;
                    }
                }
            }
            Self::External(raw) => {
                let Some(url) = markup::web_url(raw) else {
                    return true;
                };
                let Ok(parsed) = reqwest::Url::parse(&url) else {
                    return true;
                };
                let host = parsed.host_str().unwrap_or_default();
                glyph(ui, pos2(x + 12., y + 10.), ic::GLOBE, 22., accent_ink());
                strong(
                    ui,
                    pos2(x + 34., y + 10.),
                    &fit(ui, host, w - 38., BOLD, 15.),
                    15.,
                    tones().fg,
                );
                let area = rect(x, y + 34., w, 85.);
                bg(ui, area, 9, tones().field);
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .id_salt("external-url")
                        .max_rect(area.shrink(9.)),
                );
                child.shrink_clip_rect(area.shrink(8.));
                ScrollArea::vertical().show(&mut child, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(url.clone())
                                .font(font(NORMAL, 13.))
                                .color(tones().sub),
                        )
                        .wrap()
                        .selectable(true),
                    );
                });
                paragraph(
                    ui,
                    rect(x, y + 128., w, 36.),
                    tr("Confira o endereço antes de abrir no navegador."),
                    13.,
                    tones().sub,
                );
                if button(
                    ui,
                    rect(x, r.bottom() - 39., 133., 39.),
                    "copy-link",
                    ic::COPY,
                    tr("Copiar link"),
                    Btn::Sub,
                ) {
                    ui.ctx().copy_text(url.clone());
                }
                if button(
                    ui,
                    rect(r.right() - 166., r.bottom() - 39., 166., 39.),
                    "open-external",
                    ic::ARROW_SQUARE_OUT,
                    tr("Abrir link"),
                    Btn::Main,
                ) {
                    if !app.qa && platform::open_chat_link(&url).is_err() {
                        app.notify(tr("Não foi possível abrir o navegador."))
                    }
                    return true;
                }
            }
            Self::Reminder(id) => {
                if !app.thread_messages().iter().any(|m| m.id == *id) {
                    return true;
                }
                let at = app
                    .chat_ui
                    .marks
                    .get(&t)
                    .and_then(|m| m.reminders.get(id))
                    .copied();
                if button(
                    ui,
                    rect(x, r.bottom() - 45., w, 38.),
                    "remind-custom",
                    ic::CALENDAR,
                    tr("Escolher data e hora"),
                    Btn::Soft,
                ) {
                    app.chat_panel(Self::Time(timestamp::Form::new(
                        Some(*id),
                        at.map(|m| (m / 1000) as i64),
                    )));
                    return true;
                }
                for (i, (label, mins)) in [
                    (tr("Em 5 minutos"), 5),
                    (tr("Em 30 minutos"), 30),
                    (tr("Em 1 hora"), 60),
                    (tr("Em 3 horas"), 180),
                    (tr("Em 24 horas"), 1440),
                    (tr("Remover lembrete"), 0),
                ]
                .into_iter()
                .enumerate()
                {
                    if mins == 0 && at.is_none() {
                        continue;
                    }
                    #[cfg(debug_assertions)]
                    qa::target(
                        format!("remind-{i}"),
                        rect(x, y + i as f32 * 38., w, 36.).center(),
                    );
                    if menu_row(
                        ui,
                        rect(x, y + i as f32 * 38., w, 36.),
                        label,
                        if mins == 0 { ic::X } else { ic::CLOCK },
                        tones().sub,
                    ) {
                        let m = app.chat_ui.marks.entry(t).or_default();
                        m.set_reminder(*id, (mins > 0).then(|| now() + mins * 60000));
                        app.persist_chat(t);
                        app.notify(if mins == 0 {
                            tr("Lembrete removido.")
                        } else {
                            tr("Lembrete salvo para quando o servidor estiver aberto.")
                        });
                        return true;
                    }
                }
            }
            Self::Reactions(id, _) => return polls::participants(app, ui, r, *id),
            Self::Poll(form) => return form.show(app, ui, r),
            Self::EndPoll(id, pending) => return polls::end(app, ui, r, *id, pending),
            Self::Help => {
                let mut list = ui.new_child(
                    UiBuilder::new()
                        .max_rect(r.with_min_y(y))
                        .id_salt("chat-help-list"),
                );
                list.shrink_clip_rect(r.with_min_y(y));
                ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(&mut list, |ui| {
                        for (k, v) in [
                            (app.prefs.appearance.reading.send_key(), tr("Enviar")),
                            (
                                if app.prefs.appearance.reading.multiline {
                                    "Enter"
                                } else {
                                    "Shift + Enter"
                                },
                                tr("Nova linha"),
                            ),
                            ("↑", tr("Editar a última mensagem")),
                            ("Esc", tr("Cancelar ou voltar")),
                            (
                                keyboard::focus_hint(app.prefs.talk),
                                tr("Navegar pelas mensagens"),
                            ),
                            ("R / Q / E", tr("Responder, citar, editar")),
                            ("+ / S / P", tr("Reagir, salvar, fixar para mim")),
                            ("F / T / M", tr("Encaminhar, abrir tópico, lembrar")),
                            ("Ctrl + C", tr("Copiar texto")),
                            ("Alt + Enter", tr("Marcar como não lida")),
                            ("Backspace", tr("Excluir mensagem")),
                            ("Ctrl + S", tr("Rascunhos")),
                            ("@silent", tr("Enviar sem som")),
                            ("Ctrl + E", tr("Inserir emoji")),
                            ("Ctrl + G", "GIFs"),
                            ("Ctrl + Shift + G", tr("Figurinhas e GIFs")),
                            ("Ctrl + F", tr("Buscar mensagens")),
                            ("Ctrl + K", tr("Mensagens diretas")),
                            ("Ctrl + Shift + F", tr("Buscar no servidor")),
                            ("Ctrl + Shift + K", tr("Canais e pessoas")),
                            (
                                if cfg!(target_os = "macos") {
                                    "⌘ + [ / ]"
                                } else {
                                    "Alt + ← / →"
                                },
                                tr("Voltar ou avançar"),
                            ),
                            ("Alt + ↑ / ↓", tr("Mudar de conversa")),
                            ("Alt + Shift + ↑ / ↓", tr("Pular para não lidas")),
                            ("Ctrl + Shift + L", tr("Detalhes da conversa")),
                            ("Ctrl + Shift + I", tr("Não lidas")),
                            ("Ctrl + Shift + R", tr("Lembretes")),
                            ("Shift + Esc", tr("Marcar todas como lidas")),
                            ("Ctrl + Shift + U", tr("Anexar arquivo")),
                            ("Ctrl + B / I / U", tr("Negrito, itálico, sublinhado")),
                            ("Ctrl + Shift + S", tr("Texto riscado")),
                            ("Ctrl + Shift + C", tr("Código")),
                            ("Ctrl + /", tr("Atalhos do chat")),
                            ("@   #   :   /", tr("Pessoas, canais, emojis e comandos")),
                            ("de:  tem:  antes:", tr("Filtros de busca")),
                            ("`código`   ||…||", tr("Código e spoiler")),
                            (">   #   -", tr("Citação, título e lista")),
                            ("/shrug", tr("Dar de ombros")),
                            ("/poll", tr("Criar enquete")),
                            ("/saved", tr("Mensagens salvas")),
                            ("/pins", tr("Mensagens fixadas")),
                            ("/mentions", tr("Minhas menções")),
                            ("/files", tr("Arquivos e mídia")),
                            ("/me", tr("Itálico")),
                            ("/spoiler", tr("Spoiler")),
                            ("/code", tr("Bloco de código")),
                            ("/quote", tr("Citação")),
                            ("/time", tr("Inserir horário")),
                        ] {
                            let (b, _) = ui.allocate_exact_size(vec2(w - 12., 23.), Sense::hover());
                            let line_y = b.center().y;
                            let k = if cfg!(target_os = "macos") {
                                k.replace("Ctrl", "⌘")
                            } else {
                                k.to_owned()
                            };
                            strong(ui, pos2(x, line_y), &k, 13., accent_ink());
                            label(
                                ui,
                                pos2(x + 154., line_y),
                                &fit(ui, v, w - 171., NORMAL, 13.),
                                13.,
                                tones().sub,
                            );
                        }
                    });
            }
            Self::Forward(form) => return form.show(app, ui, r),
        }
        false
    }
}
