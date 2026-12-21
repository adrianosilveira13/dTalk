//! Archived chats are readable offline. Sending requires a live contact.
use super::*;
use peer_rooms::{Availability, RosterMember};

impl App {
    pub(in crate::ui) fn roster(&self) -> Arc<[RosterMember]> {
        self.mesh
            .as_ref()
            .map(|m| m.view())
            .filter(|view| view.ready)
            .map(|view| view.roster)
            .unwrap_or_default()
    }

    pub(in crate::ui) fn availability(&self, id: Uid) -> Availability {
        self.roster()
            .iter()
            .find(|member| member.id == id)
            .map_or(Availability::Offline, |m| m.status)
    }

    pub(in crate::ui) fn members(&mut self, ui: &mut Ui, r: Rect) {
        let members = self.roster();
        let inbox = self.inbox.open.is_some();
        let hidden = inbox && self.inbox.threads().any(|(t, _)| self.hidden_chat(t));
        self.inbox.show_hidden &= hidden;
        if hidden {
            let toggle = square(pos2(r.right() - 49., r.top() + 16.), 30.);
            let active = self.inbox.show_hidden;
            if active {
                bg(ui, toggle, 8, accent_surface());
            }
            if icon_btn(
                ui,
                toggle,
                "hidden-chats",
                if active { ic::EYE } else { ic::EYE_SLASH },
                if active {
                    tr("Voltar às conversas")
                } else {
                    tr("Conversas ocultas")
                },
                if active { accent_ink() } else { tones().sub },
            ) {
                self.inbox.show_hidden = !active;
                self.member_filter.clear();
            }
        }
        if icon_btn(
            ui,
            square(pos2(r.right() - 15., r.top() + 16.), 30.),
            "group-new",
            ic::USERS_THREE,
            tr("Novo grupo privado"),
            tones().sub,
        ) {
            self.new_group();
        }
        input(
            ui,
            rect(
                r.left(),
                r.top(),
                r.width() - if hidden { 69. } else { 35. },
                32.,
            ),
            "member-search",
            &mut self.member_filter,
            tr("Buscar membros"),
            MAX_NAME,
        );
        let query = search_key(&self.member_filter);
        let visible = |t: Thread| {
            if self.inbox.show_hidden {
                self.hidden_chat(t)
            } else {
                !query.is_empty()
                    || (!inbox && matches!(t, Thread::Direct(_)))
                    || !self.hidden_chat(t)
            }
        };
        let mut matches: Vec<_> = members
            .iter()
            .filter(|m| {
                visible(Thread::Direct(m.id))
                    && (query.is_empty() || search_key(&m.profile.name).contains(&query))
            })
            .collect();
        if inbox {
            matches.sort_by_cached_key(|person| {
                std::cmp::Reverse(self.inbox.contacts.get(&person.id).map_or((false, 0), |c| {
                    (c.unread > 0, c.messages.last().map_or(0, |m| m.time))
                }))
            });
        }
        let header = rect(r.left(), r.top() + 35., r.width(), 28.);
        let title = text(
            ui,
            header.left_center() + vec2(10., 0.),
            Align2::LEFT_CENTER,
            &if self.inbox.show_hidden {
                tr("Conversas ocultas").to_owned()
            } else if inbox {
                tr("CONVERSAS E MEMBROS").to_owned()
            } else {
                interpolate("MEMBROS  •  {}", &[&matches.len()])
            },
            HEAVY,
            11.,
            tones().muted,
        );
        tip(
            ui.interact(title, ui.scope_id().with("members-info"), Sense::hover()),
            tr(
                "Abra uma conversa salva mesmo com a pessoa offline. Para enviar, aguarde a conexão.",
            ),
        );
        let list = Rect::from_min_max(header.left_bottom(), r.right_bottom());
        let mut groups = self
            .inbox
            .groups
            .iter()
            .filter(|(id, g)| {
                visible(Thread::Group(**id))
                    && (query.is_empty() || search_key(&g.profile.name).contains(&query))
            })
            .collect::<Vec<_>>();
        groups.sort_by_cached_key(|(_, c)| {
            std::cmp::Reverse((c.unread > 0, c.messages.last().map_or(0, |m| m.time)))
        });
        // Keep the existing member order in the server view. In the inbox,
        // groups and pairs share a single list ordered by local activity.
        let index = inbox.then(|| {
            let mut order = groups
                .iter()
                .map(|(id, _)| Thread::Group(**id))
                .chain(matches.iter().map(|m| Thread::Direct(m.id)))
                .collect::<Vec<_>>();
            order.sort_by_cached_key(|&t| {
                let c = self.inbox.contact(t);
                std::cmp::Reverse((
                    self.is_favorite(t),
                    c.is_some_and(|c| c.unread > 0),
                    c.and_then(|c| c.messages.last()).map_or(0, |m| m.time),
                ))
            });

            order
                .into_iter()
                .enumerate()
                .map(|(i, t)| (t, i))
                .collect::<HashMap<_, _>>()
        });
        if matches.is_empty() && groups.is_empty() && !query.is_empty() {
            paragraph(
                ui,
                list.shrink(8.),
                tr("Nenhum membro encontrado."),
                13.,
                tones().sub,
            );
        }
        let mut area = ui.new_child(UiBuilder::new().max_rect(list).id_salt("server-members"));
        area.shrink_clip_rect(list);

        let reveal = std::mem::take(&mut self.inbox.reveal);
        let mut hidden_unread = 0_u32;
        let mut first_hidden = None;
        let mut clicked = None;
        let mut profile = None;
        let height = if ui.ctx().content_rect().height() < 672. {
            36.
        } else {
            40.
        };
        let _scroll = ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(("roster", self.inbox.show_hidden))
            .show(&mut area, |ui| {
                let bounds = ui.max_rect();
                ui.set_min_height((matches.len() + groups.len()) as f32 * height);
                for (i, (&id, c)) in groups.iter().copied().enumerate() {
                    let t = Thread::Group(id);
                    let position = index.as_ref().map_or(i, |index| index[&t]);
                    let row = rect(
                        bounds.left(),
                        bounds.top() + position as f32 * height,
                        bounds.width(),
                        height - 2.,
                    );
                    if reveal && self.inbox.open == Some(t) {
                        ui.scroll_to_rect(row, None);
                    }
                    if !ui.is_rect_visible(row) {
                        if c.unread > 0 {
                            hidden_unread = hidden_unread.saturating_add(c.unread);
                            first_hidden.get_or_insert(t);
                        }
                        continue;
                    }
                    let response = action(ui, row, format!("private-group-{i}"));
                    if self.inbox.open == Some(t) || response.hovered() {
                        bg(
                            ui,
                            row,
                            8,
                            if self.inbox.open == Some(t) {
                                accent_surface()
                            } else {
                                tones().over
                            },
                        );
                    }
                    groups::group_icon(ui, row.left_center() + vec2(20., 0.), 27.);
                    let p = row.left_center() + vec2(40., 0.);
                    let width = row.width() - 67.;
                    strong(
                        ui,
                        p - vec2(0., 7.),
                        &fit(ui, &c.profile.name, width, BOLD, 12.5),
                        12.5,
                        tones().fg,
                    );
                    let preview = if c.is_typing() {
                        tr("Digitando…").to_string()
                    } else if self.has_draft(t) {
                        tr("Rascunho").to_string()
                    } else if !c.connected {
                        tr("Grupo offline").to_string()
                    } else {
                        c.messages.last().map_or_else(
                            || tr("Grupo privado").to_string(),
                            chat::model::short_text,
                        )
                    };
                    label(
                        ui,
                        p + vec2(0., 8.),
                        &fit(ui, &preview, width, NORMAL, 11.),
                        11.,
                        tones().sub,
                    );
                    if c.unread > 0 {
                        unread_dot(ui, row.right_center() - vec2(14., 0.), c.unread);
                    } else if self.is_favorite(t) {
                        solid(ui, row.right_center() - vec2(15., 0.), ic::STAR, 14., GOLD);
                    }
                    response
                        .widget_info(|| WidgetInfo::labeled(Role::Button, true, &c.profile.name));
                    if tip(response, &c.profile.name).clicked() {
                        clicked = Some(t);
                    }
                }
                for (i, person) in matches.iter().enumerate() {
                    let position = index
                        .as_ref()
                        .map_or(groups.len() + i, |index| index[&Thread::Direct(person.id)]);
                    let row = rect(
                        bounds.left(),
                        bounds.top() + position as f32 * height,
                        bounds.width(),
                        height - 2.,
                    );
                    let contact = self.inbox.contacts.get(&person.id);
                    let count = contact.map_or(0, |c| c.unread);
                    if row.top() < list.top() || row.bottom() > list.bottom() {
                        if reveal && self.inbox.open == Some(Thread::Direct(person.id)) {
                            ui.scroll_to_rect(row, None);
                        }
                        // A clipped badge needs a reachable target in the
                        // header. Do not count fully visible badges twice.
                        if count > 0
                            && (row.center().y - 11. < list.top()
                                || row.center().y + 11. > list.bottom())
                        {
                            hidden_unread = hidden_unread.saturating_add(count);
                            first_hidden.get_or_insert(Thread::Direct(person.id));
                        }
                    }
                    if !ui.is_rect_visible(row) {
                        continue;
                    }
                    let a = self.member_row(ui, row, person, contact, count);
                    #[cfg(debug_assertions)]
                    {
                        qa::target(format!("member-{i}"), row.center());
                        if self.hidden_chat(Thread::Direct(person.id)) {
                            qa::target("hidden-member", row.center());
                        }
                        if self
                            .chat_ui
                            .marks
                            .get(&Thread::Direct(person.id))
                            .is_some_and(|m| !m.saved.is_empty())
                        {
                            qa::target("saved-member", row.center());
                        }
                        if person.id != self.me && contact.is_some_and(|c| c.connected) {
                            qa::target(
                                if person.status == Availability::Away {
                                    "away-guest"
                                } else {
                                    "active-guest"
                                },
                                row.center(),
                            );
                        }
                    }
                    if a.secondary_clicked()
                        || (person.id == self.me
                            || contact.is_none_or(|c| {
                                !c.connected
                                    && c.messages.is_empty()
                                    && !self.has_draft(Thread::Direct(person.id))
                                    && !self.is_favorite(Thread::Direct(person.id))
                                    && !self.hidden_chat(Thread::Direct(person.id))
                            }))
                            && a.clicked()
                    {
                        profile = Some(person.id);
                    } else if a.clicked() && contact.is_some() {
                        clicked = Some(Thread::Direct(person.id));
                    }
                }
            });
        #[cfg(debug_assertions)]
        {
            self.checks.member_scroll = _scroll.state.clamped_offset().y;
        }
        if let Some(id) = first_hidden {
            let badge = header.right_center() - vec2(16., 0.);
            unread_dot(ui, badge, hidden_unread);
            let a = action(ui, square(badge, 28.), "unread-direct");
            if tip(a, tr("Abrir conversa não lida")).clicked() {
                clicked = Some(id);
            }
        }
        if let Some(id) = profile {
            self.dialog = Some(Dialog::Person(id));
        } else if let Some(id) = clicked {
            self.open_private(id);
        }
    }

    fn member_row(
        &self,
        ui: &Ui,
        row: Rect,
        person: &RosterMember,
        contact: Option<&Contact>,
        count: u32,
    ) -> Response {
        let own = person.id == self.me;
        let can_open = own
            || contact.is_some_and(|c| {
                c.connected
                    || !c.messages.is_empty()
                    || self.is_favorite(Thread::Direct(person.id))
                    || self.has_draft(Thread::Direct(person.id))
            });
        let a = if can_open || !own {
            action(ui, row, ("member", person.id))
        } else {
            ui.interact(
                row,
                ui.scope_id().with(("member", person.id)),
                Sense::hover(),
            )
        };
        let active = self.inbox.open == Some(Thread::Direct(person.id));
        let typing = contact.is_some_and(Contact::is_typing);
        let hot = can_open && (a.hovered() || a.has_focus());
        let fill = if active {
            accent_surface()
        } else if hot {
            tones().field
        } else {
            tones().side
        };
        if active || hot {
            bg(ui, row, 8, fill);
        }
        let c = row.left_center() + vec2(20., 0.);
        self.member_avatar(ui, c, 26., person.id, person.profile.avatar);
        let status = status_dot(ui, c + vec2(9., 9.), fill, person.status);
        let preview = if self.inbox.open.is_some() && !typing {
            contact
                .and_then(|c| c.messages.last())
                .map(chat::model::short_text)
        } else {
            None
        };
        let draft = !active && self.has_draft(Thread::Direct(person.id));
        let label = if typing {
            tr("Digitando…")
        } else if draft {
            tr("Rascunho")
        } else {
            preview.as_deref().unwrap_or(status)
        };
        text(
            ui,
            c + vec2(22., 8.),
            Align2::LEFT_CENTER,
            &fit(ui, label, row.width() - 75., NORMAL, 11.),
            NORMAL,
            11.,
            if typing || draft {
                accent_ink()
            } else if person.status == Availability::Away && preview.is_none() {
                GOLD
            } else {
                tones().muted
            },
        );
        let suffix = if own { tr(" (você)") } else { "" };
        let name = format!("{}{suffix}", person.profile.name);
        let w = row.width() - 75. - if person.host { 21. } else { 0. };
        let color = if person.status == Availability::Offline {
            tones().muted
        } else if active {
            accent_ink()
        } else if hot || count > 0 {
            tones().fg
        } else {
            tones().sub
        };
        let name = text(
            ui,
            c + vec2(22., -7.),
            Align2::LEFT_CENTER,
            &fit(ui, &name, w, BOLD, 13.),
            if active || count > 0 { BOLD } else { NORMAL },
            13.,
            color,
        );
        if person.host {
            solid(
                ui,
                name.right_center() + vec2(12., 0.),
                ic::CROWN_SIMPLE,
                13.,
                GOLD,
            );
        }
        let end = row.right_center() - vec2(17., 0.);
        if count > 0 {
            unread_dot(ui, end, count);
        } else if self.is_favorite(Thread::Direct(person.id)) {
            solid(ui, end, ic::STAR, 14., GOLD);
        } else if hot || active {
            glyph(
                ui,
                end,
                if own {
                    ic::USER_CIRCLE
                } else {
                    ic::CHAT_CIRCLE
                },
                17.,
                accent_ink(),
            );
        } else if typing {
            glyph(ui, end, ic::DOTS_THREE, 18., accent_ink());
        } else if self.overrides.board.muted.contains(&person.device) {
            glyph(ui, end, ic::SPEAKER_SLASH, 16., tones().muted);
        }

        if !a.hovered() {
            a
        } else if !can_open {
            tip(
                a,
                &interpolate(
                    "{} • {label}   •   Clique com o botão direito para ajustar os efeitos",
                    &[&person.profile.name, &label],
                ),
            )
        } else if own {
            tip(a, tr("Ver meu perfil"))
        } else {
            tip(
                a,
                &interpolate(
                    "Conversar com {}   •   Clique direito para ver o perfil e {} efeitos",
                    &[
                        &person.profile.name,
                        &if self.overrides.board.muted.contains(&person.device) {
                            tr("reativar")
                        } else {
                            tr("silenciar")
                        },
                    ],
                ),
            )
        }
    }
}
