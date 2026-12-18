use super::*;
impl App {
    pub(super) fn chat(&mut self, ui: &mut Ui, r: Rect, side: bool) {
        let Some(channel) = self.channel(self.focus).cloned() else {
            return;
        };
        let thread = self.thread();
        let person = self.direct_profile().cloned();
        let mut top = r.top() + 12.;
        let pad = if side { 16. } else { 23. };
        let x = r.left() + pad;
        let w = r.width() - pad * 2.;
        if side {
            bg(ui, r, 0, SIDE);
            let y = r.top() + 29.;
            glyph(ui, pos2(x + 11., y), ic::CHAT_TEXT, 21., SUB);
            text(
                ui,
                pos2(x + 31., y),
                Align2::LEFT_CENTER,
                "Chat da sala",
                HEAVY,
                15.,
                FG,
            );
            if icon_btn(
                ui,
                square(pos2(r.right() - 60., y), 30.),
                "search-side",
                ic::MAGNIFYING_GLASS,
                "Buscar no chat   Ctrl+F",
                MUTED,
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
                "Fechar chat",
                MUTED,
            ) {
                self.toggle_chat();
                ui.ctx().request_repaint();
            }
            line(
                ui,
                pos2(r.left(), r.top() + 58.),
                pos2(r.right(), r.top() + 58.),
                LINE,
            );
            top += 58.;
        }
        if let Some(query) = &mut self.search {
            let response = input(
                ui,
                rect(x, top, w - 37., 35.),
                "query",
                query,
                "Buscar mensagens",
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
                "Sair da busca",
                MUTED,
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
                    .layout(d.clone(), font(NORMAL, 14.), FG, w - 90.)
                    .size()
                    .y
            })
            .unwrap_or(line_h);
        let chat_h = if side { 46. } else { 51. } + (draft_h - line_h).clamp(0., line_h * 4.);
        let composer = rect(x, bottom - chat_h, w, chat_h);
        let mut end = composer.top() - 16.;
        if self.editing.is_some() {
            end -= 25.;
            glyph(ui, pos2(x + 9., end + 5.), ic::PENCIL_SIMPLE, 16., LILAC);
            strong(ui, pos2(x + 23., end + 5.), "Editando mensagem", 12., LILAC);
            if icon_btn(
                ui,
                square(pos2(x + w - 12., end + 5.), 23.),
                "cancel-edit",
                ic::X,
                "Cancelar edição",
                SUB,
            ) {
                self.cancel_edit();
            }
        }
        if let Some(p) = self.typing_profile() {
            end -= 22.;
            label(
                ui,
                pos2(x + 4., end + 8.),
                &format!("{} está digitando…", fit(ui, &p.name, w - 110., BOLD, 12.)),
                12.,
                MUTED,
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
                glyph(ui, c - vec2(0., 29.), ic::MAGNIFYING_GLASS, 33., DIM);
                middle(ui, c + vec2(0., 10.), "Nenhum resultado", BOLD, 15., SUB);
            } else if side {
                let c = area.center() - vec2(0., 14.);
                chat_art(ui, c - vec2(0., 31.));
                middle(ui, c + vec2(0., 34.), "Comece a conversa", HEAVY, 16., FG);
                middle(
                    ui,
                    c + vec2(0., 60.),
                    "Envie uma mensagem para a sala.",
                    NORMAL,
                    13.,
                    MUTED,
                );
            } else {
                welcome(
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
                        welcome(ui, rect(x, y, w, 140.), &channel.name, person.as_ref());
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
                            format!("{}  (editada)", m.text)
                        } else {
                            m.text.clone()
                        };
                        let g = ui.painter().layout(
                            shown,
                            font(NORMAL, if side { 13.5 } else { 14.5 }),
                            rgb(0xd9dae2),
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
                            bg(ui, row, 7, FIELD);
                        }
                        let hit = action(ui, row, ("msg", m.id));
                        if hit.secondary_clicked() || hit.clicked() {
                            clicked = Some(m.id);
                        }
                        if !joined {
                            let c = pos2(x + if side { 16. } else { 19. }, y + 16.);
                            avatar(ui, c, if side { 32. } else { 38. }, m.profile.avatar);
                            let name = fit(ui, &m.profile.name, max_w - 73., BOLD, 13.5);
                            let title = strong(
                                ui,
                                pos2(msg_x, y + 8.),
                                &name,
                                13.5,
                                avatar_colors(m.profile.avatar).0,
                            );
                            label(
                                ui,
                                pos2(title.right() + 9., y + 9.),
                                &platform::formatted_time(m.time),
                                11.,
                                MUTED,
                            );
                            y += 22.;
                        }
                        ui.painter().galley(pos2(msg_x, y), g, FG);
                        if hot {
                            let c = pos2(x + w - 9., row.top() + 10.);
                            bg(ui, square(c, 23.), 6, OVER);
                            glyph(ui, c, ic::DOTS_THREE, 16., FG);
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
                                bg(ui, rr, 7, if active { SELECT } else { FIELD });
                                if hit.hovered() || active {
                                    border(ui, rr, 7, if active { VIOLET } else { DIM });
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
                                    FG,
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
        bg(ui, r, 12, if side { rgb(0x292a33) } else { FIELD });
        let mut show_emoji = false;
        let mut send = false;
        let em = pos2(r.right() - 58., y);
        if icon_btn(
            ui,
            square(em, 28.),
            "emoji",
            ic::SMILEY,
            "Inserir emoji",
            SUB,
        ) {
            show_emoji = true;
        }
        let thread = self.thread();
        let focus = self.scope.with(("compose", thread));
        let t = rect(
            r.left() + 13.,
            r.top() + 1.,
            r.width() - 90.,
            r.height() - 2.,
        );
        let hint = if let Some(p) = self.direct_profile() {
            format!(
                "Conversar com {}",
                fit(ui, &p.name, t.width() - 120., NORMAL, 14.)
            )
        } else if side {
            "Mensagem na sala".into()
        } else {
            format!(
                "Conversar em #{}",
                fit(ui, name, t.width() - 110., NORMAL, 14.)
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
                        .hint_text(RichText::new(hint).color(MUTED))
                        .text_color(FG),
                )
            })
            .inner;
        let focused = response.has_focus();
        border(ui, r, 12, if focused { VIOLET } else { rgb(0x393b47) });
        let valid = !draft.trim().is_empty();
        let c = pos2(r.right() - 22., y);
        let a = action(ui, square(c, 31.), "send");
        bg(
            ui,
            square(c, 31.),
            9,
            if a.hovered() {
                VIOLET_OVER
            } else if valid {
                VIOLET
            } else {
                rgb(0x483c70)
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
            if valid || a.hovered() { FG } else { LILAC },
        );
        if tip(a, "Enviar   Enter  •  Nova linha   Shift+Enter").clicked() || pressed {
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
                self.notify("Envie até 16 linhas de texto por mensagem.");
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
        let frame = self.frame();
        let Some(f) = frame else {
            return;
        };
        self.renderer.paint(ui, r, f);
        border(ui, r, 0, VIOLET);
        shell::live_badge(ui, pos2(r.left() + 37., r.top() + 17.));
        let a = action(ui, r, "mini-preview");
        if a.hovered() {
            bg(ui, r, 0, Color32::from_black_alpha(95));
            glyph(ui, r.center(), ic::ARROWS_OUT, 28., FG);
        }
        if a.clicked() {
            self.choose(self.voice);
        }
    }
    pub(super) fn members(&mut self, ui: &mut Ui, r: Rect) {
        bg(ui, r, 0, SIDE);
        let t = r.top() + 29.;
        let x = r.left() + 17.;
        glyph(ui, pos2(x + 9., t), ic::USERS, 20., SUB);
        text(
            ui,
            pos2(x + 29., t),
            Align2::LEFT_CENTER,
            "Membros",
            HEAVY,
            15.,
            FG,
        );
        line(
            ui,
            pos2(r.left(), r.top() + 58.),
            pos2(r.right(), r.top() + 58.),
            LINE,
        );
        text(
            ui,
            pos2(x, t + 57.),
            Align2::LEFT_CENTER,
            &format!("ONLINE  •  {}", self.online.len()),
            HEAVY,
            11.,
            MUTED,
        );
        let list = rect(
            x - 8.,
            t + 76.,
            r.width() - 18.,
            r.height() - t + r.top() - 96.,
        );
        let mut area = ui.new_child(UiBuilder::new().max_rect(list).id_salt("list-online"));
        area.shrink_clip_rect(list);
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut area, |ui| {
                let mut y = ui.max_rect().top();
                for p in &self.online {
                    let a = action(ui, rect(x - 8., y, list.width(), 49.), ("member", p.id));
                    if a.hovered() {
                        bg(ui, a.rect, 8, FIELD);
                    }
                    let c = pos2(x + 17., y + 24.);
                    avatar(ui, c, 34., p.profile.avatar);
                    status_dot(ui, c + vec2(12., 12.), SIDE);
                    let name = fit(ui, &p.profile.name, list.width() - 89., BOLD, 13.);
                    let pos = strong(
                        ui,
                        pos2(x + 44., y + 16.),
                        &name,
                        13.,
                        if p.host { LILAC } else { SUB },
                    );
                    if p.host {
                        solid(
                            ui,
                            pos2(pos.right() + 14., y + 16.),
                            ic::CROWN_SIMPLE,
                            14.,
                            GOLD,
                        );
                    }
                    let status = self
                        .rooms
                        .iter()
                        .find(|r| r.id == p.room)
                        .map(|r| format!("Em {}", r.name))
                        .unwrap_or_else(|| "Online".into());
                    label(
                        ui,
                        pos2(x + 44., y + 33.),
                        &fit(ui, &status, list.width() - 70., NORMAL, 12.),
                        12.,
                        MUTED,
                    );
                    if a.clicked() {
                        self.dialog = Some(Dialog::Person(p.id));
                    }
                    y += 52.;
                }
                ui.set_min_height(y - ui.max_rect().top());
            });
    }
}

pub(super) fn chat_art(ui: &Ui, c: Pos2) {
    let p = ui.painter();
    p.circle_filled(c, 47., rgb(0x272431));
    solid(ui, c + vec2(12., 5.), ic::CHAT_CIRCLE, 59., rgb(0x644caa));
    solid(ui, c + vec2(-10., -8.), ic::CHAT_CIRCLE, 62., rgb(0xb39aff));
    for i in -1..=1 {
        p.circle_filled(c + vec2(-10. + i as f32 * 9., -8.), 2.7, rgb(0x513695));
    }
    solid(ui, c + vec2(45., -25.), ic::SPARKLE, 17., rgb(0xd0bcff));
    solid(ui, c + vec2(-44., 19.), ic::SPARKLE, 13., VIOLET_OVER);
    p.circle_filled(c + vec2(-42., -28.), 2., rgb(0xe5b7ff));
}
fn welcome(ui: &Ui, r: Rect, name: &str, person: Option<&Profile>) {
    if let Some(person) = person {
        avatar(ui, pos2(r.left() + 29., r.top() + 34.), 58., person.avatar);
        let name = fit(ui, &person.name, r.width() - 14., HEAVY, 24.);
        text(
            ui,
            pos2(r.left(), r.top() + 90.),
            Align2::LEFT_CENTER,
            &name,
            HEAVY,
            24.,
            FG,
        );
        label(
            ui,
            pos2(r.left(), r.top() + 115.),
            "As mensagens vão apenas para essa pessoa.",
            13.,
            SUB,
        );
        label(
            ui,
            pos2(r.left(), r.top() + 135.),
            "A conversa se apaga quando um dos dois sai.",
            13.,
            MUTED,
        );
        return;
    }
    let c = pos2(r.left() + 29., r.top() + 34.);
    ui.painter().circle_filled(c, 29., FIELD);
    glyph(ui, c, ic::HASH, 34., LILAC);
    let title = fit(
        ui,
        &format!("Boas-vindas a #{name}!"),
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
        FG,
    );
    label(
        ui,
        pos2(r.left(), r.top() + 122.),
        "Este é o início do canal de texto.",
        14.,
        MUTED,
    );
}
