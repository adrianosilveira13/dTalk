//! The two bars share one popover per server. Only the live capture worker
//! provides levels. Opening a menu just enumerates Windows device metadata.
use super::*;
use audio::VoiceMode;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(in crate::ui) enum AudioButton {
    CallMic,
    CallHeadphones,
    BarMic,
    BarHeadphones,
}

impl AudioButton {
    fn output(self) -> bool {
        matches!(self, Self::CallHeadphones | Self::BarHeadphones)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Main,
    Devices,
    Profiles,
}

pub(in crate::ui) struct QuickAudio {
    button: AudioButton,
    anchor: Option<Pos2>,
    just_opened: bool,
    devices: DeviceList,
    view: View,
    level: f32,
    sampled: Instant,
}

impl App {
    pub(in crate::ui) fn profile_audio(&mut self, ui: &Ui, area: Rect, button: AudioButton) {
        let response = action(ui, area, ("profile-audio", button));
        let selected = self
            .quick_audio
            .as_ref()
            .is_some_and(|q| q.button == button);
        let hover = transition(
            ui.ctx(),
            response.id.with("hover"),
            response.hovered(),
            0.11,
        );
        if selected || hover > 0. {
            bg(
                ui,
                area,
                8,
                if selected {
                    SELECT
                } else {
                    OVER.gamma_multiply(hover)
                },
            );
        }
        let (icon, muted, hint) = if button.output() {
            if self.deaf() {
                (
                    ic::SPEAKER_SLASH,
                    true,
                    "Ativar som   Ctrl+Shift+D".to_owned(),
                )
            } else {
                (
                    ic::HEADPHONES,
                    false,
                    "Ensurdecer   Ctrl+Shift+D".to_owned(),
                )
            }
        } else {
            (
                if self.mic() {
                    ic::MICROPHONE
                } else {
                    ic::MICROPHONE_SLASH
                },
                !self.mic(),
                self.mic_tip(),
            )
        };
        let color = if muted {
            CORAL
        } else if selected {
            LILAC
        } else {
            SUB
        };
        glyph(
            ui,
            area.center(),
            icon,
            20.,
            color.lerp_to_gamma(FG, hover * 0.35),
        );
        let menu = response.secondary_clicked()
            || (response.has_focus()
                && ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F10)));
        let label = if button.output() {
            "opções de saída"
        } else {
            "opções do microfone"
        };
        let hint = format!("{hint}\nBotão direito para abrir {label}");
        if tip(response, &hint).clicked() && !menu {
            if button.output() {
                self.toggle_deaf();
            } else {
                self.toggle_mic();
            }
        }
        self.audio_menu(button, area.center(), menu);
    }

    pub(in crate::ui) fn audio_arrow(
        &mut self,
        ui: &Ui,
        area: Rect,
        button: AudioButton,
        secondary: bool,
    ) {
        let selected = self
            .quick_audio
            .as_ref()
            .is_some_and(|q| q.button == button);
        let a = action(ui, area, ("quick-audio", button));
        if selected || a.hovered() {
            bg(ui, area, 7, if selected { SELECT } else { OVER });
        }
        glyph(
            ui,
            area.center(),
            if selected {
                ic::CARET_DOWN
            } else {
                ic::CARET_UP
            },
            15.,
            if a.hovered() { FG } else { LILAC },
        );
        let title = if button.output() {
            "Opções de saída de áudio"
        } else {
            "Opções do microfone"
        };
        self.audio_menu(button, area.center(), tip(a, title).clicked() || secondary);
    }

    fn audio_menu(&mut self, button: AudioButton, anchor: Pos2, toggle: bool) {
        if toggle && self.dialog.is_none() {
            let selected = self
                .quick_audio
                .as_ref()
                .is_some_and(|q| q.button == button);
            self.flush_prefs();
            self.quick_audio = (!selected).then(|| {
                if let Some(s) = &self.session {
                    s.take_input_peak();
                }
                Box::new(QuickAudio {
                    button,
                    anchor: None,
                    just_opened: true,
                    devices: DeviceList::new(self.qa, button.output()),
                    view: View::Main,
                    level: 0.,
                    sampled: Instant::now(),
                })
            });
        }
        if let Some(q) = &mut self.quick_audio
            && q.button == button
        {
            // Renewed every frame so the menu follows resizing and disappears
            // if its bar is hidden, a call ends or the user goes full-screen.
            q.anchor = Some(anchor);
        }
    }

    pub(in crate::ui) fn show_quick_audio(&mut self, ctx: &Context) {
        let Some(mut q) = self.quick_audio.take() else {
            return;
        };
        let Some(anchor) = q.anchor.take().filter(|_| self.dialog.is_none()) else {
            self.flush_prefs();
            return;
        };
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if q.view == View::Main {
                self.flush_prefs();
                return;
            }
            q.view = View::Main;
        }
        let output = q.button.output();
        q.devices.poll(ctx);
        if !output && self.mic() && !self.deaf() && self.prefs.input_volume > 0. {
            let peak = self.session.as_ref().map_or(0., Session::take_input_peak);
            q.level = peak
                .sqrt()
                .max(q.level * (-5. * q.sampled.elapsed().as_secs_f32()).exp());
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            q.level = 0.;
        }
        q.sampled = Instant::now();
        let size = vec2(
            344.,
            match q.view {
                View::Devices => 252.,
                View::Profiles => 184.,
                View::Main if output => 178.,
                View::Main => 294.,
            },
        );
        let bounds = ctx.content_rect().shrink(10.);
        let pos = pos2(anchor.x - size.x / 2., anchor.y - 36. - size.y)
            .max(bounds.min)
            .min(bounds.max - size);
        let mut next = self.prefs.clone();
        let menu = Area::new(self.scope.with(("quick-audio", q.button)))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .movable(false)
            .default_size(size)
            .constrain(false)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                bg(
                    ui,
                    r.translate(vec2(0., 4.)).expand(3.),
                    13,
                    Color32::from_black_alpha(40),
                );
                bg(ui, r, 10, rgb(0x27272f));
                border(ui, r, 10, rgb(0x43434e));
                match q.view {
                    View::Main => return q.main(ui, r, &mut next),
                    View::Devices => q.devices(ui, r, &mut next),
                    View::Profiles => q.profiles(ui, r, &mut next.voice),
                }
                false
            });
        let down = ctx.input(|i| i.pointer.primary_down());
        self.apply_preferences(next, down);
        if menu.inner {
            if output {
                self.output_dialog();
            } else {
                self.microphone_dialog();
            }
        } else if !q.just_opened && menu.response.clicked_elsewhere() {
            self.flush_prefs();
        } else {
            q.just_opened = false;
            self.quick_audio = Some(q);
        }
    }
}

fn mode_label(mode: VoiceMode) -> &'static str {
    match mode {
        VoiceMode::Focused => "Voz focada",
        VoiceMode::Direct => "Entrada direta",
        VoiceMode::Custom => "Personalizado",
    }
}

fn row(ui: &Ui, r: Rect, title: &str, value: &str) -> bool {
    let a = action(ui, r, title);
    if a.hovered() {
        bg(ui, r, 7, rgb(0x353540));
    }
    let x = r.left() + 9.;
    strong(ui, pos2(x, r.top() + 14.), title, 13.5, FG);
    let mut job =
        egui::text::LayoutJob::simple(value.to_owned(), font(NORMAL, 12.5), SUB, r.width() - 48.);
    job.wrap.max_rows = 2;
    let galley = ui.painter().layout_job(job);
    let elided = galley.elided;
    ui.painter().galley(pos2(x, r.top() + 25.), galley, SUB);
    glyph(
        ui,
        pos2(r.right() - 16., r.center().y),
        ic::CARET_RIGHT,
        15.,
        SUB,
    );
    tip(a, if elided { value } else { "" }).clicked()
}

impl QuickAudio {
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn checkpoint(&self) -> (&'static str, bool) {
        let view = match self.view {
            View::Main if self.button.output() => "output",
            View::Main => "input",
            View::Devices if self.button.output() => "outputs",
            View::Devices => "inputs",
            View::Profiles => "profiles",
        };
        (view, self.level > 0.01)
    }

    fn main(&mut self, ui: &Ui, r: Rect, prefs: &mut Settings) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let output = self.button.output();
        let id = if output {
            &prefs.output
        } else {
            &prefs.microphone
        };
        let subtitle = match self.devices.list.get(id) {
            Some(d) if id.is_empty() => format!("Padrão do Windows ({})", d.name),
            Some(d) => d.name.clone(),
            None if self.devices.loading.is_some() => "Consultando o Windows…".into(),
            None => "Indisponível · Escolha outro dispositivo".into(),
        };
        let title = if output {
            "Dispositivo de saída"
        } else {
            "Dispositivo de entrada"
        };
        if row(ui, rect(x + 7., y + 7., w - 14., 62.), title, &subtitle) {
            self.devices.reveal = true;
            self.view = View::Devices;
        }
        if !output
            && row(
                ui,
                rect(x + 7., y + 69., w - 14., 48.),
                "Perfil de entrada",
                mode_label(prefs.voice.mode),
            )
        {
            self.view = View::Profiles;
        }
        let divider = y + if output { 73. } else { 121. };
        line(
            ui,
            pos2(x + 10., divider),
            pos2(r.right() - 10., divider),
            rgb(0x393943),
        );
        let volume = if output {
            &mut prefs.output_volume
        } else {
            &mut prefs.input_volume
        };
        settings::master_slider(
            ui,
            rect(x + 15., divider + 9., w - 30., 48.),
            output,
            volume,
        );
        if !output {
            strong(ui, pos2(x + 16., y + 198.), "Nível de entrada", 13.5, FG);
            self.meter(ui, rect(x + 16., y + 216., w - 32., 23.));
        }
        let top = r.bottom() - 44.;
        line(
            ui,
            pos2(x + 10., top),
            pos2(r.right() - 10., top),
            rgb(0x393943),
        );
        let a = action(ui, rect(x + 7., top + 4., w - 14., 35.), "quick-settings");
        if a.hovered() {
            bg(ui, a.rect, 7, OVER);
        }
        solid(ui, pos2(x + 24., top + 22.), ic::GEAR_SIX, 17., FG);
        strong(
            ui,
            pos2(x + 40., top + 22.),
            "Configurações de voz",
            13.5,
            FG,
        );
        a.clicked()
    }

    fn meter(&self, ui: &Ui, r: Rect) {
        let step = r.width() / 20.;
        for i in 0..20 {
            let x = r.left() + i as f32 * step;
            let y = r.bottom();
            let h = 8. + 15. * (i as f32 / 19.);
            let color = if self.level <= i as f32 / 20. {
                rgb(0x474751)
            } else if i >= 19 {
                CORAL
            } else if i >= 16 {
                GOLD
            } else {
                GREEN
            };
            ui.painter().add(Shape::convex_polygon(
                vec![
                    pos2(x, y),
                    pos2(x + 3., y - h),
                    pos2(x + step - 1., y - h),
                    pos2(x + step - 4., y),
                ],
                color,
                Stroke::NONE,
            ));
        }
    }

    fn back(&mut self, ui: &Ui, r: Rect, title: &str) {
        let a = action(
            ui,
            rect(r.left() + 7., r.top() + 6., r.width() - 55., 35.),
            "quick-back",
        );
        if a.hovered() {
            bg(ui, a.rect, 7, OVER);
        }
        glyph(
            ui,
            pos2(r.left() + 23., r.top() + 24.),
            ic::CARET_LEFT,
            16.,
            LILAC,
        );
        strong(ui, pos2(r.left() + 41., r.top() + 24.), title, 13.5, FG);
        if a.clicked() {
            self.view = View::Main;
        }
    }

    fn devices(&mut self, ui: &mut Ui, r: Rect, prefs: &mut Settings) {
        let output = self.button.output();
        self.back(
            ui,
            r,
            if output {
                "Dispositivo de saída"
            } else {
                "Dispositivo de entrada"
            },
        );
        if icon_btn(
            ui,
            square(pos2(r.right() - 24., r.top() + 24.), 30.),
            "quick-refresh",
            ic::ARROWS_CLOCKWISE,
            "Atualizar",
            SUB,
        ) {
            self.devices.refresh();
        }
        let id = if output {
            &mut prefs.output
        } else {
            &mut prefs.microphone
        };
        let card = Rect::from_min_max(r.min + vec2(9., 48.), r.max - vec2(9., 9.));
        bg(ui, card, 8, BASE);
        if let Some(next) = self.devices.options(ui, card.shrink(5.), id)
            && self.devices.available(&next)
        {
            *id = next;
            self.level = 0.;
            self.view = View::Main;
        }
    }

    fn profiles(&mut self, ui: &Ui, r: Rect, profile: &mut audio::VoiceProfile) {
        self.back(ui, r, "Perfil de entrada");
        for (idx, mode) in [VoiceMode::Focused, VoiceMode::Direct, VoiceMode::Custom]
            .into_iter()
            .enumerate()
        {
            let title = mode_label(mode);
            let b = rect(
                r.left() + 8.,
                r.top() + 47. + idx as f32 * 43.,
                r.width() - 16.,
                41.,
            );
            let a = action(ui, b, title);
            if profile.mode == mode {
                bg(ui, b, 7, SELECT);
                solid(
                    ui,
                    pos2(b.right() - 21., b.center().y),
                    ic::CHECK_CIRCLE,
                    18.,
                    LILAC,
                );
            } else if a.hovered() {
                bg(ui, b, 7, OVER);
            }
            strong(ui, pos2(b.left() + 12., b.center().y), title, 13.5, FG);
            if a.clicked() {
                profile.mode = mode;
                self.view = View::Main;
            }
        }
    }
}
