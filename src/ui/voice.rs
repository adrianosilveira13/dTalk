use super::*;

impl App {
    pub(super) fn stream_action(&mut self) {
        if self.on_air() {
            self.act(Action::StopOwnStream);
        } else if self.live().is_some() {
            self.send(Client::Watch { enabled: true });
            self.choose(self.voice);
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
        let live = current && channel.live.is_some();
        let pad = if r.width() < 485. { 14. } else { 22. };
        let bottom = if r.height() < 570. { 69. } else { 88. };
        let tile_h = (r.height() * 0.155).clamp(70., 126.);
        let section_h = if live { 0. } else { tile_h + 55. };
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
            self.idle_stage(ui, area, current);
            self.participants(
                ui,
                rect(area.left(), area.bottom() + 11., area.width(), tile_h + 38.),
                &channel,
            );
        }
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
    fn idle_stage(&mut self, ui: &Ui, r: Rect, current: bool) {
        let uv = cover_uv(&self.art, r);
        art(ui, &self.art, r, 16, uv);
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
        let tx = if current {
            "Transmita sua"
        } else {
            "Entre no canal"
        };
        let ty = if current { "partida" } else { "de voz" };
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
                &format!("{}p  ·  {} FPS", q.height, q.fps),
                13.5 * scale.max(0.9),
                rgb(0xd6cffa),
            );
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
    fn participants(&mut self, ui: &mut Ui, r: Rect, room: &Room) {
        let label_x = r.left() + 1.;
        let y = r.top() + 18.;
        let head = strong(ui, pos2(label_x, y), "Participantes", 14., SUB);
        let c = pos2(head.right() + 17., y);
        bg(ui, Rect::from_center_size(c, vec2(22., 19.)), 6, FIELD);
        middle(ui, c, &room.members.len().to_string(), BOLD, 11., SUB);
        let h = r.height() - 39.;
        let w = (h * 1.67).clamp(119., 211.).min((r.width() - 12.) / 2.);
        let region = rect(r.left(), r.top() + 39., r.width(), h);
        let mut child = ui.new_child(UiBuilder::new().id_salt("members").max_rect(region));
        child.set_clip_rect(region);
        ScrollArea::horizontal()
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let mut x = ui.max_rect().left();
                let start = x;
                for member in &room.members {
                    let a = rect(x, region.top(), w, h);
                    let hit = action(ui, a, ("tile", member.id));
                    let (light, dark) = avatar_colors(member.profile.avatar);
                    let accented = Color32::from_rgb(
                        (dark.r() as f32 * 0.39 + 20.) as u8,
                        (dark.g() as f32 * 0.4 + 20.) as u8,
                        (dark.b() as f32 * 0.39 + 22.) as u8,
                    );
                    bg(
                        ui,
                        a,
                        12,
                        if hit.hovered() {
                            accented.gamma_multiply(1.18)
                        } else {
                            accented
                        },
                    );
                    let c = a.center() - vec2(0., 5.);
                    let s = (h * 0.46).min(55.);
                    avatar(ui, c, s, member.profile.avatar);
                    if self.speaker(member.id) {
                        ui.painter()
                            .circle_stroke(c, s / 2. + 3., Stroke::new(2., GREEN));
                        border(ui, a, 12, GREEN);
                    } else {
                        border(ui, a, 12, Color32::from_white_alpha(15));
                    }
                    let left = a.left() + 11.;
                    let bottom = a.bottom() - 15.;
                    let name = fit(ui, &member.profile.name, a.width() - 48., BOLD, 12.);
                    let t = strong(ui, pos2(left, bottom), &name, 12., FG);
                    if member.host {
                        solid(
                            ui,
                            pos2(t.right() + 12., bottom),
                            ic::CROWN_SIMPLE,
                            13.,
                            GOLD,
                        );
                    }
                    let ico = if member.deaf {
                        ic::SPEAKER_SLASH
                    } else if member.mic {
                        ic::MICROPHONE
                    } else {
                        ic::MICROPHONE_SLASH
                    };
                    glyph(
                        ui,
                        pos2(a.right() - 16., bottom),
                        ico,
                        15.,
                        if member.mic { light } else { SUB },
                    );
                    if hit.clicked() || hit.secondary_clicked() {
                        self.dialog = Some(Dialog::Person(member.id));
                    }
                    x += w + 12.;
                }
                if self.admin() {
                    let a = rect(x, region.top(), w, h);
                    let hit = action(ui, a, "invite-tile");
                    bg(ui, a, 12, if hit.hovered() { FIELD } else { SIDE });
                    let color = if hit.hovered() { LILAC } else { MUTED };
                    border(
                        ui,
                        a,
                        12,
                        if hit.hovered() { VIOLET } else { rgb(0x343540) },
                    );
                    let c = a.center();
                    ui.painter().circle_filled(
                        c - vec2(0., 10.),
                        h.min(108.) * 0.174,
                        if hit.hovered() { SELECT } else { FIELD },
                    );
                    glyph(
                        ui,
                        c - vec2(0., 10.),
                        ic::USER_PLUS,
                        (h * 0.22).clamp(16., 21.),
                        color,
                    );
                    middle(ui, c + vec2(0., h * 0.18), "Convidar", BOLD, 12.5, color);
                    if hit.clicked() {
                        self.invite_dialog();
                    }
                    x += w + 12.;
                }
                ui.set_min_width((x - start - 12.).max(1.));
            });
    }
    fn call_controls(&mut self, ui: &Ui, r: Rect) {
        let c = r.center();
        let size = if r.height() < 78. { 42. } else { 48. };
        let delta = size + 10.;
        let mic = self.mic();
        let mic_tip = self.mic_tip();
        if self.prefs.talk.enabled {
            let (text, color) = if self.talk_paused || self.deaf() {
                ("Tecla pausada".to_owned(), CORAL)
            } else if mic {
                ("Falando".to_owned(), GREEN)
            } else {
                (format!("Segure {}", self.prefs.talk.key.name()), LILAC)
            };
            let width = c.x - 2. * delta - size / 2. - 36. - r.left();
            if width >= 116. {
                let tag = rect(r.left() + (width - 110.) * 0.5, c.y - 15., 110., 30.);
                bg(ui, tag, 8, FIELD);
                middle(ui, tag.center(), &text, BOLD, 12., color);
            }
        }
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
                } else if self.live().is_some() {
                    "Ver transmissão"
                } else {
                    "Transmitir tela   Ctrl+Shift+S"
                },
            ),
            (3, ic::FADERS, "Volumes e isolamento de ruídos"),
            (4, ic::PHONE_DISCONNECT, "Desconectar da voz   Ctrl+Shift+H"),
        ] {
            let offset = match i {
                0 => -20.,
                4 => 22.,
                _ => 9.,
            };
            let center = c + vec2((i as f32 - 2.) * delta + offset, 0.);
            let rr = square(center, size);
            let a = action(ui, rr, ("controle", i));
            let active = i == 0 && !mic || i == 1 && deaf;
            let mut fill = if i == 4 {
                RED
            } else if i == 2 && live {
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
                glyph(ui, center, ico, 22., if active { CORAL } else { FG });
            }
            if i == 0 {
                let button_area = rect(rr.right() + 4., center.y - 15., 24., 30.);
                let change = icon_btn(
                    ui,
                    button_area,
                    "call-input",
                    ic::CARET_UP,
                    "Microfone e isolamento de ruídos",
                    LILAC,
                );
                if change || a.secondary_clicked() {
                    self.microphone_dialog();
                }
            }
            if tip(a, title).clicked() {
                match i {
                    0 => self.toggle_mic(),
                    1 => self.toggle_deaf(),
                    2 => self.stream_action(),
                    3 => self.dialog = Some(Dialog::Volume),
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
        let watching = mine || self.person(self.me).is_some_and(|p| p.watching);
        let available = if mine { self.preview_on } else { watching };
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
            } else if !watching {
                "Transmissão disponível"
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
                    if mine { "Mostrar prévia" } else { "Assistir" },
                    Btn::Main,
                )
            {
                if mine {
                    self.preview_on = true;
                    self.act(Action::Preview(true));
                } else {
                    self.send(Client::Watch { enabled: true });
                }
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
        if icon_btn(
            ui,
            square(pos2(x, y), 33.),
            "preview",
            if available { ic::EYE_SLASH } else { ic::EYE },
            if mine {
                "Alternar prévia"
            } else if watching {
                "Parar de assistir"
            } else {
                "Assistir"
            },
            FG,
        ) {
            if mine {
                self.preview_on = !self.preview_on;
                self.act(Action::Preview(self.preview_on));
            } else {
                self.send(Client::Watch { enabled: !watching });
            }
        }
        x -= 41.;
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
                self.dialog = Some(Dialog::Confirm(dialogs::Confirm::StopGuest(live.stream)));
            }
        }
    }
}
