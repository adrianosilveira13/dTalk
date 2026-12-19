use super::*;
use board_api::Availability;

fn board_icon(ui: &Ui, r: Rect, id: &str, icon: &str, title: &str, color: Color32) -> bool {
    let clicked = icon_btn(ui, r, id, icon, title, color);
    let key = ui.scope_id().with(id);
    if ui.memory(|m| m.has_focus(key)) {
        border(ui, r, 7, LILAC);
    }
    clicked
}

fn availability(view: &View, id: SoundId) -> Availability {
    view.sound_status
        .get(&id)
        .copied()
        .unwrap_or(Availability::Unavailable)
}

fn availability_text(state: Availability) -> &'static str {
    match state {
        Availability::Local => "Disponível neste PC",
        Availability::Downloading => "Baixando…",
        Availability::Remote => "Clique para baixar. Depois, clique de novo para tocar.",
        Availability::Unavailable => "Indisponível. Aguardando alguém com uma cópia.",
    }
}

fn location(view: &View, id: SoundId) -> String {
    let state = availability(view, id);
    let Some(&peer) = view.sound_sources.get(&id) else {
        return availability_text(state).into();
    };
    let name = member_name(view, peer);
    match state {
        Availability::Downloading => format!("Baixando de {name}…"),
        Availability::Remote => format!("Baixar de {name}"),
        _ => availability_text(state).into(),
    }
}

fn matches_search(sound: &Sound, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let fields = search_key(&format!("{} {}", sound.labels.name, sound.labels.category));
    query.split_whitespace().all(|term| fields.contains(term))
}

fn preview_rect(tile: Rect) -> Rect {
    square(tile.right_top() + vec2(-14., 14.), 26.)
}

fn play_reason(app: &App, view: &View) -> Option<&'static str> {
    if app.voice == 0 {
        Some("Entre em uma chamada para tocar o som.")
    } else if !view.is_owner() && !view.soundboard.permissions.broadcast {
        Some("O proprietário desativou a reprodução na chamada.")
    } else if !view.links.iter().any(|link| link.in_voice) {
        Some("Aguarde outra pessoa entrar na chamada.")
    } else {
        None
    }
}

pub(super) fn categories(
    a: &Response,
    width: f32,
    choices: &[String],
    current: &str,
) -> Option<String> {
    let mut chosen = None;
    Popup::menu(a)
        .width(width)
        .gap(5.)
        .frame(
            egui::Frame::NONE
                .fill(SIDE)
                .corner_radius(10)
                .inner_margin(5)
                .stroke(Stroke::new(1., rgb(0x464753))),
        )
        .show(|ui| {
            ScrollArea::vertical().max_height(213.).show(ui, |ui| {
                for name in choices {
                    let (r, _) = ui.allocate_exact_size(vec2(width - 12., 34.), Sense::hover());
                    let response = action(ui, r, ("category-option", name));
                    let selected = current == name;
                    if response.hovered() || selected {
                        bg(ui, r.shrink(1.), 6, if selected { SELECT } else { FIELD });
                    }
                    let shortened = fit(ui, name, r.width() - 40., BOLD, 13.);
                    strong(
                        ui,
                        r.left_center() + vec2(10., 0.),
                        &shortened,
                        13.,
                        if selected { LILAC } else { FG },
                    );
                    if selected {
                        glyph(ui, r.right_center() - vec2(19., 0.), ic::CHECK, 14., LILAC);
                    }
                    if tip(response, if shortened == *name { "" } else { name }).clicked() {
                        chosen = Some(name.clone());
                        ui.close();
                    }
                }
            });
        });
    chosen
}

pub(super) fn plus(ui: &Ui, r: Rect, view: &View) -> bool {
    if let Some(reason) = view.soundboard.category_limit(view.device) {
        bg(ui, r, 7, FIELD);
        glyph(ui, r.center(), ic::PLUS, 18., MUTED);
        tip(
            ui.interact(r, ui.scope_id().with("full-category"), Sense::hover()),
            &reason,
        );
        return false;
    }
    let a = action(ui, r, "new-category");
    bg(ui, r, 7, if a.hovered() { rgb(0x493b69) } else { SELECT });
    glyph(ui, r.center(), ic::PLUS, 18., LILAC);
    tip(a, "Criar categoria").clicked()
}

impl Board {
    fn tabs(&mut self, ui: &Ui, r: Rect, view: &View) {
        let library = &view.soundboard;
        bg(ui, r, 9, BODY);
        let row = r.shrink(3.);
        let choices = &library.categories;
        let overflow = choices.len() > 3;
        let width = (row.width() - if overflow { 72. } else { 36. }) / 4.;
        let last = if choices[..3].contains(&self.filter) || self.filter.is_empty() {
            &choices[2]
        } else {
            &self.filter
        };
        let mut selected = None;
        for (i, tab) in ["", &choices[0], &choices[1], last].into_iter().enumerate() {
            let item = rect(
                row.left() + i as f32 * width,
                row.top(),
                width - 2.,
                row.height(),
            );
            let a = action(ui, item, ("sound-category", i));
            let active = self.filter == tab;
            if active || a.hovered() {
                bg(ui, item, 7, if active { SELECT } else { FIELD });
            }
            let name = if tab.is_empty() { "Todos" } else { tab };
            middle(
                ui,
                item.center(),
                &fit(ui, name, item.width() - 5., BOLD, 12.5),
                BOLD,
                12.5,
                if active {
                    LILAC
                } else if a.hovered() {
                    FG
                } else {
                    SUB
                },
            );
            if tip(a, name).clicked() {
                selected = Some(tab.to_owned());
            }
        }
        if overflow {
            let more = square(row.right_center() - vec2(52., 0.), 30.);
            let a = action(ui, more, "more-categories");
            if a.hovered() {
                bg(ui, more, 7, FIELD);
            }
            glyph(ui, more.center(), ic::CARET_DOWN, 16., SUB);
            if let Some(value) = categories(&a, 238., choices, &self.filter) {
                selected = Some(value);
            }
            tip(a, "Todas as categorias");
        }
        if let Some(value) = selected {
            self.choose_category(value);
        }
        if plus(ui, square(row.right_center() - vec2(15., 0.), 30.), view) {
            self.create_category();
        }
    }
}

impl Board {
    fn call_sound(&mut self, app: &mut App, sound: SoundId, action: EffectAction) {
        let Some(mesh) = &app.mesh else { return };
        match mesh.soundboard(Request::InCall {
            room: app.voice,
            sound,
            action,
        }) {
            Ok(reply) => self.triggers.push(Trigger {
                sound,
                kind: if action == EffectAction::Play {
                    TriggerKind::Play
                } else {
                    TriggerKind::Control
                },
                reply,
            }),
            Err(e) => app.notify(e.to_string()),
        }
    }

    fn activate(&mut self, app: &mut App, view: &View, sound: &Sound) {
        // Clicking the card is a trigger, never a selection. Only the
        // headphones or a context click open the adjustment controls.
        self.select(None);
        let state = availability(view, sound.id);
        let request = match state {
            Availability::Local => {
                if let Some(reason) = play_reason(app, view) {
                    app.notify(reason);
                    return;
                }
                self.call_sound(app, sound.id, EffectAction::Play);
                return;
            }
            Availability::Remote => {
                if self
                    .triggers
                    .iter()
                    .any(|t| t.kind == TriggerKind::Download && t.sound == sound.id)
                {
                    return;
                }
                Request::Download(sound.id)
            }
            _ => {
                app.notify(availability_text(state));
                return;
            }
        };
        if let Some(mesh) = &app.mesh {
            match mesh.soundboard(request) {
                Ok(reply) => {
                    // The mesh has a single foreground fetch. Superseding it
                    // is intentional and should not show an interruption error.
                    self.triggers.retain(|t| t.kind != TriggerKind::Download);
                    self.triggers.push(Trigger {
                        sound: sound.id,
                        kind: TriggerKind::Download,
                        reply,
                    });
                }
                Err(e) => app.notify(e.to_string()),
            }
        }
    }
    fn tile(&mut self, app: &mut App, ui: &Ui, r: Rect, sound: &Sound, view: &View) {
        let id = sound.id;
        let state = availability(view, id);
        let selected = self.selected == Some(id);
        let playing = selected && self.player.playing();
        let recent = self.last_sent.is_some_and(|(key, _)| key == id);
        let preview = preview_rect(r);
        let body = action(ui, r, ("sound-tile", id));
        if std::mem::take(&mut self.focus_first) {
            body.request_focus();
            body.scroll_to_me(None);
        }
        // Register the smaller control last so its entire hit target, including
        // its padding, receives input in preference to the underlying card.
        let headphones = action(ui, preview, ("sound-preview", id));
        let paused = app.effects.paused(id, view.device, app.voice);
        let transport = square(r.min + vec2(14., 14.), 26.);
        let control = paused.map(|_| action(ui, transport, ("sound-pause", id)));
        // Arrow focus changes at the end of the previous pass, too late
        // for Response::gained_focus. Follow a new stop only once, so
        // scrolling with the mouse can still move the focused tile out of view.
        let focus = ui.memory(|memory| memory.focused());
        let focused = focus.is_some_and(|id| {
            id == body.id || id == headphones.id || control.as_ref().is_some_and(|c| c.id == id)
        });
        if focused && focus != self.last_grid_focus {
            body.scroll_to_me(None);
        }
        // Keep keyboard stops in the list but only decode visible covers.
        if !ui.is_rect_visible(r) && !focused {
            return;
        }
        let hover = body.hovered()
            && !headphones.hovered()
            && !control.as_ref().is_some_and(Response::hovered);
        bg(
            ui,
            r,
            11,
            if selected {
                SELECT
            } else if hover {
                OVER
            } else {
                FIELD
            },
        );
        border(
            ui,
            r,
            11,
            if body.has_focus() {
                FG
            } else if recent {
                GREEN
            } else if selected {
                LILAC
            } else if hover {
                MUTED
            } else {
                rgb(0x3b3c47)
            },
        );
        if matches!(sound.labels.icon, Icon::Photo(_))
            && !self.thumbs.contains_key(&id)
            && let Some(tex) = thumbnail(ui.ctx(), &sound.labels.icon)
        {
            self.thumbs.insert(id, tex);
        }
        badge(
            ui,
            square(r.center_top() + vec2(0., 24.), 34.),
            &sound.labels.icon,
            self.thumbs.get(&id),
        );
        middle(
            ui,
            r.center_bottom() - vec2(0., 15.),
            &fit(ui, &sound.labels.name, r.width() - 10., BOLD, 13.),
            BOLD,
            13.,
            FG,
        );
        let status = match state {
            Availability::Downloading => Some((ic::ARROWS_CLOCKWISE, LILAC)),
            Availability::Remote => Some((ic::CLOUD_ARROW_DOWN, SUB)),
            Availability::Unavailable => Some((ic::WARNING_CIRCLE, GOLD)),
            Availability::Local if recent => Some((ic::BROADCAST, GREEN)),
            Availability::Local => None,
        };
        let mut transport_action = None;
        if let (Some(control), Some(paused)) = (control, paused) {
            let c = transport.center();
            let help = if paused {
                "Continuar minhas reproduções deste som na chamada"
            } else {
                "Pausar minhas reproduções deste som na chamada"
            };
            control.widget_info(|| {
                WidgetInfo::labeled(
                    Role::Button,
                    true,
                    format!("{help} · {}", sound.labels.name),
                )
            });
            let color = if control.hovered() || control.has_focus() {
                FG
            } else if paused {
                LILAC
            } else {
                GREEN
            };
            ui.painter().circle_filled(c, 10., BODY);
            ui.painter().circle_stroke(
                c,
                10.,
                Stroke::new(if control.has_focus() { 2. } else { 1. }, color),
            );
            glyph(ui, c, if paused { ic::PLAY } else { ic::PAUSE }, 14., color);
            if tip(
                control,
                &format!("{help}\nParticipantes com Manga 1.20 ou mais recente."),
            )
            .clicked()
            {
                transport_action = Some(if paused {
                    EffectAction::Resume
                } else {
                    EffectAction::Pause
                });
            }
        } else if let Some((symbol, color)) = status {
            glyph(ui, r.min + vec2(13., 14.), symbol, 15., color);
        }
        let focus = headphones.has_focus();
        let over = headphones.hovered() || focus;
        let c = preview.center();
        ui.painter().circle_filled(
            c,
            10.,
            if playing {
                VIOLET
            } else if over {
                VIOLET_OVER
            } else {
                BODY
            },
        );
        glyph(
            ui,
            c,
            ic::HEADPHONES,
            14.,
            if playing || over { FG } else { LILAC },
        );
        if focus {
            ui.painter().circle_stroke(c, 11., Stroke::new(1.5, FG));
        }
        let hint = if playing {
            "Pausar prévia"
        } else if selected && self.player.paused() {
            "Continuar prévia privada"
        } else {
            "Prévia privada · Só você ouve"
        };
        let name = &sound.labels.name;
        let action = match state {
            Availability::Local => play_reason(app, view).unwrap_or("Tocar agora no canal de voz"),
            _ => availability_text(state),
        };
        body.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{action} · {name}")));
        headphones
            .widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{hint} · {name}")));
        let preview_click = tip(
            headphones,
            &format!("{hint}\n{name} · {}", duration(sound.frames)),
        )
        .clicked();
        let body = tip(
            body,
            &format!(
                "{name} · {}\n{action}\n{} · {}\nBotão direito para ajustar",
                duration(sound.frames),
                credit(view, id.author),
                location(view, id)
            ),
        );
        if let Some(command) = transport_action {
            self.call_sound(app, id, command);
        } else if preview_click {
            self.select(Some(id));
            self.player.toggle(app, Some(id));
            if self.player.loading() {
                self.triggers.retain(|t| t.kind != TriggerKind::Download);
            }
        } else if body.secondary_clicked() {
            self.select(Some(id));
        } else if body.clicked()
            && !body
                .interact_pointer_pos()
                .is_some_and(|p| preview.contains(p) || (paused.is_some() && transport.contains(p)))
        {
            self.activate(app, view, sound);
        }
    }

    fn search_or_tabs(&mut self, ui: &mut Ui, r: Rect, view: &View) {
        let start = ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F))
            || board_icon(
                ui,
                square(r.right_top() + vec2(-203., 19.), 31.),
                "find-sound",
                ic::MAGNIFYING_GLASS,
                "Buscar som ou categoria   Ctrl+F",
                SUB,
            );
        if start {
            self.search.get_or_insert_with(String::new);
            self.filter.clear();
        }
        let row = rect(r.left(), r.top() + 55., r.width(), 36.);
        let Some(query) = self.search.as_mut() else {
            self.tabs(ui, row, view);
            return;
        };
        let close = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        bg(ui, row, 9, BODY);
        glyph(
            ui,
            row.left_center() + vec2(17., 0.),
            ic::MAGNIFYING_GLASS,
            16.,
            SUB,
        );
        let field = row.shrink2(vec2(33., 1.));
        let edit = ui.place(
            field,
            TextEdit::singleline(query)
                .id_salt("soundboard-search")
                .font(font(NORMAL, 13.5))
                .frame(egui::Frame::NONE)
                .align(Align2::LEFT_CENTER)
                .desired_width(field.width())
                .char_limit(80)
                .hint_text("Buscar som ou categoria")
                .text_color(FG),
        );
        if start {
            edit.request_focus();
        }
        self.focus_first =
            edit.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown));
        border(ui, row, 9, if edit.has_focus() { VIOLET } else { LINE });
        if close
            || board_icon(
                ui,
                square(row.right_center() - vec2(17., 0.), 28.),
                "clear-sounds",
                ic::X,
                "Fechar busca   Esc",
                SUB,
            )
        {
            self.search = None;
            edit.surrender_focus();
        }
    }
    pub(super) fn results<'a>(&self, library: &'a Library) -> Vec<&'a Sound> {
        let key = self.filter.to_lowercase();
        let query = search_key(self.search.as_deref().unwrap_or_default());
        library
            .sounds
            .iter()
            .filter(|s| key.is_empty() || s.labels.category.to_lowercase() == key)
            .filter(|s| matches_search(s, &query))
            .collect()
    }
    fn tiles(&mut self, app: &mut App, ui: &mut Ui, r: Rect, view: &View) {
        let sounds = self.results(&view.soundboard);
        if let Some(id) = self.selected
            && !sounds.iter().any(|s| s.id == id)
        {
            self.select(None);
        }
        let key = &self.filter;
        let query = self.search.as_deref().unwrap_or_default().trim();
        if sounds.is_empty() {
            self.focus_first = false;
            let c = r.center();
            bg(ui, square(c - vec2(0., 43.), 52.), 16, SELECT);
            glyph(ui, c - vec2(0., 43.), ic::WAVEFORM, 29., LILAC);
            middle(
                ui,
                c + vec2(0., 9.),
                if !query.is_empty() {
                    "Nenhum som encontrado"
                } else if key.is_empty() {
                    "Adicione o primeiro som"
                } else {
                    "Esta categoria ainda não tem sons"
                },
                HEAVY,
                16.,
                FG,
            );
            middle(
                ui,
                c + vec2(0., 35.),
                if query.is_empty() {
                    "Qualquer membro pode enviar um áudio de até 1 minuto."
                } else {
                    "Tente outro nome ou feche a busca para ver todos."
                },
                NORMAL,
                12.5,
                SUB,
            );
            return;
        }
        let rows = sounds.len().div_ceil(4);
        let mut child = ui.new_child(UiBuilder::new().max_rect(r).id_salt((
            "board-grid",
            key,
            query,
        )));
        let height = (r.height() + 7.) / 3.;
        let width = (r.width() + 7. - if rows > 3 { 7. } else { 0. }) / 4.;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let (content, _) = ui.allocate_exact_size(
                    vec2(r.width(), rows as f32 * height - 7.),
                    Sense::hover(),
                );
                for (i, sound) in sounds.into_iter().enumerate() {
                    let item = rect(
                        content.left() + (i % 4) as f32 * width,
                        content.top() + (i / 4) as f32 * height,
                        width - 7.,
                        height - 7.,
                    );
                    self.tile(app, ui, item, sound, view);
                }
            });
        self.last_grid_focus = ui.memory(|memory| memory.focused());
    }

    fn footer(&mut self, ui: &Ui, r: Rect, view: &View) {
        line(ui, r.left_top(), r.right_top(), rgb(0x3b3c47));
        let c = r.center() + vec2(0., 4.);
        let Some(sound) = self.selected.and_then(|id| view.soundboard.find(id)) else {
            glyph(ui, pos2(r.left() + 14., c.y), ic::BROADCAST, 23., LILAC);
            strong(
                ui,
                pos2(r.left() + 40., c.y - 10.),
                "Clique no cartão para tocar no canal",
                13.5,
                FG,
            );
            label(
                ui,
                pos2(r.left() + 40., c.y + 11.),
                "Fones para prévia privada. Pausa à esquerda do som.",
                12.5,
                SUB,
            );
            return;
        };
        let mine = sound.id.author == view.device;
        let edit = can_edit(view);
        let mut right = r.right();
        if mine {
            if board_icon(
                ui,
                square(pos2(right - 13., c.y), 30.),
                "remove-sound",
                ic::TRASH,
                "Excluir meu som",
                CORAL,
            ) {
                self.removing = true;
                self.player.pause();
            }
            right -= 35.;
        }
        if edit {
            if board_icon(
                ui,
                square(pos2(right - 13., c.y), 30.),
                "edit-sound",
                ic::PENCIL_SIMPLE,
                "Editar som",
                SUB,
            ) {
                self.player.pause();
                self.form = Some(Form::edit(sound));
            }
            right -= 35.;
        }
        let previewing = self.player.loading() || self.player.audio.is_some();
        let active = self.last_sent.is_some_and(|(key, _)| key == sound.id);
        let (glyph_name, color) = if previewing {
            (ic::HEADPHONES, LILAC)
        } else if active {
            (ic::BROADCAST, GREEN)
        } else {
            (ic::WAVEFORM, LILAC)
        };
        glyph(ui, pos2(r.left() + 19., c.y), glyph_name, 25., color);
        let x = r.left() + 49.;
        let time = if previewing {
            self.player.time(sound.frames)
        } else {
            duration(sound.frames)
        };
        let title = if self.player.loading() {
            "Carregando prévia…"
        } else if self.player.playing() {
            "Prévia privada · Tocando"
        } else if self.player.paused() {
            "Prévia privada · Pausada"
        } else if previewing {
            "Prévia privada"
        } else {
            &sound.labels.name
        };
        strong(
            ui,
            pos2(x, c.y - 21.),
            &fit(
                ui,
                title,
                right - x - width(ui, &time, NORMAL, 12.) - 8.,
                BOLD,
                12.5,
            ),
            12.5,
            FG,
        );
        text(
            ui,
            pos2(right, c.y - 21.),
            Align2::RIGHT_CENTER,
            &time,
            NORMAL,
            12.,
            SUB,
        );
        if previewing {
            self.player
                .waveform(ui, rect(x, c.y - 10., right - x, 20.), sound.frames);
        } else {
            let description = if active {
                "Enviado ao canal".to_owned()
            } else {
                location(view, sound.id)
            };
            label(
                ui,
                pos2(x, c.y),
                &fit(ui, &description, right - x, NORMAL, 12.),
                12.,
                color,
            );
        }
        let by = credit(view, sound.id.author);
        let origin = pos2(x + 18., c.y + 21.);
        glyph(
            ui,
            pos2(x + 6., origin.y),
            if mine { ic::USER } else { ic::LOCK_SIMPLE },
            13.,
            SUB,
        );
        label(
            ui,
            origin,
            &fit(ui, &by, right - origin.x, NORMAL, 12.),
            12.,
            SUB,
        );
        let hover = ui.interact(
            rect(x, origin.y - 9., right - x, 18.),
            ui.scope_id().with("sound-author"),
            Sense::hover(),
        );
        tip(
            hover,
            &format!(
                "{} · {} · Só quem enviou pode excluir.",
                credit(view, sound.id.author),
                location(view, sound.id)
            ),
        );
    }

    pub(super) fn grid(&mut self, app: &mut App, ui: &mut Ui, r: Rect, view: &View) -> bool {
        let library = &view.soundboard;
        let count = library.sounds.len();
        let caption = format!(
            "{} · {count} {}",
            view.info.name,
            if count == 1 { "som" } else { "sons" }
        );
        let close = panels::header(ui, r, "Soundboard", &caption, 226.);
        if board_icon(
            ui,
            square(r.right_top() + vec2(-51., 19.), 31.),
            "sound-rules",
            ic::SHIELD_CHECK,
            "Permissões",
            SUB,
        ) {
            self.player.pause();
            self.rules = Some(library.permissions);
        }
        let add = rect(r.right() - 181., r.top() + 2., 108., 35.);
        if let Some(reason) = library.sound_limit(view.device) {
            bg(ui, add, 9, FIELD);
            middle(ui, add.center(), "Limite de sons", BOLD, 12.5, SUB);
            tip(
                ui.interact(add, ui.scope_id().with("full-library"), Sense::hover()),
                &reason,
            );
        } else if button(ui, add, "add-sound", ic::PLUS, "Adicionar", Btn::Main) {
            self.player = Player::default();
            self.form = Some(Form::add(&self.filter));
        }
        self.search_or_tabs(ui, r, view);
        if dialogs::inline_slider(
            ui,
            rect(r.left(), r.top() + 96., r.width(), 22.),
            "Volume dos efeitos",
            &mut app.overrides.board.master,
        ) {
            app.save_pending = true;
        }
        self.tiles(
            app,
            ui,
            rect(r.left(), r.top() + 132., r.width(), r.height() - 254.),
            view,
        );
        self.footer(ui, rect(r.left(), r.bottom() - 111., r.width(), 78.), view);
        let selected = self.selected.and_then(|id| library.find(id));
        if let Some(sound) = selected {
            let levels = &mut app.overrides.board;
            let mut level = levels.level(sound);
            let y = r.bottom() - 23.;
            if dialogs::inline_slider(
                ui,
                rect(r.left(), y, r.width(), 22.),
                "Este som",
                &mut level,
            ) {
                levels.adjust(library, sound, level);
                app.save_pending = true;
            }
            if let Some(audio) = &self.player.audio {
                audio.set_gain(levels.gain(Some(sound)));
            }
        } else {
            label(
                ui,
                r.left_bottom() + vec2(40., -16.),
                "Botão direito no cartão para ajustar o volume.",
                12.5,
                SUB,
            );
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            app.flush_prefs();
        }
        close
    }
}
