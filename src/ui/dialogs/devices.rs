//! Select input and output by WASAPI ID. The private test has no access
//! to the call transmission queue.
use super::*;
pub(super) mod quick;
use crossbeam_channel::{Receiver, TryRecvError};

pub(super) struct AudioPanel {
    inputs: DeviceList,
    outputs: DeviceList,
}

impl AudioPanel {
    pub(super) fn new(qa: bool, reference: audio::Reference) -> Self {
        Self {
            inputs: DeviceList {
                reference,
                ..DeviceList::new(qa, false)
            },
            outputs: DeviceList::new(qa, true),
        }
    }

    pub(super) fn stop(&mut self) {
        self.inputs.stop();
    }

    #[cfg(debug_assertions)]
    pub(super) fn test_phase(&self) -> Option<audio::TestPhase> {
        self.inputs.meter.as_ref().map(audio::MicTest::phase)
    }

    pub(super) fn validate(&self, current: &Settings, next: &Settings) -> Result<(), &'static str> {
        if current.microphone != next.microphone && !self.inputs.available(&next.microphone) {
            return Err(tr("Escolha uma entrada disponível."));
        }
        if current.output != next.output && !self.outputs.available(&next.output) {
            return Err(tr("Escolha uma saída disponível."));
        }
        Ok(())
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        draft: &mut Settings,
        output: bool,
        mic_status: Option<&str>,
    ) {
        if output {
            self.outputs.show(ui, r, draft, None);
        } else {
            self.inputs.show(ui, r, draft, mic_status);
        }
    }
}

struct DeviceList {
    output: bool,
    list: audio::Devices,
    loading: Option<Receiver<Result<audio::Devices>>>,
    next_scan: Instant,
    error: Option<String>,
    meter: Option<audio::MicTest>,
    reference: audio::Reference,
    level: f32,
    reveal: bool,
    qa: bool,
}

impl DeviceList {
    fn new(qa: bool, output: bool) -> Self {
        Self {
            output,
            list: audio::Devices::default(),
            loading: None,
            next_scan: Instant::now(),
            error: None,
            meter: None,
            reference: audio::Reference::default(),
            level: 0.,
            reveal: true,
            qa,
        }
    }

    pub(super) fn stop(&mut self) {
        self.meter = None;
        self.level = 0.;
    }

    fn refresh(&mut self) {
        if self.loading.is_some() {
            return;
        }
        self.next_scan = Instant::now() + Duration::from_secs(3);
        if self.qa {
            let (prefix, names) = if self.output {
                (
                    "out",
                    [
                        tr("Fone de ouvido USB"),
                        tr("Áudio do monitor"),
                        tr("Alto-falantes"),
                        tr("Fone Bluetooth"),
                    ],
                )
            } else {
                (
                    "qa",
                    [
                        tr("Fone USB sem fio"),
                        tr("Interface de áudio digital"),
                        tr("Microfone da câmera"),
                        tr("Microfone do monitor"),
                    ],
                )
            };
            self.list = audio::Devices {
                items: names
                    .into_iter()
                    .enumerate()
                    .map(|(i, n)| audio::Device {
                        id: format!("{prefix}-{i}"),
                        name: n.into(),
                    })
                    .collect(),
                default_id: Some(format!("{prefix}-2")),
            };
        } else {
            self.loading = Some(if self.output {
                audio::Devices::outputs()
            } else {
                audio::Devices::request()
            });
        }
    }
    fn poll(&mut self, ctx: &Context) {
        if Instant::now() >= self.next_scan {
            self.refresh();
        }
        let Some(rx) = &self.loading else { return };
        match rx.try_recv() {
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(30));
                return;
            }
            Ok(Ok(items)) => {
                if self.list.items.is_empty() && !items.items.is_empty() {
                    self.error = None;
                }
                self.list = items;
            }
            _ => {
                self.list = audio::Devices::default();
                self.error = Some(tr("Falha ao consultar o sistema. Clique em Atualizar.").into());
            }
        }
        self.loading = None;
    }

    pub(super) fn available(&self, id: &str) -> bool {
        self.list.get(id).is_some()
    }

    fn options(&mut self, ui: &mut Ui, inset: Rect, id: &str) -> Option<String> {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inset)
                .id_salt(("devices", self.output)),
        );
        child.set_clip_rect(inset);
        child.spacing_mut().item_spacing.y = 1.;
        let rows = self.list.items.len() + 1;
        let mut pick = None;
        let row_height = ((inset.height() - 4.) / 5.).clamp(28., 34.);
        let scroll_width = if rows as f32 * (row_height + 1.) - 1. > inset.height() {
            8.
        } else {
            0.
        };
        let default = self
            .list
            .get("")
            .map(|d| interpolate("Padrão do sistema  ·  {}", &[&d.name]))
            .unwrap_or_else(|| tr("Padrão do sistema").into());
        let options = std::iter::once(("", default.as_str())).chain(
            self.list
                .items
                .iter()
                .map(|d| (d.id.as_str(), d.name.as_str())),
        );
        // On small HiDPI displays this list may be shorter than egui’s
        // default 64-point viewport. The last row still needs to scroll in.
        ScrollArea::vertical()
            .min_scrolled_height(row_height)
            .animated(ui.ctx().global_style().animation_time > 0.)
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                for (key, name) in options {
                    let size = vec2(inset.width() - scroll_width, row_height);
                    let (_, b) = ui.allocate_space(size);
                    let b = b.shrink2(vec2(0., 0.5));
                    let a = action(ui, b, ("audio-device", self.output, key));
                    let selected = key == id;
                    a.widget_info(|| {
                        WidgetInfo::selected(Role::RadioButton, a.enabled(), selected, name)
                    });
                    if a.gained_focus() {
                        a.scroll_to_me(None);
                    }
                    if selected {
                        bg(ui, b, 7, accent_surface());
                        if self.reveal {
                            ui.scroll_to_rect(b, None);
                        }
                    } else if a.hovered() {
                        bg(ui, b, 7, tones().field);
                    }
                    if a.has_focus() {
                        border(ui, b, 7, tones().fg);
                    }
                    let cy = b.center().y;
                    let color = if selected { accent_ink() } else { tones().sub };
                    let icon = if key.is_empty() {
                        if cfg!(target_os = "windows") {
                            ic::WINDOWS_LOGO
                        } else {
                            ic::DESKTOP
                        }
                    } else if self.output {
                        ic::HEADPHONES
                    } else {
                        ic::MICROPHONE
                    };
                    glyph(ui, pos2(b.left() + 18., cy), icon, 17., color);
                    let face = if selected { BOLD } else { NORMAL };
                    let visible = fit(ui, name, b.width() - 70., face, 13.);
                    text(
                        ui,
                        pos2(b.left() + 36., cy),
                        Align2::LEFT_CENTER,
                        &visible,
                        face,
                        13.,
                        if selected || a.hovered() {
                            tones().fg
                        } else {
                            tones().sub
                        },
                    );
                    if selected {
                        solid(
                            ui,
                            pos2(b.right() - 19., cy),
                            ic::CHECK_CIRCLE,
                            19.,
                            accent_ink(),
                        );
                    }
                    if tip(a, if visible == name { "" } else { name }).clicked() {
                        pick = Some(key.to_owned());
                    }
                }
                if rows == 1 {
                    let msg = if self.error.is_some() {
                        tr("Falha na consulta. Clique em Atualizar.")
                    } else if self.loading.is_some() {
                        tr("Procurando dispositivos…")
                    } else if self.output {
                        tr("Nenhuma saída ativa. Conecte um fone de ouvido.")
                    } else {
                        tr("Nenhuma entrada ativa. Conecte um microfone.")
                    };
                    middle(ui, inset.center(), msg, NORMAL, 13., tones().muted);
                }
            });
        if self.loading.is_none() {
            self.reveal = false;
        }
        pick
    }

    fn show(&mut self, ui: &mut Ui, r: Rect, draft: &mut Settings, mic_status: Option<&str>) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        self.poll(ui.ctx());
        caption(
            ui,
            x,
            y + 14.,
            if self.output {
                tr("DISPOSITIVO DE SAÍDA")
            } else {
                tr("DISPOSITIVO DE ENTRADA")
            },
        );
        let (id, playback) = if self.output {
            (&mut draft.output, "")
        } else {
            (&mut draft.microphone, draft.output.as_str())
        };
        if button(
            ui,
            rect(r.right() - 114., y, 114., 29.),
            "mic-reload",
            ic::ARROWS_CLOCKWISE,
            tr("Atualizar"),
            Btn::Ghost,
        ) {
            self.stop();
            self.error = None;
            self.reveal = true;
            self.refresh();
        }
        let card = rect(
            x,
            y + 40.,
            w,
            r.height() - if self.output { 257. } else { 234. },
        );
        bg(ui, card, 11, tones().base);
        border(ui, card, 11, tones().line);
        let pick = self.options(ui, card.shrink(5.), id);
        if let Some(next) = pick
            && next != *id
        {
            self.stop();
            self.error = None;
            *id = next;
        }
        if !self.output {
            let mut isolation = draft.voice.processing().isolation;
            settings::toggle(
                ui,
                rect(x, card.bottom() + 13., w, 32.),
                "mic-isolation",
                tr("Isolamento de ruídos"),
                &mut isolation,
            );
            draft.voice.set_isolation(isolation);
            settings::master_slider(
                ui,
                rect(x, card.bottom() + 50., w, 48.),
                false,
                &mut draft.input_volume,
            );
        }
        let area = rect(
            x,
            card.bottom() + if self.output { 6. } else { 110. },
            w,
            36.,
        );
        if !self.available(id) || mic_status.is_some() {
            self.stop();
            let (msg, col) = if !self.available(id) {
                if let Some(err) = self.error.as_deref() {
                    (err, CORAL)
                } else if self.loading.is_some() {
                    (tr("Consultando o sistema…"), tones().muted)
                } else if self.output {
                    (
                        tr("Saída indisponível. Selecione outra ou reconecte seus fones."),
                        GOLD,
                    )
                } else {
                    (
                        tr("Entrada indisponível. Selecione outra ou reconecte o microfone."),
                        GOLD,
                    )
                }
            } else {
                (mic_status.unwrap_or_default(), GREEN)
            };
            label(ui, pos2(x, area.center().y), msg, 12.3, col);
        } else if self.output {
            label(
                ui,
                pos2(x, area.center().y),
                tr("A voz e o som do jogo usam a saída selecionada."),
                12.3,
                tones().sub,
            );
        } else {
            if let Some(test) = &self.meter {
                test.set_volumes(draft.input_volume, draft.output_volume);
            }
            self.test_control(ui, area, id, playback, draft.voice.processing());
        }
        if self.output {
            settings::master_slider(
                ui,
                rect(x, card.bottom() + 35., w, 48.),
                true,
                &mut draft.output_volume,
            );
            for (index, (title, volume)) in [
                (tr("Voz dos participantes"), &mut draft.voice_volume),
                (tr("Som do jogo"), &mut draft.game_volume),
            ]
            .into_iter()
            .enumerate()
            {
                settings::slider(
                    ui,
                    rect(x, card.bottom() + 87. + index as f32 * 67., w, 52.),
                    title,
                    volume,
                );
            }
        }
    }

    fn test_control(
        &mut self,
        ui: &Ui,
        r: Rect,
        id: &str,
        output: &str,
        settings: audio::Processing,
    ) {
        let isolation = settings.isolation;
        use audio::TestPhase::{Playing, Ready, Recording};
        let (x, y) = (r.left(), r.center().y);
        let status = match self.meter.as_mut().map(|t| t.poll(isolation)) {
            Some(Ok(status)) => Some(status),
            Some(Err(e)) => {
                self.stop();
                self.error = Some(e.to_owned());
                None
            }
            None => None,
        };
        let (icon, title) = match status {
            None => (ic::WAVEFORM, tr("Testar")),
            Some((Recording, ..)) => (ic::CHECK, tr("Concluir")),
            Some((Ready, ..)) => (ic::PLAY, tr("Ouvir")),
            Some((Playing, ..)) => (ic::STOP, tr("Parar")),
        };
        if button(
            ui,
            rect(x, r.top(), 110., r.height()),
            "mic-test",
            icon,
            title,
            Btn::Soft,
        ) {
            if let Some(test) = &mut self.meter {
                test.finish_or_listen();
            } else if self.qa {
                #[cfg(debug_assertions)]
                {
                    self.meter = Some(audio::MicTest::synthetic(settings));
                }
            } else {
                self.error = None;
                self.meter = Some(audio::MicTest::start(
                    id.into(),
                    output.into(),
                    settings,
                    self.reference.clone(),
                ));
            }
            ui.ctx().request_repaint();
        }
        let message = match status {
            Some((Ready, ..)) => {
                label(
                    ui,
                    pos2(x + 123., y),
                    if isolation {
                        tr("Com isolamento")
                    } else {
                        tr("Sem isolamento")
                    },
                    13.,
                    accent_ink(),
                );
                if button(
                    ui,
                    rect(r.right() - 119., r.top(), 119., r.height()),
                    "mic-discard",
                    ic::TRASH,
                    tr("Descartar"),
                    Btn::Ghost,
                ) {
                    self.stop();
                }
                tr("Alterne o isolamento para comparar a mesma gravação.")
            }
            Some((phase, value, seconds)) => {
                self.level = value.sqrt().max(self.level * 0.85);
                ui.ctx().request_repaint_after(Duration::from_millis(33));
                let left = x + 126.;
                let step = (r.right() - left - 54.) / 28.;
                for i in 0..28 {
                    let filled = (i as f32) / 28. < self.level;
                    bg(
                        ui,
                        rect(left + i as f32 * step, y - 6., step - 3., 12.),
                        2,
                        if filled { GREEN } else { tones().field },
                    );
                }
                let time = moxim::i18n::decimal(format!("{seconds:.1} s"));
                text(
                    ui,
                    pos2(r.right(), y),
                    Align2::RIGHT_CENTER,
                    &time,
                    BOLD,
                    12.5,
                    tones().sub,
                );
                if phase == Recording {
                    tr("Fale por até 8 s. Clique em Concluir para terminar antes.")
                } else {
                    tr("Só você ouve. Alterne o isolamento para comparar.")
                }
            }
            None => {
                label(
                    ui,
                    pos2(x + 123., y),
                    tr("Grave até 8 s para ouvir sua voz."),
                    13.,
                    tones().sub,
                );
                tr("A amostra fica na memória deste PC até você sair desta seção.")
            }
        };
        label(
            ui,
            pos2(x, r.bottom() + 19.),
            self.error.as_deref().unwrap_or(message),
            12.3,
            if self.error.is_some() {
                CORAL
            } else {
                tones().muted
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolation_works_without_reopening_an_unplugged_device() {
        let panel = AudioPanel::new(true, Default::default());
        let base = Settings {
            microphone: "offline".into(),
            ..Default::default()
        };
        let mut draft = base.clone();
        draft.voice.set_isolation(false);
        assert!(panel.validate(&base, &draft).is_ok());
    }

    #[test]
    fn changing_one_endpoint_preserves_the_other_even_if_unplugged() {
        let mut panel = AudioPanel::new(true, Default::default());
        panel.inputs.refresh();
        panel.outputs.refresh();
        let mut current = Settings {
            microphone: "unplugged-headset".into(),
            ..Default::default()
        };
        let mut draft = current.clone();
        draft.output = "out-0".into();
        assert!(panel.validate(&current, &draft).is_ok());
        current = draft.clone();
        draft.microphone = "qa-1".into();
        assert!(panel.validate(&current, &draft).is_ok());
        draft.output = draft.microphone.clone();
        assert!(panel.validate(&current, &draft).is_err());
        draft.microphone = "out-1".into();
        assert!(panel.validate(&current, &draft).is_err());
        draft.microphone.clear();
        draft.output.clear();
        assert!(panel.validate(&current, &draft).is_ok());
    }
}

#[cfg(test)]
mod keyboard_tests {
    use super::*;

    #[test]
    fn tab_reveals_the_last_output_before_enter_selects_it() {
        for (height, duration) in [(36., 0.), (36., 0.15), (121., 0.), (121., 0.15)] {
            let ctx = Context::default();
            fonts(&ctx);
            ctx.global_style_mut(|s| s.animation_time = duration);
            let mut devices = DeviceList::new(true, true);
            devices.refresh();
            let last = devices.list.items.last().unwrap();
            let (label, key) = (last.name.clone(), last.id.clone());
            let count = devices.list.items.len() + 1;
            let viewport = rect(18., 32., 420., height);
            let mut now = 0.;
            let mut draw = |event: Option<Key>| {
                let mut input = RawInput {
                    time: Some(now),
                    ..Default::default()
                };
                now += 0.25;
                if let Some(key) = event {
                    for pressed in [true, false] {
                        input.events.push(egui::Event::Key {
                            key,
                            physical_key: Some(key),
                            pressed,
                            repeat: false,
                            modifiers: Modifiers::NONE,
                        });
                    }
                }
                let mut selected = None;
                let mut frame = ctx.run_ui(input, |ui| {
                    selected = devices.options(ui, viewport, "");
                });
                frame.textures_delta.clear();
                let visible = frame.shapes.iter().any(|entry| {
                    matches!(&entry.shape, Shape::Text(text) if text.galley.text() == label &&
                        entry.clip_rect.contains_rect(text.visual_bounding_rect()))
                });
                (selected, visible)
            };
            assert!(!draw(None).1);
            for _ in 0..count {
                draw(Some(Key::Tab));
                for _ in 0..3 {
                    draw(None);
                }
            }
            assert!(
                draw(None).1,
                "the last output is clipped at height {height}"
            );
            assert_eq!(draw(Some(Key::Enter)).0, Some(key));
        }
    }
}
