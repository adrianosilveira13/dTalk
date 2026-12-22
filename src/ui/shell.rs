mod layout;

use super::*;

pub(super) fn sliding_panel(ui: &mut Ui, id: &str, panel: Rect, progress: f32, open: bool) -> Ui {
    let mut side = ui.new_child(UiBuilder::new().id_salt(id).max_rect(panel));
    side.shrink_clip_rect(panel);
    if !open {
        side.disable();
    }
    // Keep the background and text at the same opacity when reversing.
    side.set_opacity(0.55 + 0.45 * progress);
    side
}

impl App {
    pub(super) fn shell(&mut self, ui: &mut Ui, root: Rect, left_progress: f32) {
        let is_text = self.chat_ui.expanded == Some(self.focus)
            || self
                .channel(self.focus)
                .is_some_and(|r| r.kind == Kind::Text);
        let direct = self.inbox.open.is_some();
        let show_right = !self.hub.open && !direct && !is_text && self.chat_open;
        let right_progress = if self.hub.open || direct || is_text {
            0.
        } else {
            transition(ui.ctx(), self.scope.with("right-panel"), show_right, 0.19)
        };
        let layout = layout::Layout::new(root, left_progress, right_progress);
        if left_progress > 0. {
            let panel = layout.channels;
            self.glass(ui, panel, if cfg!(target_os = "macos") { 14 } else { 20 });
            let mut side = sliding_panel(ui, "channels-panel", panel, left_progress, !self.compact);
            self.sidebar(&mut side, panel);
        }
        let main = layout.main;
        if self.hub.open {
            self.glass(ui, main, 20);
            self.hub_page(ui, main);
            return;
        }
        let bar = if direct || is_text { 53. } else { 44. };
        let head = main.with_max_y(main.top() + bar);
        let body = main.with_min_y(head.bottom());
        if direct || is_text {
            self.glass(ui, main, 20);
        }
        if direct {
            self.inbox_main(ui, head, body);
        } else {
            self.channel_header(ui, head, is_text);
            if is_text {
                self.chat(ui, body, false);
            } else {
                self.voice_view(ui, body);
            }
        }
        if right_progress > 0. {
            self.glass(ui, layout.chat, 20);
            let mut side =
                sliding_panel(ui, "right-panel", layout.chat, right_progress, show_right);
            self.chat(&mut side, layout.chat, true);
        }
    }

    pub(super) fn titlebar(&mut self, ui: &mut Ui, r: Rect) -> Rect {
        self.glass(ui, r, 0);
        line(ui, r.left_bottom(), r.right_bottom(), rim());
        let y = r.center().y;
        self.frame_controls(ui, r);
        let right = r.right() - if cfg!(target_os = "macos") { 54. } else { 186. };
        let privacy = self.mesh.as_ref().map(|m| m.view().security);
        let needs_review = privacy.as_ref().is_some_and(|s| {
            !s.changes.is_empty()
                || !s.failed.is_empty()
                || s.relay == peer_rooms::RelayStatus::Unavailable
        });
        let (route, color) = self.route_label();
        let (label, color) = if needs_review {
            if privacy.as_ref().is_some_and(|s| !s.changes.is_empty()) {
                (tr("Identidade alterada"), GOLD)
            } else if privacy
                .as_ref()
                .is_some_and(|s| s.relay == peer_rooms::RelayStatus::Unavailable)
            {
                (tr("Relay indisponível"), GOLD)
            } else {
                (tr("Conexão pausada"), GOLD)
            }
        } else if self.on_air() {
            (tr("Transmitindo ao vivo"), CORAL)
        } else if self.mesh.is_some() && self.connected && !self.guilds.is_empty() {
            (
                tr("P2P · Conectado"),
                if color == GOLD { GOLD } else { GREEN },
            )
        } else {
            (route, color)
        };
        #[cfg(debug_assertions)]
        let demo = self.preview_open() && !needs_review && !self.on_air();
        #[cfg(debug_assertions)]
        let label = if demo {
            tr("Demonstração local")
        } else {
            label
        };
        let size = width(ui, label, BOLD, 13.).min(163.);
        let gap = 42.;
        #[cfg(debug_assertions)]
        let gap = if demo { 61. } else { gap };
        let status = rect(right - size - gap, y - 17., size + gap, 34.);
        let response = action(ui, status, "link-status");
        if response.hovered() {
            bg(ui, status, 10, tones().over);
        }
        #[cfg(debug_assertions)]
        if demo {
            border(ui, status, 10, tones().line);
            glyph(
                ui,
                status.right_center() - vec2(14., 0.),
                ic::CARET_DOWN,
                13.,
                tones().sub,
            );
        }
        if self.mesh.is_some() && self.connected {
            signal(ui, status.left_center() + vec2(9., 0.), color);
        } else {
            glyph(
                ui,
                status.left_center() + vec2(17., 0.),
                if self.connected {
                    ic::DESKTOP
                } else {
                    ic::WIFI_SLASH
                },
                18.,
                color,
            );
        }
        strong(
            ui,
            status.left_center() + vec2(32., 0.),
            &fit(ui, label, size, BOLD, 13.),
            13.,
            tones().fg,
        );
        #[cfg(debug_assertions)]
        let route = if demo {
            tr("Atalhos e histórico da prévia")
        } else {
            route
        };
        if tip(response, route).clicked() {
            if needs_review {
                self.privacy_dialog();
            } else {
                self.dialog = Some(Dialog::Quality);
                #[cfg(debug_assertions)]
                if demo {
                    self.chat_panel(chat::Panel::Demo);
                }
            }
        }
        if icon_btn(
            ui,
            square(status.left_center() - vec2(20., 0.), 32.),
            "privacy-hub",
            if needs_review {
                ic::WARNING
            } else {
                ic::SHIELD_CHECK
            },
            tr("Privacidade"),
            if needs_review { GOLD } else { tones().sub },
        ) {
            self.privacy_dialog();
        }
        line(
            ui,
            pos2(right + 6., y - 13.),
            pos2(right + 6., y + 13.),
            rim(),
        );
        if icon_btn(
            ui,
            square(pos2(right + 30., y), 27.),
            "ajuda",
            ic::QUESTION,
            tr("Ajuda e atalhos   F1"),
            tones().muted,
        ) {
            self.dialog = Some(Dialog::Help);
        }
        Rect::from_min_max(r.min, pos2(status.left() - 43., r.bottom()))
    }
    pub(super) fn frame_controls(&mut self, ui: &Ui, r: Rect) {
        if cfg!(target_os = "macos") {
            return;
        }
        let drag = ui.interact(
            r.shrink2(vec2(5., 3.)),
            Id::unique("titulo"),
            Sense::click_and_drag(),
        );
        let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        if drag.double_clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!max));
        } else if drag.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        for (i, s) in [
            ic::X,
            if max { ic::COPY_SIMPLE } else { ic::SQUARE },
            ic::MINUS,
        ]
        .iter()
        .enumerate()
        {
            let b = rect(
                r.right() - 44. * (i + 1) as f32,
                r.top() + 1.,
                44.,
                r.height() - 1.,
            );
            let a = action(ui, b, ("win", i));
            if a.hovered() {
                bg(ui, b, 0, if i == 0 { RED } else { tones().over });
            }
            glyph(
                ui,
                b.center(),
                s,
                if i == 1 { 13. } else { 16. },
                if a.hovered() { tones().fg } else { tones().sub },
            );
            if i == 0 {
                #[cfg(debug_assertions)]
                let demo = self.qa && self.checks.demo.is_some();
                #[cfg(not(debug_assertions))]
                let demo = false;
                if tip(
                    a,
                    if demo {
                        tr("Sair do Manga")
                    } else {
                        tr("Minimizar para a bandeja · Shift + clique para sair")
                    },
                )
                .clicked()
                {
                    if demo || ui.input(|i| i.modifiers.shift) {
                        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                    } else {
                        self.nav = Some(Nav::Hide);
                    }
                }
            } else if tip(
                a,
                if i == 2 {
                    tr("Minimizar")
                } else if max {
                    tr("Restaurar janela")
                } else {
                    tr("Maximizar")
                },
            )
            .clicked()
            {
                ui.ctx().send_viewport_cmd(if i == 1 {
                    ViewportCommand::Maximized(!max)
                } else {
                    ViewportCommand::Minimized(true)
                });
            }
        }
    }
    pub(super) fn resize(&self, ui: &Ui, r: Rect) {
        if cfg!(target_os = "macos") {
            return;
        }
        if ui.input(|i| i.viewport().maximized.unwrap_or(false)) || self.dialog.is_some() {
            return;
        }
        let Some(p) = ui.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        let x = if p.x < r.left() + 5. {
            -1
        } else if p.x > r.right() - 5. {
            1
        } else {
            0
        };
        let y = if p.y < r.top() + 4. {
            -1
        } else if p.y > r.bottom() - 5. {
            1
        } else {
            0
        };
        use ResizeDirection::*;
        let (edge, icon) = match (x, y) {
            (-1, -1) => (NorthWest, CursorIcon::ResizeNwSe),
            (1, 1) => (SouthEast, CursorIcon::ResizeNwSe),
            (1, -1) => (NorthEast, CursorIcon::ResizeNeSw),
            (-1, 1) => (SouthWest, CursorIcon::ResizeNeSw),
            (-1, 0) => (West, CursorIcon::ResizeHorizontal),
            (1, 0) => (East, CursorIcon::ResizeHorizontal),
            (0, -1) => (North, CursorIcon::ResizeVertical),
            (0, 1) => (South, CursorIcon::ResizeVertical),
            _ => return,
        };
        ui.ctx().set_cursor_icon(icon);
        if ui.input(|i| i.pointer.primary_pressed()) {
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::BeginResize(edge));
        }
    }
    fn sidebar(&mut self, ui: &mut Ui, r: Rect) {
        let Some(server) = self.guild().cloned() else {
            return;
        };
        let title = rect(r.left() + 10., r.top() + 10., r.width() - 20., 41.);
        bg(ui, title, 12, glass(tones().base, 162));
        border(ui, title, 12, rim());
        let half = (title.width() - 9.) / 2.;
        let slide = transition(
            ui.ctx(),
            self.scope.with("members-tab"),
            self.members_open,
            0.15,
        );
        let active = rect(
            title.left() + 3. + slide * (half + 3.),
            title.top() + 3.,
            half,
            35.,
        );
        bg(ui, active, 9, accent_surface());
        border(ui, active, 9, accent_ink().gamma_multiply(0.47));
        for (members, name, symbol) in [
            (false, tr("Canais"), ic::LIST_BULLETS),
            (true, tr("Membros"), ic::USERS),
        ] {
            let tab = rect(
                title.left() + 3. + (if members { half + 3. } else { 0. }),
                title.top() + 3.,
                half,
                35.,
            );
            let a = action(
                ui,
                tab,
                if members {
                    "members-tab"
                } else {
                    "channels-tab"
                },
            );
            tab_state(&a, name, self.members_open == members);
            let selected = self.members_open == members;
            // Handle delivered arrow keys using egui's keyboard target. Window
            // activation and logical focus can arrive on different frames.
            if ui.memory(|mem| mem.has_focus(a.id)) {
                if a.has_focus() {
                    border(ui, tab, 9, accent_ink());
                }
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        a.id,
                        EventFilter {
                            horizontal_arrows: true,
                            ..Default::default()
                        },
                    )
                });
                if ui.input_mut(|input| {
                    input.consume_key(
                        Modifiers::NONE,
                        if members {
                            Key::ArrowLeft
                        } else {
                            Key::ArrowRight
                        },
                    )
                }) {
                    self.members_open = !members;
                    if members {
                        self.close_inbox();
                    }
                    let next = ui.scope_id().with(if members {
                        "channels-tab"
                    } else {
                        "members-tab"
                    });
                    ui.memory_mut(|mem| mem.request_focus(next));
                    ui.ctx().request_repaint();
                }
            }
            if a.hovered() && !selected {
                bg(ui, tab, 9, glass(tones().sub, 22));
            }
            let color = if selected || a.hovered() {
                tones().fg
            } else {
                tones().sub
            };
            let size = if half < 104. { 12. } else { 13.5 };
            let unread = members && self.direct_unread() > 0;
            let full = width(ui, name, BOLD, size);
            let icon = full + 25. + if unread { 12. } else { 0. } < half;
            let label = fit(
                ui,
                name,
                half - if icon { 26. } else { 6. } - if unread { 12. } else { 0. },
                BOLD,
                size,
            );
            let c = tab.center() - vec2(if unread { 5. } else { 0. }, 0.);
            if icon {
                glyph(ui, c - vec2(full * 0.5 + 4., 0.), symbol, 17., color);
            }
            middle(
                ui,
                c + vec2(if icon { 11. } else { 0. }, 0.),
                &label,
                BOLD,
                size,
                color,
            );
            if unread {
                ui.painter()
                    .circle_filled(tab.right_center() - vec2(7., 0.), 3.5, CORAL);
            }
            let hint = if members {
                format!("{} · {}", name, self.roster().len())
            } else {
                name.to_string()
            };
            if tip(a.clone(), &hint).clicked() {
                a.request_focus();
                self.members_open = members;
                if !members {
                    self.close_inbox();
                }
                ui.ctx().request_repaint();
            }
        }
        let bottom = r.bottom() - 70.;
        let panel = if self.voice == 0 { 0. } else { 95. };
        let peer_button = 52.;
        let small = r.height() < 638.;
        let inset = if small {
            7.
        } else if cfg!(target_os = "macos") {
            10.
        } else {
            14.
        };
        let list = rect(
            r.left() + 10.,
            title.bottom() + inset,
            r.width() - 20.,
            bottom - panel - peer_button - title.bottom() - inset - 4.,
        );
        if self.members_open {
            self.members(ui, list);
        } else {
            let list = if self.mesh.is_some() {
                let height = if small { 32. } else { 38. };
                let entry = list.with_max_y(list.top() + height);
                self.hub_entry(ui, entry);
                list.with_min_y(entry.bottom() + if small { 4. } else { 10. })
            } else {
                list
            };
            // Keep a channel in view when joining voice reduces the available
            // space. Manual scrolling after the join must remain independent.
            let key = ui.scope_id().with("last-channel");
            // At 930 × 610 keep the hub, the two default voice rooms, three
            // callers and the first text channel accessible together.
            let dense = small && list.height() < 278.;
            let selection = (self.focus, self.voice, small, dense);
            let reveal = ui.data_mut(|data| {
                if data.get_temp(key) == Some(selection) {
                    false
                } else {
                    data.insert_temp(key, selection);
                    true
                }
            });
            let mut child = ui.new_child(UiBuilder::new().id_salt("sidebar-list").max_rect(list));
            child.shrink_clip_rect(list);
            let _scroll = ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt(server.id)
                .show(&mut child, |ui| {
                    let x = ui.max_rect().left();
                    let w = ui.max_rect().width();
                    let mut y = ui.max_rect().top();
                    for (idx, kind, section) in [
                        (1, Kind::Voice, tr("CANAIS DE VOZ")),
                        (0, Kind::Text, tr("CANAIS DE TEXTO")),
                    ] {
                        if !self.admin()
                            && !self
                                .rooms
                                .iter()
                                .any(|r| r.guild == server.id && r.kind == kind)
                        {
                            continue;
                        }
                        let height = if dense { 25. } else { 30. };
                        let h = rect(x, y, w, height);
                        let a = action(ui, rect(x, y, w - 35., height), ("section", idx));
                        glyph(
                            ui,
                            pos2(x + 9., h.center().y),
                            if self.collapsed[idx] {
                                ic::CARET_RIGHT
                            } else {
                                ic::CARET_DOWN
                            },
                            12.,
                            tones().muted,
                        );
                        text(
                            ui,
                            pos2(x + 21., h.center().y),
                            Align2::LEFT_CENTER,
                            section,
                            HEAVY,
                            11.,
                            if a.hovered() {
                                tones().fg
                            } else {
                                tones().muted
                            },
                        );
                        if a.clicked() {
                            self.collapsed[idx] = !self.collapsed[idx];
                        }
                        if self.admin()
                            && icon_btn(
                                ui,
                                square(pos2(x + w - 13., h.center().y), 25.),
                                if idx == 0 { "add-text" } else { "add-voice" },
                                ic::PLUS,
                                tr("Criar canal"),
                                tones().sub,
                            )
                        {
                            self.edit_channel(None, kind);
                        }
                        y += if small { height } else { 35. };
                        for (index, room) in self
                            .rooms
                            .iter()
                            .filter(|r| r.guild == server.id && r.kind == kind)
                            .cloned()
                            .collect::<Vec<_>>()
                            .into_iter()
                            .enumerate()
                        {
                            let focused = self.focus == room.id;
                            let current = focused && self.inbox.open.is_none() && !self.hub.open;
                            if self.collapsed[idx] && !focused && room.id != self.voice {
                                continue;
                            }
                            let row = rect(
                                x,
                                y,
                                w,
                                if dense {
                                    27.
                                } else if small {
                                    30.
                                } else if cfg!(target_os = "macos") {
                                    33.
                                } else {
                                    36.
                                },
                            );
                            if focused && reveal && !list.contains_rect(row) {
                                ui.scroll_to_rect(row, None);
                            }
                            let a = action(ui, row, ("channel", room.id));
                            tab_state(&a, &room.name, current);
                            #[cfg(debug_assertions)]
                            if ui.is_rect_visible(row) {
                                qa::target(
                                    format!("channel-{kind:?}-{index}"),
                                    row.intersect(ui.clip_rect()).center(),
                                );
                            }
                            #[cfg(not(debug_assertions))]
                            let _ = index;
                            let unread = self.unread.get(&room.id).copied().unwrap_or(0);
                            let tone = if current || a.has_focus() || a.hovered() || unread > 0 {
                                tones().fg
                            } else {
                                tones().sub
                            };
                            if a.has_focus() {
                                border(ui, row.expand(1.), 9, accent_ink());
                            }
                            if current {
                                bg(ui, row, 10, accent_surface());
                                border(ui, row, 10, rim());
                            } else if a.hovered() {
                                bg(ui, row, 8, tones().field);
                            }
                            let cy = row.center().y;
                            let sym = if kind == Kind::Text {
                                ic::HASH
                            } else {
                                ic::SPEAKER_HIGH
                            };
                            glyph(
                                ui,
                                pos2(x + 20., cy),
                                sym,
                                20.,
                                if current { tones().fg } else { tones().sub },
                            );
                            let draft = !current && self.has_draft(Thread::Room(room.id));
                            let over_voice = kind == Kind::Voice && ui.rect_contains_pointer(row);
                            let right = if unread > 0 || !room.broadcasts.is_empty() || over_voice {
                                66.
                            } else {
                                39.
                            };
                            let shown = fit(ui, &room.name, w - 38. - right, BOLD, 14.);
                            text(
                                ui,
                                pos2(x + 39., cy),
                                Align2::LEFT_CENTER,
                                &shown,
                                if current || unread > 0 { BOLD } else { NORMAL },
                                14.,
                                tone,
                            );
                            let edit = self.admin()
                                && a.hovered()
                                && ui.input(|i| {
                                    i.pointer
                                        .hover_pos()
                                        .is_some_and(|p| p.x > row.right() - 32.)
                                });
                            if over_voice || (a.hovered() && self.admin()) {
                                if self.admin() {
                                    glyph(
                                        ui,
                                        pos2(x + w - 18., cy),
                                        ic::GEAR_SIX,
                                        17.,
                                        if edit { tones().fg } else { tones().muted },
                                    );
                                }
                                if kind == Kind::Voice {
                                    let c = pos2(x + w - if self.admin() { 47. } else { 18. }, cy);
                                    if icon_btn(
                                        ui,
                                        square(c, 25.),
                                        &format!("sidebar-chat-{}", room.id),
                                        ic::CHAT_TEXT,
                                        tr("Abrir chat sem entrar na voz"),
                                        tones().sub,
                                    ) {
                                        self.browse_chat(Thread::Room(room.id), None);
                                    }
                                }
                            } else if !room.broadcasts.is_empty() {
                                live_badge(ui, pos2(row.right() - 34., cy));
                            } else if unread > 0 {
                                bg(
                                    ui,
                                    rect(row.right() - 30., cy - 9., 22., 18.),
                                    9,
                                    accent_fill(),
                                );
                                middle(
                                    ui,
                                    pos2(row.right() - 19., cy),
                                    &unread.min(99).to_string(),
                                    HEAVY,
                                    10.,
                                    tones().fg,
                                );
                            } else if draft {
                                glyph(
                                    ui,
                                    pos2(row.right() - 18., cy),
                                    ic::PENCIL_SIMPLE,
                                    16.,
                                    accent_ink(),
                                );
                            } else if self
                                .chat_ui
                                .marks
                                .get(&Thread::Room(room.id))
                                .is_some_and(|m| m.muted)
                            {
                                glyph(
                                    ui,
                                    pos2(row.right() - 18., cy),
                                    ic::BELL_SLASH,
                                    16.,
                                    tones().muted,
                                );
                            } else if kind == Kind::Voice && !room.members.is_empty() {
                                middle(
                                    ui,
                                    pos2(row.right() - 23., cy),
                                    &room.members.len().to_string(),
                                    BOLD,
                                    12.5,
                                    tones().sub,
                                );
                            }
                            if kind == Kind::Voice && room.id != self.voice && a.hovered() && !edit
                            {
                                tip(a.clone(), self.voice_entry_hint());
                            }
                            if (a.secondary_clicked() || a.clicked() && edit) && self.admin() {
                                self.edit_channel(Some(room.clone()), kind);
                            } else if a.clicked() {
                                self.choose(room.id);
                            }
                            y += row.height() + if dense { 1. } else { 3. };
                            for person in &room.members {
                                let row_h = if dense {
                                    27.
                                } else if small {
                                    34.
                                } else {
                                    42.
                                };
                                let c = pos2(x + 39., y + row_h / 2.);
                                let a = action(
                                    ui,
                                    rect(x + 20., y, w - 20., row_h),
                                    ("voice-member", person.id),
                                );
                                if a.hovered() {
                                    bg(ui, a.rect, 7, tones().field);
                                }
                                if self.speaker(person.id) {
                                    ui.painter().circle_stroke(
                                        c,
                                        row_h * 0.38 + 1.,
                                        Stroke::new(1.8, GREEN),
                                    );
                                }
                                self.member_avatar(
                                    ui,
                                    c,
                                    row_h * 0.72,
                                    person.id,
                                    person.profile.avatar,
                                );
                                let name = fit(
                                    ui,
                                    &person.profile.name,
                                    w - if person.host { 110. } else { 93. },
                                    BOLD,
                                    13.5,
                                );
                                let caption = strong(
                                    ui,
                                    pos2(x + 62., c.y),
                                    &name,
                                    13.5,
                                    if a.hovered() { tones().fg } else { tones().sub },
                                );
                                if person.host {
                                    solid(
                                        ui,
                                        caption.right_center() + vec2(12., 0.),
                                        ic::CROWN_SIMPLE,
                                        15.,
                                        GOLD,
                                    );
                                }
                                if person.deaf || !person.mic {
                                    glyph(
                                        ui,
                                        pos2(x + w - 17., c.y),
                                        if person.deaf {
                                            ic::SPEAKER_SLASH
                                        } else {
                                            ic::MICROPHONE_SLASH
                                        },
                                        15.,
                                        tones().muted,
                                    );
                                }
                                if a.clicked() || a.secondary_clicked() {
                                    self.dialog = Some(Dialog::Person(person.id));
                                }
                                y += row_h;
                            }
                            if !room.members.is_empty() {
                                y += if dense { 2. } else { 5. };
                            }
                        }
                        y += if dense {
                            3.
                        } else if small {
                            8.
                        } else {
                            15.
                        };
                    }
                    ui.set_min_height((y - ui.max_rect().top()).max(10.));
                });
            #[cfg(debug_assertions)]
            {
                self.checks.channel_scroll = _scroll.state.clamped_offset().y;
            }
        }
        let buttons = rect(r.left() + 12., bottom - panel - 47., r.width() - 24., 36.);
        let owner = self.admin();
        if button(
            ui,
            buttons,
            "peer-hub",
            if owner {
                ic::SHARE_NETWORK
            } else {
                ic::WIFI_HIGH
            },
            if owner {
                tr("Painel P2P")
            } else {
                tr("Minha rede")
            },
            Btn::Soft,
        ) {
            self.peer_panel(false);
        }
        if self.voice != 0 {
            let p = rect(r.left(), bottom - panel, r.width(), panel);
            self.voice_status(ui, p);
        }
        self.profile_bar(ui, rect(r.left(), bottom, r.width(), 70.));
    }
    fn voice_status(&mut self, ui: &Ui, r: Rect) {
        line(ui, r.left_top(), r.right_top(), tones().line);
        let (x, y) = (r.left() + 15., r.top() + 20.);
        let name = self
            .channel(self.voice)
            .map(|r| r.name.clone())
            .unwrap_or_default();
        signal(ui, pos2(x, y), GREEN);
        strong(ui, pos2(x + 22., y), tr("Voz conectada"), 13., GREEN);
        let latency = self
            .mesh
            .as_ref()
            .map(|mesh| paths::call_latency(&mesh.view().links))
            .unwrap_or_default();
        let sub = fit(
            ui,
            &format!("{name}  •  {latency}"),
            r.width() - 52.,
            NORMAL,
            11.5,
        );
        label(ui, pos2(x, y + 19.), &sub, 11.5, tones().muted);
        if action(ui, rect(x, y - 11., r.width() - 67., 42.), "return-call").clicked() {
            self.choose(self.voice);
        }
        if icon_btn(
            ui,
            square(pos2(r.right() - 27., y + 7.), 31.),
            "leave-left",
            ic::PHONE_DISCONNECT,
            tr("Desconectar da voz"),
            tones().sub,
        ) {
            self.disconnect();
        }
        let on = self.on_air();
        let mut button_area = rect(r.left() + 13., r.bottom() - 39., r.width() - 26., 32.);
        let shortcut = self.mesh.is_some().then(|| {
            let width = (button_area.width() * 0.25).clamp(42., 66.);
            let shortcut = button_area.with_min_x(button_area.right() - width);
            button_area.max.x = shortcut.left() - 7.;
            shortcut
        });
        if button(
            ui,
            button_area,
            "share-sidebar",
            if on {
                ic::STOP_CIRCLE
            } else {
                ic::MONITOR_ARROW_UP
            },
            if on {
                tr("Encerrar transmissão")
            } else {
                tr("Transmitir tela")
            },
            if on { Btn::Danger } else { Btn::Sub },
        ) {
            self.stream_action();
        }
        if let Some(area) = shortcut {
            let a = action(ui, area, "soundboard-sidebar");
            let title = tr("Abrir Soundboard");
            let selected = self.soundboard_button(&a, board::Origin::Sidebar);
            a.widget_info(|| WidgetInfo::labeled(Role::Button, a.enabled(), title));
            ui.ctx()
                .accesskit_node_builder(a.id, |node| node.set_expanded(selected));
            let fill = if selected {
                accent_fill()
            } else if a.hovered() || a.has_focus() {
                tones().over
            } else {
                glass(tones().field, 205)
            };
            bg(ui, area, 10, fill);
            border(
                ui,
                area,
                10,
                if a.has_focus() { accent_ink() } else { rim() },
            );
            glyph(ui, area.center(), ic::CONFETTI, 21., tones().fg);
            tip(a, title);
        }
    }
    fn profile_bar(&mut self, ui: &Ui, r: Rect) {
        line(ui, r.left_top(), r.right_top(), tones().line);
        let (x, y) = (r.left(), r.center().y);
        let compact = r.width() < 230.;
        let c = pos2(x + if compact { 22. } else { 26. }, y);
        let left = c.x + if compact { 19. } else { 24. };
        let limit = r.right() - if self.other_call { 42. } else { 112. };
        let a = action(ui, rect(x + 5., y - 24., limit - x - 5., 48.), "profile");
        if a.hovered() {
            bg(ui, a.rect, 8, tones().field);
        }
        self.photo.draw(
            ui,
            c,
            if compact { 31. } else { 35. },
            self.prefs.profile.avatar,
        );
        let availability = status_dot(
            ui,
            c + vec2(12., 12.),
            tones().side,
            self.availability(self.me),
        );
        strong(
            ui,
            pos2(left, y - 8.),
            &fit(ui, &self.prefs.profile.name, limit - left - 2., BOLD, 13.5),
            13.5,
            tones().fg,
        );
        let talk = self.prefs.talk;
        let (status, color) = if self.voice == 0 {
            (availability, tones().muted)
        } else if self.deaf() {
            (tr("Sem som"), CORAL)
        } else if self.mic_volume_warning() {
            (tr("Mic em 0%"), GOLD)
        } else if !talk.enabled {
            if self.mic() {
                (tr("Mic ligado"), GREEN)
            } else {
                (tr("Silenciado"), CORAL)
            }
        } else if self.talk_paused {
            (tr("Em pausa"), CORAL)
        } else if self.mic() {
            (tr("Falando"), GREEN)
        } else {
            (talk.key.name(), accent_ink())
        };
        label(
            ui,
            pos2(left, y + 10.),
            &fit(ui, status, limit - left, NORMAL, 11.5),
            11.5,
            color,
        );
        if tip(
            a,
            &interpolate("{} · Editar perfil", &[&self.prefs.profile.name]),
        )
        .clicked()
        {
            self.settings_dialog();
        }
        if icon_btn(
            ui,
            square(pos2(r.right() - 22., y), 32.),
            "group-settings",
            ic::GEAR_SIX,
            tr("Configurações deste servidor"),
            tones().sub,
        ) {
            self.settings_dialog();
        }
        if self.other_call {
            return;
        }
        self.profile_audio(
            ui,
            square(pos2(r.right() - 94., y), 32.),
            dialogs::AudioButton::BarMic,
        );
        self.profile_audio(
            ui,
            square(pos2(r.right() - 58., y), 32.),
            dialogs::AudioButton::BarHeadphones,
        );
    }
    fn channel_header(&mut self, ui: &Ui, r: Rect, is_text: bool) {
        let Some(channel) = self.channel(self.focus).cloned() else {
            return;
        };
        let y = r.center().y;
        let invite_w = if self.admin() {
            if r.width() < 500. { 38. } else { 118. }
        } else {
            0.
        };
        let expanded = is_text && channel.kind == Kind::Voice;
        let mut right_w = invite_w + 14. + if expanded { 38. } else { 0. };
        if is_text || self.live().is_some() {
            right_w += 38.;
        }
        if !is_text && self.mesh.is_some() {
            right_w += 38.;
        }
        if (is_text && self.compact) || (!is_text && !self.chat_open) {
            right_w += 38.;
        }
        let title_w = (width(ui, &channel.name, HEAVY, 15.) + 137.).min(r.width() - right_w - 12.);
        if !is_text {
            self.glass(ui, rect(r.left(), y - 19., title_w, 38.), 17);
            if right_w > 14. {
                self.glass(ui, rect(r.right() - right_w, y - 19., right_w, 38.), 17);
            }
        }
        if icon_btn(
            ui,
            square(pos2(r.left() + 21., y), 30.),
            "collapse-side",
            if self.compact {
                ic::LIST
            } else {
                ic::SIDEBAR_SIMPLE
            },
            tr("Alternar lista de canais"),
            tones().muted,
        ) {
            self.compact = !self.compact;
            ui.ctx().request_repaint();
        }
        let mut right = r.right() - 6.;
        if expanded {
            if icon_btn(
                ui,
                square(pos2(right - 16., y), 32.),
                "voice-chat-minimize",
                ic::CORNERS_IN,
                tr("Mostrar sala de voz"),
                tones().sub,
            ) {
                self.chat_ui.expanded = None;
                self.chat_open = true;
            }
            right -= 38.;
        }
        if is_text && self.compact {
            if icon_btn(
                ui,
                square(pos2(right - 16., y), 32.),
                "toggle-members",
                ic::USERS,
                tr("Mostrar membros"),
                if self.members_open {
                    tones().fg
                } else {
                    tones().muted
                },
            ) {
                self.compact = false;
                self.members_open = true;
                ui.ctx().request_repaint();
            }
            right -= 38.;
        } else if !is_text && !self.chat_open {
            if icon_btn(
                ui,
                square(pos2(right - 16., y), 32.),
                "toggle-chat",
                ic::CHAT_TEXT,
                tr("Abrir chat"),
                tones().sub,
            ) {
                self.toggle_chat();
                ui.ctx().request_repaint();
            }
            if self.unread.contains_key(&self.focus) {
                ui.painter()
                    .circle_filled(pos2(right - 5., y - 9.), 4., CORAL);
            }
            right -= 38.;
        }
        if self.admin() {
            let invite = rect(right - invite_w, y - 16., invite_w, 32.);
            let title = tr("Convidar");
            if if invite_w > 40. {
                button(
                    ui,
                    invite,
                    "invite-header",
                    ic::USER_PLUS,
                    title,
                    Btn::Ghost,
                )
            } else {
                icon_btn(
                    ui,
                    invite,
                    "invite-header",
                    ic::USER_PLUS,
                    title,
                    tones().sub,
                )
            } {
                self.invite_dialog();
            }
            right -= invite_w;
        }
        if is_text {
            if icon_btn(
                ui,
                square(pos2(right - 16., y), 32.),
                "search-main",
                ic::MAGNIFYING_GLASS,
                tr("Pesquisar mensagens"),
                tones().sub,
            ) {
                self.start_search();
            }
            let wide = r.width() >= 550. && right - r.left() >= 413.;
            right = self.chat_tools(ui, right - 38., y, wide);
        } else if self.live().is_some() {
            if icon_btn(
                ui,
                square(pos2(right - 16., y), 32.),
                "expand-main",
                ic::CORNERS_OUT,
                tr("Tela cheia   F11"),
                tones().sub,
            ) {
                self.fullscreen(ui.ctx(), true);
            }
            right -= 38.;
        }
        if !is_text && self.mesh.is_some() {
            self.wallpaper_button(ui, square(pos2(right - 16., y), 32.));
            right -= 38.;
        }
        let x = r.left() + 51.;
        glyph(
            ui,
            pos2(x, y),
            if channel.kind == Kind::Text {
                ic::HASH
            } else {
                ic::SPEAKER_HIGH
            },
            22.,
            tones().sub,
        );
        let available = if is_text {
            right - x - 28.
        } else {
            title_w - 137.
        };
        let name = fit(ui, &channel.name, available.max(38.), HEAVY, 15.);
        let title = text(
            ui,
            pos2(x + 19., y),
            Align2::LEFT_CENTER,
            &name,
            HEAVY,
            15.,
            tones().fg,
        );
        if !is_text && title.right() + 62. < right {
            let l = title.right() + 16.;
            line(ui, pos2(l, y - 9.), pos2(l, y + 9.), tones().line);
            glyph(ui, pos2(l + 22., y), ic::USERS, 18., tones().muted);
            strong(
                ui,
                pos2(l + 36., y),
                &channel.members.len().to_string(),
                13.,
                tones().sub,
            );
        }
        if is_text {
            line(ui, r.left_bottom(), r.right_bottom(), tones().line);
        }
    }
    fn route_label(&self) -> (&'static str, Color32) {
        if self.mesh.is_none() {
            return (tr("Servidores neste PC"), tones().muted);
        }
        if !self.connected {
            return (tr("Desconectado"), CORAL);
        }
        if self.guilds.is_empty() {
            return (tr("Conectando"), accent_ink());
        }
        if let Some(mesh) = &self.mesh {
            let s = mesh.view();
            return if s.online < 2 {
                (tr("P2P · aguardando participantes"), accent_ink())
            } else if s.gauges.relay == 0 {
                (tr("P2P · conexões diretas"), GREEN)
            } else if s.gauges.direct == 0 {
                (tr("P2P · via retransmissor"), GOLD)
            } else {
                (tr("P2P · rotas mistas"), GREEN)
            };
        }
        (tr("Neste PC"), tones().muted)
    }

    pub(super) fn connecting(&mut self, ui: &mut Ui, r: Rect) {
        let c = r.center();
        app_logo(ui, &self.logo, square(c - vec2(0., 78.), 62.));
        middle(
            ui,
            c - vec2(0., 14.),
            tr("Conectando ao servidor…"),
            HEAVY,
            21.,
            tones().fg,
        );
        middle(
            ui,
            c + vec2(0., 17.),
            tr("Verificando seu acesso e procurando participantes."),
            NORMAL,
            13.5,
            tones().sub,
        );
        if button(
            ui,
            Rect::from_center_size(c + vec2(0., 79.), vec2(145., 40.)),
            "cancel-server",
            ic::X,
            tr("Cancelar"),
            Btn::Sub,
        ) && let Some(mesh) = &self.mesh
        {
            self.nav = Some(Nav::Close(mesh.view().info.server));
        }
    }

    pub(super) fn offline(&mut self, ui: &mut Ui, r: Rect) {
        let c = r.center();
        let panel = Rect::from_center_size(c, vec2(r.width().min(540.), 322.));
        bg(ui, panel, 20, glass(tones().side, 242));
        border(ui, panel, 20, rim());
        glyph(ui, c - vec2(0., 112.), ic::WIFI_SLASH, 42., CORAL);
        middle(
            ui,
            c - vec2(0., 54.),
            tr("Servidor desconectado"),
            HEAVY,
            22.,
            tones().fg,
        );
        let message = self.connection_error.as_deref().unwrap_or(tr(
            "Não foi possível manter a conexão. Confira sua rede e tente novamente.",
        ));
        let width = 460_f32.min(r.width() - 56.);
        paragraph(
            ui,
            rect(c.x - width / 2., c.y - 18., width, 92.),
            message,
            14.,
            tones().sub,
        );
        let Some(mesh) = &self.mesh else {
            return;
        };
        let key = mesh.view().info.server;
        let saved = platform::peers::LocalVault(self.dir.clone()).exists(key);
        if button(
            ui,
            rect(c.x - 188., c.y + 80., 154., 42.),
            "return-home",
            ic::HOUSE,
            tr("Ir ao início"),
            Btn::Sub,
        ) {
            self.nav = Some(Nav::Close(key));
        }
        if button(
            ui,
            rect(c.x - 22., c.y + 80., 210., 42.),
            "retry-connection",
            ic::ARROW_CLOCKWISE,
            if saved {
                tr("Tentar novamente")
            } else {
                tr("Usar outro convite")
            },
            Btn::Main,
        ) {
            self.nav = Some(Nav::Retry(key));
        }
    }

    pub(super) fn hotkeys(&mut self, ctx: &Context) {
        if self.dialog.is_some() {
            return;
        }
        let hit = |key| ctx.input_mut(|i| i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, key));
        if hit(Key::P) {
            self.peer_panel(false);
        }
        if ctx.input(|i| i.key_pressed(Key::F1)) {
            self.dialog = Some(Dialog::Help);
        }
        if self.mesh.is_none() || !self.connected || self.guilds.is_empty() {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::F11)) && self.live().is_some() {
            self.fullscreen(ctx, !self.fullscreen);
        }
        if self.hub.open && !self.fullscreen && self.hub.hotkeys(ctx) {
            return;
        }
        if self.travel_keys(ctx) || self.message_keys(ctx) {
            return;
        }
        if self.chat_visible() && !self.recording_note() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::L)) {
                self.toggle_details();
                return;
            }
            if ctx.input_mut(|i| i.events.iter().any(|ev|matches!(ev,Event::Key{key:Key::S,pressed:true,modifiers,..} if modifiers.matches_exact(Modifiers::COMMAND))) && i.consume_key(Modifiers::COMMAND,Key::S)) {
                self.open_chat_drafts();
                return;
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::E)) {
                self.emoji_picker(None);
                return;
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::G)) {
                self.open_stickers(ctx);
                return;
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::G)) {
                self.open_collection(ctx, 2);
                return;
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Slash)) {
                self.chat_panel(chat::Panel::Help);
                return;
            }
        }
        if !self.fullscreen {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::R)) {
                self.open_reminders(ctx);
                return;
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::I)) {
                self.open_unread(ctx);
                return;
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Escape)) {
                self.read_server();
                return;
            }
            for (key, backwards) in [(Key::ArrowUp, true), (Key::ArrowDown, false)] {
                for (mods, only_unread) in [
                    (Modifiers::ALT | Modifiers::SHIFT, true),
                    (Modifiers::ALT, false),
                ] {
                    if ctx.input_mut(|i| i.consume_key(mods, key)) {
                        self.cycle_chats(backwards, only_unread);
                        return;
                    }
                }
            }
        }
        if !self.fullscreen
            && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::F))
        {
            self.open_finder(ctx, false);
            return;
        }
        if !self.fullscreen
            && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::K))
        {
            self.open_finder(ctx, true);
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            self.start_search();
        }
        if !self.fullscreen && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
            self.open_inbox(None);
        }
        if self.quick_audio.is_none() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.fullscreen {
                self.fullscreen(ctx, false);
            } else if self.recording_note() {
                self.cancel_note();
            } else if self.chat_ui.details.take().is_some() {
                self.chat_ui.focus = true;
            } else if self.chat_ui.suggesting {
                self.chat_ui.dismissed = true;
                self.chat_ui.suggesting = false;
            } else if self.search.is_some() {
                self.close_filter();
            } else if self.editing.is_some() {
                self.cancel_edit();
            } else if self.chat_ui.replies.remove(&self.draft_key()).is_some() {
                self.chat_ui.focus = true;
            } else if self.chat_ui.format {
                self.chat_ui.format = false;
            } else if self.chat_ui.filter != chat::model::Filter::All {
                self.close_filter();
            } else if self.chat_ui.docked.take().is_some() {
                self.chat_ui.focus = true;
            } else if self
                .chat_ui
                .marks
                .get(&self.thread())
                .is_some_and(|m| m.manual_unread)
            {
                self.read_to_end();
            } else {
                self.close_inbox();
            }
        }
    }
}
pub(super) fn live_badge(ui: &Ui, c: Pos2) {
    bg(ui, Rect::from_center_size(c, vec2(55., 18.)), 5, RED);
    middle(ui, c, tr("AO VIVO"), HEAVY, 10., tones().fg);
}
