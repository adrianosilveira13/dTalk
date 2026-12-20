use super::*;
mod strip;
pub(super) use strip::Strip;

impl App {
    pub(super) fn stream_action(&mut self) {
        if self.on_air() {
            self.act(Action::StopOwnStream);
        } else if self.voice == 0 {
            self.notify(tr("Entre no canal de voz para transmitir."));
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
        let compact = r.height() < 570.;
        let pad = if r.width() < 485. { 14. } else { 22. };
        let bottom = if compact { 69. } else { 88. };
        let tile_h = (r.height() * 0.145).clamp(82., 118.);
        let available = rect(
            r.left() + pad,
            r.top() + pad,
            r.width() - 2. * pad,
            r.height() - pad - bottom - tile_h - 52.,
        );
        // The row expands for screen cards and larger groups, preserving
        // the center line of the channel as the sidebar or chat moves.
        let count = channel.members.len() + channel.broadcasts.len();
        let width = (count as f32 * 142. - 10.)
            .clamp(434., 842.)
            .min(r.width() - 44.);
        let row = rect(
            r.center().x - width * 0.5,
            available.bottom() + 9.,
            width,
            tile_h + 40.,
        );
        let margin = if compact { 10. } else { 14. };
        let card = Rect::from_min_max(
            row.min - vec2(margin, 6.),
            pos2(row.right() + margin, r.bottom() - margin),
        );
        #[cfg(debug_assertions)]
        {
            self.checks.stage = r;
            self.checks.dock = card;
        }
        self.backdrop(ui, r, card, live);
        if live {
            self.video_panel(ui, available, false);
        }
        self.participants(ui, row, &channel);
        let center = pos2(r.center().x, r.bottom() - if compact { 41. } else { 51. });
        let controls = Rect::from_center_size(center, vec2(width, bottom));
        if current {
            self.call_controls(ui, controls);
        } else if button(
            ui,
            Rect::from_center_size(center, vec2(208., 42.)),
            "join-v",
            ic::PHONE,
            tr("Entrar na chamada"),
            Btn::Main,
        ) {
            self.choose(self.focus);
        }
    }
    fn call_controls(&mut self, ui: &Ui, r: Rect) {
        let c = r.center();
        let board = self.mesh.is_some();
        let count = if board { 6. } else { 5. };
        let size =
            ((r.width() - 128.) / count).clamp(31., if r.height() < 78. { 42. } else { 48. });
        let delta = size + 10.;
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
                    tr("Ativar som   Ctrl+Shift+D")
                } else {
                    tr("Ensurdecer   Ctrl+Shift+D")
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
                    tr("Encerrar transmissão")
                } else {
                    tr("Transmitir tela   Ctrl+Shift+S")
                },
            ),
            (5, ic::WAVEFORM, "Soundboard"),
            (3, ic::FADERS, tr("Volumes e isolamento de ruídos")),
            (
                4,
                ic::PHONE_DISCONNECT,
                tr("Desconectar da voz   Ctrl+Shift+H"),
            ),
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
            if i == 5 {
                if let Some(Dialog::Soundboard(panel)) = self.dialog.as_mut() {
                    panel.button = rr;
                }
                #[cfg(debug_assertions)]
                {
                    self.checks.sound_button = center;
                }
            }
            let a = action(ui, rr, ("controle", i));
            let active = i == 0 && !mic || i == 1 && deaf;
            let mut fill = if i == 4 {
                RED
            } else if i == 2 && live || i == 5 && matches!(self.dialog, Some(Dialog::Soundboard(_)))
            {
                accent_fill()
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
                    5 => self.dialog = Some(Dialog::Soundboard(Box::new(board::Board::new(rr)))),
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
                tr("Prévia oculta")
            } else {
                tr("Aguardando vídeo…")
            };
            let c = r.center();
            glyph(ui, c - vec2(0., 45.), ic::BROADCAST, 38., accent_ink());
            middle(ui, c, title, HEAVY, 21., FG);
            if !available
                && button(
                    ui,
                    rect(c.x - 85., c.y + 33., 170., 38.),
                    "show-player",
                    ic::PLAY,
                    tr("Mostrar prévia"),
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
            interpolate("{name}   •   Teste de vídeo", &[&name])
        } else {
            interpolate("Tela de {name}", &[&name])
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
            moxim::i18n::decimal(format!(
                "{}p   ·   {:.0} FPS   ·   {:.1} Mbps",
                live.quality.height, fps, self.stats.mbps
            ))
        } else {
            format!("{}p  ·  {:.0} FPS", live.quality.height, fps)
        };
        let end = strong(ui, pos2(x, y), &info, 12., FG);
        if tip(
            action(ui, end.expand(5.), "open-stats"),
            tr("Estatísticas de transmissão"),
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
            tr("Tela cheia   F11"),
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
            tr("Volume"),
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
                tr("Alternar prévia"),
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
                    tr("Parar de assistir"),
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
                    tr("Parar de assistir"),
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
                tr("Mudar fonte, som ou qualidade"),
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
                tr("Encerrar transmissão"),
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
