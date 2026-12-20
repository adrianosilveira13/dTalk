//! Display all authorized members. Keep private chat tied to a live link.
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
        input(
            ui,
            rect(r.left(), r.top(), r.width(), 32.),
            "member-search",
            &mut self.member_filter,
            tr("Buscar membros"),
            MAX_NAME,
        );
        let query = search_key(&self.member_filter);
        let matches: Vec<_> = members
            .iter()
            .filter(|m| query.is_empty() || search_key(&m.profile.name).contains(&query))
            .collect();
        let header = rect(r.left(), r.top() + 35., r.width(), 28.);
        let title = text(
            ui,
            header.left_center() + vec2(10., 0.),
            Align2::LEFT_CENTER,
            &interpolate("MEMBROS  •  {}", &[&matches.len()]),
            HEAVY,
            11.,
            tones().muted,
        );
        tip(
            ui.interact(title, ui.scope_id().with("members-info"), Sense::hover()),
            tr("Todos os membros deste servidor. Clique em quem está conectado para conversar."),
        );
        let list = Rect::from_min_max(header.left_bottom(), r.right_bottom());
        if matches.is_empty() && !query.is_empty() {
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
        let height = if ui.ctx().content_rect().height() < 672. {
            36.
        } else {
            40.
        };
        let _scroll = ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("roster")
            .show(&mut area, |ui| {
                let bounds = ui.max_rect();
                ui.set_min_height(matches.len() as f32 * height);
                for (i, person) in matches.iter().enumerate() {
                    let row = rect(
                        bounds.left(),
                        bounds.top() + i as f32 * height,
                        bounds.width(),
                        height - 2.,
                    );
                    let contact = self.inbox.contacts.get(&person.id);
                    let count = contact.map_or(0, |c| c.unread);
                    if row.top() < list.top() || row.bottom() > list.bottom() {
                        if reveal && self.inbox.open == Some(person.id) {
                            ui.scroll_to_rect(row, None);
                        }
                        // A clipped badge needs a reachable target in the
                        // header. Do not count fully visible badges twice.
                        if count > 0
                            && (row.center().y - 11. < list.top()
                                || row.center().y + 11. > list.bottom())
                        {
                            hidden_unread = hidden_unread.saturating_add(count);
                            first_hidden.get_or_insert(person.id);
                        }
                    }
                    if !ui.is_rect_visible(row) {
                        continue;
                    }
                    let a = self.member_row(ui, row, person, contact, count);
                    #[cfg(debug_assertions)]
                    {
                        qa::target(format!("member-{i}"), row.center());
                        if person.id != self.me && contact.is_some() {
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
                        || (person.id == self.me || person.status == Availability::Offline)
                            && a.clicked()
                    {
                        self.dialog = Some(Dialog::Person(person.id));
                    } else if a.clicked()
                        && contact.is_some()
                        && person.status != Availability::Offline
                    {
                        clicked = Some(person.id);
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
        if let Some(id) = clicked {
            self.open_inbox(Some(id));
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
        let can_open = person.status != Availability::Offline && (own || contact.is_some());
        let a = if can_open || !own {
            action(ui, row, ("member", person.id))
        } else {
            ui.interact(
                row,
                ui.scope_id().with(("member", person.id)),
                Sense::hover(),
            )
        };
        let active = self.inbox.open == Some(person.id);
        let typing = contact
            .and_then(|c| c.typing)
            .is_some_and(|time| time.elapsed() < Duration::from_secs(3));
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
        let label = status_dot(ui, c + vec2(9., 9.), fill, person.status);
        text(
            ui,
            c + vec2(22., 8.),
            Align2::LEFT_CENTER,
            label,
            NORMAL,
            11.,
            if person.status == Availability::Away {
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
