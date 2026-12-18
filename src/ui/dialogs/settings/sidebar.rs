use super::*;

pub(super) const WIDTH: f32 = 242.;

impl Preferences {
    fn search(&mut self, ui: &mut Ui, r: Rect) -> bool {
        let start = ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F));
        if !self.query.is_empty() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.query.clear();
        }
        bg(ui, r, 9, BASE);
        glyph(
            ui,
            pos2(r.left() + 19., r.center().y),
            ic::MAGNIFYING_GLASS,
            18.,
            MUTED,
        );
        let shortcut = self.query.is_empty();
        let field = Rect::from_min_max(
            r.min + vec2(34., 1.),
            r.max - vec2(if shortcut { 49. } else { 32. }, 1.),
        );
        let response = ui.place(
            field,
            TextEdit::singleline(&mut self.query)
                .id_salt("find-settings")
                .font(font(NORMAL, 13.5))
                .frame(Frame::NONE)
                .desired_width(field.width())
                .align(Align2::LEFT_CENTER)
                .hint_text("Buscar ajustes")
                .char_limit(60)
                .text_color(FG),
        );
        if start {
            response.request_focus();
        }
        border(ui, r, 9, if response.has_focus() { VIOLET } else { LINE });
        if self.query.is_empty() {
            text(
                ui,
                pos2(r.right() - 10., r.center().y),
                Align2::RIGHT_CENTER,
                "Ctrl F",
                BOLD,
                11.5,
                MUTED,
            );
        } else if icon_btn(
            ui,
            square(pos2(r.right() - 17., r.center().y), 26.),
            "reset-search",
            ic::X,
            "Limpar busca",
            SUB,
        ) {
            self.query.clear();
            response.request_focus();
        }
        let query = search_key(&self.query);
        if response.changed() && !query.is_empty() {
            self.network.search(&query);
        }
        if query.is_empty() {
            return true;
        }
        let Some(first) = Page::first(&query) else {
            return false;
        };
        if response.changed() || !self.page.matches(&query) {
            self.page = first;
        }
        // Match TextEdit's keyboard target even if the OS moved focus after
        // queuing a key event for this window.
        if ui.memory(|m| m.has_focus(response.id)) {
            let forward = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown));
            let back = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp));
            if forward || back {
                let hits: Vec<_> = Page::ALL
                    .into_iter()
                    .filter(|p| p.matches(&query))
                    .collect();
                let at = hits.iter().position(|p| *p == self.page).unwrap_or(0);
                self.page = hits[(at + if back { hits.len() - 1 } else { 1 }) % hits.len()];
            }
        }
        if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            self.query.clear();
        }
        true
    }

    pub(super) fn sidebar(&mut self, app: &App, ui: &mut Ui, r: Rect) -> bool {
        let (x, y, w) = (r.left() + 18., r.top(), WIDTH - 36.);
        let side = rect(r.left(), y, WIDTH, r.height());
        ui.painter().rect_filled(
            side,
            CornerRadius {
                nw: 16,
                sw: 16,
                ne: 0,
                se: 0,
            },
            BODY,
        );
        line(ui, side.right_top(), side.right_bottom(), LINE);
        glyph(ui, pos2(x + 16., y + 37.), ic::GEAR_SIX, 23., LILAC);
        text(
            ui,
            pos2(x + 37., y + 37.),
            Align2::LEFT_CENTER,
            "Configurações",
            HEAVY,
            19.,
            FG,
        );
        let found = self.search(ui, rect(x, y + 68., w, CONTROL_HEIGHT));
        let query = search_key(&self.query);
        let mut top = y + 118.;
        let step = ((r.height() - 285.) / Page::ALL.len() as f32).clamp(28., 39.);
        if !query.is_empty() {
            caption(ui, x + 9., top + 8., "RESULTADOS");
            top += 25.;
        }
        for page in Page::ALL.into_iter().filter(|p| p.matches(&query)) {
            if query.is_empty()
                && let Some(group) = page.group()
            {
                if page != Page::Profile {
                    top += 8.;
                }
                caption(ui, x + 9., top + 10., group);
                top += 26.;
            }
            let item = rect(x, top, w, step - 3.);
            let a = action(ui, item, ("prefs-page", page.title()));
            if a.clicked() {
                self.page = page;
                self.query.clear();
                ui.ctx().request_repaint();
            }
            let current = page == self.page && found;
            let active = transition(ui.ctx(), a.id.with("active"), current, 0.16);
            let hover = transition(ui.ctx(), a.id.with("hover"), a.hovered(), 0.11);
            let base = BODY.lerp_to_gamma(FIELD, hover);
            bg(ui, item, 8, base.lerp_to_gamma(SELECT, active));
            let color = SUB.lerp_to_gamma(FG, hover).lerp_to_gamma(LILAC, active);
            glyph(ui, pos2(x + 22., item.center().y), page.icon(), 20., color);
            strong(
                ui,
                pos2(x + 43., item.center().y),
                page.title(),
                if page == Page::Storage { 12.6 } else { 14. },
                color.lerp_to_gamma(FG, active),
            );
            if active > 0. {
                bg(
                    ui,
                    rect(item.right() - 10., item.center().y - 8., 3., 16.),
                    2,
                    LILAC.gamma_multiply(active),
                );
            }
            top += step;
        }
        if !found {
            label(ui, pos2(x + 9., top + 14.), "Nenhum resultado", 13., MUTED);
        }
        let foot = r.bottom() - 36.;
        line(ui, pos2(x, foot - 31.), pos2(x + w, foot - 31.), LINE);
        let global = self.page.global() || app.mesh.is_none();
        let name = if global {
            "Manga"
        } else {
            app.guild().map_or("Servidor", |g| g.name.as_str())
        };
        if global {
            app_logo(ui, &app.logo, square(pos2(x + 22., foot), 34.));
        } else {
            app.photo
                .draw(ui, pos2(x + 22., foot), 36., app.prefs.profile.avatar);
        }
        strong(
            ui,
            pos2(x + 50., foot - 9.),
            &fit(ui, name, w - 50., BOLD, 13.5),
            13.5,
            FG,
        );
        label(
            ui,
            pos2(x + 50., foot + 10.),
            if self.page.global() {
                "Neste computador"
            } else if global {
                "Padrão do aplicativo"
            } else {
                "Neste servidor"
            },
            12.,
            MUTED,
        );
        found
    }
}
