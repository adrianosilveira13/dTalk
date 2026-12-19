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
            return Err("Escolha uma entrada disponível.");
        }
        if current.output != next.output && !self.outputs.available(&next.output) {
            return Err("Escolha uma saída disponível.");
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
                        "Fone de ouvido USB",
                        "Áudio do monitor",
                        "Alto-falantes",
                        "Fone Bluetooth",
                    ],
                )
            } else {
                (
                    "qa",
                    [
                        "Fone USB sem fio",
                        "Interface de áudio digital",
                        "Microfone da câmera",
                        "Microfone do monitor",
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
                self.error = Some("Falha ao consultar o sistema. Clique em Atualizar.".into());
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
            .map(|d| format!("Padrão do sistema  ·  {}", d.name))
            .unwrap_or_else(|| "Padrão do sistema".into());
        let options = std::iter::once(("", default.as_str())).chain(
            self.list
                .items
                .iter()
                .map(|d| (d.id.as_str(), d.name.as_str())),
        );
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                for (key, name) in options {
                    let size = vec2(inset.width() - scroll_width, row_height);
                    let (_, b) = ui.allocate_space(size);
                    let b = b.shrink2(vec2(0., 0.5));
                    let a = action(ui, b, ("audio-device", self.output, key));
                    let selected = key == id;
                    if selected {
                        bg(ui, b, 7, SELECT);
                        if self.reveal {
                            ui.scroll_to_rect(b, None);
                        }
                    } else if a.hovered() {
                        bg(ui, b, 7, FIELD);
                    }
                    let cy = b.center().y;
                    let color = if selected { LILAC } else { SUB };
                    let icon = if key.is_empty() {
                        ic::WINDOWS_LOGO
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
                        if selected || a.hovered() { FG } else { SUB },
                    );
                    if selected {
                        solid(ui, pos2(b.right() - 19., cy), ic::CHECK_CIRCLE, 19., LILAC);
                    }
                    if tip(a, if visible == name { "" } else { name }).clicked() {
                        pick = Some(key.to_owned());
                    }
                }
                if rows == 1 {
                    let msg = if self.error.is_some() {
                        "Falha na consulta. Clique em Atualizar."
                    } else if self.loading.is_some() {
                        "Procurando dispositivos…"
                    } else if self.output {
                        "Nenhuma saída ativa. Conecte um fone de ouvido."
                    } else {
                        "Nenhuma entrada ativa. Conecte um microfone."
                    };
                    middle(ui, inset.center(), msg, NORMAL, 13., MUTED);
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
                "DISPOSITIVO DE SAÍDA"
            } else {
                "DISPOSITIVO DE ENTRADA"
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
            "Atualizar",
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
        bg(ui, card, 11, BASE);
        border(ui, card, 11, LINE);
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
            row_switch(
                ui,
                rect(x, card.bottom() + 13., w, 32.),
                "Isolamento de ruídos",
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
                    ("Consultando o sistema…", MUTED)
                } else if self.output {
                    (
                        "Saída indisponível. Selecione outra ou reconecte seus fones.",
                        GOLD,
                    )
                } else {
                    (
                        "Entrada indisponível. Selecione outra ou reconecte o microfone.",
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
                "A voz e o som do jogo usam a saída selecionada.",
                12.3,
                SUB,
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
                ("Voz dos participantes", &mut draft.voice_volume),
                ("Som do jogo", &mut draft.game_volume),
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
            None => (ic::WAVEFORM, "Testar"),
            Some((Recording, ..)) => (ic::CHECK, "Concluir"),
            Some((Ready, ..)) => (ic::PLAY, "Ouvir"),
            Some((Playing, ..)) => (ic::STOP, "Parar"),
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
                        "Com isolamento"
                    } else {
                        "Sem isolamento"
                    },
                    13.,
                    LILAC,
                );
                if button(
                    ui,
                    rect(r.right() - 119., r.top(), 119., r.height()),
                    "mic-discard",
                    ic::TRASH,
                    "Descartar",
                    Btn::Ghost,
                ) {
                    self.stop();
                }
                "Alterne o isolamento para comparar a mesma gravação."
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
                        if filled { GREEN } else { rgb(0x393b46) },
                    );
                }
                let time = format!("{seconds:.1} s").replace('.', ",");
                text(
                    ui,
                    pos2(r.right(), y),
                    Align2::RIGHT_CENTER,
                    &time,
                    BOLD,
                    12.5,
                    SUB,
                );
                if phase == Recording {
                    "Fale por até 8 s. Clique em Concluir para terminar antes."
                } else {
                    "Só você ouve. Alterne o isolamento para comparar."
                }
            }
            None => {
                label(
                    ui,
                    pos2(x + 123., y),
                    "Grave até 8 s para ouvir sua voz.",
                    13.,
                    SUB,
                );
                "A amostra fica na memória deste PC até você sair desta seção."
            }
        };
        label(
            ui,
            pos2(x, r.bottom() + 19.),
            self.error.as_deref().unwrap_or(message),
            12.3,
            if self.error.is_some() { CORAL } else { MUTED },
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
