use super::*;

impl Feed<'_> {
    fn people(&self, users: &[Uid]) -> String {
        let mut names = users
            .iter()
            .take(8)
            .map(|uid| {
                self.names
                    .members
                    .iter()
                    .find(|(id, _)| id == uid)
                    .map_or_else(|| tr("Participante").to_owned(), |(_, name)| name.clone())
            })
            .collect::<Vec<_>>()
            .join(", ");
        if users.len() > 8 {
            names.push_str(&format!(" +{}", users.len() - 8));
        }
        names
    }

    pub(super) fn poll(&mut self, ui: &Ui, r: Rect, m: &Chat, p: &Poll<'_>) {
        let total = m
            .reactions
            .iter()
            .filter(|v| p.answer(v.icon).is_some())
            .map(|v| v.users.len())
            .sum::<usize>();
        let open = p.open(now()) && self.app.live_message(m.id);
        let w = r.width().min(485.);
        for (i, choice) in p.options.iter().enumerate() {
            let revealed = self.marks.disclosure(m.id).shows(Part::Answer(BALLOT[i].1));
            let text_choice = markup::preview(choice, revealed);
            let hidden = !revealed && text_choice.as_ref() != *choice;
            let choice = text_choice.as_ref();
            let icon = BALLOT[i].1;
            let users = m
                .reactions
                .iter()
                .find(|v| v.icon == icon)
                .map_or(&[][..], |v| v.users.as_slice());
            let own = users.contains(&self.app.me);
            let pct = users.len() as f32 / total.max(1) as f32;
            let b = rect(r.left(), r.top() + i as f32 * 35., w, 31.);
            let hit = action(ui, b, ("vote", m.id, icon));
            #[cfg(debug_assertions)]
            qa::target(format!("vote-{i}"), b.center());
            bg(
                ui,
                b,
                7,
                if hit.hovered() {
                    tones().over
                } else {
                    tones().field
                },
            );
            if !users.is_empty() {
                bg(
                    ui,
                    b.with_max_x(b.left() + w * pct),
                    6,
                    glass(accent(), if own { 84 } else { 46 }),
                );
            }
            if own {
                border(ui, b, 7, accent());
            }
            draw_reaction(ui, b.left_center() + vec2(16., 0.), icon, 17.);
            let txt = if w > 228. {
                format!("{}   {:.0}%", users.len(), 100. * pct)
            } else {
                users.len().to_string()
            };
            let n = text(
                ui,
                b.right_center() - vec2(10., 0.),
                Align2::RIGHT_CENTER,
                &txt,
                BOLD,
                12.,
                if own { accent_ink() } else { tones().sub },
            );
            strong(
                ui,
                b.left_center() + vec2(31., 0.),
                &fit(ui, choice, (n.left() - b.left() - 37.).max(16.), BOLD, 13.),
                13.,
                tones().fg,
            );
            let hint = if hidden {
                tr("Revelar spoiler").to_string()
            } else if users.is_empty() {
                choice.to_string()
            } else {
                format!("{choice}\n{}", self.people(users))
            };
            hit.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &hint));
            if tip(hit, &hint).clicked() {
                self.intent = Some(if self.results {
                    Intent::Jump(m.id)
                } else if hidden {
                    Intent::Follow(m.id, Target::Reveal(Part::Answer(icon)))
                } else if open {
                    Intent::React(m.id, icon)
                } else {
                    Intent::Reactors(m.id)
                });
            }
        }
        let status = if !open {
            tr("Encerrada")
        } else if p.multiple {
            tr("Várias opções")
        } else {
            tr("Uma opção")
        };
        let votes = if total == 1 {
            tr("1 voto").to_owned()
        } else {
            interpolate("{} votos", &[&total])
        };
        let mut line = format!("{votes} · {status}");
        if open && p.closes > 0 {
            let minutes = (p.closes - now().min(p.closes)).div_ceil(60_000);
            if minutes > 60 {
                line.push_str(&format!(" · {} h", minutes.div_ceil(60)));
            } else {
                line.push_str(&format!(" · {minutes} min"));
            }
            ui.ctx().request_repaint_after(Duration::from_secs(15));
        }
        let row = rect(r.left(), r.top() + p.options.len() as f32 * 35., w, 24.);
        let hit = action(ui, row, ("voters", m.id));
        #[cfg(debug_assertions)]
        qa::target("view-votes", row.center());
        label(
            ui,
            row.left_center(),
            &fit(ui, &line, w, NORMAL, 12.),
            12.,
            if hit.hovered() {
                accent_ink()
            } else {
                tones().muted
            },
        );
        if tip(hit, tr("Ver votos")).clicked() {
            self.intent = Some(Intent::Reactors(m.id))
        }
    }

    pub(super) fn reactions(&mut self, ui: &Ui, r: Rect, m: &Chat, cols: usize) {
        for (i, reaction) in m.reactions.iter().enumerate() {
            let icon = reaction.icon;
            let b = rect(
                r.left() + (i % cols) as f32 * PILL_STEP,
                r.top() + (i / cols) as f32 * REACTION_LINE + 1.,
                (PILL_STEP - 4.).min(r.width()),
                26.,
            );
            let hit = action(ui, b, ("pill", m.id, icon));
            let own = reaction.users.contains(&self.app.me);
            bg(
                ui,
                b,
                7,
                if own {
                    accent_surface()
                } else if hit.hovered() {
                    tones().over
                } else {
                    tones().field
                },
            );
            let edge = if own {
                accent()
            } else if hit.hovered() {
                tones().dim
            } else {
                glass(tones().dim, 105)
            };
            border(ui, b, 7, edge);
            draw_counted_reaction(
                ui,
                b.center(),
                icon,
                reaction.users.len(),
                if own { accent_ink() } else { tones().sub },
            );
            let names = self.people(&reaction.users);
            hit.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &names));
            if tip(hit, &names).clicked() {
                self.intent = Some(if self.results {
                    Intent::Jump(m.id)
                } else if self.app.live_message(m.id) {
                    Intent::React(m.id, icon)
                } else {
                    Intent::Reactors(m.id)
                });
            }
        }
    }

    pub(super) fn actions(&mut self, ui: &Ui, row: Rect, m: &Chat, revealed: bool) {
        let id = m.id;
        let live = self.app.live_message(id) && Poll::parse(body(m)).is_none();
        let saved = self.marks.saved.contains(&id);
        let active = m
            .reactions
            .iter()
            .any(|r| r.icon == 0 && r.users.contains(&self.app.me));
        let wide = !self.side && row.width() > 390.;
        let options = [
            (
                ic::DOTS_THREE,
                tr("Mais ações"),
                Intent::Menu(id),
                true,
                false,
            ),
            (
                ic::ARROW_BEND_UP_LEFT,
                tr("Responder"),
                Intent::Reply(id),
                !self.results,
                false,
            ),
            (
                ic::ARROW_SQUARE_OUT,
                tr("Ir à mensagem"),
                Intent::Jump(id),
                self.results,
                false,
            ),
            (
                ic::EYE_SLASH,
                tr("Ocultar spoiler"),
                Intent::Follow(id, Target::Hide),
                revealed,
                false,
            ),
            (
                ic::HEART,
                tr("Coração"),
                Intent::React(id, 0),
                live && !self.results,
                active,
            ),
            (
                ic::SMILEY,
                tr("Adicionar reação"),
                Intent::ChooseReaction(id),
                live && !self.results && wide && self.app.more_reactions(),
                false,
            ),
            (
                ic::BOOKMARK_SIMPLE,
                if saved {
                    tr("Remover dos salvos")
                } else {
                    tr("Salvar mensagem")
                },
                Intent::Save(id),
                wide,
                saved,
            ),
            (
                ic::PENCIL_SIMPLE,
                tr("Editar"),
                Intent::Edit(id),
                wide && m.author == self.app.me && live && !self.results,
                false,
            ),
            (
                ic::ARROW_BEND_UP_RIGHT,
                tr("Encaminhar"),
                Intent::Forward(id),
                wide && !self.results && peer_rooms::hub::PrivateFile::parse(body(m), id).is_none(),
                false,
            ),
        ];
        let n = options.iter().filter(|opt| opt.3).count();
        let y = row.top() + 10.;
        let right = row.right() - 3.;
        let bar = rect(
            right - 28. * n as f32 - 4.,
            y - 15.,
            28. * n as f32 + 4.,
            31.,
        );
        bg(ui, bar, 8, tones().panel);
        border(ui, bar, 8, rim());
        for (i, (icon, hint, act, _, on)) in options.into_iter().filter(|opt| opt.3).enumerate() {
            let c = pos2(right - 16. - 28. * i as f32, y + 0.5);
            let hit = action(ui, square(c, 26.), ("quick", id, i));
            if hit.hovered() || hit.has_focus() {
                bg(ui, hit.rect, 6, tones().over);
            }
            hit.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), hint));
            if on {
                solid(
                    ui,
                    c,
                    icon,
                    17.,
                    if icon == ic::HEART {
                        CORAL
                    } else {
                        accent_ink()
                    },
                )
            } else {
                glyph(
                    ui,
                    c,
                    icon,
                    17.,
                    if hit.hovered() {
                        tones().fg
                    } else {
                        tones().sub
                    },
                )
            }
            if tip(hit, hint).clicked() {
                self.intent = Some(act)
            }
        }
    }
}
