use super::*;

mod welcome;

const GAP: f32 = 11.;
const TILE: f32 = 38.;

enum Hit {
    Select(KeyId),
    Options(usize),
    Menu(Pos2),
    Create,
    Join,
    Home,
    Refresh,
}

impl Desktop {
    pub(super) fn navigation(&mut self, ui: &mut Ui, bar: Rect, body: Rect) {
        let logo = square(bar.left_center() + vec2(32., 0.), 36.);
        let y = logo.center().y;
        let home = action(ui, logo.expand(4.), "desktop-home");
        home.widget_info(|| {
            WidgetInfo::labeled(
                Role::Button,
                ui.is_enabled(),
                format!("Manga · {}", tr("Início")),
            )
        });
        if home.hovered() || home.has_focus() {
            bg(ui, home.rect, 11, glass(tones().field, 195));
        }
        app_logo(ui, &self.home.logo, logo);
        if home.has_focus() {
            border(ui, home.rect, 11, accent_ink());
        }
        if tip(home, tr("Início")).clicked() {
            self.current_mut().nav = Some(Nav::Home);
        }
        let divider = logo.right() + GAP;
        line(
            ui,
            pos2(divider, logo.top()),
            pos2(divider, logo.bottom()),
            rim(),
        );
        let mut x = divider + GAP;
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
                    let mut info = self.saved[index].clone();
                    let opened = self.open.get(&info.server);
                    if let Some(guild) = opened.and_then(App::guild) {
                        info.name.clone_from(&guild.name);
                        info.icon = guild.icon;
                        info.photo.clone_from(&guild.photo);
                    }
                    let opened = opened.is_some();
                    let calling = self.call() == Some(info.server);
                    self.current_mut().server_options(info, opened, calling);
                }
                Hit::Menu(anchor) => self.current_mut().dialog = Some(Dialog::ServerMenu(anchor)),
                Hit::Create => self.current_mut().create_peer(),
                Hit::Join => self.current_mut().join_dialog(),
                Hit::Home => self.current_mut().nav = Some(Nav::Home),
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
                    glass(tones().field, 195)
                },
            );
            border(ui, r, 11, rim());
            glyph(ui, r.center(), ico, 21., tones().fg);
            if tip(hit, title).clicked() {
                if i == 0 {
                    self.current_mut().create_peer();
                } else {
                    self.current_mut().join_dialog();
                }
            }
            x += TILE + GAP;
        }
        if self.active.is_some() {
            self.current_mut()
                .travel_bar(ui, rect(x, bar.top(), end - x, bar.height()));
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
                tones().fg,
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
        self.server_icons.begin_frame();
        let available = area.width();
        let selected = self.active;
        let y = area.center().y;
        let target = entries.iter().find(|s| Some(s.server) == selected);
        let active_width = target.map_or(TILE, |s| {
            let server = self
                .open
                .get(&s.server)
                .and_then(App::guild)
                .map_or(&s.name, |g| &g.name);
            (width(ui, server, HEAVY, 14.) + 80.)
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
        let mut selector = None;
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
            let page = self.open.get(&key);
            let live = page.and_then(App::guild);
            let server = live.map_or(&info.name, |g| &g.name);
            tab_state(&hit, server, on);
            #[cfg(debug_assertions)]
            {
                qa::target(format!("server-{}", i + 1), hit.rect.center());
                if on {
                    qa::target("active-server", hit.rect.center());
                }
            }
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
                self.server_icons.draw(
                    ui,
                    &self.home.art,
                    square(rect.left_center() + vec2(20., 0.), 31.),
                    info,
                    live,
                );
                text(
                    ui,
                    pos2(sx + 44., y),
                    Align2::LEFT_CENTER,
                    &fit(ui, server, w - 72., HEAVY, 14.),
                    HEAVY,
                    14.,
                    tones().fg,
                );
                glyph(
                    ui,
                    rect.right_center() - vec2(16., 0.),
                    ic::CARET_DOWN,
                    15.,
                    tones().fg,
                );
            } else {
                self.server_icons.draw(ui, &self.home.art, rect, info, live);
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
                None if info.owner => (tr("Seu servidor"), tones().muted),
                None => (tr("Salvo neste PC"), tones().muted),
            };
            let unread = page.map_or(0, |p| {
                p.unread.values().fold(
                    p.direct_unread().saturating_add(p.due_reminders()),
                    |n, v| n.saturating_add(*v),
                )
            });
            if !on && (page.is_some() || pending) {
                let dot = rect.right_bottom() - vec2(4., 4.);
                ui.painter().circle_filled(dot, 6., tones().base);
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
                    server,
                    status,
                    &key.to_string()[..6],
                    extra
                ),
            );
            if is_saved && hit.secondary_clicked() {
                result = Some(Hit::Options(i));
            } else if on {
                selector = Some(hit);
            } else if hit.clicked() {
                result = Some(Hit::Select(key));
            }
            sx += w + GAP;
        }
        self.reveal = None;
        let more = selector.unwrap_or_else(|| {
            let more = action(ui, square(pos2(sx + 16., y), 32.), "all-servers");
            if more.hovered() || more.has_focus() {
                bg(ui, more.rect, 10, tones().over);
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
                if self.unreadable > 0 {
                    GOLD
                } else {
                    tones().sub
                },
            );
            sx += 39.;
            tip(more, tr("Servidores neste PC"))
        });
        let anchor = more.rect.left_bottom() + vec2(0., 10.);
        Popup::menu(&more)
            .width(336.)
            .gap(10.)
            .frame(frosted_frame(16).inner_margin(12))
            .show(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(312., 38.), Sense::hover());
                glyph(
                    ui,
                    r.left_center() + vec2(12., 0.),
                    ic::SQUARES_FOUR,
                    17.,
                    accent_ink(),
                );
                strong(
                    ui,
                    r.left_center() + vec2(32., 0.),
                    tr("Servidores neste PC"),
                    16.,
                    tones().fg,
                );
                if icon_btn(
                    ui,
                    square(r.right_center() - vec2(16., 0.), 30.),
                    "close-servers",
                    ic::X,
                    tr("Fechar   Esc"),
                    tones().sub,
                ) {
                    ui.close();
                }
                if self.unreadable > 0
                    && icon_btn(
                        ui,
                        square(r.right_center() - vec2(48., 0.), 28.),
                        "reload-saved",
                        ic::ARROW_CLOCKWISE,
                        tr("Atualizar servidores deste PC"),
                        tones().sub,
                    )
                {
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
                        tones().sub,
                    );
                }
                ScrollArea::vertical()
                    .id_salt("server-scroll")
                    .max_height(
                        (ui.ctx().content_rect().height() - anchor.y - 240.).clamp(66., 350.),
                    )
                    .show(ui, |ui| {
                        for (i, info) in entries.iter().enumerate() {
                            let (row, _) = ui.allocate_exact_size(vec2(312., 60.), Sense::hover());
                            if !ui.is_rect_visible(row) {
                                continue;
                            }
                            let open = action(
                                ui,
                                row.with_max_x(row.right() - 40.),
                                ("recent", info.server),
                            );
                            if open.hovered() || open.has_focus() || Some(info.server) == selected {
                                bg(ui, row, 10, accent_surface());
                            }
                            let page = self.open.get(&info.server);
                            let live = page.and_then(App::guild);
                            let current = Some(info.server) == selected;
                            if current {
                                border(ui, row, 10, accent_ink().gamma_multiply(0.65));
                            }
                            let status = match page {
                                Some(p) if p.connected && p.voice != 0 => {
                                    let room = p.channel(p.voice).map_or("", |c| c.name.as_str());
                                    format!("{} · {}", room, tr("Voz conectada"))
                                }
                                Some(p) if p.connected && live.is_some() => {
                                    interpolate("P2P · {} online", &[&p.online.len()])
                                }
                                Some(p) if p.connected => tr("Conectando…").into(),
                                _ => tr("Desconectado").into(),
                            };
                            let server = live.map_or(&info.name, |g| &g.name);
                            self.server_icons.draw(
                                ui,
                                &self.home.art,
                                square(row.left_center() + vec2(24., 0.), 32.),
                                info,
                                live,
                            );
                            strong(
                                ui,
                                row.left_center() + vec2(50., -10.),
                                &fit(ui, server, 217., BOLD, 14.),
                                14.,
                                tones().fg,
                            );
                            label(
                                ui,
                                row.left_center() + vec2(50., 11.),
                                &fit(ui, &status, 217., BOLD, 12.5),
                                12.5,
                                tones().sub,
                            );
                            if tip(open, &format!("{server} · {status}")).clicked() {
                                result = Some(Hit::Select(info.server));
                            }
                            #[cfg(debug_assertions)]
                            if current {
                                qa::target("active-options", row.right_center() - vec2(20., 0.));
                            }
                            if i < self.saved.len()
                                && icon_btn(
                                    ui,
                                    square(row.right_center() - vec2(20., 0.), 33.),
                                    &format!("options-{i}"),
                                    ic::DOTS_THREE,
                                    tr("Opções do servidor"),
                                    tones().sub,
                                )
                            {
                                result = Some(if current && live.is_some() {
                                    Hit::Menu(anchor)
                                } else {
                                    Hit::Options(i)
                                });
                            }
                        }
                    });
                let (separator, _) = ui.allocate_exact_size(vec2(312., 14.), Sense::hover());
                line(ui, separator.left_center(), separator.right_center(), rim());
                for (kind, icon, name) in [
                    (Hit::Create, ic::PLUS_CIRCLE, tr("Criar servidor")),
                    (Hit::Join, ic::SIGN_IN, tr("Entrar com convite")),
                    (Hit::Home, ic::HOUSE, tr("Início")),
                ] {
                    let (row, _) = ui.allocate_exact_size(vec2(312., 36.), Sense::hover());
                    if dialogs::menu_row(ui, row, name, icon, tones().fg) {
                        result = Some(kind);
                    }
                }
                if result.is_some() {
                    ui.close();
                }
            });
        (result, sx)
    }

    fn call_bar(&mut self, ui: &Ui, r: Rect, key: KeyId) {
        let page = &self.open[&key];
        let title = page
            .guild()
            .map(|g| g.name.as_str())
            .unwrap_or(tr("Servidor"));
        let live = page.on_air();
        bg(ui, r, 11, glass(tones().panel, 232));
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
            if mic { tones().fg } else { CORAL },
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
            if deaf { CORAL } else { tones().fg },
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
