use super::*;

fn hint(rate: Rate) -> &'static str {
    match rate {
        Rate::Adaptive(_) => tr("Ajusta a qualidade à sua conexão."),
        Rate::Economy => tr("Reduz o consumo e os detalhes."),
        Rate::Balanced => tr("Boa imagem, consumo moderado."),
        Rate::High => tr("Mais nitidez e maior consumo."),
    }
}

impl Picker {
    pub(super) fn controls(&mut self, ui: &Ui, r: Rect, adaptive: bool) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let gap = ((r.height() - 330.) / 3.).clamp(10., 24.);
        let step = 64. + gap;
        let mut res = match self.quality.height {
            720 => 0,
            1440 => 2,
            _ => 1,
        };
        let mut fps = usize::from(self.quality.fps == 60);
        for (i, title) in [
            tr("Resolução"),
            tr("Quadros por segundo"),
            tr("Uso de internet"),
        ]
        .iter()
        .enumerate()
        {
            strong(
                ui,
                pos2(x, y + 9. + step * i as f32),
                title,
                12.5,
                tones().sub,
            );
        }
        tabs(
            ui,
            rect(x, y + 24., w, 40.),
            "res",
            &["720p", "1080p", "1440p"],
            &mut res,
        );
        tabs(
            ui,
            rect(x, y + step + 24., w, 40.),
            "speed",
            &["30 FPS", "60 FPS"],
            &mut fps,
        );
        self.quality = Quality {
            height: [720, 1080, 1440][res],
            fps: [30, 60][fps],
        };
        let control = rect(x, y + step * 2. + 24., w, 40.);
        self.preset_menu(ui, control, adaptive);
        let hint = hint(Rate::ALL[self.rate]);
        paragraph(
            ui,
            rect(x, control.bottom() + 7., w, 35.),
            hint,
            12.,
            tones().sub,
        );
        let divider = control.bottom() + 38. + gap * 0.5;
        line(ui, pos2(x, divider), pos2(r.right(), divider), tones().line);
        let sound_y = divider + gap * 0.55 + 21.;
        if self.tab == 2 {
            glyph(
                ui,
                pos2(x + 10., sound_y),
                ic::SPEAKER_SLASH,
                20.,
                tones().muted,
            );
            strong(
                ui,
                pos2(x + 29., sound_y),
                tr("Teste sem áudio"),
                13.5,
                tones().sub,
            );
            paragraph(
                ui,
                rect(x, sound_y + 16., w, 39.),
                tr("O teste usa apenas um padrão de cores em movimento."),
                12.,
                tones().muted,
            );
        } else {
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            if self.tab == 0 {
                glyph(
                    ui,
                    pos2(x + 10., sound_y),
                    ic::SPEAKER_SLASH,
                    19.,
                    tones().muted,
                );
                label(
                    ui,
                    pos2(x + 29., sound_y),
                    tr("Janela sem áudio"),
                    13.5,
                    tones().sub,
                );
                glyph(
                    ui,
                    pos2(x + 10., sound_y + 39.),
                    ic::CURSOR,
                    19.,
                    tones().sub,
                );
                row_switch(
                    ui,
                    rect(x + 29., sound_y + 23., w - 29., 32.),
                    tr("Mostrar cursor"),
                    &mut self.cursor,
                );
                return;
            }
            let sound_label = if self.tab == 1 {
                if cfg!(target_os = "macos") {
                    tr("Som do Mac")
                } else {
                    tr("Som do PC")
                }
            } else {
                tr("Som do app")
            };
            for (cy, symbol, title, value) in [
                (
                    sound_y,
                    ic::SPEAKER_HIGH,
                    sound_label,
                    &mut self.sound[self.tab],
                ),
                (
                    sound_y + 39.,
                    ic::CURSOR,
                    tr("Mostrar cursor"),
                    &mut self.cursor,
                ),
            ] {
                glyph(ui, pos2(x + 10., cy), symbol, 19., tones().sub);
                row_switch(ui, rect(x + 29., cy - 16., w - 29., 32.), title, value);
            }
        }
    }

    fn preset_menu(&mut self, ui: &Ui, r: Rect, adaptive: bool) {
        let a = action(ui, r, "stream-preset");
        let rate = Rate::ALL[self.rate];
        let menu = Popup::menu(&a).width(r.width()).gap(4.);
        bg(ui, r, 9, tones().base);
        border(
            ui,
            r,
            9,
            if menu.is_open() {
                accent_ink()
            } else if a.hovered() {
                tones().dim
            } else {
                tones().line
            },
        );
        strong(
            ui,
            pos2(r.left() + 13., r.center().y),
            rate.label(),
            13.5,
            tones().fg,
        );
        glyph(
            ui,
            pos2(r.right() - 19., r.center().y),
            if menu.is_open() {
                ic::CARET_UP
            } else {
                ic::CARET_DOWN
            },
            16.,
            tones().sub,
        );
        if !menu.is_open() {
            tip(a, &rate.title(self.quality));
        }
        menu.frame(
            egui::Frame::NONE
                .fill(tones().side)
                .corner_radius(10)
                .inner_margin(5)
                .stroke(Stroke::new(1., tones().line)),
        )
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 4.;
            for i in [3, 0, 1, 2] {
                if i == 3 && !adaptive {
                    continue;
                }
                let (item, _) = ui.allocate_exact_size(vec2(r.width() - 12., 46.), Sense::hover());
                let response = action(ui, item, ("preset", i));
                let selected = self.rate == i;
                if response.hovered() || selected {
                    bg(
                        ui,
                        item,
                        7,
                        if selected {
                            accent_surface()
                        } else {
                            tones().over
                        },
                    );
                }
                let rate = Rate::ALL[i];
                let title = rate.label();
                let x = item.left() + 10.;
                strong(
                    ui,
                    pos2(x, item.top() + 14.),
                    title,
                    13.,
                    if selected { accent_ink() } else { tones().fg },
                );
                let info = fit(ui, hint(rate), item.width() - 35., NORMAL, 11.5);
                label(ui, pos2(x, item.top() + 32.), &info, 11.5, tones().sub);
                if selected {
                    glyph(
                        ui,
                        pos2(item.right() - 17., item.center().y),
                        ic::CHECK,
                        17.,
                        accent_ink(),
                    );
                }
                if tip(response, &rate.title(self.quality)).clicked() {
                    self.rate = i;
                    ui.close();
                }
            }
        });
    }

    pub(super) fn summary(&mut self, ui: &mut Ui, r: Rect) -> (bool, bool) {
        let (x, y, w) = (r.left(), r.bottom() - 20., r.width());
        let (icon, color, info) = match self.tab {
            1 => (
                ic::WARNING,
                GOLD,
                if self.audio() {
                    if cfg!(any(target_os = "linux", target_os = "macos")) {
                        tr(
                            "Todos verão a tela e ouvirão os outros aplicativos da saída padrão, inclusive notificações.",
                        )
                    } else {
                        tr(
                            "Tudo nesta tela ficará visível, inclusive notificações. O som do PC também será compartilhado.",
                        )
                    }
                } else {
                    tr("Tudo nesta tela ficará visível, inclusive notificações e outras janelas.")
                },
            ),
            2 => (
                ic::EYE,
                tones().sub,
                tr("O vídeo de teste não captura sua tela nem o som do computador."),
            ),
            _ => (
                ic::EYE,
                tones().sub,
                if self.audio() {
                    tr(
                        "Só a janela selecionada ficará visível. O som pode incluir outras janelas do mesmo aplicativo.",
                    )
                } else {
                    tr(
                        "Só a janela selecionada ficará visível. O áudio do aplicativo ficará de fora.",
                    )
                },
            ),
        };
        glyph(ui, pos2(x + 9., y - 55.), icon, 17., color);
        label(ui, pos2(x + 29., y - 55.), info, 12.5, color);
        line(ui, pos2(x, y - 35.), pos2(r.right(), y - 35.), tones().line);
        if let Some(source) = self.target {
            #[cfg(windows)]
            self.live.icon(ui, source, pos2(x + 12., y));
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            glyph(
                ui,
                pos2(x + 12., y),
                match source {
                    Target::Monitor { .. } => ic::MONITOR,
                    Target::Window { .. } => ic::APP_WINDOW,
                    Target::Demo => ic::MONITOR_PLAY,
                },
                20.,
                accent_ink(),
            );
            let title = fit(ui, self.title(), w - 332., BOLD, 14.);
            strong(ui, pos2(x + 36., y - 9.), &title, 14., tones().fg);
            let sound = if !self.audio() {
                tr("Sem áudio")
            } else if self.tab == 1 {
                if cfg!(target_os = "macos") {
                    tr("Som do Mac")
                } else {
                    tr("Som do PC")
                }
            } else {
                tr("Som do app")
            };
            let q = self.quality;
            let info = format!(
                "{}p  ·  {} FPS  ·  {}  ·  {sound}",
                q.height,
                q.fps,
                Rate::ALL[self.rate].label()
            );
            label(ui, pos2(x + 36., y + 10.), &info, 12., tones().sub);
        } else {
            glyph(ui, pos2(x + 10., y), ic::CURSOR, 20., tones().muted);
            label(
                ui,
                pos2(x + 31., y),
                if self.tab == 0 {
                    tr("Selecione uma janela para transmitir.")
                } else {
                    tr("Selecione uma tela para transmitir.")
                },
                13.,
                tones().sub,
            );
        }
        let send = rect(r.right() - 149., r.bottom() - 41., 149., 41.);
        let cancel = button(
            ui,
            send.translate(vec2(-110., 0.))
                .with_max_x(send.left() - 12.),
            "cancel",
            "",
            tr("Cancelar"),
            Btn::Ghost,
        );
        let title = if cfg!(any(target_os = "linux", target_os = "macos"))
            && self.tab != 2
            && self.target.is_none()
        {
            if self.tab == 0 {
                tr("Escolher janela")
            } else {
                tr("Escolher tela")
            }
        } else if self.replace.is_some() {
            tr("Aplicar")
        } else if self.tab == 2 {
            tr("Iniciar teste")
        } else {
            tr("Transmitir")
        };
        let mut child = ui.new_child(UiBuilder::new().max_rect(send));
        #[cfg(windows)]
        let disabled = self.target.is_none();
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let disabled =
            self.tab != 2 && (self.linux.hidden || (self.target.is_some() && !self.linux.ready()));
        if disabled {
            child.disable();
        }
        let submit = button(
            &child,
            send,
            "submit",
            ic::MONITOR_ARROW_UP,
            title,
            Btn::Main,
        );
        (cancel, submit)
    }
}
