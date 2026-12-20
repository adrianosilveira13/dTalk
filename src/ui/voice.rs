use super::*;
mod strip;
pub(super) use strip::Strip;

// Keep both device menus on their own button, with a little extra clearance
// before the next one. Even diameters keep popover anchors on whole points.
fn call_buttons(r: Rect, board: bool) -> impl Iterator<Item = Rect> {
    let count = if board { 6 } else { 5 };
    let n = count as f32;
    let (diameter, spacing) = if r.height() < 78. {
        (46., 16.)
    } else if cfg!(target_os = "macos") {
        (48., 18.)
    } else {
        (54., 20.)
    };
    // Each device button is two points larger, plus six for its caret.
    let extra = 2. * (2. + 6.);
    let radius = ((r.width() - extra - (n - 1.) * 16.) / (2. * n)).floor();
    let size = (2. * radius).clamp(32., diameter);
    let gap = ((r.width() - extra - n * size) / (n - 1.)).min(spacing);
    let width = n * size + extra + (n - 1.) * gap;
    let mut left = r.center().x - width / 2.;
    (0..count).map(move |index| {
        let (side, offset) = if index < 2 {
            (size + 2., gap + 6.)
        } else {
            (size, gap)
        };
        let button = square(pos2(left + side / 2., r.center().y), side);
        left += side + offset;
        button
    })
}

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
        let board = self.mesh.is_some();
        let mic = self.mic();
        let mic_tip = self.mic_tip();
        let deaf = self.deaf();
        let live = self.on_air();
        let controls = [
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
        ];
        for ((i, ico, title), rr) in controls
            .into_iter()
            .filter(|(i, _, _)| *i != 5 || board)
            .zip(call_buttons(r, board))
        {
            let center = rr.center();
            let size = rr.width();
            #[cfg(debug_assertions)]
            if i == 5 {
                self.checks.sound_button = center;
            }
            let a = action(ui, rr, ("controle", i));
            let audio_open =
                i == 3 && matches!(self.dialog, Some(Dialog::Volume { video: false, .. }));
            if audio_open {
                self.dialog = Some(Dialog::Volume {
                    anchor: rr.center_top(),
                    video: false,
                });
            }
            let board_open = i == 5 && self.soundboard_button(&a, board::Origin::Call);
            let active = i == 0 && !mic || i == 1 && deaf;
            let mut fill = if i == 4 {
                RED
            } else if i == 2 && live || board_open || audio_open {
                accent_fill()
            } else if active {
                tones().panel.lerp_to_gamma(RED, 0.14)
            } else if i < 2 {
                tones().field.lerp_to_gamma(accent_fill(), 0.14)
            } else {
                glass(tones().over, 170)
            };
            if a.hovered() {
                fill = if i == 4 { RED_HOVER } else { tones().over };
            }
            let border = if a.has_focus() {
                Stroke::new(2., tones().fg)
            } else if i < 2 {
                Stroke::new(1., glass(if active { CORAL } else { accent_ink() }, 96))
            } else {
                Stroke::new(1., glass(tones().fg, if i == 4 { 65 } else { 19 }))
            };
            ui.painter().circle(center, size / 2., fill, border);
            let icon_size = size * 0.47;
            if i == 4 {
                solid(ui, center, ico, icon_size, tones().fg);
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
                    tones().fg
                };
                glyph(ui, center, ico, icon_size, color);
            }
            let menu = i < 2
                && self.audio_arrow(
                    ui,
                    &a,
                    if i == 0 {
                        dialogs::AudioButton::CallMic
                    } else {
                        dialogs::AudioButton::CallHeadphones
                    },
                );
            if tip(a, title).clicked() && !menu && i != 5 {
                match i {
                    0 => self.toggle_mic(),
                    1 => self.toggle_deaf(),
                    2 => self.stream_action(),
                    3 => {
                        self.dialog = Some(Dialog::Volume {
                            anchor: rr.center_top(),
                            video: false,
                        })
                    }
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
            middle(ui, c, title, HEAVY, 21., tones().fg);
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
            glass(tones().base, 224),
            CLEAR,
            true,
        );
        gradient(
            ui,
            rect(r.left(), r.bottom() - 83., r.width(), 83.),
            CLEAR,
            glass(tones().base, 232),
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
            tones().fg,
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
            tones().fg,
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
        let end = strong(ui, pos2(x, y), &info, 12., tones().fg);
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
            tones().fg,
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
            tones().fg,
        ) {
            self.dialog = Some(Dialog::Volume {
                anchor: pos2(x, y - 16.),
                video: true,
            });
        }
        x -= 41.;
        if mine {
            if icon_btn(
                ui,
                square(pos2(x, y), 33.),
                "preview",
                if available { ic::EYE_SLASH } else { ic::EYE },
                tr("Alternar prévia"),
                tones().fg,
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
                    tones().fg,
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
                tones().fg,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_bar_stays_centered_and_clickable_with_or_without_soundboard() {
        for width in [362., 434., 842.] {
            for height in [69., 88.] {
                for board in [true, false] {
                    let area = rect(282., 551., width, height);
                    let buttons: Vec<_> = call_buttons(area, board).collect();
                    assert_eq!(buttons.len(), if board { 6 } else { 5 });
                    let bounds = buttons[0].union(*buttons.last().unwrap());
                    assert!(area.expand(0.01).contains_rect(bounds));
                    assert!(area.center().distance(bounds.center()) < 0.01);
                    for b in &buttons {
                        assert!(b.width() >= 44. - 0.01);
                        assert_eq!(b.height() % 2., 0.);
                        assert_eq!(b.center().y, area.center().y);
                    }
                    for pair in buttons.windows(2) {
                        assert!(pair[1].left() - pair[0].right() >= 16.);
                    }
                }
            }
        }
    }
}
