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
    pub(super) fn shell(&mut self, ui: &mut Ui, root: Rect, left_progress: f32, rail: f32) {
        let (x, y, w, h) = (root.left(), root.top(), root.width(), root.height());
        let t = y;
        let ht = h;
        let expanded_width = w - rail * (1. - left_progress);
        let channels = if expanded_width < 1100. { 212. } else { 238. };
        let left = channels * left_progress;
        let is_text = self
            .channel(self.focus)
            .is_some_and(|r| r.kind == Kind::Text);
        let right_width = if is_text {
            226.
        } else {
            (w * 0.233).clamp(265., 355.)
        };
        let show_right = if is_text {
            self.members_open && (self.compact || expanded_width - channels > 725.)
        } else {
            self.chat_open
        };
        let right_progress = if self.inbox.open.is_some() {
            0.
        } else {
            transition(
                ui.ctx(),
                self.scope.with(("right-panel", is_text)),
                show_right,
                0.22,
            )
        };
        let right = right_width * right_progress;
        // Slide at full width and clip at the rail/window edge. Text and
        // controls never rewrap as the video takes up the freed space.
        if left > 0. {
            let panel = rect(x + left - channels, t, channels, ht);
            let mut side = sliding_panel(ui, "channels-panel", panel, left_progress, !self.compact);
            self.sidebar(&mut side, panel);
        }
        let main = rect(x + left, t, w - left - right, ht);
        let head = rect(main.left(), t, main.width(), 58.);
        let body = rect(main.left(), t + 58., main.width(), ht - 58.);
        let last = rect(root.right() - right, t, right_width, ht);
        if self.inbox.open.is_none() {
            self.channel_header(ui, head, is_text);
        }
        if self.inbox.open.is_some() {
            self.inbox_main(ui, head, body);
        } else if is_text {
            self.chat(ui, body, false);
        } else {
            self.voice_view(ui, body);
        }
        if right > 0. {
            let mut side = sliding_panel(ui, "right-panel", last, right_progress, show_right);
            if is_text {
                self.members(&mut side, last);
            } else {
                self.chat(&mut side, last, true);
            }
        }
        if left > 0. {
            line(ui, pos2(main.left(), t), main.left_bottom(), LINE);
        }
        if right > 0. {
            line(ui, last.left_top(), last.left_bottom(), LINE);
        }
    }

    pub(super) fn titlebar(&mut self, ui: &mut Ui, r: Rect) {
        bg(ui, r, 0, BASE);
        let (x, y) = (r.left(), r.center().y);
        let drag = ui.interact(
            rect(x + 2., r.top() + 3., r.width() - 180., r.height() - 3.),
            Id::unique("titulo"),
            Sense::click_and_drag(),
        );
        let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        if drag.double_clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!max));
        } else if drag.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        text(
            ui,
            pos2(x + 16., y),
            Align2::LEFT_CENTER,
            "Manga",
            DISPLAY,
            16.,
            SUB,
        );
        let details_x = x + 28. + width(ui, "Manga", DISPLAY, 16.);
        if let Some(mesh) = &self.mesh {
            let title = if mesh.view().is_owner() {
                "P2P   •   Proprietário"
            } else {
                "P2P   •   Participante"
            };
            label(ui, pos2(details_x, y), title, 11.5, LILAC);
        } else {
            label(
                ui,
                pos2(details_x, y),
                concat!(env!("CARGO_PKG_VERSION"), "   ·   Powered by dTalk"),
                11.5,
                MUTED,
            );
        }
        let (status, col) = self.route_label();
        if self.on_air() {
            let s = "Transmitindo ao vivo";
            let c = r.center();
            ui.painter().circle_filled(
                pos2(c.x - width(ui, s, BOLD, 12.) / 2. - 10., y),
                3.5,
                CORAL,
            );
            middle(ui, c, s, BOLD, 12., CORAL);
        } else {
            let c = r.center();
            glyph(
                ui,
                pos2(c.x - width(ui, status, NORMAL, 12.) / 2. - 11., y),
                if self.mesh.is_some() {
                    ic::WIFI_HIGH
                } else {
                    ic::DESKTOP
                },
                14.,
                col,
            );
            middle(ui, c, status, NORMAL, 12., col);
        }
        if icon_btn(
            ui,
            square(pos2(r.right() - 156., y), 27.),
            "ajuda",
            ic::QUESTION,
            "Ajuda e atalhos   F1",
            MUTED,
        ) {
            self.dialog = Some(Dialog::Help);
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
                bg(ui, b, 0, if i == 0 { RED } else { OVER });
            }
            glyph(
                ui,
                b.center(),
                s,
                if i == 1 { 13. } else { 16. },
                if a.hovered() { FG } else { SUB },
            );
            if i == 0 {
                if tip(a, "Minimizar para a bandeja · Shift + clique para sair").clicked() {
                    if ui.input(|i| i.modifiers.shift) {
                        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                    } else {
                        self.nav = Some(Nav::Hide);
                    }
                }
            } else if a.clicked() {
                ui.ctx().send_viewport_cmd(if i == 1 {
                    ViewportCommand::Maximized(!max)
                } else {
                    ViewportCommand::Minimized(true)
                });
            }
        }
    }
    pub(super) fn resize(&self, ui: &Ui, r: Rect) {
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
        bg(ui, r, 0, SIDE);
        if self.inbox.open.is_some() {
            let end = r.bottom() - 70.;
            let call = if self.voice == 0 { 0. } else { 95. };
            self.inbox_list(
                ui,
                rect(r.left(), r.top(), r.width(), r.height() - 70. - call),
            );
            if self.voice != 0 {
                self.voice_status(ui, rect(r.left(), end - call, r.width(), call));
            }
            self.profile_bar(ui, rect(r.left(), end, r.width(), 70.));
            return;
        }
        let title = rect(r.left(), r.top(), r.width(), 58.);
        let server = self.guild().cloned();
        let Some(server) = server else {
            return;
        };
        let a = action(ui, title, "gerir-servidor");
        if a.hovered() {
            bg(ui, title, 0, FIELD);
        }
        let shown = fit(ui, &server.name, r.width() - 56., HEAVY, 16.);
        text(
            ui,
            pos2(r.left() + 18., title.center().y),
            Align2::LEFT_CENTER,
            &shown,
            HEAVY,
            16.,
            FG,
        );
        glyph(
            ui,
            pos2(r.right() - 23., title.center().y),
            ic::CARET_DOWN,
            15.,
            SUB,
        );
        if a.clicked() {
            self.dialog = Some(Dialog::ServerMenu);
        }
        line(ui, title.left_bottom(), title.right_bottom(), LINE);
        let bottom = r.bottom() - 70.;
        let panel = if self.voice == 0 { 0. } else { 95. };
        let peer_button = 52.;
        let small = r.height() < 638.;
        let inset = if small { 7. } else { 14. };
        let list = rect(
            r.left() + 10.,
            title.bottom() + inset,
            r.width() - 20.,
            bottom - panel - peer_button - title.bottom() - inset - 4.,
        );
        let mut child = ui.new_child(UiBuilder::new().id_salt("sidebar-list").max_rect(list));
        child.shrink_clip_rect(list);
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(server.id)
            .show(&mut child, |ui| {
                let x = ui.max_rect().left();
                let w = ui.max_rect().width();
                let mut y = ui.max_rect().top();
                for (idx, kind, section) in [
                    (0, Kind::Text, "CANAIS DE TEXTO"),
                    (1, Kind::Voice, "CANAIS DE VOZ"),
                ] {
                    if !self.admin()
                        && !self
                            .rooms
                            .iter()
                            .any(|r| r.guild == server.id && r.kind == kind)
                    {
                        continue;
                    }
                    let h = rect(x, y, w, 30.);
                    let a = action(ui, rect(x, y, w - 35., 30.), ("section", idx));
                    glyph(
                        ui,
                        pos2(x + 9., h.center().y),
                        if self.collapsed[idx] {
                            ic::CARET_RIGHT
                        } else {
                            ic::CARET_DOWN
                        },
                        12.,
                        MUTED,
                    );
                    text(
                        ui,
                        pos2(x + 21., h.center().y),
                        Align2::LEFT_CENTER,
                        section,
                        HEAVY,
                        11.,
                        if a.hovered() { FG } else { MUTED },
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
                            "Criar canal",
                            SUB,
                        )
                    {
                        self.edit_channel(None, kind);
                    }
                    y += if small { 30. } else { 35. };
                    for room in self
                        .rooms
                        .iter()
                        .filter(|r| r.guild == server.id && r.kind == kind)
                        .cloned()
                        .collect::<Vec<_>>()
                    {
                        let current = self.focus == room.id;
                        if self.collapsed[idx] && !current && room.id != self.voice {
                            continue;
                        }
                        let row = rect(x, y, w, if small { 30. } else { 36. });
                        let a = action(ui, row, ("channel", room.id));
                        let unread = self.unread.get(&room.id).copied().unwrap_or(0);
                        let tone = if current {
                            LILAC
                        } else if a.hovered() || unread > 0 {
                            FG
                        } else {
                            SUB
                        };
                        if current {
                            bg(ui, row, 8, SELECT);
                        } else if a.hovered() {
                            bg(ui, row, 8, FIELD);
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
                            if current { LILAC } else { MUTED },
                        );
                        let right = if unread > 0 || !room.broadcasts.is_empty() {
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
                        if a.hovered() && self.admin() {
                            glyph(
                                ui,
                                pos2(x + w - 18., cy),
                                ic::GEAR_SIX,
                                17.,
                                if edit { FG } else { MUTED },
                            );
                        } else if !room.broadcasts.is_empty() {
                            live_badge(ui, pos2(row.right() - 34., cy));
                        } else if unread > 0 {
                            bg(ui, rect(row.right() - 30., cy - 9., 22., 18.), 9, VIOLET);
                            middle(
                                ui,
                                pos2(row.right() - 19., cy),
                                &unread.min(99).to_string(),
                                HEAVY,
                                10.,
                                FG,
                            );
                        }
                        if (a.secondary_clicked() || a.clicked() && edit) && self.admin() {
                            self.edit_channel(Some(room.clone()), kind);
                        } else if a.clicked() {
                            self.choose(room.id);
                        }
                        y += row.height() + 3.;
                        for person in &room.members {
                            let c = pos2(x + 39., y + 16.);
                            let a = action(
                                ui,
                                rect(x + 20., y, w - 20., 32.),
                                ("voice-member", person.id),
                            );
                            if a.hovered() {
                                bg(ui, a.rect, 7, FIELD);
                            }
                            if self.speaker(person.id) {
                                ui.painter().circle_stroke(c, 12., Stroke::new(1.8, GREEN));
                            }
                            avatar(ui, c, 21., person.profile.avatar);
                            let name = fit(ui, &person.profile.name, w - 93., BOLD, 13.);
                            label(
                                ui,
                                pos2(x + 58., c.y),
                                &name,
                                13.,
                                if a.hovered() { FG } else { SUB },
                            );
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
                                    MUTED,
                                );
                            }
                            if a.clicked() {
                                self.dialog = Some(Dialog::Person(person.id));
                            }
                            y += 32.;
                        }
                        if !room.members.is_empty() {
                            y += 5.;
                        }
                    }
                    y += if small { 8. } else { 15. };
                }
                ui.set_min_height((y - ui.max_rect().top()).max(10.));
            });
        let buttons = rect(r.left() + 12., bottom - panel - 47., r.width() - 24., 36.);
        let dm = rect(buttons.right() - 38., buttons.top(), 38., 36.);
        let owner = self.admin();
        if button(
            ui,
            rect(buttons.left(), buttons.top(), buttons.width() - 44., 36.),
            "peer-hub",
            if owner {
                ic::SHARE_NETWORK
            } else {
                ic::WIFI_HIGH
            },
            if owner { "Painel P2P" } else { "Minha rede" },
            Btn::Soft,
        ) {
            self.peer_panel(false);
        }
        if icon_btn(
            ui,
            dm,
            "open-directs",
            ic::CHATS_CIRCLE,
            "Mensagens diretas    Ctrl+K",
            SUB,
        ) {
            self.open_inbox(None);
        }
        let unread = self.direct_unread();
        if unread > 0 {
            inbox::unread_dot(ui, dm.right_top() + vec2(-3., 5.), unread);
        }
        if self.voice != 0 {
            let p = rect(r.left(), bottom - panel, r.width(), panel);
            self.voice_status(ui, p);
        }
        self.profile_bar(ui, rect(r.left(), bottom, r.width(), 70.));
    }
    fn voice_status(&mut self, ui: &Ui, r: Rect) {
        bg(ui, r, 0, rgb(0x191a21));
        line(ui, r.left_top(), r.right_top(), LINE);
        let (x, y) = (r.left() + 15., r.top() + 20.);
        let name = self
            .channel(self.voice)
            .map(|r| r.name.clone())
            .unwrap_or_default();
        signal(ui, pos2(x, y), GREEN);
        strong(ui, pos2(x + 22., y), "Voz conectada", 13., GREEN);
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
        label(ui, pos2(x, y + 19.), &sub, 11.5, MUTED);
        if action(ui, rect(x, y - 11., r.width() - 67., 42.), "return-call").clicked() {
            self.choose(self.voice);
        }
        if icon_btn(
            ui,
            square(pos2(r.right() - 27., y + 7.), 31.),
            "leave-left",
            ic::PHONE_DISCONNECT,
            "Desconectar da voz",
            SUB,
        ) {
            self.disconnect();
        }
        let on = self.on_air();
        let button_area = rect(r.left() + 13., r.bottom() - 39., r.width() - 26., 32.);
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
                "Encerrar transmissão"
            } else {
                "Transmitir tela"
            },
            if on { Btn::Danger } else { Btn::Sub },
        ) {
            self.stream_action();
        }
    }
    fn profile_bar(&mut self, ui: &Ui, r: Rect) {
        bg(ui, r, 0, rgb(0x14151a));
        line(ui, r.left_top(), r.right_top(), LINE);
        let (x, y) = (r.left(), r.center().y);
        let compact = r.width() < 230.;
        let c = pos2(x + if compact { 22. } else { 26. }, y);
        let left = c.x + if compact { 19. } else { 24. };
        let limit = r.right() - if self.other_call { 44. } else { 132. };
        let a = action(ui, rect(x + 5., y - 24., limit - x - 5., 48.), "profile");
        if a.hovered() {
            bg(ui, a.rect, 8, FIELD);
        }
        avatar(
            ui,
            c,
            if compact { 31. } else { 35. },
            self.prefs.profile.avatar,
        );
        status_dot(ui, c + vec2(12., 12.), rgb(0x14151a));
        strong(
            ui,
            pos2(left, y - 8.),
            &fit(ui, &self.prefs.profile.name, limit - left - 2., BOLD, 13.5),
            13.5,
            FG,
        );
        let talk = self.prefs.talk;
        let (status, color) = if self.voice == 0 || !talk.enabled {
            ("Online", MUTED)
        } else if self.talk_paused || self.deaf() {
            ("Pausa", CORAL)
        } else if self.mic() {
            ("Falando", GREEN)
        } else {
            (talk.key.name(), LILAC)
        };
        label(
            ui,
            pos2(left, y + 10.),
            &fit(ui, status, limit - left, NORMAL, 11.5),
            11.5,
            color,
        );
        if tip(a, &format!("{} · Editar perfil", self.prefs.profile.name)).clicked() {
            self.settings_dialog();
        }
        if icon_btn(
            ui,
            square(pos2(r.right() - 18., y), 30.),
            "group-settings",
            ic::GEAR_SIX,
            "Configurações deste servidor",
            SUB,
        ) {
            self.settings_dialog();
        }
        if self.other_call {
            return;
        }
        let m = square(pos2(r.right() - 118., y), 26.);
        let mic = action(ui, m, "mic-bar");
        if mic.hovered() {
            bg(ui, m, 7, OVER);
        }
        glyph(
            ui,
            m.center(),
            if self.mic() {
                ic::MICROPHONE
            } else {
                ic::MICROPHONE_SLASH
            },
            20.,
            if self.mic() { SUB } else { CORAL },
        );
        let mic = tip(mic, &self.mic_tip());
        if mic.clicked() {
            self.toggle_mic();
        }
        self.audio_arrow(
            ui,
            rect(r.right() - 105., y - 15., 20., 30.),
            dialogs::AudioButton::BarMic,
            mic.secondary_clicked(),
        );
        let deaf = self.deaf();
        let sound = action(ui, square(pos2(r.right() - 70., y), 26.), "deaf-bar");
        if sound.hovered() {
            bg(ui, sound.rect, 7, OVER);
        }
        glyph(
            ui,
            sound.rect.center(),
            if deaf {
                ic::SPEAKER_SLASH
            } else {
                ic::HEADPHONES
            },
            20.,
            if deaf { CORAL } else { SUB },
        );
        let sound = tip(
            sound,
            if deaf {
                "Ativar som   Ctrl+Shift+D"
            } else {
                "Ensurdecer   Ctrl+Shift+D"
            },
        );
        if sound.clicked() {
            self.toggle_deaf();
        }
        self.audio_arrow(
            ui,
            rect(r.right() - 57., y - 15., 20., 30.),
            dialogs::AudioButton::BarHeadphones,
            sound.secondary_clicked(),
        );
    }
    fn channel_header(&mut self, ui: &Ui, r: Rect, is_text: bool) {
        let Some(channel) = self.channel(self.focus).cloned() else {
            return;
        };
        let y = r.center().y;
        if icon_btn(
            ui,
            square(pos2(r.left() + 28., y), 30.),
            "collapse-side",
            if self.compact {
                ic::LIST
            } else {
                ic::SIDEBAR_SIMPLE
            },
            "Alternar lista de canais",
            MUTED,
        ) {
            self.compact = !self.compact;
            ui.ctx().request_repaint();
        }
        let mut right = r.right() - 18.;
        if is_text {
            if icon_btn(
                ui,
                square(pos2(right - 16., y), 32.),
                "toggle-members",
                ic::USERS,
                "Mostrar membros",
                if self.members_open { FG } else { MUTED },
            ) {
                self.members_open = !self.members_open;
                ui.ctx().request_repaint();
            }
            right -= 38.;
        } else if !self.chat_open {
            if icon_btn(
                ui,
                square(pos2(right - 16., y), 32.),
                "toggle-chat",
                ic::CHAT_TEXT,
                "Abrir chat",
                SUB,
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
            if button(
                ui,
                rect(right - 113., y - 17., 113., 34.),
                "invite-header",
                ic::USER_PLUS,
                "Convidar",
                Btn::Sub,
            ) {
                self.invite_dialog();
            }
            right -= 122.;
        }
        if is_text {
            if icon_btn(
                ui,
                square(pos2(right - 16., y), 32.),
                "search-main",
                ic::MAGNIFYING_GLASS,
                "Pesquisar mensagens",
                SUB,
            ) {
                self.search = Some(String::new());
                self.search_focus = true;
            }
            right -= 38.;
        } else if self.live().is_some() {
            if icon_btn(
                ui,
                square(pos2(right - 16., y), 32.),
                "expand-main",
                ic::CORNERS_OUT,
                "Tela cheia   F11",
                SUB,
            ) {
                self.fullscreen(ui.ctx(), true);
            }
            right -= 38.;
        }
        let x = r.left() + 63.;
        glyph(
            ui,
            pos2(x, y),
            if is_text { ic::HASH } else { ic::SPEAKER_HIGH },
            22.,
            SUB,
        );
        let name = fit(ui, &channel.name, (right - x - 87.).max(52.), HEAVY, 17.);
        let title = text(
            ui,
            pos2(x + 19., y),
            Align2::LEFT_CENTER,
            &name,
            HEAVY,
            17.,
            FG,
        );
        if !is_text && title.right() + 62. < right {
            let l = title.right() + 16.;
            line(ui, pos2(l, y - 9.), pos2(l, y + 9.), LINE);
            glyph(ui, pos2(l + 22., y), ic::USERS, 18., MUTED);
            strong(
                ui,
                pos2(l + 36., y),
                &channel.members.len().to_string(),
                13.,
                SUB,
            );
        }
        line(ui, r.left_bottom(), r.right_bottom(), LINE);
    }
    fn route_label(&self) -> (&'static str, Color32) {
        if self.mesh.is_none() {
            return ("Servidores neste PC", MUTED);
        }
        if !self.connected {
            return ("Desconectado", CORAL);
        }
        if self.guilds.is_empty() {
            return ("Conectando", LILAC);
        }
        if let Some(mesh) = &self.mesh {
            let s = mesh.view();
            return if s.online < 2 {
                ("P2P · aguardando participantes", LILAC)
            } else if s.gauges.relay == 0 {
                ("P2P · conexões diretas", GREEN)
            } else if s.gauges.direct == 0 {
                ("P2P · via retransmissor", GOLD)
            } else {
                ("P2P · rotas mistas", GREEN)
            };
        }
        ("Neste PC", MUTED)
    }

    pub(super) fn connecting(&mut self, ui: &mut Ui, r: Rect) {
        let c = r.center();
        app_logo(ui, &self.logo, square(c - vec2(0., 78.), 62.));
        middle(
            ui,
            c - vec2(0., 14.),
            "Conectando ao servidor…",
            HEAVY,
            21.,
            FG,
        );
        middle(
            ui,
            c + vec2(0., 17.),
            "Verificando seu acesso e procurando participantes.",
            NORMAL,
            13.5,
            SUB,
        );
        if button(
            ui,
            Rect::from_center_size(c + vec2(0., 79.), vec2(145., 40.)),
            "cancel-server",
            ic::X,
            "Cancelar",
            Btn::Sub,
        ) && let Some(mesh) = &self.mesh
        {
            self.nav = Some(Nav::Close(mesh.view().info.server));
        }
    }

    pub(super) fn offline(&mut self, ui: &mut Ui, r: Rect) {
        let c = r.center();
        glyph(ui, c - vec2(0., 112.), ic::WIFI_SLASH, 42., CORAL);
        middle(
            ui,
            c - vec2(0., 54.),
            "Servidor desconectado",
            HEAVY,
            22.,
            FG,
        );
        let message = self
            .connection_error
            .as_deref()
            .unwrap_or("Não foi possível manter a conexão. Confira sua rede e tente novamente.");
        let width = 460_f32.min(r.width() - 56.);
        paragraph(
            ui,
            rect(c.x - width / 2., c.y - 18., width, 92.),
            message,
            14.,
            SUB,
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
            "Ir ao início",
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
                "Tentar novamente"
            } else {
                "Usar outro convite"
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
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F)) {
            self.search = Some(String::new());
            self.search_focus = true;
            if self.inbox.open.is_none() {
                self.chat_open = true;
            }
        }
        if !self.fullscreen && ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::K)) {
            self.open_inbox(None);
        }
        if self.quick_audio.is_none() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.fullscreen {
                self.fullscreen(ctx, false);
            } else if self.search.is_some() {
                self.search = None;
            } else if self.editing.is_some() {
                self.cancel_edit();
            } else {
                self.close_inbox();
            }
        }
    }
}
pub(super) fn live_badge(ui: &Ui, c: Pos2) {
    bg(ui, Rect::from_center_size(c, vec2(55., 18.)), 5, RED);
    middle(ui, c, "AO VIVO", HEAVY, 10., FG);
}
