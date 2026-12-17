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

fn tile(ui: &Ui, c: Pos2, info: &Summary, on: bool) {
    let colors = [
        (0x433666, 0xe1d6ff),
        (0x244548, 0xb3f7e5),
        (0x493048, 0xffceec),
        (0x283955, 0xbad8ff),
        (0x4d3830, 0xffd9b8),
        (0x30395e, 0xd1d6ff),
    ];
    let (base, ink) = colors[usize::from(info.server.as_bytes()[0]) % colors.len()];
    let b = square(c, 36.);
    bg(ui, b, 11, if on { VIOLET } else { rgb(base) });
    let letters = fit(ui, &initials(&info.name), 32., HEAVY, 13.);
    middle(ui, c, &letters, HEAVY, 13., if on { FG } else { rgb(ink) });
}

enum Hit {
    Select(KeyId),
    Options(usize),
}

impl Desktop {
    pub(super) fn navigation(&mut self, ui: &mut Ui, body: Rect) -> Rect {
        let page = self.current();
        if page.compact && page.connected && !page.guilds.is_empty() {
            return body;
        }
        let narrow = self.active.is_some()
            && body.width() < 1080.
            && page.chat_open
            && page
                .channel(page.focus)
                .is_some_and(|c| c.kind == Kind::Voice)
            && self.call().is_none_or(|id| self.active == Some(id));
        let w = if narrow {
            68.
        } else if self.active.is_none() {
            (body.width() * 0.213).clamp(238., 284.)
        } else {
            (body.width() * 0.16).clamp(198., 238.)
        };
        let r = rect(body.left(), body.top(), w, body.height());
        let (x, top, end) = (r.left(), r.top(), r.bottom());
        bg(ui, r, 0, BASE);
        let home = rect(x + 9., top + 6., w - 18., 46.);
        let hit = action(ui, home, "desktop-home");
        if self.active.is_none() || hit.hovered() {
            bg(
                ui,
                home,
                11,
                if self.active.is_none() { SELECT } else { FIELD },
            );
        }
        let c = pos2(x + 34., home.center().y);
        art(ui, &self.home.logo, square(c, 31.), 10, full_uv());
        if !narrow {
            strong(ui, c + vec2(29., 0.), "Início", 15., FG);
            if self.active.is_none() {
                glyph(
                    ui,
                    home.right_center() - vec2(21., 0.),
                    ic::HOUSE,
                    17.,
                    LILAC,
                );
            }
        }
        if tip(hit, "Início").clicked() {
            self.current_mut().nav = Some(Nav::Home);
        }
        line(
            ui,
            pos2(x + 14., top + 63.),
            pos2(r.right() - 14., top + 63.),
            LINE,
        );
        let y = top + 88.;
        if !narrow {
            text(
                ui,
                pos2(x + 18., y),
                Align2::LEFT_CENTER,
                "SERVIDORES",
                HEAVY,
                11.,
                MUTED,
            );
        }
        let x_reload = if narrow {
            r.center().x
        } else {
            r.right() - 26.
        };
        if icon_btn(
            ui,
            square(pos2(x_reload, y), 28.),
            "reload-saved",
            ic::ARROW_CLOCKWISE,
            "Atualizar servidores deste PC",
            MUTED,
        ) {
            self.current_mut().nav = Some(Nav::Refresh);
        }
        let mut bottom = end - 12.;
        if self.active.is_none() {
            bottom -= 60.;
            self.home_profile(ui, rect(x + 9., bottom + 3., w - 18., 56.));
            bottom -= 14.;
        }
        let bg_call = self.call().filter(|id| Some(*id) != self.active);
        if let Some(id) = bg_call {
            bottom -= 113.;
            self.call_bar(ui, rect(x + 10., bottom, w - 20., 103.), id);
        }
        for (i, ico, title) in [
            (1, ic::SIGN_IN, "Entrar com convite"),
            (0, ic::PLUS, "Criar servidor"),
        ] {
            bottom -= 43.;
            let b = rect(x + 10., bottom, w - 20., 38.);
            let hit = action(ui, b, ("rail-action", i));
            let col = if i == 0 { LILAC } else { SUB };
            if hit.hovered() {
                bg(ui, b, 9, FIELD);
            }
            glyph(ui, pos2(x + 34., b.center().y), ico, 20., col);
            if !narrow {
                strong(ui, pos2(x + 54., b.center().y), title, 13.4, col);
            }
            if tip(hit, title).clicked() {
                if i == 0 {
                    self.current_mut().create_peer();
                } else {
                    self.current_mut().join_dialog();
                }
            }
        }
        bottom -= 10.;
        line(
            ui,
            pos2(x + 14., bottom),
            pos2(r.right() - 14., bottom),
            LINE,
        );
        if self.unreadable > 0 {
            bottom -= if narrow { 35. } else { 52. };
            let msg = format!("{} acesso(s) ilegível(is) neste PC.", self.unreadable);
            let b = rect(x + 12., bottom, w - 24., 32.);
            tip(
                ui.interact(b, ui.scope_id().with("unreadable"), Sense::hover()),
                &msg,
            );
            glyph(
                ui,
                pos2(x + 32., bottom + 18.),
                ic::WARNING_CIRCLE,
                19.,
                GOLD,
            );
            if !narrow {
                paragraph(
                    ui,
                    rect(x + 50., bottom + 4., w - 62., 43.),
                    &msg,
                    12.5,
                    GOLD,
                );
            }
        }
        let area = rect(x + 7., top + 109., w - 14., bottom - top - 117.);
        if let Some(result) = self.servers(ui, area, narrow) {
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
        rect(r.right(), top, body.width() - w, body.height())
    }

    fn home_profile(&mut self, ui: &Ui, r: Rect) {
        let hit = action(ui, r, "home-settings");
        if hit.hovered() {
            bg(ui, r, 10, FIELD);
        }
        let c = r.left_center() + vec2(25., 0.);
        avatar(ui, c, 36., self.home.prefs.profile.avatar);
        strong(
            ui,
            c + vec2(28., -9.),
            &fit(
                ui,
                &self.home.prefs.profile.name,
                r.width() - 107.,
                BOLD,
                14.,
            ),
            14.,
            FG,
        );
        label(ui, c + vec2(28., 10.), "Configurações", 12., MUTED);
        glyph(ui, r.right_center() - vec2(22., 0.), ic::GEAR_SIX, 21., SUB);
        if hit.clicked() {
            self.home.settings_dialog();
        }
    }

    fn servers(&mut self, ui: &mut Ui, area: Rect, narrow: bool) -> Option<Hit> {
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
        if self.saved.is_empty() && waiting.is_empty() && !narrow {
            let hint = rect(area.left() + 10., area.top() + 5., area.width() - 20., 70.);
            paragraph(
                ui,
                hint,
                "Crie um servidor ou use um convite. O acesso fica salvo aqui.",
                13.,
                MUTED,
            );
            return None;
        }
        let mut column = ui.new_child(UiBuilder::new().id_salt("server-column").max_rect(area));
        column.set_clip_rect(area);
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
                        ui.allocate_exact_size(vec2(ui.available_width(), 59.), Sense::hover());
                    if Some(key) == reveal {
                        ui.scroll_to_rect(slot, None);
                    }
                    if !slot.intersects(area) {
                        continue;
                    }
                    let row = slot.shrink2(vec2(1., 2.5));
                    let on = self.active == Some(key);
                    let mut main = row;
                    if !narrow && saved {
                        main.max.x -= 31.;
                    }
                    let hit = action(ui, main, ("server", key));
                    let hover = ui.rect_contains_pointer(row);
                    if on || hover {
                        bg(ui, row, 11, if on { SELECT } else { FIELD });
                    }
                    if on {
                        bg(
                            ui,
                            rect(row.left() + 1., row.center().y - 11., 3., 22.),
                            2,
                            LILAC,
                        );
                    }
                    let c = if narrow {
                        row.center()
                    } else {
                        row.left_center() + vec2(27., 0.)
                    };
                    tile(ui, c, info, on);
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
                    if page.is_some() || pending {
                        let dot = c + vec2(13., 13.);
                        ui.painter()
                            .circle_filled(dot, 6.5, if on { SELECT } else { BASE });
                        ui.painter().circle_filled(dot, 4., color);
                    }
                    let short = &key.to_string()[..6];
                    let duplicate = self
                        .saved
                        .iter()
                        .any(|s| s.server != key && s.name.eq_ignore_ascii_case(&info.name));
                    let subtitle = if duplicate {
                        format!("ID {short}")
                    } else {
                        status.to_owned()
                    };
                    let mut options = false;
                    if !narrow {
                        let max = row.width() - 85.;
                        strong(
                            ui,
                            c + vec2(28., -9.),
                            &fit(ui, &info.name, max, BOLD, 14.),
                            14.,
                            FG,
                        );
                        label(
                            ui,
                            c + vec2(28., 11.),
                            &fit(ui, &subtitle, max, NORMAL, 11.7),
                            11.7,
                            color,
                        );
                        if !saved {
                            glyph(
                                ui,
                                row.right_center() - vec2(16., 0.),
                                ic::ARROW_RIGHT,
                                17.,
                                SUB,
                            );
                        } else {
                            let more = square(row.right_center() - vec2(16., 0.), 29.);
                            let menu = action(ui, more, ("server-actions", key));
                            if count > 0 && !hover {
                                inbox::unread_dot(ui, more.center(), count);
                            } else {
                                glyph(
                                    ui,
                                    more.center(),
                                    ic::DOTS_THREE,
                                    19.,
                                    if menu.hovered() { FG } else { SUB },
                                );
                            }
                            options = tip(menu, "Opções do servidor").clicked();
                        }
                    } else if count > 0 {
                        inbox::unread_dot(ui, c + vec2(13., -12.), count);
                    }
                    let hit = tip(
                        hit,
                        &format!("{}  ·  {}  ·  ID {}", info.name, status, short),
                    );
                    if saved && (options || hit.secondary_clicked()) {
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
        let go = action(ui, rect(r.left(), r.top(), r.width(), 58.), "back-to-call");
        let x = r.left() + 12.;
        let y = r.top() + 19.;
        strong(
            ui,
            pos2(x, y),
            if live { "Transmitindo" } else { "Em chamada" },
            13.5,
            if live { CORAL } else { GREEN },
        );
        glyph(ui, pos2(r.right() - 19., y), ic::ARROW_UP_RIGHT, 16., GREEN);
        label(
            ui,
            pos2(x, y + 21.),
            &fit(ui, title, r.width() - 24., NORMAL, 12.5),
            12.5,
            SUB,
        );
        let mic = page.mic();
        let deaf = page.deaf();
        let y = r.bottom() - 25.;
        let left = pos2(r.center().x - 52., y);
        if icon_btn(
            ui,
            square(left, 34.),
            "background-mic",
            if mic {
                ic::MICROPHONE
            } else {
                ic::MICROPHONE_SLASH
            },
            "Microfone da chamada",
            if mic { FG } else { CORAL },
        ) {
            page.toggle_mic();
        }
        if icon_btn(
            ui,
            square(left + vec2(52., 0.), 34.),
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
            square(left + vec2(104., 0.), 34.),
            "background-disconnect",
            ic::PHONE_DISCONNECT,
            "Sair da chamada",
            CORAL,
        );
        if tip(go, "Voltar à chamada").clicked() {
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
