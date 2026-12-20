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

const GAP: f32 = 11.;
const TILE: f32 = 38.;

fn server_mark(ui: &Ui, r: Rect, info: &Summary, selected: bool, icon: u8) {
    let (ink, base) = avatar_colors(info.server.as_bytes()[0]);
    let fill = if selected { accent_fill() } else { base };
    bg(ui, r, 10, fill);
    bg(ui, r.shrink(1.), 9, Color32::from_white_alpha(14));
    if icon != 0 {
        solid(ui, r.center(), room_symbol(icon), r.height() * 0.62, FG);
    } else {
        let letters = fit(ui, &initials(&info.name), r.width() - 4., HEAVY, 14.);
        middle(
            ui,
            r.center(),
            &letters,
            HEAVY,
            14.,
            if selected {
                FG
            } else {
                ink.lerp_to_gamma(FG, 0.5)
            },
        );
    }
    border(ui, r, 10, rim());
}

enum Hit {
    Select(KeyId),
    Options(usize),
    Menu,
    Refresh,
}

impl Desktop {
    pub(super) fn navigation(&mut self, ui: &mut Ui, bar: Rect, body: Rect) {
        let c = bar.left_center();
        let mut x = bar.left() + 14.;
        let y = c.y;
        let brand = if bar.width() < 620. { 112. } else { 135. };
        let home = action(ui, rect(x - 4., y - 22., brand, 44.), "desktop-home");
        if home.hovered() {
            bg(ui, home.rect, 11, Color32::from_white_alpha(18));
        }
        app_logo(ui, &self.home.logo, square(pos2(x + 18., y), 36.));
        text(
            ui,
            pos2(x + 47., y),
            Align2::LEFT_CENTER,
            "Manga",
            DISPLAY,
            19.,
            FG,
        );
        if tip(home, tr("Início")).clicked() {
            self.current_mut().nav = Some(Nav::Home);
        }
        x += brand + 3.;
        line(ui, pos2(x, y - 18.), pos2(x, y + 18.), rim());
        x += 16.;
        let mut end = bar.right();
        if let Some(key) = self.call().filter(|key| Some(*key) != self.active) {
            end -= 150.;
            self.call_bar(ui, rect(end, y - 19., 146., 38.), key);
            end -= 8.;
        }
        let area = rect(x, bar.top(), end - x - 157., bar.height());
        let (hit, next) = self.servers(ui, area);
        if let Some(hit) = hit {
            match hit {
                Hit::Select(key) => self.current_mut().nav = Some(Nav::Select(key)),
                Hit::Options(index) => {
                    let info = self.saved[index].clone();
                    let opened = self.open.contains_key(&info.server);
                    let calling = self.call() == Some(info.server);
                    self.current_mut().server_options(info, opened, calling);
                }
                Hit::Menu => self.current_mut().dialog = Some(Dialog::ServerMenu),
                Hit::Refresh => self.current_mut().nav = Some(Nav::Refresh),
            }
        }
        x = next;
        for (i, ico, title) in [
            (0, ic::PLUS, tr("Criar servidor")),
            (1, ic::SIGN_IN, tr("Entrar com convite")),
        ] {
            let r = rect(x, y - TILE / 2., TILE, TILE);
            let hit = action(ui, r, ("rail-action", i));
            bg(
                ui,
                r,
                11,
                if hit.hovered() {
                    accent_surface()
                } else {
                    Color32::from_white_alpha(18)
                },
            );
            border(ui, r, 11, rim());
            glyph(ui, r.center(), ico, 21., FG);
            if tip(hit, title).clicked() {
                if i == 0 {
                    self.current_mut().create_peer();
                } else {
                    self.current_mut().join_dialog();
                }
            }
            x += TILE + GAP;
        }
        if self.opening.is_some() {
            let painter = ui
                .ctx()
                .layer_painter(LayerId::new(Order::Tooltip, Id::unique("opening")));
            let status = Rect::from_center_size(body.center_top() + vec2(0., 36.), vec2(206., 38.));
            painter.rect_filled(status, 10, accent_surface());
            painter.text(
                status.center(),
                Align2::CENTER_CENTER,
                tr("Abrindo servidor…"),
                font(BOLD, 13.),
                FG,
            );
        }
    }

    fn servers(&mut self, ui: &mut Ui, area: Rect) -> (Option<Hit>, f32) {
        // Unconfirmed joins stay out of saved membership options.
        let waiting: Vec<_> = self
            .open
            .iter()
            .filter_map(|(id, page)| {
                if self.closing.contains_key(id) || self.saved.iter().any(|s| s.server == *id) {
                    return None;
                }
                Some(page.mesh.as_ref()?.view().info)
            })
            .collect();
        let entries: Vec<_> = self.saved.iter().chain(&waiting).collect();
        let available = area.width();
        let selected = self.active;
        let y = area.center().y;
        let target = entries.iter().find(|s| Some(s.server) == selected);
        let active_width = target.map_or(TILE, |s| {
            (width(ui, &s.name, HEAVY, 14.) + 80.)
                .clamp(112., 206.)
                .min(available.max(TILE))
        });
        let wanted = entries
            .iter()
            .map(|s| {
                if Some(s.server) == selected {
                    active_width
                } else {
                    TILE
                }
            })
            .sum::<f32>()
            + GAP * entries.len().saturating_sub(1) as f32;
        let overflow = wanted > available;
        let mut sx = area.left();
        let mut result = None;
        // Keep the selected server on screen even with dozens of saved rooms.
        // The all-servers popup provides keyboard access and long names.
        for (i, info) in entries
            .iter()
            .enumerate()
            .filter(|(_, s)| Some(s.server) == selected)
            .chain(
                entries
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| Some(s.server) != selected),
            )
        {
            let key = info.server;
            let on = Some(key) == selected;
            let w = if on { active_width } else { TILE };
            if sx + w > area.right() + 0.1 {
                break;
            }
            let rect = rect(sx, y - TILE / 2., w, TILE);
            let hit = action(ui, rect, ("server", key));
            tab_state(&hit, &info.name, on);
            #[cfg(debug_assertions)]
            {
                qa::target(format!("server-{}", i + 1), hit.rect.center());
                if on {
                    qa::target("active-server", hit.rect.center());
                }
            }
            let page = self.open.get(&key);
            let icon = page.and_then(App::guild).map_or(info.icon, |g| g.icon);
            let hot = transition(
                ui.ctx(),
                hit.id.with("hover"),
                hit.hovered() || hit.has_focus(),
                0.14,
            );
            if on {
                bg(
                    ui,
                    rect,
                    12,
                    accent_surface().lerp_to_gamma(accent_fill(), hot * 0.4),
                );
                border(ui, rect, 12, accent_ink().gamma_multiply(0.68));
                server_mark(
                    ui,
                    square(rect.left_center() + vec2(20., 0.), 31.),
                    info,
                    true,
                    icon,
                );
                let server = page
                    .and_then(App::guild)
                    .map_or(info.name.as_str(), |g| g.name.as_str());
                text(
                    ui,
                    pos2(sx + 44., y),
                    Align2::LEFT_CENTER,
                    &fit(ui, server, w - 72., HEAVY, 14.),
                    HEAVY,
                    14.,
                    FG,
                );
                glyph(
                    ui,
                    rect.right_center() - vec2(16., 0.),
                    ic::CARET_DOWN,
                    15.,
                    FG,
                );
            } else {
                server_mark(ui, rect, info, false, icon);
                if hot > 0. {
                    border(ui, rect.expand(1.5), 12, accent_ink().gamma_multiply(hot));
                }
            }
            let pending = self.opening.as_ref().and_then(|p| p.id) == Some(key);
            let (status, color) = match page {
                _ if self.closing.contains_key(&key) => (tr("Salvando…"), GOLD),
                _ if pending => (tr("Abrindo…"), accent_ink()),
                Some(p) if !p.connected => (tr("Desconectado"), CORAL),
                Some(p) if p.guilds.is_empty() => (tr("Conectando…"), accent_ink()),
                Some(p) if p.on_air() => (tr("Ao vivo"), CORAL),
                Some(p) if p.voice != 0 => (tr("Em chamada"), GREEN),
                Some(_) => (tr("Conectado"), GREEN),
                None if info.owner => (tr("Seu servidor"), MUTED),
                None => (tr("Salvo neste PC"), MUTED),
            };
            let unread = page.map_or(0, |p| {
                p.unread
                    .values()
                    .fold(p.direct_unread(), |n, v| n.saturating_add(*v))
            });
            if !on && (page.is_some() || pending) {
                let dot = rect.right_bottom() - vec2(4., 4.);
                ui.painter().circle_filled(dot, 6., BASE);
                ui.painter().circle_filled(dot, 4., color);
            }
            if unread > 0 {
                inbox::unread_dot(ui, rect.right_top() + vec2(-4., 5.), unread);
            }
            let is_saved = i < self.saved.len();
            let extra = if is_saved {
                tr(" · Botão direito para ver as opções")
            } else {
                ""
            };
            let hit = tip(
                hit,
                &format!(
                    "{} · {} · ID {}{}",
                    info.name,
                    status,
                    &key.to_string()[..6],
                    extra
                ),
            );
            if is_saved && hit.secondary_clicked() {
                result = Some(Hit::Options(i));
            } else if hit.clicked() {
                result = Some(if on && page.and_then(App::guild).is_some() {
                    Hit::Menu
                } else {
                    Hit::Select(key)
                });
            }
            sx += w + GAP;
        }
        self.reveal = None;
        let more = action(ui, square(pos2(sx + 16., y), 32.), "all-servers");
        if more.hovered() || more.has_focus() {
            bg(ui, more.rect, 10, OVER);
        }
        glyph(
            ui,
            more.rect.center(),
            if self.unreadable > 0 {
                ic::WARNING_CIRCLE
            } else if overflow {
                ic::SQUARES_FOUR
            } else {
                ic::DOTS_THREE
            },
            19.,
            if self.unreadable > 0 { GOLD } else { SUB },
        );
        let more = tip(more, tr("Servidores neste PC"));
        Popup::menu(&more)
            .width(336.)
            .gap(8.)
            .frame(frosted_frame(16).inner_margin(12))
            .show(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(312., 38.), Sense::hover());
                strong(
                    ui,
                    r.left_center() + vec2(6., 0.),
                    tr("Servidores neste PC"),
                    15.,
                    FG,
                );
                if icon_btn(
                    ui,
                    square(r.right_center() - vec2(16., 0.), 30.),
                    "reload-saved",
                    ic::ARROW_CLOCKWISE,
                    tr("Atualizar servidores deste PC"),
                    SUB,
                ) {
                    result = Some(Hit::Refresh);
                }
                if self.unreadable > 0 {
                    let (r, _) = ui.allocate_exact_size(vec2(312., 38.), Sense::hover());
                    label(
                        ui,
                        r.left_center(),
                        &interpolate("{} acesso(s) ilegível(is) neste PC.", &[&self.unreadable]),
                        12.5,
                        GOLD,
                    );
                }
                if entries.is_empty() {
                    let (r, _) = ui.allocate_exact_size(vec2(312., 40.), Sense::hover());
                    label(
                        ui,
                        r.left_center(),
                        tr("Crie um servidor ou entre com um convite."),
                        13.,
                        SUB,
                    );
                }
                ScrollArea::vertical()
                    .id_salt("server-scroll")
                    .max_height(350.)
                    .show(ui, |ui| {
                        for (i, info) in entries.iter().enumerate() {
                            let (row, _) = ui.allocate_exact_size(vec2(312., 48.), Sense::hover());
                            if !ui.is_rect_visible(row) {
                                continue;
                            }
                            let open = action(
                                ui,
                                row.with_max_x(row.right() - 40.),
                                ("recent", info.server),
                            );
                            if open.hovered() || Some(info.server) == selected {
                                bg(ui, row, 10, accent_surface());
                            }
                            server_mark(
                                ui,
                                square(row.left_center() + vec2(24., 0.), 32.),
                                info,
                                Some(info.server) == selected,
                                info.icon,
                            );
                            strong(
                                ui,
                                row.left_center() + vec2(50., 0.),
                                &fit(ui, &info.name, 217., BOLD, 14.),
                                14.,
                                FG,
                            );
                            if tip(open, &info.name).clicked() {
                                result = Some(Hit::Select(info.server));
                            }
                            if i < self.saved.len()
                                && icon_btn(
                                    ui,
                                    square(row.right_center() - vec2(20., 0.), 33.),
                                    &format!("options-{i}"),
                                    ic::DOTS_THREE,
                                    tr("Opções do servidor"),
                                    SUB,
                                )
                            {
                                result = Some(Hit::Options(i));
                            }
                        }
                    });
                if result.is_some() {
                    ui.close();
                }
            });
        (result, sx + 39.)
    }

    fn call_bar(&mut self, ui: &Ui, r: Rect, key: KeyId) {
        let page = &self.open[&key];
        let title = page
            .guild()
            .map(|g| g.name.as_str())
            .unwrap_or(tr("Servidor"));
        let live = page.on_air();
        bg(ui, r, 11, Color32::from_rgba_unmultiplied(24, 82, 82, 155));
        border(ui, r, 11, rim());
        let c = pos2(r.left() + 20., r.center().y);
        let go = icon_btn(
            ui,
            square(c, 36.),
            "back-to-call",
            if live { ic::BROADCAST } else { ic::PHONE_CALL },
            &interpolate("Voltar à chamada · {title}", &[&title]),
            if live { CORAL } else { GREEN },
        );
        let mic = page.mic();
        let deaf = page.deaf();
        if icon_btn(
            ui,
            square(c + vec2(36., 0.), 34.),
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
            square(c + vec2(72., 0.), 34.),
            "background-sound",
            if deaf {
                ic::SPEAKER_SLASH
            } else {
                ic::HEADPHONES
            },
            tr("Som da chamada"),
            if deaf { CORAL } else { FG },
        ) {
            page.toggle_deaf();
        }
        let leave = icon_btn(
            ui,
            square(c + vec2(108., 0.), 34.),
            "background-disconnect",
            ic::PHONE_DISCONNECT,
            tr("Sair da chamada"),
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
