use super::*;

fn slider(ui: &Ui, r: Rect, title: &str, value: &mut i32, zoom: bool) {
    let (min, max) = if zoom { (100, 400) } else { (-50, 50) };
    let y = r.bottom() - 15.;
    let pad = if zoom { 40. } else { 7. };
    let lane = rect(r.left() + pad, y - 2.5, r.width() - pad * 2., 5.);
    if zoom {
        if button(
            ui,
            square(pos2(r.left() + 15., y), 30.),
            "zoom-out",
            ic::MINUS,
            "",
            Btn::Sub,
        ) {
            *value -= 10;
        }
        if button(
            ui,
            square(pos2(r.right() - 15., y), 30.),
            "zoom-in",
            ic::PLUS,
            "",
            Btn::Sub,
        ) {
            *value += 10;
        }
    }
    let resp = ui
        .interact(
            lane.expand2(vec2(6., 10.)),
            ui.scope_id().with(title),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    if resp.double_clicked() {
        *value = if zoom { 100 } else { 0 };
    } else if (resp.is_pointer_button_down_on() || resp.clicked())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        *value = min + ((max - min) as f32 * (pos.x - lane.left()) / lane.width()).round() as i32;
    }
    *value = (*value).clamp(min, max);
    let progress = (*value - min) as f32 / (max - min) as f32;
    let x = lane.left() + progress * lane.width();
    strong(ui, r.left_top() + vec2(0., 9.), title, 13., tones().sub);
    let label = if zoom {
        format!("{value}%")
    } else {
        value.to_string()
    };
    text(
        ui,
        r.right_top() + vec2(0., 9.),
        Align2::RIGHT_CENTER,
        &label,
        HEAVY,
        14.,
        accent_ink(),
    );
    bg(ui, lane, 3, tones().base);
    if x > lane.left() {
        bg(
            ui,
            Rect::from_min_max(lane.min, pos2(x, lane.bottom())),
            3,
            accent_fill(),
        );
    }
    ui.painter().circle_filled(pos2(x, y), 8.5, tones().base);
    ui.painter().circle_filled(pos2(x, y), 7., tones().fg);
}

fn adjustments(ui: &Ui, r: Rect, t: &mut Transform) {
    let (x, w) = (r.left(), r.width());
    let gap = (r.height() - 256.) / 4.;
    let mut y = r.top();
    slider(ui, rect(x, y, w, 54.), tr("Zoom"), &mut t.zoom, true);
    y += 54. + gap;
    strong(ui, pos2(x, y + 9.), tr("Orientação"), 13., tones().sub);
    let group = rect(x, y + 24., w, 40.);
    bg(ui, group, 9, tones().base);
    for (i, (symbol, title)) in [
        (ic::ARROW_COUNTER_CLOCKWISE, tr("Girar à esquerda")),
        (ic::ARROW_CLOCKWISE, tr("Girar à direita")),
        (ic::FLIP_HORIZONTAL, tr("Espelhar foto")),
    ]
    .into_iter()
    .enumerate()
    {
        let area = rect(x + w * i as f32 / 3., group.top(), w / 3., group.height()).shrink(3.);
        let a = action(ui, area, ("orientation", i));
        let selected = t.flip && i == 2;
        if selected || a.hovered() {
            bg(
                ui,
                area,
                7,
                if selected {
                    accent_surface()
                } else {
                    tones().field
                },
            );
        }
        glyph(
            ui,
            area.center(),
            symbol,
            19.,
            if selected { accent_ink() } else { tones().fg },
        );
        if tip(a, title).clicked() {
            if i == 2 {
                t.flip = !t.flip;
            } else {
                t.rotate(i == 1);
            }
        }
    }
    y += 64. + gap;
    slider(
        ui,
        rect(x, y, w, 50.),
        tr("Brilho"),
        &mut t.tone.brightness,
        false,
    );
    y += 50. + gap;
    slider(
        ui,
        rect(x, y, w, 50.),
        tr("Contraste"),
        &mut t.tone.contrast,
        false,
    );
    if button(
        ui,
        rect(x, r.bottom() - 38., w, 38.),
        "restore-crop",
        ic::ARROW_U_UP_LEFT,
        tr("Restaurar ajustes"),
        Btn::Soft,
    ) {
        *t = Transform::default();
    }
}

impl Editor {
    pub(super) fn show(&mut self, app: &App, ctx: &Context) -> bool {
        let modal = Modal::new(app.scope.with("crop-photo"))
            .backdrop_color(glass(tones().base, 185))
            .frame(frosted_frame(20).inner_margin(24));
        let response = modal.show(ctx, |ui| self.contents(app, ui));
        response.inner || response.should_close()
    }

    fn contents(&mut self, app: &App, ui: &mut Ui) -> bool {
        let ctx = ui.ctx();

        let desired = vec2(950., 540.).min(ctx.content_rect().size() - vec2(76., 72.));
        let (r, _) = ui.allocate_exact_size(desired, Sense::hover());
        let (x, y, end) = (r.left(), r.top(), r.right());
        let profile = self.destination.round();
        text(
            ui,
            pos2(x, y + 12.),
            Align2::LEFT_CENTER,
            match self.destination {
                Destination::Profile { .. } => tr("Ajustar foto de perfil"),
                Destination::Sound => tr("Ajustar ícone do som"),
                Destination::Server => tr("Ajustar foto do servidor"),
            },
            HEAVY,
            21.,
            tones().fg,
        );
        label(
            ui,
            pos2(x, y + 40.),
            tr(
                "Arraste a foto para enquadrar. Use a roda do mouse ou o controle de zoom para ampliá-la.",
            ),
            13.5,
            tones().sub,
        );
        let close = icon_btn(
            ui,
            square(pos2(end - 12., y + 12.), 30.),
            "close-crop",
            ic::X,
            tr("Cancelar recorte   Esc"),
            tones().sub,
        );
        let top = y + 64.;
        let footer = r.bottom() - 56.;
        let bottom = footer - 14.;
        let sep = end - 262.;
        let right = sep - 20.;
        line(ui, pos2(sep, top), pos2(sep, bottom), rim());
        let choose = tr("Escolher foto do PC");
        let formats = tr("PNG ou JPEG · Até 16 MiB");
        let available = right - x - 136. - width(ui, formats, NORMAL, 12.);
        let choose_w = (width(ui, choose, BOLD, 13.) + 44.).clamp(179., available.max(179.));
        if button(
            ui,
            rect(x, top, choose_w, 38.),
            "crop-file",
            ic::IMAGE,
            choose,
            Btn::Soft,
        ) {
            self.open(app, Input::Pick);
        }
        label(
            ui,
            pos2(x + choose_w + 12., top + 19.),
            formats,
            12.,
            tones().sub,
        );
        if button(
            ui,
            rect(right - 112., top, 112., 38.),
            "center-crop",
            ic::CROSSHAIR,
            tr("Centralizar"),
            Btn::Ghost,
        ) && let Some(d) = &mut self.draft
        {
            d.transform.center = Vec2::splat(0.5);
        }
        let area = rect(x, top + 51., right - x, bottom - top - 82.);
        let (tx, w) = (sep + 20., end - sep - 20.);
        strong(ui, pos2(tx, top + 8.), tr("Prévia"), 13., tones().sub);
        let card = rect(tx, top + 24., w, 68.);
        bg(ui, card, 12, tones().field);
        border(ui, card, 12, rim());
        let preview = square(pos2(tx + 36., card.center().y), 48.);
        bg(ui, preview, if profile { 24 } else { 12 }, tones().base);
        strong(
            ui,
            pos2(tx + 74., card.center().y - 9.),
            &fit(ui, &self.name, w - 83., HEAVY, 14.),
            14.,
            tones().fg,
        );
        label(
            ui,
            pos2(tx + 74., card.center().y + 11.),
            match self.destination {
                Destination::Profile { .. } => tr("Foto de perfil"),
                Destination::Sound => tr("Ícone do som"),
                Destination::Server => tr("Ícone do servidor"),
            },
            12.5,
            tones().sub,
        );
        let mut fallback = Transform::default();
        let adjust = self
            .draft
            .as_mut()
            .map(|d| &mut d.transform)
            .unwrap_or(&mut fallback);
        ui.add_enabled_ui(self.job.is_none(), |ui| {
            adjustments(ui, rect(tx, top + 106., w, bottom - top - 106.), adjust)
        });
        self.canvas(ui, area, preview);
        let msg = pos2(x + 23., bottom - 8.);
        if self.error.is_empty() {
            glyph(ui, msg - vec2(15., 0.), ic::LOCK_SIMPLE, 16., accent_ink());
            label(
                ui,
                msg,
                tr("Só o recorte será salvo. O arquivo original será preservado."),
                13.,
                tones().sub,
            );
        } else {
            glyph(ui, msg - vec2(15., 0.), ic::WARNING_CIRCLE, 16., CORAL);
            label(
                ui,
                msg,
                &fit(ui, &self.error, right - msg.x, NORMAL, 13.),
                13.,
                CORAL,
            );
        }
        line(ui, pos2(x, footer), pos2(end, footer), rim());
        let fy = r.bottom() - 21.;
        let apply = tr("Aplicar recorte");
        let confirm_w = (width(ui, apply, BOLD, 14.) + 46.).clamp(174., 220.);
        if let Some(d) = &self.draft {
            let source = &d.source;
            bg(ui, square(pos2(x + 18., fy), 36.), 10, accent_surface());
            glyph(ui, pos2(x + 18., fy), ic::IMAGE, 18., accent_ink());
            strong(
                ui,
                pos2(x + 47., fy - 9.),
                &fit(ui, &source.title, r.width() - confirm_w - 176., BOLD, 13.),
                13.,
                tones().fg,
            );
            let (width, height) = source.raw.dimensions();
            label(
                ui,
                pos2(x + 47., fy + 11.),
                &interpolate("{width} × {height} px", &[&width, &height]),
                12.,
                tones().sub,
            );
        }
        let cancel = button(
            ui,
            rect(end - confirm_w - 109., fy - 21., 98., 42.),
            "cancel-crop",
            "",
            tr("Cancelar"),
            Btn::Ghost,
        );
        let confirm = rect(end - confirm_w, fy - 21., confirm_w, 42.);
        if self.job.is_none() && self.draft.is_some() {
            if button(ui, confirm, "apply-crop", ic::CROP, apply, Btn::Main)
                || ui.input(|i| i.key_pressed(Key::Enter))
            {
                self.save();
            }
        } else {
            bg(ui, confirm, 9, tones().field);
            middle(ui, confirm.center(), apply, BOLD, 14., tones().muted);
        }
        cancel || close
    }
}
