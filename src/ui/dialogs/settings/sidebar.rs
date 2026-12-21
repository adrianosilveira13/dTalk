use super::*;

pub(super) const WIDTH: f32 = 242.;

// The compositor can constrain the initial window below its requested
// minimum on fractional-DPI monitors. Reserve the footer first, then fit
// all tabs, including their focus rings, in the remaining space.
struct SidebarLayout {
    title: Option<f32>,
    search: Rect,
    heading: f32,
    gap: f32,
    step: f32,
    footer: f32,
    divider: f32,
}

impl SidebarLayout {
    fn new(side: Rect) -> Self {
        let height = side.height();
        let space = ((height - 480.) / 90.).clamp(0., 1.);
        let short = height < 365.;
        let title = (height >= 540.).then_some(side.top() + 24. + 13. * space);
        let search = rect(
            side.left() + 14.,
            side.top()
                + if title.is_some() {
                    43. + 25. * space
                } else if short {
                    3.
                } else {
                    8.
                },
            side.width() - 28.,
            if short {
                24.
            } else {
                32. + (CONTROL_HEIGHT - 32.) * space
            },
        );
        let footer = side.bottom() - 28. - 8. * space;
        let divider = footer - 27. - 4. * space;
        let rows = Page::ALL.len() as f32;
        let groups = Page::ALL.iter().filter(|p| p.group().is_some()).count() as f32;
        let available = divider - search.bottom() - 10.;
        let heading = 18. + 5. * space;
        let gap = 3. + 3. * space;
        let headings = groups * heading + (groups - 1.) * gap;
        let grouped = available >= rows * 21. + headings;
        let step = ((available - if grouped { headings } else { 0. }) / rows).min(37.);
        Self {
            title,
            search,
            heading: if grouped { heading } else { 0. },
            gap: if grouped { gap } else { 0. },
            step,
            footer,
            divider,
        }
    }
}

impl Preferences {
    fn search(&mut self, ui: &mut Ui, r: Rect) -> bool {
        let start = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F));
        if !self.query.is_empty() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.query.clear();
        }
        bg(ui, r, 9, tones().base);
        glyph(
            ui,
            pos2(r.left() + 19., r.center().y),
            ic::MAGNIFYING_GLASS,
            18.,
            tones().muted,
        );
        let placeholder = tr("Buscar ajustes");
        let shortcut =
            self.query.is_empty() && width(ui, placeholder, NORMAL, 13.5) < r.width() - 88.;
        let inset = if shortcut {
            49.
        } else if self.query.is_empty() {
            8.
        } else {
            32.
        };
        let field = Rect::from_min_max(r.min + vec2(34., 1.), r.max - vec2(inset, 1.));
        let response = ui.place(
            field,
            TextEdit::singleline(&mut self.query)
                .id_salt("find-settings")
                .font(font(NORMAL, 13.5))
                .frame(Frame::NONE)
                .desired_width(field.width())
                .align(Align2::LEFT_CENTER)
                .hint_text(
                    RichText::new(placeholder)
                        .font(font(NORMAL, 13.5))
                        .color(tones().muted),
                )
                .char_limit(60)
                .text_color(tones().fg),
        );
        #[cfg(debug_assertions)]
        qa::target("find-settings", response.rect.center());
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label(placeholder));
        if start {
            response.request_focus();
        }
        border(
            ui,
            r,
            9,
            if response.has_focus() {
                accent_ink()
            } else {
                tones().line
            },
        );
        if shortcut {
            text(
                ui,
                pos2(r.right() - 10., r.center().y),
                Align2::RIGHT_CENTER,
                "Ctrl F",
                BOLD,
                11.5,
                tones().muted,
            );
        } else if !self.query.is_empty()
            && icon_btn(
                ui,
                square(pos2(r.right() - 17., r.center().y), 26.),
                "reset-search",
                ic::X,
                tr("Limpar busca"),
                tones().sub,
            )
        {
            self.query.clear();
            response.request_focus();
        }
        let query = search_key(&self.query);
        if response.changed() && !query.is_empty() {
            self.network.search(&query);
        }
        if query.is_empty() {
            return true;
        }
        let Some(first) = Page::first(&query) else {
            return false;
        };
        if response.changed() || !self.page.matches(&query) {
            self.page = first;
        }
        // Match TextEdit's keyboard target even if the OS moved focus after
        // queuing a key event for this window.
        if ui.memory(|m| m.has_focus(response.id)) {
            let forward = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown));
            let back = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp));
            if forward || back {
                let hits: Vec<_> = Page::ALL
                    .into_iter()
                    .filter(|p| p.matches(&query))
                    .collect();
                let at = hits.iter().position(|p| *p == self.page).unwrap_or(0);
                self.page = hits[(at + if back { hits.len() - 1 } else { 1 }) % hits.len()];
            }
        }
        if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            self.query.clear();
        }
        true
    }

    pub(super) fn sidebar(&mut self, app: &App, ui: &mut Ui, r: Rect) -> bool {
        let (x, y, w) = (r.left() + 14., r.top(), WIDTH - 28.);
        let side = rect(r.left(), y, WIDTH, r.height());
        ui.painter().rect_filled(
            side,
            CornerRadius {
                nw: 16,
                sw: 16,
                ne: 0,
                se: 0,
            },
            tones().body,
        );
        line(ui, side.right_top(), side.right_bottom(), tones().line);
        let layout = SidebarLayout::new(side);
        if let Some(center) = layout.title {
            glyph(ui, pos2(x + 16., center), ic::GEAR_SIX, 23., accent_ink());
            text(
                ui,
                pos2(x + 37., center),
                Align2::LEFT_CENTER,
                tr("Configurações"),
                HEAVY,
                19.,
                tones().fg,
            );
        }
        let found = self.search(ui, layout.search);
        let query = search_key(&self.query);
        let mut top = layout.search.bottom() + 5.;
        if !query.is_empty() && layout.heading > 0. {
            caption(ui, x + 9., top + 8., tr("RESULTADOS"));
            top += layout.heading;
        }
        for page in Page::ALL.into_iter().filter(|p| p.matches(&query)) {
            if query.is_empty()
                && layout.heading > 0.
                && let Some(group) = page.group()
            {
                if page != Page::Profile {
                    top += layout.gap;
                }
                caption(ui, x + 9., top + layout.heading * 0.45, group);
                top += layout.heading;
            }
            let item = rect(
                x,
                top,
                w,
                layout.step - if layout.step < 23. { 2. } else { 3. },
            );
            let a = action(ui, item, ("prefs-page", page));
            #[cfg(debug_assertions)]
            qa::target(format!("prefs-{page:?}"), item.center());
            if a.clicked() {
                self.page = page;
                self.query.clear();
                ui.ctx().request_repaint();
            }
            let current = page == self.page && found;
            let title = page.title();
            a.widget_info(|| WidgetInfo::labeled(Role::Tab, a.enabled(), title));
            ui.ctx()
                .accesskit_node_builder(a.id, |node| node.set_selected(current));
            let active = transition(ui.ctx(), a.id.with("active"), current, 0.16);
            let hover = transition(ui.ctx(), a.id.with("hover"), a.hovered(), 0.11);
            let base = tones().body.lerp_to_gamma(tones().field, hover);
            bg(ui, item, 8, base.lerp_to_gamma(accent_surface(), active));
            let color = tones()
                .sub
                .lerp_to_gamma(tones().fg, hover)
                .lerp_to_gamma(accent_ink(), active);
            glyph(ui, pos2(x + 18., item.center().y), page.icon(), 18., color);
            let room = w - 54.;
            let size = (14. * room / width(ui, title, BOLD, 14.).max(1.)).clamp(11.8, 14.);
            let visible = fit(ui, title, room, BOLD, size);
            strong(
                ui,
                pos2(x + 35., item.center().y - 0.75),
                &visible,
                size,
                color.lerp_to_gamma(tones().fg, active),
            );
            if active > 0. {
                border(
                    ui,
                    item.expand(1.),
                    8,
                    accent_ink().gamma_multiply(0.3 * active),
                );
                glyph(
                    ui,
                    pos2(item.right() - 11., item.center().y),
                    ic::CARET_RIGHT,
                    13.,
                    accent_ink().gamma_multiply(active),
                );
            }
            if a.has_focus() {
                ui.painter().rect_stroke(
                    item,
                    8,
                    Stroke::new(1.5, tones().fg),
                    StrokeKind::Outside,
                );
            }
            if visible != title {
                tip(a, title);
            }
            top += layout.step;
        }
        if !found {
            label(
                ui,
                pos2(x + 9., top + 14.),
                tr("Nenhum resultado"),
                13.,
                tones().muted,
            );
        }
        let foot = layout.footer;
        line(
            ui,
            pos2(x, layout.divider),
            pos2(x + w, layout.divider),
            tones().line,
        );
        let global = self.page.global() || app.mesh.is_none();
        let name = if global {
            "Manga"
        } else {
            app.guild().map_or(tr("Servidor"), |g| g.name.as_str())
        };
        if global {
            app_logo(ui, &app.logo, square(pos2(x + 22., foot), 34.));
        } else {
            app.photo
                .draw(ui, pos2(x + 22., foot), 36., app.prefs.profile.avatar);
        }
        strong(
            ui,
            pos2(x + 50., foot - 9.),
            &fit(ui, name, w - 50., BOLD, 13.5),
            13.5,
            tones().fg,
        );
        label(
            ui,
            pos2(x + 50., foot + 10.),
            if self.page.global() {
                tr("Neste computador")
            } else if global {
                tr("Padrão do aplicativo")
            } else {
                tr("Neste servidor")
            },
            12.,
            tones().muted,
        );
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_clears_the_footer_even_when_the_compositor_shrinks_the_window() {
        // At 150% a 1680 × 1050 output can yield 1260 × 788 physical pixels.
        for height in [344., 407., 460., 485., 788. / 1.5 - 40., 539., 570., 658.] {
            let frame = rect(13., 22., WIDTH, height);
            let layout = SidebarLayout::new(frame);
            let mut y = layout.search.bottom() + 5.;
            for page in Page::ALL {
                if page.group().is_some() {
                    if page != Page::Profile {
                        y += layout.gap;
                    }
                    y += layout.heading;
                }
                y += layout.step;
            }
            assert!(layout.step >= 18.);
            assert!(y <= layout.divider - 4.9, "{height}");
            assert!(layout.footer - layout.divider >= 26.9);
            assert!(frame.bottom() - layout.footer >= 27.9);
            if height >= 485. {
                assert!(layout.heading >= 18.);
                assert!(layout.step >= 21.);
            }
        }
    }
}
