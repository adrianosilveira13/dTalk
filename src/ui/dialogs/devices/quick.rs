//! The two bars share one popover per server. Only the live capture worker
//! provides levels. Opening a menu just enumerates device metadata.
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
    opener: Option<Id>,
    focus_next: Option<&'static str>,
    just_opened: bool,
    devices: DeviceList,
    view: View,
    level: f32,
    sampled: Instant,
}

fn menu_button(ui: &Ui, a: &Response, title: &str) {
    a.widget_info(|| WidgetInfo::labeled(Role::Button, a.enabled(), title));
    if a.has_focus() {
        border(ui, a.rect, 7, tones().fg);
    }
}

fn arrow_target(primary: Rect) -> Rect {
    // The visible circle overlaps the bottom-right rim. A further 3 points
    // on each side belong to the menu, even where it overlaps the main hitbox.
    let diameter = (primary.width() * 0.41).clamp(18., 23.);
    let center = primary.right_bottom() - vec2(0.28, 0.41) * diameter;
    square(center, diameter + 6.)
}

fn menu_opener(primary: &Response, arrow: &Response) -> Option<Id> {
    // A key can arrive before window activation is reflected in has_focus,
    // especially when an encoder starts on Windows. Use its logical target.
    let focused = primary.ctx.memory(|mem| mem.focused());
    let keyboard = (focused == Some(arrow.id) || focused == Some(primary.id))
        && primary
            .ctx
            .input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F10));
    if primary.secondary_clicked() || (keyboard && focused == Some(primary.id)) {
        return Some(primary.id);
    }
    // A press starting on the main button can end on the overlapping
    // menu. Route that pointer click to the menu only, never mute/deafen.
    let overlap = primary.clicked_by(PointerButton::Primary)
        && primary
            .interact_pointer_pos()
            .is_some_and(|p| arrow.rect.contains(p));
    (arrow.clicked() || arrow.secondary_clicked() || keyboard || overlap).then_some(arrow.id)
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
                    accent_surface()
                } else {
                    tones().over.gamma_multiply(hover)
                },
            );
        }
        let (icon, muted, hint) = if button.output() {
            if self.deaf() {
                (
                    ic::SPEAKER_SLASH,
                    true,
                    tr("Ativar som   Ctrl+Shift+D").to_owned(),
                )
            } else {
                (
                    ic::HEADPHONES,
                    false,
                    tr("Ensurdecer   Ctrl+Shift+D").to_owned(),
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
            accent_ink()
        } else {
            tones().sub
        };
        glyph(
            ui,
            area.center(),
            icon,
            20.,
            color.lerp_to_gamma(tones().fg, hover * 0.35),
        );
        let menu = response.secondary_clicked()
            || (ui.memory(|m| m.has_focus(response.id))
                && ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F10)));
        let label = if button.output() {
            tr("opções de saída")
        } else {
            tr("opções do microfone")
        };
        let help = interpolate("Botão direito para abrir {label}", &[&label]);
        let hint = format!("{hint}\n{help}");
        menu_button(ui, &response, &hint);
        let opener = response.id;
        if tip(response, &hint).clicked() && !menu {
            if button.output() {
                self.toggle_deaf();
            } else {
                self.toggle_mic();
            }
        }
        self.audio_menu(button, area.center(), menu);
        self.audio_opener(button, opener);
    }

    pub(in crate::ui) fn audio_arrow(
        &mut self,
        ui: &Ui,
        primary: &Response,
        button: AudioButton,
    ) -> bool {
        let selected = self
            .quick_audio
            .as_ref()
            .is_some_and(|q| q.button == button);
        let area = arrow_target(primary.rect);
        let diameter = area.width() - 6.;
        let a = action(ui, area, ("quick-audio", button));
        let fill = if selected || a.hovered() {
            accent_fill()
        } else {
            tones().panel.lerp_to_gamma(accent_fill(), 0.46)
        };
        let outline = if a.has_focus() {
            Stroke::new(2., tones().fg)
        } else {
            Stroke::new(1., glass(accent_ink(), if selected { 230 } else { 105 }))
        };
        ui.painter()
            .circle(area.center(), diameter / 2., fill, outline);
        glyph(
            ui,
            area.center(),
            if selected {
                ic::CARET_DOWN
            } else {
                ic::CARET_UP
            },
            diameter * 0.64,
            tones().fg,
        );
        let title = if button.output() {
            tr("Opções de saída de áudio")
        } else {
            tr("Opções do microfone")
        };
        a.widget_info(|| WidgetInfo::labeled(Role::Button, a.enabled(), title));
        ui.ctx()
            .accesskit_node_builder(a.id, |node| node.set_expanded(selected));
        let opener = menu_opener(primary, &a);
        let anchor = pos2(area.center().x, primary.rect.center().y);
        self.audio_menu(button, anchor, opener.is_some());
        self.audio_opener(button, opener.unwrap_or(a.id));
        tip(a, title);
        opener.is_some()
    }

    fn audio_opener(&mut self, button: AudioButton, id: Id) {
        if let Some(q) = &mut self.quick_audio
            && q.button == button
        {
            q.opener.get_or_insert(id);
        }
    }

    pub(in crate::ui) fn audio_menu(&mut self, button: AudioButton, anchor: Pos2, toggle: bool) {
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
                    opener: None,
                    focus_next: None,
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
                if let Some(id) = q.opener {
                    ctx.memory_mut(|m| m.request_focus(id));
                }
                self.flush_prefs();
                return;
            }
            q.focus_next = Some(if q.view == View::Profiles {
                "quick-profile"
            } else {
                "quick-device"
            });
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
        let area = self.scope.with(("quick-audio", q.button));
        let activate = ctx.input(|i| {
            i.key_pressed(Key::Enter) || i.key_pressed(Key::Space) || i.key_pressed(Key::F10)
        });
        let tabbing_in = ctx.input(|i| i.key_pressed(Key::Tab))
            && ctx
                .memory(|m| m.focused())
                .and_then(|id| ctx.read_response(id))
                .is_none_or(|response| response.layer_id.id != area);
        if (q.just_opened && activate) || tabbing_in {
            q.focus_next = Some(if q.view == View::Main {
                "quick-device"
            } else {
                "quick-back"
            });
        }
        let menu = Area::new(area)
            .order(Order::Foreground)
            .fixed_pos(pos)
            .movable(false)
            .default_size(size)
            .constrain(false)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                self.glass(ui, r, 10);
                bg(ui, r, 10, tones().panel.gamma_multiply(0.54));
                border(ui, r, 10, accent_ink().gamma_multiply(0.35));
                let previous = q.view;
                let settings = match q.view {
                    View::Main => q.main(ui, r, &mut next),
                    View::Devices => {
                        q.devices(ui, r, &mut next);
                        false
                    }
                    View::Profiles => {
                        q.profiles(ui, r, &mut next.voice);
                        false
                    }
                };
                if let Some(target) = q.focus_next.take() {
                    let id = ui.scope_id().with(target);
                    ui.memory_mut(|m| m.request_focus(id));
                }
                if previous != q.view && activate {
                    q.focus_next = Some(match previous {
                        View::Main => "quick-back",
                        View::Devices => "quick-device",
                        View::Profiles => "quick-profile",
                    });
                }
                settings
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
        VoiceMode::Focused => tr("Voz focada"),
        VoiceMode::Direct => tr("Entrada direta"),
        VoiceMode::Custom => tr("Personalizado"),
    }
}

fn row(ui: &Ui, r: Rect, id: &str, title: &str, value: &str) -> bool {
    let a = action(ui, r, id);
    if a.hovered() {
        bg(ui, r, 7, tones().over);
    }
    menu_button(ui, &a, title);
    ui.ctx()
        .accesskit_node_builder(a.id, |node| node.set_description(value));
    let x = r.left() + 9.;
    strong(ui, pos2(x, r.top() + 14.), title, 13.5, tones().fg);
    let mut job = egui::text::LayoutJob::simple(
        value.to_owned(),
        font(NORMAL, 12.5),
        tones().sub,
        r.width() - 48.,
    );
    job.wrap.max_rows = 2;
    let galley = ui.painter().layout_job(job);
    let elided = galley.elided;
    ui.painter()
        .galley(pos2(x, r.top() + 25.), galley, tones().sub);
    glyph(
        ui,
        pos2(r.right() - 16., r.center().y),
        ic::CARET_RIGHT,
        15.,
        tones().sub,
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
            Some(d) if id.is_empty() => interpolate("Padrão do sistema ({})", &[&d.name]),
            Some(d) => d.name.clone(),
            None if self.devices.loading.is_some() => tr("Consultando o sistema…").into(),
            None => tr("Indisponível · Escolha outro dispositivo").into(),
        };
        let title = if output {
            tr("Dispositivo de saída")
        } else {
            tr("Dispositivo de entrada")
        };
        if row(
            ui,
            rect(x + 7., y + 7., w - 14., 62.),
            "quick-device",
            title,
            &subtitle,
        ) {
            self.devices.reveal = true;
            self.view = View::Devices;
        }
        if !output
            && row(
                ui,
                rect(x + 7., y + 69., w - 14., 48.),
                "quick-profile",
                tr("Perfil de entrada"),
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
            rim(),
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
            strong(
                ui,
                pos2(x + 16., y + 198.),
                tr("Nível de entrada"),
                13.5,
                tones().fg,
            );
            self.meter(ui, rect(x + 16., y + 216., w - 32., 23.));
        }
        let top = r.bottom() - 44.;
        line(ui, pos2(x + 10., top), pos2(r.right() - 10., top), rim());
        let a = action(ui, rect(x + 7., top + 4., w - 14., 35.), "quick-settings");
        if a.hovered() {
            bg(ui, a.rect, 7, tones().over);
        }
        menu_button(ui, &a, tr("Configurações de voz"));
        solid(ui, pos2(x + 24., top + 22.), ic::GEAR_SIX, 17., tones().fg);
        strong(
            ui,
            pos2(x + 40., top + 22.),
            tr("Configurações de voz"),
            13.5,
            tones().fg,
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
                accent_ink().gamma_multiply(0.25)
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
            bg(ui, a.rect, 7, tones().over);
        }
        menu_button(ui, &a, tr("Voltar"));
        ui.ctx()
            .accesskit_node_builder(a.id, |node| node.set_description(title));
        glyph(
            ui,
            pos2(r.left() + 23., r.top() + 24.),
            ic::CARET_LEFT,
            16.,
            accent_ink(),
        );
        strong(
            ui,
            pos2(r.left() + 41., r.top() + 24.),
            title,
            13.5,
            tones().fg,
        );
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
                tr("Dispositivo de saída")
            } else {
                tr("Dispositivo de entrada")
            },
        );
        if icon_btn(
            ui,
            square(pos2(r.right() - 24., r.top() + 24.), 30.),
            "quick-refresh",
            ic::ARROWS_CLOCKWISE,
            tr("Atualizar"),
            tones().sub,
        ) {
            self.devices.refresh();
        }
        let id = if output {
            &mut prefs.output
        } else {
            &mut prefs.microphone
        };
        let card = Rect::from_min_max(r.min + vec2(9., 48.), r.max - vec2(9., 9.));
        bg(ui, card, 8, tones().base);
        if let Some(next) = self.devices.options(ui, card.shrink(5.), id)
            && self.devices.available(&next)
        {
            *id = next;
            self.level = 0.;
            self.view = View::Main;
        }
    }

    fn profiles(&mut self, ui: &Ui, r: Rect, profile: &mut audio::VoiceProfile) {
        self.back(ui, r, tr("Perfil de entrada"));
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
            let a = action(ui, b, ("quick-mode", idx));
            a.widget_info(|| {
                WidgetInfo::selected(Role::RadioButton, a.enabled(), profile.mode == mode, title)
            });
            if profile.mode == mode {
                bg(ui, b, 7, accent_surface());
                solid(
                    ui,
                    pos2(b.right() - 21., b.center().y),
                    ic::CHECK_CIRCLE,
                    18.,
                    accent_ink(),
                );
            } else if a.hovered() {
                bg(ui, b, 7, tones().over);
            }
            if a.has_focus() {
                border(ui, b, 7, tones().fg);
            }
            strong(
                ui,
                pos2(b.left() + 12., b.center().y),
                title,
                13.5,
                tones().fg,
            );
            if a.clicked() {
                profile.mode = mode;
                self.view = View::Main;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_menu_target_straddles_only_its_own_lower_right_corner() {
        for size in [46., 47., 55., 56.] {
            let primary = square(pos2(55., 130.), size);
            let target = arrow_target(primary);
            assert!(target.width() >= 24.);
            assert!(target.contains(primary.right_bottom()));
            assert!(primary.contains(target.center()));
            assert!(target.left() > primary.center().x);
            assert!(target.top() > primary.center().y);
            assert!(target.right() < primary.right() + 9.);
            assert!(target.bottom() < primary.bottom() + 6.);
        }
    }

    #[test]
    fn overlapping_menu_and_primary_have_independent_pointer_and_keyboard_actions() {
        let ctx = Context::default();
        let main = Id::unique("main");
        let menu = Id::unique("arrow");
        let primary = square(pos2(150., 100.), 56.);
        let arrow = arrow_target(primary);
        let frame = |events: Vec<Event>| {
            let mut result = (false, None);
            let mut output = ctx.run_ui(
                RawInput {
                    // Emulate a delivered key while native activation lags.
                    focused: !events
                        .iter()
                        .any(|event| matches!(event, Event::Key { key: Key::F10, .. })),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let p = ui.interact(primary, main, Sense::click());
                    let a = ui.interact(arrow, menu, Sense::click());
                    let opener = menu_opener(&p, &a);
                    result = (p.clicked() && opener.is_none(), opener);
                },
            );
            output.textures_delta.clear();
            result
        };
        frame(Vec::new());
        let click = |pos, button| {
            let mut events = vec![Event::PointerMoved(pos)];
            events.extend([true, false].map(|pressed| Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            }));
            frame(events)
        };
        assert_eq!(
            click(primary.center(), PointerButton::Primary),
            (true, None)
        );
        assert_eq!(
            click(primary.center(), PointerButton::Secondary),
            (false, Some(main))
        );
        for pos in [
            arrow.center(),
            arrow.left_top() + vec2(1., 1.),
            arrow.right_bottom() - vec2(1., 1.),
        ] {
            assert_eq!(click(pos, PointerButton::Primary), (false, Some(menu)));
        }
        let press = |id, key, modifiers| {
            ctx.memory_mut(|m| m.request_focus(id));
            frame(
                [true, false]
                    .map(|pressed| Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed,
                        repeat: false,
                        modifiers,
                    })
                    .into(),
            )
        };
        assert_eq!(press(main, Key::Enter, Modifiers::NONE), (true, None));
        assert_eq!(press(main, Key::F10, Modifiers::SHIFT), (false, Some(main)));
        assert_eq!(
            press(menu, Key::Space, Modifiers::NONE),
            (false, Some(menu))
        );
    }
}
