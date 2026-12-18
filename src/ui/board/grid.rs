use super::*;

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

pub(super) fn plus(ui: &Ui, r: Rect) -> bool {
    let a = action(ui, r, "new-category");
    bg(ui, r, 7, if a.hovered() { rgb(0x493b69) } else { SELECT });
    glyph(ui, r.center(), ic::PLUS, 18., LILAC);
    tip(a, "Criar categoria").clicked()
}

impl Board {
    fn tabs(&mut self, ui: &Ui, r: Rect, library: &Library) {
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
        if plus(ui, square(row.right_center() - vec2(15., 0.), 30.)) {
            self.create_category();
        }
    }
}

impl Board {
    fn tile(&mut self, app: &mut App, ui: &Ui, r: Rect, sound: &Sound) {
        let id = sound.id;
        let a = action(ui, r, ("sound-tile", id));
        let selected = self.selected == Some(id);
        bg(
            ui,
            r,
            11,
            if selected {
                SELECT
            } else if a.hovered() {
                OVER
            } else {
                FIELD
            },
        );
        border(
            ui,
            r,
            11,
            if selected {
                LILAC
            } else if a.hovered() {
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
        let playing = selected && self.player.playing();
        if selected || a.hovered() {
            let c = r.right_top() + vec2(-13., 13.);
            ui.painter()
                .circle_filled(c, 8., if selected { VIOLET } else { OVER });
            let symbol = if playing {
                ic::PAUSE
            } else if selected && self.player.audio.is_none() {
                ic::CHECK
            } else {
                ic::PLAY
            };
            solid(ui, c, symbol, 11., FG);
        }
        let action = if playing {
            "Pausar"
        } else if selected && self.player.paused() {
            "Continuar"
        } else {
            "Ouvir"
        };
        if tip(
            a,
            &format!(
                "{action} · {} · {}",
                sound.labels.name,
                duration(sound.frames)
            ),
        )
        .clicked()
        {
            self.select(Some(id));
            self.player.toggle(app, Some(id));
        }
    }

    fn tiles(&mut self, app: &mut App, ui: &mut Ui, r: Rect, library: &Library) {
        let key = self.filter.to_lowercase();
        let sounds: Vec<_> = library
            .sounds
            .iter()
            .filter(|s| key.is_empty() || s.labels.category.to_lowercase() == key)
            .collect();
        if sounds.is_empty() {
            let c = r.center();
            bg(ui, square(c - vec2(0., 43.), 52.), 16, SELECT);
            glyph(ui, c - vec2(0., 43.), ic::WAVEFORM, 29., LILAC);
            middle(
                ui,
                c + vec2(0., 9.),
                if key.is_empty() {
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
                "Qualquer membro pode enviar um áudio de até 1 minuto.",
                NORMAL,
                12.5,
                SUB,
            );
            return;
        }
        let rows = sounds.len().div_ceil(4);
        let mut child = ui.new_child(UiBuilder::new().max_rect(r).id_salt(("board-grid", key)));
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
                    if ui.is_rect_visible(item) {
                        self.tile(app, ui, item, sound);
                    }
                }
            });
    }

    fn footer(&mut self, app: &mut App, ui: &Ui, r: Rect, view: &View) {
        line(ui, r.left_top(), r.right_top(), rgb(0x3b3c47));
        let c = r.center() + vec2(0., 4.);
        let Some(sound) = self.selected.and_then(|id| view.soundboard.find(id)) else {
            glyph(ui, pos2(r.left() + 14., c.y), ic::HEADPHONES, 23., LILAC);
            strong(
                ui,
                pos2(r.left() + 40., c.y - 10.),
                "Prévia privada",
                13.5,
                FG,
            );
            label(
                ui,
                pos2(r.left() + 40., c.y + 11.),
                "Clique em um som para ouvir ou pausar. Só você ouve.",
                12.5,
                SUB,
            );
            return;
        };
        let mine = sound.id.author == view.device;
        let edit = can_edit(view);
        let mut right = r.right();
        if mine {
            if icon_btn(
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
            if icon_btn(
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
        self.player.play_button(
            app,
            ui,
            square(pos2(r.left() + 19., c.y), 38.),
            Some(sound.id),
        );
        let x = r.left() + 49.;
        glyph(ui, pos2(x + 7., c.y - 21.), ic::HEADPHONES, 14., LILAC);
        strong(ui, pos2(x + 20., c.y - 21.), self.player.status(), 12.5, FG);
        let time = self.player.time(sound.frames);
        text(
            ui,
            pos2(right, c.y - 21.),
            Align2::RIGHT_CENTER,
            &time,
            NORMAL,
            12.,
            SUB,
        );
        self.player
            .waveform(ui, rect(x, c.y - 10., right - x, 20.), sound.frames);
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
        tip(hover, &format!("{by} · Só quem enviou pode excluir."));
    }

    pub(super) fn grid(&mut self, app: &mut App, ui: &mut Ui, r: Rect, view: &View) -> bool {
        let library = &view.soundboard;
        let count = library.sounds.len();
        let caption = format!(
            "{} · {count} {}",
            view.info.name,
            if count == 1 { "som" } else { "sons" }
        );
        let close = panels::header(ui, r, "Soundboard", &caption, 191.);
        if icon_btn(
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
        if button(
            ui,
            rect(r.right() - 181., r.top() + 2., 108., 35.),
            "add-sound",
            ic::PLUS,
            "Adicionar",
            Btn::Main,
        ) {
            self.player = Player::default();
            self.form = Some(Form::add(&self.filter));
        }
        self.tabs(ui, rect(r.left(), r.top() + 55., r.width(), 36.), library);
        self.tiles(
            app,
            ui,
            rect(r.left(), r.top() + 103., r.width(), r.height() - 192.),
            library,
        );
        self.footer(
            app,
            ui,
            rect(r.left(), r.bottom() - 78., r.width(), 78.),
            view,
        );
        close
    }
}
