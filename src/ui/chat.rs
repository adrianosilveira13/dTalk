use super::*;
impl App {
    pub(super) fn chat(&mut self, ui: &mut Ui, r: Rect, side: bool) {
        let Some(channel) = self.channel(self.focus).cloned() else {
            return;
        };
        let thread = self.thread();
        let person = self.direct_profile().cloned();
        let mut top = r.top() + 12.;
        let pad = if side && cfg!(target_os = "macos") {
            13.
        } else if side {
            16.
        } else {
            23.
        };
        let x = r.left() + pad;
        let w = r.width() - pad * 2.;
        if side {
            let y = r.top() + 29.;
            glyph(ui, pos2(x + 11., y), ic::CHAT_TEXT, 21., tones().sub);
            text(
                ui,
                pos2(x + 31., y),
                Align2::LEFT_CENTER,
                &fit(ui, tr("Chat da sala"), r.right() - x - 110., HEAVY, 15.),
                HEAVY,
                15.,
                tones().fg,
            );
            if icon_btn(
                ui,
                square(pos2(r.right() - 60., y), 30.),
                "search-side",
                ic::MAGNIFYING_GLASS,
                tr("Buscar no chat   Ctrl+F"),
                tones().muted,
            ) {
                self.search_focus = self.search.is_none();
                self.search = if self.search.is_some() {
                    None
                } else {
                    Some(String::new())
                };
            }
            if icon_btn(
                ui,
                square(pos2(r.right() - 26., y), 30.),
                "chat-close",
                ic::X,
                tr("Fechar chat"),
                tones().muted,
            ) {
                self.toggle_chat();
                ui.ctx().request_repaint();
            }
            line(
                ui,
                pos2(r.left(), r.top() + 58.),
                pos2(r.right(), r.top() + 58.),
                tones().line,
            );
            top += 58.;
        }
        if let Some(query) = &mut self.search {
            let response = input(
                ui,
                rect(x, top, w - 37., 35.),
                "query",
                query,
                tr("Buscar mensagens"),
                80,
            );
            if self.search_focus {
                response.request_focus();
                self.search_focus = false;
            }
            if icon_btn(
                ui,
                square(pos2(x + w - 14., top + 17.), 30.),
                "clear-query",
                ic::X,
                tr("Sair da busca"),
                tones().muted,
            ) {
                self.search = None;
            }
            top += 46.;
        }
        let bottom = r.bottom() - 20.;
        let line_h = ui.fonts_mut(|fonts| fonts.row_height(&font(NORMAL, 14.)));
        let draft_h = self
            .drafts
            .get(&thread)
            .filter(|d| !d.is_empty())
            .map(|d| {
                ui.painter()
                    .layout(d.clone(), font(NORMAL, 14.), tones().fg, w - 90.)
                    .size()
                    .y
            })
            .unwrap_or(line_h);
        let chat_h = if side { 46. } else { 51. } + (draft_h - line_h).clamp(0., line_h * 4.);
        let composer = rect(x, bottom - chat_h, w, chat_h);
        let mut end = composer.top() - 16.;
        if self.editing.is_some() {
            end -= 25.;
            glyph(
                ui,
                pos2(x + 9., end + 5.),
                ic::PENCIL_SIMPLE,
                16.,
                accent_ink(),
            );
            strong(
                ui,
                pos2(x + 23., end + 5.),
                tr("Editando mensagem"),
                12.,
                accent_ink(),
            );
            if icon_btn(
                ui,
                square(pos2(x + w - 12., end + 5.), 23.),
                "cancel-edit",
                ic::X,
                tr("Cancelar edição"),
                tones().sub,
            ) {
                self.cancel_edit();
            }
        }
        if let Some(p) = self.typing_profile() {
            end -= 22.;
            label(
                ui,
                pos2(x + 4., end + 8.),
                &interpolate(
                    "{} está digitando…",
                    &[&fit(ui, &p.name, w - 110., BOLD, 12.)],
                ),
                12.,
                tones().muted,
            );
        }
        let area = rect(r.left() + 4., top, r.width() - 8., end - top);
        let term = self.search.as_deref().unwrap_or("").trim().to_lowercase();
        let filtered: Vec<_> = self
            .thread_messages()
            .iter()
            .filter(|m| {
                term.is_empty()
                    || m.text.to_lowercase().contains(&term)
                    || m.profile.name.to_lowercase().contains(&term)
            })
            .collect();
        let mut clicked = None;
        let mut react = None;
        if filtered.is_empty() {
            if !term.is_empty() {
                let c = area.center();
                glyph(
                    ui,
                    c - vec2(0., 29.),
                    ic::MAGNIFYING_GLASS,
                    33.,
                    tones().dim,
                );
                middle(
                    ui,
                    c + vec2(0., 10.),
                    tr("Nenhum resultado"),
                    BOLD,
                    15.,
                    tones().sub,
                );
            } else if side {
                let c = area.center() - vec2(0., 14.);
                chat_art(ui, c - vec2(0., 31.));
                middle(
                    ui,
                    c + vec2(0., 34.),
                    tr("Comece a conversa"),
                    HEAVY,
                    16.,
                    tones().fg,
                );
                middle(
                    ui,
                    c + vec2(0., 60.),
                    tr("Envie uma mensagem para a sala."),
                    NORMAL,
                    13.,
                    tones().muted,
                );
            } else {
                welcome(
                    self,
                    ui,
                    rect(x, area.bottom() - 162., w, 150.),
                    &channel.name,
                    person.as_ref(),
                );
            }
        } else {
            let mut child = ui.new_child(UiBuilder::new().id_salt("chat-thread").max_rect(area));
            child.shrink_clip_rect(area);
            ScrollArea::vertical()
                .id_salt(("msgs", thread))
                .auto_shrink([false, false])
                .stick_to_bottom(term.is_empty())
                .show(&mut child, |ui| {
                    let start = ui.max_rect().top();
                    let mut y = start + 4.;
                    if !side && term.is_empty() {
                        welcome(
                            self,
                            ui,
                            rect(x, y, w, 140.),
                            &channel.name,
                            person.as_ref(),
                        );
                        y += 156.;
                    }
                    let mut prior: Option<(Uid, u64)> = None;
                    let msg_x = x + if side { 42. } else { 51. };
                    let max_w = x + w - msg_x - 2.;
                    for m in filtered {
                        let joined = prior.is_some_and(|(id, time)| {
                            m.author == id && m.time.saturating_sub(time) < 90000
                        });
                        prior = Some((m.author, m.time));
                        if !joined {
                            y += 10.;
                        }
                        let shown = if m.edited {
                            interpolate("{}  (editada)", &[&m.text])
                        } else {
                            m.text.clone()
                        };
                        let g = ui.painter().layout(
                            shown,
                            font(NORMAL, if side { 13.5 } else { 14.5 }),
                            tones().sub,
                            max_w,
                        );
                        let h = g.size().y;
                        let columns = (max_w / 45.).floor().max(1.) as usize;
                        let mh = h
                            + if joined { 6. } else { 28. }
                            + m.reactions.len().div_ceil(columns) as f32 * 30.;
                        let row = rect(x - 8., y - 4., w + 16., mh + 3.);
                        let hot = ui.rect_contains_pointer(row);
                        if !row.intersects(ui.clip_rect()) {
                            y += mh;
                            continue;
                        }
                        if hot {
                            bg(ui, row, 7, tones().field);
                        }
                        let hit = action(ui, row, ("msg", m.id));
                        #[cfg(debug_assertions)]
                        qa::target("visible-message", row.intersect(ui.clip_rect()).center());
                        hit.widget_info(|| {
                            WidgetInfo::labeled(
                                Role::Button,
                                ui.is_enabled(),
                                format!("{} · {}", m.profile.name, m.text),
                            )
                        });
                        if hit.secondary_clicked() || hit.clicked() {
                            clicked = Some(m.id);
                        }
                        if !joined {
                            let c = pos2(x + if side { 16. } else { 19. }, y + 16.);
                            self.member_avatar(
                                ui,
                                c,
                                if side { 32. } else { 38. },
                                m.author,
                                m.profile.avatar,
                            );
                            let name = fit(ui, &m.profile.name, max_w - 73., BOLD, 13.5);
                            let title = strong(ui, pos2(msg_x, y + 8.), &name, 13.5, accent_ink());
                            label(
                                ui,
                                pos2(title.right() + 9., y + 9.),
                                &platform::formatted_time(m.time),
                                11.,
                                tones().muted,
                            );
                            y += 22.;
                        }
                        ui.painter().galley(pos2(msg_x, y), g, tones().fg);
                        if hot {
                            let c = pos2(x + w - 9., row.top() + 10.);
                            bg(ui, square(c, 23.), 6, tones().over);
                            glyph(ui, c, ic::DOTS_THREE, 16., tones().fg);
                        }
                        y += h + 6.;
                        if !m.reactions.is_empty() {
                            let mut px = msg_x;
                            for (idx, reply) in m.reactions.iter().enumerate() {
                                if idx > 0 && idx.is_multiple_of(columns) {
                                    y += 30.;
                                    px = msg_x;
                                }
                                let rr = rect(px, y, 41., 23.);
                                let hit = action(ui, rr, ("react", m.id, reply.icon));
                                let active = reply.users.contains(&self.me);
                                bg(
                                    ui,
                                    rr,
                                    7,
                                    if active {
                                        accent_surface()
                                    } else {
                                        tones().field
                                    },
                                );
                                if hit.hovered() || active {
                                    border(
                                        ui,
                                        rr,
                                        7,
                                        if active { accent_fill() } else { tones().dim },
                                    );
                                }
                                solid(
                                    ui,
                                    pos2(px + 12., y + 11.),
                                    reaction_symbol(reply.icon),
                                    14.,
                                    reaction_color(reply.icon),
                                );
                                middle(
                                    ui,
                                    pos2(px + 29., y + 11.),
                                    &reply.users.len().to_string(),
                                    BOLD,
                                    11.,
                                    tones().fg,
                                );
                                if hit.clicked() {
                                    react = Some((m.id, reply.icon));
                                }
                                px += 45.;
                            }
                            y += 30.;
                        }
                    }
                    ui.set_min_height(y - start + 4.);
                });
        }
        if let Some(id) = clicked {
            self.dialog = Some(Dialog::Message(id));
        }
        if let Some((id, icon)) = react {
            self.chat_action(DirectAction::React { id, icon });
        }
        self.composer(ui, composer, side, &channel.name);
        if !side && self.live().is_some() && self.search.is_none() {
            self.mini_video(ui, rect(r.right() - 218., top + 4., 201., 113.));
        }
    }
    fn composer(&mut self, ui: &mut Ui, r: Rect, side: bool, name: &str) {
        let y = r.center().y;
        bg(ui, r, 12, glass(tones().field, 203));
        border(ui, r, 12, rim());
        let mut show_emoji = false;
        let mut send = false;
        let em = pos2(r.right() - 58., y);
        if icon_btn(
            ui,
            square(em, 28.),
            "emoji",
            ic::SMILEY,
            tr("Inserir emoji"),
            tones().sub,
        ) {
            show_emoji = true;
        }
        let thread = self.thread();
        #[cfg(debug_assertions)]
        qa::target("composer", r.center());
        let focus = self.scope.with(("compose", thread));
        let t = rect(
            r.left() + 13.,
            r.top() + 1.,
            r.width() - 90.,
            r.height() - 2.,
        );
        let hint = if let Some(p) = self.direct_profile() {
            interpolate(
                "Conversar com {}",
                &[&fit(ui, &p.name, t.width() - 120., NORMAL, 14.)],
            )
        } else if side {
            tr("Mensagem na sala").into()
        } else {
            interpolate(
                "Conversar em #{}",
                &[&fit(ui, name, t.width() - 110., NORMAL, 14.)],
            )
        };
        let pressed = ui.is_enabled() && self.dialog.is_none() && ui.memory(|m|m.has_focus(focus)) && ui.input(|i|i.events.iter().any(|e|
            matches!(e, Event::Key{key:Key::Enter,pressed:true,repeat:false,modifiers,..} if modifiers.matches_exact(Modifiers::NONE))));
        let draft = self.drafts.entry(thread).or_default();
        let mut field = ui.new_child(UiBuilder::new().id_salt(("write", thread)).max_rect(t));
        field.shrink_clip_rect(t);
        let response = ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(("input-scroll", thread))
            .show(&mut field, |ui| {
                ui.add(
                    TextEdit::multiline(draft)
                        .id(focus)
                        .font(font(NORMAL, 14.))
                        .desired_width(t.width())
                        .min_size(t.size())
                        .desired_rows(1)
                        .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                        .align(Align2::LEFT_CENTER)
                        .char_limit(MAX_TEXT)
                        .frame(egui::Frame::NONE)
                        .hint_text(RichText::new(hint).color(tones().muted))
                        .text_color(tones().fg),
                )
            })
            .inner;
        // A click on the member row is outside this text field. Request
        // focus after TextEdit has handled that event.
        if matches!(thread, Thread::Direct(_)) && std::mem::take(&mut self.inbox.focus_input) {
            response.request_focus();
        }
        let focused = response.has_focus();
        border(ui, r, 12, if focused { accent_ink() } else { rim() });
        let valid = !draft.trim().is_empty();
        let c = pos2(r.right() - 22., y);
        let a = action(ui, square(c, 31.), "send");
        bg(
            ui,
            square(c, 31.),
            9,
            if a.hovered() {
                accent_hover()
            } else if valid {
                accent_fill()
            } else {
                accent_surface()
            },
        );
        solid(
            ui,
            c,
            if self.editing.is_some() {
                ic::CHECK
            } else {
                ic::PAPER_PLANE_RIGHT
            },
            17.,
            if valid || a.hovered() {
                tones().fg
            } else {
                accent_ink()
            },
        );
        if tip(a, tr("Enviar   Enter  •  Nova linha   Shift+Enter")).clicked() || pressed {
            send = true;
            response.request_focus();
        }
        if show_emoji {
            self.dialog = Some(Dialog::Emoji);
        }
        if send && valid {
            if draft.trim().lines().count() > 16
                || draft.trim().chars().any(|c| c.is_control() && c != '\n')
            {
                self.notify(tr("Envie até 16 linhas de texto por mensagem."));
                return;
            }
            let text = std::mem::take(draft);
            if let Some(id) = self.editing.take() {
                self.chat_action(DirectAction::Edit { id, text });
            } else {
                self.chat_action(DirectAction::Say { text });
            }
        } else if valid
            && response.changed()
            && self
                .last_typing
                .is_none_or(|t| t.elapsed() > Duration::from_secs(1))
        {
            self.chat_action(DirectAction::Typing);
            self.last_typing = Some(Instant::now());
        }
    }
    fn mini_video(&mut self, ui: &Ui, r: Rect) {
        let Some(live) = self.live() else { return };
        let mine = self.me == live.user;
        if mine && !self.preview_on {
            return;
        }
        let frame = self.frame();
        let Some(f) = frame else {
            return;
        };
        self.renderer.paint(ui, r, f);
        border(ui, r, 0, accent_fill());
        shell::live_badge(ui, pos2(r.left() + 37., r.top() + 17.));
        let a = action(ui, r.with_max_x(r.right() - 34.), "mini-preview");
        a.widget_info(|| {
            WidgetInfo::labeled(Role::Button, ui.is_enabled(), tr("Voltar à chamada"))
        });
        if a.hovered() || a.has_focus() {
            bg(ui, r, 0, Color32::from_black_alpha(65));
        }
        let expand = square(r.right_top() + vec2(-52., 17.), 29.);
        let close = square(r.right_top() + vec2(-18., 17.), 29.);
        bg(ui, expand.union(close), 9, glass(tones().base, 213));
        glyph(ui, expand.center(), ic::ARROWS_OUT, 18., Color32::WHITE);
        if a.clicked() {
            self.choose(self.voice);
        }
        if icon_btn(
            ui,
            close,
            "mini-close",
            ic::X,
            if mine {
                tr("Ocultar prévia")
            } else {
                tr("Parar de assistir")
            },
            tones().fg,
        ) {
            if mine {
                self.preview_on = false;
                self.act(Action::Preview(false));
            } else {
                self.send(Client::SelectScreen {
                    room: self.voice,
                    screen: None,
                });
            }
        }
    }
}

pub(super) fn chat_art(ui: &Ui, c: Pos2) {
    let p = ui.painter();
    p.circle_filled(c, 47., glass(tones().sub, 14));
    let back = accent().lerp_to_gamma(accent_ink(), 0.16);
    solid(ui, c + vec2(12., 5.), ic::CHAT_CIRCLE, 59., back);
    solid(ui, c + vec2(-10., -8.), ic::CHAT_CIRCLE, 62., accent_ink());
    for i in -1..=1 {
        p.circle_filled(c + vec2(-10. + i as f32 * 9., -8.), 2.7, accent_surface());
    }
    solid(ui, c + vec2(45., -25.), ic::SPARKLE, 17., accent_ink());
    solid(ui, c + vec2(-44., 19.), ic::SPARKLE, 13., back);
    p.circle_filled(c + vec2(-42., -28.), 2., accent_ink());
}
fn welcome(app: &App, ui: &Ui, r: Rect, name: &str, person: Option<&Profile>) {
    if let Some(person) = person {
        app.member_avatar(
            ui,
            pos2(r.left() + 29., r.top() + 34.),
            58.,
            app.inbox.open.unwrap_or(0),
            person.avatar,
        );
        let name = fit(ui, &person.name, r.width() - 14., HEAVY, 24.);
        text(
            ui,
            pos2(r.left(), r.top() + 90.),
            Align2::LEFT_CENTER,
            &name,
            HEAVY,
            24.,
            tones().fg,
        );
        label(
            ui,
            pos2(r.left(), r.top() + 115.),
            tr("As mensagens vão apenas para essa pessoa."),
            13.,
            tones().sub,
        );
        label(
            ui,
            pos2(r.left(), r.top() + 135.),
            tr("A conversa se apaga quando um dos dois sai."),
            13.,
            tones().muted,
        );
        return;
    }
    let c = pos2(r.left() + 29., r.top() + 34.);
    ui.painter().circle_filled(c, 29., tones().field);
    glyph(ui, c, ic::HASH, 34., accent_ink());
    let title = fit(
        ui,
        &interpolate("Boas-vindas a #{name}!", &[&name]),
        r.width(),
        HEAVY,
        24.,
    );
    text(
        ui,
        pos2(r.left(), r.top() + 92.),
        Align2::LEFT_CENTER,
        &title,
        HEAVY,
        24.,
        tones().fg,
    );
    label(
        ui,
        pos2(r.left(), r.top() + 122.),
        tr("Este é o início do canal de texto."),
        14.,
        tones().muted,
    );
}
