use super::*;

mod welcome;

fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let mut chars = words.next().unwrap_or_default().chars();
    let first = chars.next().unwrap_or('?');
    let second = words
        .next()
        .and_then(|s| s.chars().next())
        .or_else(|| chars.next());
    std::iter::once(first)
        .chain(second)
        .flat_map(char::to_uppercase)
        .take(2)
        .collect()
}

pub(super) const WIDTH: f32 = 72.;

fn marker(ui: &Ui, c: Pos2, on: bool, hover: bool, unread: bool) {
    let height = if on {
        34.
    } else if hover {
        18.
    } else if unread {
        8.
    } else {
        return;
    };
    bg(
        ui,
        rect(c.x - 36., c.y - height * 0.5, 4., height),
        2,
        if on { LILAC } else { FG },
    );
}

fn tile(ui: &Ui, c: Pos2, info: &Summary, on: bool, hover: bool) {
    let colors = [
        (0x433666, 0xe1d6ff),
        (0x244548, 0xb3f7e5),
        (0x493048, 0xffceec),
        (0x283955, 0xbad8ff),
        (0x4d3830, 0xffd9b8),
        (0x30395e, 0xd1d6ff),
    ];
    let (base, ink) = colors[usize::from(info.server.as_bytes()[0]) % colors.len()];
    let selected = on || hover;
    let b = square(c, 44.);
    bg(
        ui,
        b,
        if selected { 14 } else { 22 },
        if on { VIOLET } else { rgb(base) },
    );
    if hover && !on {
        border(ui, b, 14, LILAC);
    }
    let letters = fit(ui, &initials(&info.name), 36., HEAVY, 15.);
    middle(ui, c, &letters, HEAVY, 15., if on { FG } else { rgb(ink) });
}

enum Hit {
    Select(KeyId),
    Options(usize),
}

impl Desktop {
    pub(super) fn navigation(
        &mut self,
        parent: &mut Ui,
        body: Rect,
        progress: f32,
        open: bool,
    ) -> Rect {
        if progress == 0. {
            return body;
        }
        let r = rect(
            body.left() - WIDTH * (1. - progress),
            body.top(),
            WIDTH,
            body.height(),
        );
        let ui = &mut shell::sliding_panel(parent, "rail", r, progress, open);
        let (x, top, mid) = (r.left(), r.top(), r.center().x);
        bg(ui, r, 0, BASE);

        let c = pos2(mid, top + 30.);
        let home = action(ui, square(c, 48.), "desktop-home");
        let on = self.active.is_none();
        marker(ui, c, on, home.hovered(), false);
        let logo = square(c, 44.);
        app_logo(ui, &self.home.logo, logo);
        if home.hovered() {
            border(ui, logo.expand(1.), 12, LILAC);
        }
        if tip(home, "Início").clicked() {
            self.current_mut().nav = Some(Nav::Home);
        }
        line(
            ui,
            pos2(mid - 18., top + 63.),
            pos2(mid + 18., top + 63.),
            LINE,
        );

        let mut bottom = r.bottom() - 8.;
        if self.active.is_none() {
            self.home_profile(ui, pos2(mid, bottom - 26.));
            bottom -= 62.;
        }
        if icon_btn(
            ui,
            square(pos2(mid, bottom - 17.), 32.),
            "reload-saved",
            ic::ARROW_CLOCKWISE,
            "Atualizar servidores deste PC",
            MUTED,
        ) {
            self.current_mut().nav = Some(Nav::Refresh);
        }
        bottom -= 40.;
        for (i, ico, title, color) in [
            (1, ic::SIGN_IN, "Entrar com convite", GREEN),
            (0, ic::PLUS, "Criar servidor", LILAC),
        ] {
            let c = pos2(mid, bottom - 22.);
            let hit = action(ui, square(c, 44.), ("rail-action", i));
            bg(
                ui,
                square(c, 42.),
                if hit.hovered() { 14 } else { 21 },
                if hit.hovered() {
                    if i == 0 { SELECT } else { rgb(0x244548) }
                } else {
                    PANEL
                },
            );
            glyph(ui, c, ico, 23., color);
            if tip(hit, title).clicked() {
                if i == 0 {
                    self.current_mut().create_peer();
                } else {
                    self.current_mut().join_dialog();
                }
            }
            bottom -= 50.;
        }
        bottom -= 5.;
        line(ui, pos2(mid - 18., bottom), pos2(mid + 18., bottom), LINE);
        if let Some(id) = self.call().filter(|id| Some(*id) != self.active) {
            bottom -= 166.;
            self.call_bar(ui, rect(x + 10., bottom, WIDTH - 20., 156.), id);
        }
        if self.unreadable > 0 {
            bottom -= 34.;
            let c = pos2(mid, bottom + 17.);
            tip(
                ui.interact(
                    square(c, 30.),
                    ui.scope_id().with("unreadable"),
                    Sense::hover(),
                ),
                &format!("{} acesso(s) ilegível(is) neste PC.", self.unreadable),
            );
            glyph(ui, c, ic::WARNING_CIRCLE, 19., GOLD);
        }
        let area = rect(x, top + 68., WIDTH, (bottom - top - 75.).max(0.));
        if let Some(result) = self.servers(ui, area) {
            match result {
                Hit::Select(key) => self.current_mut().nav = Some(Nav::Select(key)),
                Hit::Options(index) => {
                    let info = self.saved[index].clone();
                    let opened = self.open.contains_key(&info.server);
                    let calling = self.call() == Some(info.server);
                    self.current_mut().server_options(info, opened, calling);
                }
            }
        }
        line(ui, r.right_top(), r.right_bottom(), LINE);
        if self.opening.is_some() {
            let painter = ui
                .ctx()
                .layer_painter(LayerId::new(Order::Tooltip, Id::unique("opening")));
            let status = Rect::from_center_size(body.center_top() + vec2(0., 36.), vec2(206., 38.));
            painter.rect_filled(status, 10, SELECT);
            painter.text(
                status.center(),
                Align2::CENTER_CENTER,
                "Abrindo servidor…",
                font(BOLD, 13.),
                FG,
            );
        }
        rect(r.right(), top, body.right() - r.right(), body.height())
    }

    fn home_profile(&mut self, ui: &Ui, c: Pos2) {
        let hit = action(ui, square(c, 50.), "home-settings");
        self.home
            .photo
            .draw(ui, c, 40., self.home.prefs.profile.avatar);
        if hit.hovered() {
            ui.painter().circle_stroke(c, 22., Stroke::new(2., LILAC));
        }
        let gear = c + vec2(14., 14.);
        ui.painter().circle_filled(gear, 11., BASE);
        glyph(ui, gear, ic::GEAR_SIX, 18., FG);
        if tip(
            hit,
            &format!("{} · Configurações do Manga", self.home.prefs.profile.name),
        )
        .clicked()
        {
            self.home.settings_dialog();
        }
    }

    fn servers(&mut self, ui: &mut Ui, area: Rect) -> Option<Hit> {
        // Until a signed grant arrives, a join can be revisited or cancelled,
        // but never appears among the saved identities or their settings.
        let waiting: Vec<Summary> = self
            .open
            .iter()
            .filter_map(|(id, page)| {
                if self.closing.contains_key(id) || self.saved.iter().any(|s| s.server == *id) {
                    return None;
                }
                Some(page.mesh.as_ref()?.view().info)
            })
            .collect();
        if self.saved.is_empty() && waiting.is_empty() {
            return None;
        }
        let mut column = ui.new_child(UiBuilder::new().id_salt("server-column").max_rect(area));
        column.shrink_clip_rect(area);
        column.spacing_mut().item_spacing.y = 0.;
        let mut click = None;
        let reveal = self.reveal.take();
        ScrollArea::vertical()
            .id_salt("server-scroll")
            .auto_shrink([false, false])
            .show(&mut column, |ui| {
                for (i, info) in self.saved.iter().chain(&waiting).enumerate() {
                    let saved = i < self.saved.len();
                    let key = info.server;
                    let (slot, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 54.), Sense::hover());
                    if Some(key) == reveal {
                        ui.scroll_to_rect(slot, None);
                    }
                    if !slot.intersects(area) {
                        continue;
                    }
                    let on = self.active == Some(key);
                    let c = pos2(area.center().x, slot.center().y);
                    let hit = action(ui, square(c, 48.), ("server", key));
                    let hover = hit.hovered();
                    tile(ui, c, info, on, hover);
                    let page = self.open.get(&key);
                    let pending = self.opening.as_ref().and_then(|loading| loading.id) == Some(key);
                    let (status, color) = match page {
                        _ if self.closing.contains_key(&key) => ("Salvando…", GOLD),
                        _ if pending => ("Abrindo…", LILAC),
                        Some(p) if !p.connected => ("Desconectado", CORAL),
                        Some(p) if p.guilds.is_empty() => ("Conectando…", LILAC),
                        Some(p) if p.on_air() => ("Ao vivo", CORAL),
                        Some(p) if p.voice != 0 => ("Em chamada", GREEN),
                        Some(_) => ("Conectado", GREEN),
                        None if info.owner => ("Seu servidor", MUTED),
                        None => ("Salvo neste PC", MUTED),
                    };
                    let count = page.map_or(0, |p| {
                        p.unread
                            .values()
                            .fold(p.direct_unread(), |n, v| n.saturating_add(*v))
                    });
                    marker(ui, c, on, hover, count > 0);
                    if page.is_some() || pending {
                        let dot = c + vec2(16., 16.);
                        ui.painter().circle_filled(dot, 7.5, BASE);
                        ui.painter().circle_filled(dot, 5., color);
                    }
                    if count > 0 {
                        inbox::unread_dot(ui, c + vec2(14., -15.), count);
                    }
                    let short = &key.to_string()[..6];
                    let help = if saved {
                        "\nBotão direito para ver as opções"
                    } else {
                        ""
                    };
                    let hit = tip(
                        hit,
                        &format!("{}  ·  {}  ·  ID {}{}", info.name, status, short, help),
                    );
                    if saved && hit.secondary_clicked() {
                        click = Some(Hit::Options(i));
                    } else if hit.clicked() {
                        click = Some(Hit::Select(key));
                    }
                }
            });
        click
    }

    fn call_bar(&mut self, ui: &Ui, r: Rect, key: KeyId) {
        let page = &self.open[&key];
        let title = page.guild().map(|g| g.name.as_str()).unwrap_or("Servidor");
        let live = page.on_air();
        bg(ui, r, 11, rgb(0x1a2828));
        border(ui, r, 11, rgb(0x28413b));
        let c = pos2(r.center().x, r.top() + 23.);
        let go = icon_btn(
            ui,
            square(c, 36.),
            "back-to-call",
            if live { ic::BROADCAST } else { ic::PHONE_CALL },
            &format!("Voltar à chamada · {title}"),
            if live { CORAL } else { GREEN },
        );
        let mic = page.mic();
        let deaf = page.deaf();
        if icon_btn(
            ui,
            square(c + vec2(0., 37.), 34.),
            "background-mic",
            if mic {
                ic::MICROPHONE
            } else {
                ic::MICROPHONE_SLASH
            },
            &page.mic_tip(),
            if mic { FG } else { CORAL },
        ) {
            page.toggle_mic();
        }
        if icon_btn(
            ui,
            square(c + vec2(0., 74.), 34.),
            "background-sound",
            if deaf {
                ic::SPEAKER_SLASH
            } else {
                ic::HEADPHONES
            },
            "Som da chamada",
            if deaf { CORAL } else { FG },
        ) {
            page.toggle_deaf();
        }
        let leave = icon_btn(
            ui,
            square(c + vec2(0., 111.), 34.),
            "background-disconnect",
            ic::PHONE_DISCONNECT,
            "Sair da chamada",
            CORAL,
        );
        if go {
            self.current_mut().nav = Some(Nav::ReturnToCall);
        }
        if leave {
            self.hang_up(ui.ctx(), key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_labels_preserve_unicode_and_single_word_names() {
        assert_eq!(initials("  café  com leite "), "CC");
        assert_eq!(initials("árvore"), "ÁR");
        assert_eq!(initials("🦊"), "🦊");
        assert_eq!(initials(""), "?");
    }
}
