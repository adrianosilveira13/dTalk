use super::*;
mod strip;
pub(super) use strip::Strip;

impl App {
    pub(super) fn stream_action(&mut self) {
        if self.on_air() {
            self.act(Action::StopOwnStream);
        } else if self.voice == 0 {
            self.notify("Entre no canal de voz para transmitir.");
        } else {
            self.show_picker();
        }
    }

    pub(super) fn voice_view(&mut self, ui: &mut Ui, r: Rect) {
        let Some(channel) = self.channel(self.focus).cloned() else {
            return;
        };
        let current = self.voice == self.focus;
        let live = current && self.live().is_some();
        let pad = if r.width() < 485. { 14. } else { 22. };
        let bottom = if r.height() < 570. { 69. } else { 88. };
        let tile_h = (r.height() * 0.145).clamp(82., 118.);
        let section_h = tile_h + 52.;
        let top = r.top() + pad;
        let area = rect(
            r.left() + pad,
            top,
            r.width() - 2. * pad,
            r.height() - pad - bottom - section_h,
        );
        if live {
            self.video_panel(ui, area, false);
        } else {
            self.idle_stage(ui, area, current, !channel.broadcasts.is_empty());
        }
        self.participants(
            ui,
            rect(area.left(), area.bottom() + 9., area.width(), tile_h + 40.),
            &channel,
        );
        let controls = rect(r.left(), r.bottom() - bottom, r.width(), bottom);
        if current {
            self.call_controls(ui, controls);
        } else if button(
            ui,
            Rect::from_center_size(controls.center(), vec2(208., 44.)),
            "join-v",
            ic::PHONE,
            "Entrar na chamada",
            Btn::Main,
        ) {
            self.choose(self.focus);
        }
    }
    fn idle_stage(&mut self, ui: &Ui, r: Rect, current: bool, streams: bool) {
        landscape(ui, &self.art, r, 16);
        let overlay = Color32::from_black_alpha(21);
        bg(ui, r, 16, overlay);
        // The overlay keeps text legible on the left even in tall windows.
        let mut shade = Mesh::default();
        let start = Color32::from_rgba_unmultiplied(6, 6, 22, 178);
        for step in 0..=27u32 {
            let bottom = step > 13;
            let theta =
                (if bottom { 27 - step } else { step }) as f32 / 13. * std::f32::consts::FRAC_PI_2;
            let dx = 16. * (1. - theta.sin());
            let dy = 16. * (1. - theta.cos());
            let y = if bottom {
                r.bottom() - dy
            } else {
                r.top() + dy
            };
            shade.colored_vertex(pos2(r.left() + dx, y), start);
            shade.colored_vertex(pos2(r.left() + r.width() * 0.68, y), CLEAR);
            if step > 0 {
                let n = step * 2;
                shade.add_triangle(n - 2, n - 1, n);
                shade.add_triangle(n, n - 1, n + 1);
            }
        }
        ui.painter().add(shade);
        border(ui, r, 16, Color32::from_white_alpha(25));
        let scale = (r.width() / 690.)
            .clamp(0.74, 1.18)
            .min((r.height() / 360.).clamp(0.72, 1.15));
        let x = r.left() + (r.width() * 0.064).clamp(24., 68.);
        let y = r.center().y;
        let q = self.prefs.quality;
        let fs = (35. * scale).round();
        let tx = if current && streams {
            "Escolha uma"
        } else if current {
            "Transmita sua"
        } else {
            "Entre no canal"
        };
        let ty = if current && streams {
            "tela abaixo"
        } else if current {
            "partida"
        } else {
            "de voz"
        };
        let y0 = y - 46. * scale;
        text(ui, pos2(x, y0), Align2::LEFT_CENTER, tx, HEAVY, fs, FG);
        text(
            ui,
            pos2(x, y0 + fs * 1.16),
            Align2::LEFT_CENTER,
            ty,
            HEAVY,
            fs,
            FG,
        );
        let sub_y = y0 + fs * 2.28;
        if current {
            glyph(
                ui,
                pos2(x + 9., sub_y),
                ic::MONITOR_PLAY,
                17. * scale.max(0.92),
                rgb(0xd6cffa),
            );
            strong(
                ui,
                pos2(x + 24., sub_y),
                &if streams {
                    "Clique em Assistir".into()
                } else {
                    format!("{}p  ·  {} FPS", q.height, q.fps)
                },
                13.5 * scale.max(0.9),
                rgb(0xd6cffa),
            );
        } else {
            let hint = fit(ui, self.voice_entry_hint(), r.right() - x - 12., BOLD, 13.);
            strong(ui, pos2(x, sub_y), &hint, 13., FG);
        }
        let btn = rect(
            x,
            y + 60. * scale,
            if current { 153. } else { 140. },
            43. * scale.clamp(0.88, 1.04),
        );
        if button(
            ui,
            btn,
            "share-stage",
            if current {
                ic::MONITOR_ARROW_UP
            } else {
                ic::PHONE
            },
            if current { "Transmitir" } else { "Entrar" },
            Btn::Main,
        ) {
            if current {
                self.stream_action();
            } else {
                self.choose(self.focus);
            }
        }
    }
    fn call_controls(&mut self, ui: &Ui, r: Rect) {
        let c = r.center();
        let board = self.mesh.is_some();
        let count = if board { 6. } else { 5. };
        let size =
            ((r.width() - 128.) / count).clamp(31., if r.height() < 78. { 42. } else { 48. });
        let delta = size + 10.;
        if let Some(Dialog::Soundboard(panel)) = self.dialog.as_mut() {
            panel.controls = r;
        }
        let mic = self.mic();
        let mic_tip = self.mic_tip();
        let deaf = self.deaf();
        let live = self.on_air();
        for (i, ico, title) in [
            (
                0,
                if mic {
                    ic::MICROPHONE
                } else {
                    ic::MICROPHONE_SLASH
                },
                mic_tip.as_str(),
            ),
            (
                1,
                if deaf {
                    ic::SPEAKER_SLASH
                } else {
                    ic::HEADPHONES
                },
                if deaf {
                    "Ativar som   Ctrl+Shift+D"
                } else {
                    "Ensurdecer   Ctrl+Shift+D"
                },
            ),
            (
                2,
                if live {
                    ic::STOP_CIRCLE
                } else {
                    ic::MONITOR_ARROW_UP
                },
                if live {
                    "Encerrar transmissão"
                } else {
                    "Transmitir tela   Ctrl+Shift+S"
                },
            ),
            (5, ic::WAVEFORM, "Soundboard"),
            (3, ic::FADERS, "Volumes e isolamento de ruídos"),
            (4, ic::PHONE_DISCONNECT, "Desconectar da voz   Ctrl+Shift+H"),
        ] {
            if i == 5 && !board {
                continue;
            }
            let index = match i {
                5 => 3,
                3 | 4 if board => i + 1,
                _ => i,
            };
            let offset = match i {
                0 => -35.,
                1 => -6.,
                4 => 35.,
                _ => 23.,
            };
            let center = c + vec2((index as f32 - (count - 1.) / 2.) * delta + offset, 0.);
            let rr = square(center, size);
            let a = action(ui, rr, ("controle", i));
            let active = i == 0 && !mic || i == 1 && deaf;
            let mut fill = if i == 4 {
                RED
            } else if i == 2 && live || i == 5 && matches!(self.dialog, Some(Dialog::Soundboard(_)))
            {
                VIOLET
            } else if active {
                rgb(0x3b2932)
            } else {
                FIELD
            };
            if a.hovered() {
                fill = if i == 4 { rgb(0xed5666) } else { rgb(0x424352) };
            }
            ui.painter().circle_filled(center, size / 2., fill);
            if i == 4 {
                solid(ui, center, ico, 23., FG);
            } else {
                let color = if active {
                    CORAL
                } else if i == 0 {
                    if self.prefs.input_volume == 0. {
                        GOLD
                    } else {
                        GREEN
                    }
                } else {
                    FG
                };
                glyph(ui, center, ico, 22., color);
            }
            if i < 2 {
                self.audio_arrow(
                    ui,
                    rect(rr.right() + 5., center.y - 15., 29., 30.),
                    if i == 0 {
                        dialogs::AudioButton::CallMic
                    } else {
                        dialogs::AudioButton::CallHeadphones
                    },
                    a.secondary_clicked(),
                );
            }
            if tip(a, title).clicked() {
                match i {
                    0 => self.toggle_mic(),
                    1 => self.toggle_deaf(),
                    2 => self.stream_action(),
                    3 => self.dialog = Some(Dialog::Volume),
                    5 => self.dialog = Some(Dialog::Soundboard(Box::new(board::Board::new(r)))),
                    _ => self.disconnect(),
                }
            }
        }
    }
    pub(super) fn video_panel(&mut self, ui: &mut Ui, r: Rect, full: bool) {
        let Some(live) = self.live().cloned() else {
            return;
        };
        let mine = self.me == live.user;
        let available = !mine || self.preview_on;
        let size = vec2(
            r.width().min(r.height() * 16. / 9.),
            r.height().min(r.width() * 9. / 16.),
        );
        let video = Rect::from_center_size(r.center(), size);
        let frame = self.frame();
        bg(ui, r, if full { 0 } else { 13 }, Color32::BLACK);
        // Register the surface before the buttons drawn above it.
        let a = ui.interact(r, Id::unique("scene"), Sense::click());
        if a.double_clicked() && available {
            self.fullscreen(ui.ctx(), !self.fullscreen);
        }
        let mut played = false;
        if let Some(frame) = frame
            && available
        {
            self.renderer.paint(ui, video, frame);
            played = true;
        } else {
            let title = if mine && !available {
                "Prévia oculta"
            } else {
                "Aguardando vídeo…"
            };
            let c = r.center();
            glyph(ui, c - vec2(0., 45.), ic::BROADCAST, 38., LILAC);
            middle(ui, c, title, HEAVY, 21., FG);
            if !available
                && button(
                    ui,
                    rect(c.x - 85., c.y + 33., 170., 38.),
                    "show-player",
                    ic::PLAY,
                    "Mostrar prévia",
                    Btn::Main,
                )
            {
                self.preview_on = true;
                self.act(Action::Preview(true));
            }
        }
        let visible = !full || self.last_motion.elapsed() < Duration::from_secs(3) || !played;
        if !visible {
            ui.ctx().set_cursor_icon(CursorIcon::None);
            return;
        }
        gradient(
            ui,
            rect(r.left(), r.top(), r.width(), 80.),
            Color32::from_black_alpha(192),
            CLEAR,
            true,
        );
        gradient(
            ui,
            rect(r.left(), r.bottom() - 83., r.width(), 83.),
            CLEAR,
            Color32::from_black_alpha(210),
            true,
        );
        let (x, y) = (r.left() + 17., r.top() + 25.);
        shell::live_badge(ui, pos2(x + 28., y));
        let name = self
            .person(live.user)
            .map(|p| p.profile.name.clone())
            .unwrap_or_default();
        let label = if mine && !self.picker_label.is_empty() {
            self.picker_label.clone()
        } else if live.demo {
            format!("{name}   •   Teste de vídeo")
        } else {
            format!("Tela de {name}")
        };
        strong(
            ui,
            pos2(x + 67., y),
            &fit(ui, &label, r.width() - 205., BOLD, 14.),
            14.,
            FG,
        );
        let elapsed = now().saturating_sub(live.since) / 1000;
        text(
            ui,
            pos2(r.right() - 18., y),
            Align2::RIGHT_CENTER,
            &format!(
                "{:02}:{:02}:{:02}",
                elapsed / 3600,
                elapsed / 60 % 60,
                elapsed % 60
            ),
            BOLD,
            13.,
            FG,
        );
        let y = r.bottom() - 27.;
        let fps = if mine {
            self.stats.fps
        } else {
            self.stats.decoded
        };
        let info = if r.width() > 520. {
            format!(
                "{}p   ·   {:.0} FPS   ·   {:.1} Mbps",
                live.quality.height, fps, self.stats.mbps
            )
        } else {
            format!("{}p  ·  {:.0} FPS", live.quality.height, fps)
        };
        let end = strong(ui, pos2(x, y), &info, 12., FG);
        if tip(
            action(ui, end.expand(5.), "open-stats"),
            "Estatísticas de transmissão",
        )
        .clicked()
        {
            self.dialog = Some(Dialog::Stats);
        }
        let mut x = r.right() - 27.;
        if icon_btn(
            ui,
            square(pos2(x, y), 33.),
            "fullscreen",
            if full {
                ic::CORNERS_IN
            } else {
                ic::CORNERS_OUT
            },
            "Tela cheia   F11",
            FG,
        ) {
            self.fullscreen(ui.ctx(), !full);
        }
        x -= 41.;
        if icon_btn(
            ui,
            square(pos2(x, y), 33.),
            "sound-game",
            if self.deaf() || !live.audio {
                ic::SPEAKER_SLASH
            } else {
                ic::SPEAKER_HIGH
            },
            "Volume",
            FG,
        ) {
            self.dialog = Some(Dialog::Volume);
        }
        x -= 41.;
        if mine {
            if icon_btn(
                ui,
                square(pos2(x, y), 33.),
                "preview",
                if available { ic::EYE_SLASH } else { ic::EYE },
                "Alternar prévia",
                FG,
            ) {
                self.preview_on = !self.preview_on;
                self.act(Action::Preview(self.preview_on));
            }
            x -= 41.;
        } else {
            let stop = if r.width() >= 560. {
                let stop = button(
                    ui,
                    rect(x - 142., y - 16., 158., 32.),
                    "stop-watching",
                    ic::EYE_SLASH,
                    "Parar de assistir",
                    Btn::Sub,
                );
                x -= 167.;
                stop
            } else {
                let stop = icon_btn(
                    ui,
                    square(pos2(x, y), 33.),
                    "stop-watching",
                    ic::EYE_SLASH,
                    "Parar de assistir",
                    FG,
                );
                x -= 41.;
                stop
            };
            if stop {
                self.send(Client::SelectScreen {
                    room: self.voice,
                    screen: None,
                });
            }
        }
        if mine {
            if icon_btn(
                ui,
                square(pos2(x, y), 33.),
                "change-stream",
                ic::GEAR_SIX,
                "Mudar fonte, som ou qualidade",
                FG,
            ) {
                self.show_picker();
            }
            x -= 41.;
        }
        if (mine || self.admin())
            && icon_btn(
                ui,
                square(pos2(x, y), 33.),
                "end-live",
                ic::STOP_CIRCLE,
                "Encerrar transmissão",
                CORAL,
            )
        {
            if mine {
                self.act(Action::StopOwnStream);
            } else {
                self.dialog = Some(Dialog::Confirm(dialogs::Confirm::StopGuest(live.screen())));
            }
        }
    }
}
