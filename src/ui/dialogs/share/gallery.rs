use super::*;

impl Picker {
    pub(super) fn gallery(&mut self, ui: &mut Ui, r: Rect, host: Option<Host>, qa: bool) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let old = self.tab;
        let tabs = if w >= 635. { 348. } else { 327. };
        segments(
            ui,
            rect(x, y, tabs, 40.),
            "source",
            &["Janelas", "Telas", "Vídeo de teste"],
            &[ic::APP_WINDOW, ic::MONITOR, ic::MONITOR_PLAY],
            &mut self.tab,
        );
        if self.tab != old {
            self.target = (self.tab == 2).then_some(Target::Demo);
            self.filter.clear();
            self.changed = Instant::now();
            self.reset_scroll = true;
        }
        if self.tab != 2 {
            let reload = icon_btn(
                ui,
                square(pos2(r.right() - 16., y + 20.), 32.),
                "refresh",
                ic::ARROWS_CLOCKWISE,
                "Atualizar fontes",
                SUB,
            );
            if reload || self.inspected.elapsed() > Duration::from_secs(2) {
                self.refresh(qa);
            }
        }
        if self.tab == 0 {
            let bar = rect(x + tabs + 12., y, w - tabs - 52., 40.);
            self.reset_scroll |= search(ui, bar, &mut self.filter);
        }
        let body = Rect::from_min_max(pos2(x, y + 54.), r.max);
        self.live.poll(ui.ctx(), &self.sources, self.tab);
        let amount = if ui.ctx().global_style().animation_time == 0. {
            1.
        } else {
            (self.changed.elapsed().as_secs_f32() / 0.18).min(1.)
        };
        if amount < 1. {
            ui.ctx().request_repaint();
        }
        let mut content = ui.new_child(
            UiBuilder::new()
                .max_rect(body)
                .id_salt(("gallery", self.tab)),
        );
        content.shrink_clip_rect(body);
        content.multiply_opacity(0.3 + 0.7 * amount);
        let area = body.translate(vec2(0., 8. * (1. - amount).powi(2)));
        if self.tab == 2 {
            demo(&mut content, area);
        } else if self.hide_previews {
            let c = body.center();
            glyph(ui, c - vec2(0., 62.), ic::EYE_SLASH, 34., LILAC);
            middle(
                ui,
                c - vec2(0., 21.),
                "Você está compartilhando a tela inteira",
                HEAVY,
                16.,
                FG,
            );
            middle(
                ui,
                c + vec2(0., 5.),
                "As outras pessoas podem ver as prévias que você abrir.",
                NORMAL,
                13.,
                SUB,
            );
            if button(
                ui,
                Rect::from_center_size(c + vec2(0., 53.), vec2(178., 39.)),
                "reveal",
                ic::EYE,
                "Ver prévias",
                Btn::Soft,
            ) {
                self.hide_previews = false;
                self.changed = Instant::now();
            }
        } else {
            self.grid(&mut content, area, host, qa);
        }
        self.live.finish(ui.ctx(), &self.sources);
    }

    fn grid(&mut self, ui: &mut Ui, area: Rect, host: Option<Host>, qa: bool) {
        let filter = search_key(&self.filter);
        let mut found = vec![];
        for (i, source) in self.sources.iter().enumerate() {
            let target = source.target;
            if source_tab(Some(target)) != self.tab {
                continue;
            }
            if !filter.is_empty() {
                self.live.identify(target);
                let key = search_key(&format!("{} {}", source.label, self.live.name(target)));
                if !filter.split_whitespace().all(|part| key.contains(part)) {
                    continue;
                }
            }
            found.push(i);
        }
        if self.target.is_some()
            && !found
                .iter()
                .any(|&i| Some(self.sources[i].target) == self.target)
        {
            self.target = None;
        }
        if found.is_empty() {
            let c = area.center();
            let searching = !self.filter.trim().is_empty();
            let message = if searching {
                "Nenhum resultado para a busca"
            } else if self.tab == 0 {
                "Nenhuma janela disponível"
            } else {
                "Nenhuma tela disponível"
            };
            glyph(
                ui,
                c - vec2(0., 49.),
                if searching {
                    ic::MAGNIFYING_GLASS
                } else {
                    ic::MONITOR
                },
                33.,
                MUTED,
            );
            middle(ui, c - vec2(0., 6.), message, HEAVY, 16., FG);
            if searching {
                if button(
                    ui,
                    Rect::from_center_size(c + vec2(0., 38.), vec2(147., 37.)),
                    "clear-filter",
                    "",
                    "Limpar busca",
                    Btn::Soft,
                ) {
                    self.filter.clear();
                }
            } else {
                middle(
                    ui,
                    c + vec2(0., 21.),
                    if self.tab == 0 {
                        "Abra ou restaure o aplicativo e atualize a lista."
                    } else {
                        "Conecte um monitor e atualize a lista."
                    },
                    NORMAL,
                    13.,
                    SUB,
                );
            }
            return;
        }
        let gap = 12.;
        let cols = if found.len() == 1 { 1 } else { 2 };
        let rows = found.len().div_ceil(cols);
        let width =
            (area.width() - if rows > 2 { 9. } else { 0. } - (cols - 1) as f32 * gap) / cols as f32;
        let height = if rows == 1 {
            area.height().min(width * 0.69 + 56.)
        } else {
            ((area.height() - gap) * 0.5).max(145.)
        };
        let mut scroll = ScrollArea::vertical()
            .id_salt("sources")
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.reset_scroll) {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        scroll.show(ui, |ui| {
            let start = pos2(
                area.left(),
                ui.max_rect().top() + (area.top() - ui.clip_rect().top()).max(0.),
            );
            ui.set_min_height((height + gap) * rows as f32 - gap);
            for (n, &i) in found.iter().enumerate() {
                let col = n % cols;
                let row = n / cols;
                let card = rect(
                    start.x + col as f32 * (width + gap),
                    start.y + row as f32 * (height + gap),
                    width,
                    height,
                );
                if !ui.is_rect_visible(card) {
                    continue;
                }
                let source = &self.sources[i];
                self.live.identify(source.target);
                let a = action(ui, card, ("source-card", source.target));
                if a.clicked() {
                    self.target = Some(source.target);
                }
                let chosen = Some(source.target) == self.target;
                let active = transition(ui.ctx(), a.id.with("chosen"), chosen, 0.15);
                let hover = transition(ui.ctx(), a.id.with("hover"), a.hovered(), 0.12);
                bg(
                    ui,
                    card,
                    12,
                    FIELD
                        .lerp_to_gamma(OVER, hover)
                        .lerp_to_gamma(SELECT, active),
                );
                let stroke = rgb(0x41424d)
                    .lerp_to_gamma(rgb(0x706381), hover)
                    .lerp_to_gamma(LILAC, active);
                ui.painter().rect_stroke(
                    card,
                    12,
                    Stroke::new(1. + active, stroke),
                    StrokeKind::Inside,
                );
                let picture = card.shrink(7.).with_max_y(card.bottom() - 53.);
                let target = source.target;
                let preview = host.is_some_and(|host| {
                    (!qa || matches!(target, Target::Window { .. }))
                        && self.live.show(ui, host, target, picture)
                });
                if !preview {
                    bg(ui, picture, platform::previews::RADIUS, BASE);
                    middle(
                        ui,
                        picture.center(),
                        "Prévia indisponível",
                        NORMAL,
                        13.,
                        MUTED,
                    );
                }
                let cy = card.bottom() - 26.5;
                let x = card.left() + 43.;
                self.live.icon(ui, target, pos2(card.left() + 22., cy));
                let title = fit(ui, &source.label, width - 82., BOLD, 13.5);
                strong(ui, pos2(x, cy - 9.), &title, 13.5, FG);
                let detail = format!(
                    "{}  ·  {} × {}",
                    self.live.name(target),
                    source.width,
                    source.height
                );
                label(
                    ui,
                    pos2(x, cy + 9.),
                    &fit(ui, &detail, width - 78., NORMAL, 12.),
                    12.,
                    SUB,
                );
                let dot = pos2(card.right() - 21., cy);
                if active > 0. {
                    ui.painter().circle_filled(dot, 10. * active, VIOLET);
                    glyph(ui, dot, ic::CHECK, 14., FG.gamma_multiply(active));
                } else {
                    glyph(
                        ui,
                        dot,
                        ic::CIRCLE,
                        17.,
                        if a.hovered() { LILAC } else { DIM },
                    );
                }
                if title != source.label {
                    tip(a, &source.label);
                }
            }
        });
    }
}

fn search(ui: &mut Ui, r: Rect, value: &mut String) -> bool {
    bg(ui, r, 9, BASE);
    glyph(
        ui,
        pos2(r.left() + 18., r.center().y),
        ic::MAGNIFYING_GLASS,
        17.,
        MUTED,
    );
    let field = r.shrink2(vec2(33., 1.));
    let edit = ui.place(
        field,
        TextEdit::singleline(value)
            .id_salt("source-filter")
            .font(font(NORMAL, 13.))
            .frame(egui::Frame::NONE)
            .align(Align2::LEFT_CENTER)
            .desired_width(field.width())
            .char_limit(100)
            .hint_text(if r.width() < 240. {
                "Buscar app ou janela"
            } else {
                "Buscar aplicativo ou janela"
            })
            .text_color(FG),
    );
    border(
        ui,
        r,
        9,
        if edit.has_focus() {
            VIOLET
        } else {
            rgb(0x393a44)
        },
    );
    if !value.is_empty()
        && icon_btn(
            ui,
            square(pos2(r.right() - 17., r.center().y), 26.),
            "clear-search",
            ic::X,
            "Limpar busca",
            SUB,
        )
    {
        value.clear();
        edit.request_focus();
        return true;
    }
    edit.changed()
}

fn demo(ui: &mut Ui, r: Rect) {
    bg(ui, r, 12, FIELD);
    let boxx = r.shrink(6.).with_max_y(r.bottom() - 55.);
    let mut child = ui.new_child(UiBuilder::new().max_rect(boxx));
    child.shrink_clip_rect(boxx);
    let colors = [
        0xebecfa, 0xf4d37b, 0x57d9cc, 0x59c17f, 0xcb77fa, 0xf46b83, 0x5164cb,
    ];
    for (i, c) in colors.iter().enumerate() {
        let w = boxx.width() / 7.;
        let bar = rect(
            boxx.left() + i as f32 * w,
            boxx.top(),
            w + 0.2,
            boxx.height(),
        );
        bg(&child, bar, 0, rgb(*c));
        bg(
            &child,
            bar.with_min_y(boxx.bottom() - boxx.height() * 0.24),
            0,
            rgb(*c).gamma_multiply(0.38),
        );
    }
    if ui.ctx().global_style().animation_time > 0. {
        let t = ui.input(|i| i.time.rem_euclid(4.)) as f32 * std::f32::consts::FRAC_PI_2;
        let point = boxx.center()
            + vec2(
                boxx.width() * 0.4 * t.sin(),
                boxx.height() * 0.25 * (t * 2.).cos(),
            );
        child.painter().circle_filled(point, 19., BASE);
        child.painter().circle_filled(point, 15., FG);
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
    glyph(
        ui,
        pos2(r.left() + 25., r.bottom() - 27.),
        ic::MONITOR_PLAY,
        22.,
        LILAC,
    );
    strong(
        ui,
        pos2(r.left() + 49., r.bottom() - 27.),
        "Padrão de cores em movimento",
        14.,
        FG,
    );
}
