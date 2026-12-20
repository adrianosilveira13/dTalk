use super::*;
use art::Ink;

pub(super) const LABEL_COLOR: Color32 = rgb(0xf3f0ff);

#[derive(Clone, Copy, Default)]
pub(super) enum Kind {
    #[default]
    Plain,
    Outline,
    Primary,
    Toggle(bool),
    Language(bool),
}

impl Kind {
    pub(super) fn hover_overlay(self, hover: f32) -> Color32 {
        // The primary fill already has color. Limit the white overlay so the
        // small next-step label stays legible in every palette.
        let alpha = if matches!(self, Self::Primary) {
            12.
        } else {
            24.
        };
        Color32::from_white_alpha((alpha * hover) as u8)
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Button {
    label: &'static str,
    before: &'static str,
    after: &'static str,
    kind: Kind,
    icon_only: bool,
}

impl Button {
    pub fn new(label: &'static str) -> Self {
        Self {
            label,
            ..Self::default()
        }
    }
    pub fn before(mut self, symbol: &'static str) -> Self {
        self.before = symbol;
        self
    }
    pub fn after(mut self, symbol: &'static str) -> Self {
        self.after = symbol;
        self
    }
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }
    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }
    pub fn width(self, ui: &Ui, scale: f32) -> f32 {
        if self.icon_only {
            return 64. * scale;
        }
        let icons = usize::from(!self.before.is_empty()) + usize::from(!self.after.is_empty());
        width(ui, self.label, BOLD, 21. * scale) + (42. + 35. * icons as f32) * scale
    }
}

pub(super) struct Controls {
    pub scale: f32,
    pub ink: Ink,
    pub animate: bool,
    pub press: Option<Press>,
}

impl Controls {
    pub fn hit(&mut self, ui: &Ui, r: Rect, button: Button, press: Press) {
        let key = match press {
            Press::Choose(Event::Reduced(_)) => Press::Choose(Event::Reduced(false)),
            _ => press,
        };
        if self.button(ui, r, button, key).clicked() {
            self.press = Some(press);
        }
    }

    fn hover(&self, ui: &Ui, a: &Response) -> f32 {
        if self.animate && ui.is_enabled() {
            ui.ctx()
                .animate_bool_with_time(a.id.with("hover"), a.hovered(), 0.18)
        } else {
            f32::from(a.hovered())
        }
    }

    fn button(
        &self,
        ui: &Ui,
        r: Rect,
        btn: Button,
        key: impl std::hash::Hash + std::fmt::Debug,
    ) -> Response {
        let s = self.scale;
        let a = action(ui, r, key);
        a.widget_info(|| match btn.kind {
            Kind::Language(on) | Kind::Toggle(on) => {
                WidgetInfo::selected(Role::Button, a.enabled(), on, btn.label)
            }
            _ => WidgetInfo::labeled(Role::Button, a.enabled(), btn.label),
        });
        if a.gained_focus() {
            a.scroll_to_me(None);
        }
        let hover = self.hover(ui, &a);
        let lift = if self.animate { 2. * s * hover } else { 0. };
        let r = r.translate(vec2(0., -lift));
        let radius = (18. * s).round() as u8;
        match btn.kind {
            Kind::Primary => {
                art::shadow(ui, r, radius, s * 0.4);
                bg(ui, r, radius, self.ink.deep);
                border(ui, r, radius, Color32::from_white_alpha(68));
            }
            Kind::Outline | Kind::Language(_) => {
                bg(ui, r, radius, rgb(0xefedff).gamma_multiply(0.047));
                border(ui, r, radius, rgb(0xeceaff).gamma_multiply(0.19));
            }
            Kind::Toggle(true) => {
                bg(ui, r, radius, self.ink.selected);
                border(ui, r, radius, self.ink.accent);
            }
            _ => {}
        }
        if hover > 0. {
            bg(ui, r, radius, btn.kind.hover_overlay(hover));
        }
        if a.has_focus() {
            focus(ui, r, radius, s);
        }
        let color = LABEL_COLOR;
        if btn.icon_only {
            glyph(ui, r.center(), btn.before, 24. * s, color);
            return tip(a, btn.label);
        }
        let mut left = r.left() + 21. * s;
        let edge = matches!(btn.kind, Kind::Language(_));
        let right = matches!(btn.kind, Kind::Language(true)) || !btn.after.is_empty();
        let icons = usize::from(!btn.before.is_empty()) + usize::from(right);
        let available = r.width() - (if edge { 42. } else { 18. } + 35. * icons as f32) * s;
        let size = (21. * s)
            .min(21. * s * available / width(ui, btn.label, BOLD, 21. * s).max(1.))
            .max(11.);
        let label = fit(ui, btn.label, available, BOLD, size);
        let w = width(ui, &label, BOLD, size);
        if !edge {
            left = r.center().x - (w + icons as f32 * 35. * s) / 2.;
        }
        let mid = r.center().y;
        if !btn.before.is_empty() {
            glyph(ui, pos2(left + 11. * s, mid), btn.before, 22. * s, color);
            left += 35. * s;
        }
        text(
            ui,
            pos2(left, mid),
            Align2::LEFT_CENTER,
            &label,
            BOLD,
            size,
            color,
        );
        if matches!(btn.kind, Kind::Language(true)) {
            glyph(
                ui,
                pos2(r.right() - 32. * s, mid),
                ic::CHECK_CIRCLE,
                23. * s,
                color,
            );
        } else if !btn.after.is_empty() {
            glyph(ui, pos2(left + w + 24. * s, mid), btn.after, 22. * s, color);
        }
        if label == btn.label {
            a
        } else {
            tip(a, btn.label)
        }
    }

    pub fn header(&mut self, ui: &mut Ui, r: Rect, tour: &Tour, seconds: f32) {
        let l = tour.labels();
        let s = self.scale;
        let gap = 16. * s;
        let show_skip = tour.page != Some(STEPS - 1);
        let repeat = Button::new(l.replay)
            .before(ic::ARROW_COUNTER_CLOCKWISE)
            .icon_only();
        let mut reduce = Button::new(l.reduce)
            .before(if tour.reduced {
                ic::PAUSE_CIRCLE
            } else {
                ic::PLAY_CIRCLE
            })
            .kind(Kind::Toggle(tour.reduced));
        let mut locale = Button::new(l.name).before(ic::GLOBE).kind(Kind::Outline);
        let mut skip = Button::new(l.skip);
        let total = |reduce: Button, language: f32, skip: Button| {
            repeat.width(ui, s)
                + reduce.width(ui, s)
                + language
                + gap * 2.
                + if show_skip {
                    skip.width(ui, s) + gap
                } else {
                    0.
                }
        };
        let mut language = 281. * s;
        if total(reduce, language, skip) + 205. * s > r.width() {
            reduce = reduce.icon_only();
        }
        if total(reduce, language, skip) + 205. * s > r.width() {
            locale = locale.icon_only();
            language = 64. * s;
        }
        if total(reduce, language, skip) + 90. * s > r.width() {
            skip = skip.before(ic::X).icon_only();
        }
        let mut x = r.right() - total(reduce, language, skip);
        let y = r.center().y;
        art::mark(ui, r.left_center() + vec2(27.5 * s, 0.), 55. * s, seconds);
        if x - r.left() > 185. * s {
            text(
                ui,
                r.left_center() + vec2(71. * s, 0.),
                Align2::LEFT_CENTER,
                "Manga",
                HEAVY,
                34. * s,
                rgb(0xfbfaff),
            );
        }
        let mut item = |w: f32, h: f32| {
            let b = rect(x, y - h / 2., w, h);
            x += w + gap;
            b
        };
        self.hit(ui, item(64. * s, 60. * s), repeat, Press::Replay);
        self.hit(
            ui,
            item(reduce.width(ui, s), 60. * s),
            reduce,
            Press::Choose(Event::Reduced(!tour.reduced)),
        );
        let anchor = self.button(ui, item(language, 78. * s), locale, "language-menu");
        let anchor = tip(anchor, l.language);
        if ui.is_enabled() {
            Popup::menu(&anchor)
                .gap(7.)
                .width(281. * s)
                .frame(
                    egui::Frame::NONE
                        .fill(rgb(0x1a1737))
                        .corner_radius(12)
                        .inner_margin(6)
                        .stroke(Stroke::new(1., rgb(0x52497c))),
                )
                .show(|ui| {
                    ScrollArea::vertical().max_height(350. * s).show(ui, |ui| {
                        for (i, row) in LABELS.iter().enumerate() {
                            let (slot, _) =
                                ui.allocate_exact_size(vec2(270. * s, 56. * s), Sense::hover());
                            let choice = Button::new(row.name)
                                .kind(Kind::Language(tour.language == i as u8));
                            self.hit(
                                ui,
                                slot.shrink(2.),
                                choice,
                                Press::Choose(Event::Language(i as u8)),
                            );
                            if self.press.is_some() {
                                ui.close();
                            }
                        }
                    });
                });
        }
        if show_skip {
            self.hit(
                ui,
                item(skip.width(ui, s), 60. * s),
                skip,
                Press::Choose(Event::Explore),
            );
        }
    }

    pub fn footer(&mut self, ui: &Ui, r: Rect, tour: &Tour, page: usize) {
        let s = self.scale;
        let l = tour.labels();
        let dot_scale = s.min(r.width() / 490.);
        let nav_width = 217. * dot_scale;
        let side = (246. * s).min((r.width() - nav_width) / 2. - 16. * dot_scale);
        let y = r.center().y;
        let mut back = if page == 0 {
            Button::new(l.replay).before(ic::ARROW_COUNTER_CLOCKWISE)
        } else {
            Button::new(l.back).before(ic::ARROW_LEFT)
        };
        let mut next = Button::new(l.next)
            .after(ic::ARROW_RIGHT)
            .kind(Kind::Primary);
        if side < 136. * s {
            back = back.icon_only();
            next = next.before(ic::ARROW_RIGHT).icon_only();
        }
        self.hit(
            ui,
            rect(r.left(), y - 30. * s, side, 60. * s),
            back,
            Press::Back,
        );
        let mut x = r.center().x - nav_width / 2.;
        for (i, (name, _)) in l.steps.iter().enumerate() {
            let selected = page == i;
            let w = if selected { 47. } else { 18. } * dot_scale;
            let hit = rect(
                x - 8. * dot_scale,
                y - 25. * s,
                w + 16. * dot_scale,
                50. * s,
            );
            let response = action(ui, hit, ("tour-page", i));
            response.widget_info(|| {
                WidgetInfo::selected(Role::Button, response.enabled(), selected, name)
            });
            let active = selected || response.hovered();
            let color = if active {
                self.ink.lit
            } else {
                rgb(0xdfd9ff).gamma_multiply(0.31)
            };
            let bar = rect(x, y - 5. * dot_scale, w, 10. * dot_scale);
            bg(ui, bar, 16, color);
            if response.has_focus() {
                focus(ui, bar, 16, dot_scale);
            }
            if tip(response, name).clicked() {
                self.press = Some(Press::Page(i));
            }
            x += w + 16. * dot_scale;
        }
        if page + 1 < STEPS {
            self.hit(
                ui,
                rect(r.right() - side, y - 33. * s, side, 66. * s),
                next,
                Press::Next,
            );
        }
    }

    pub fn palette(&mut self, ui: &Ui, region: Rect, tour: &Tour) {
        let s = self.scale.min(region.width() / 636.);
        for (i, color) in PALETTES.into_iter().enumerate() {
            let c = region.min + vec2(38. + 80. * i as f32, 42.) * s;
            let active = usize::from(tour.palette) == i;
            let name = tour.labels().colors[i];
            let hit = action(ui, square(c, 72. * s), ("tour-palette", i));
            hit.widget_info(|| WidgetInfo::selected(Role::Button, hit.enabled(), active, name));
            let radius = (32. + self.hover(ui, &hit) * 2.) * s;
            ui.painter().circle_filled(c, radius, color);
            if active {
                ui.painter()
                    .circle_stroke(c, 38.5 * s, Stroke::new(3. * s, Color32::WHITE));
                glyph(ui, c, ic::CHECK, 25. * s, rgb(0x121221));
            }
            if hit.has_focus() {
                focus(ui, square(c, 70. * s), 8, s);
            }
            if hit.gained_focus() {
                hit.scroll_to_me(None);
            }
            if tip(hit, name).clicked() {
                self.press = Some(Press::Choose(Event::Palette(i as u8)));
            }
        }
    }
}

fn focus(ui: &Ui, r: Rect, radius: u8, s: f32) {
    ui.painter().rect_stroke(
        r.expand(4. * s),
        radius,
        Stroke::new((2.5 * s).max(1.5), Color32::WHITE),
        StrokeKind::Outside,
    );
}
