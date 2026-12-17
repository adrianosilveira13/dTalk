//! List input and output by WASAPI ID. Selection stays provisional until
//! Save. The local test has no access to the call transmission queue.
use super::*;
use crossbeam_channel::{Receiver, TryRecvError};

pub(super) struct AudioPanel {
    tab: usize,
    inputs: DeviceList,
    outputs: DeviceList,
}

impl AudioPanel {
    pub(super) fn new(qa: bool) -> Self {
        Self {
            tab: 0,
            inputs: DeviceList::new(qa, false),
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

    pub(super) fn validate(
        &mut self,
        current: &Settings,
        draft: &Settings,
        audio_page: bool,
    ) -> Result<Option<String>, &'static str> {
        let input = current.microphone != draft.microphone;
        let output = current.output != draft.output;
        if input && !self.inputs.available(&draft.microphone) {
            self.tab = 0;
            return Err("Escolha uma entrada disponível.");
        }
        if output && !self.outputs.available(&draft.output) {
            self.tab = 1;
            return Err("Escolha uma saída disponível.");
        }
        if !input && !output && current.noise_isolation != draft.noise_isolation {
            let status = if draft.noise_isolation {
                "Isolamento de ruídos ativado."
            } else {
                "Isolamento de ruídos desativado."
            };
            return Ok(Some(status.into()));
        }
        Ok(if input && output {
            Some("Entrada e saída selecionadas.".into())
        } else if output
            || (!input && audio_page && self.tab == 1 && self.outputs.available(&draft.output))
        {
            Some(format!(
                "Saída selecionada · {}",
                self.outputs.name(&draft.output)
            ))
        } else if input || (audio_page && self.tab == 0 && self.inputs.available(&draft.microphone))
        {
            Some(format!(
                "Entrada selecionada · {}",
                self.inputs.name(&draft.microphone)
            ))
        } else {
            None
        })
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        draft: &mut Settings,
        mic_status: Option<&str>,
        primary: Option<&Settings>,
    ) {
        tabs(
            ui,
            rect(r.left(), r.top() + 101., 186., 34.),
            "device-direction",
            &["Microfone", "Saída"],
            &mut self.tab,
        );
        if self.tab == 0 {
            self.inputs.show(ui, r, draft, mic_status, primary);
        } else {
            self.stop();
            self.outputs.show(ui, r, draft, None, primary);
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
                self.error = Some("Falha ao consultar o Windows. Clique em Atualizar.".into());
            }
        }
        self.loading = None;
    }

    pub(super) fn available(&self, id: &str) -> bool {
        self.list.get(id).is_some()
    }

    pub(super) fn name(&self, id: &str) -> String {
        if id.is_empty() {
            return "Padrão do Windows".into();
        }
        self.list
            .get(id)
            .map_or_else(|| "Dispositivo indisponível".into(), |d| d.name.clone())
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        draft: &mut Settings,
        mic_status: Option<&str>,
        primary: Option<&Settings>,
    ) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        self.poll(ui.ctx());
        if let Some(base) = primary
            && !self.inherits(draft, base)
            && button(
                ui,
                rect(r.right() - 280., y + 104., 170., 29.),
                "mic-primary",
                "",
                "Usar padrão do Moxim",
                Btn::Soft,
            )
        {
            self.stop();
            self.error = None;
            self.reveal = true;
            if self.output {
                draft.output.clone_from(&base.output);
            } else {
                draft.microphone.clone_from(&base.microphone);
                draft.noise_isolation = base.noise_isolation;
            }
        }
        let (id, playback) = if self.output {
            (&mut draft.output, "")
        } else {
            (&mut draft.microphone, draft.output.as_str())
        };
        if button(
            ui,
            rect(r.right() - 106., y + 104., 106., 29.),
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
        let card = rect(x, y + 137., w, if self.output { 176. } else { 143. });
        bg(ui, card, 11, BASE);
        border(ui, card, 11, LINE);
        let inset = card.shrink(5.);
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inset)
                .id_salt(("devices", self.output)),
        );
        child.set_clip_rect(inset);
        let rows = self.list.items.len() + 1;
        let mut pick = None;
        let scroll_width = if rows as f32 * 33. > inset.height() {
            8.
        } else {
            0.
        };
        let default = self
            .list
            .get("")
            .map(|d| format!("Padrão do Windows  ·  {}", d.name))
            .unwrap_or_else(|| "Padrão do Windows".into());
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
                    let size = vec2(inset.width() - scroll_width, 33.);
                    let (_, b) = ui.allocate_space(size);
                    let b = b.shrink2(vec2(0., 0.5));
                    let a = action(ui, b, ("microphone", key));
                    let selected = key == id.as_str();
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
                    let msg = if self.loading.is_some() {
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
        if let Some(next) = pick
            && next != *id
        {
            self.stop();
            self.error = None;
            *id = next;
        }
        if !self.output {
            row_switch(
                ui,
                rect(x, y + 289., w, 30.),
                "Isolamento de ruídos",
                &mut draft.noise_isolation,
            );
            label(
                ui,
                pos2(x, y + 328.),
                "Reduz o ruído de vento, ventilador, teclado e mouse.",
                12.5,
                SUB,
            );
        }
        let area = rect(x, y + if self.output { 321. } else { 354. }, w, 34.);
        if !self.available(id) || mic_status.is_some() {
            self.stop();
            let (msg, col) = if !self.available(id) {
                if let Some(err) = self.error.as_deref() {
                    (err, CORAL)
                } else if self.loading.is_some() {
                    ("Consultando o Windows…", MUTED)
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
                "A voz e o som do jogo usam esta saída depois de salvar.",
                12.3,
                SUB,
            );
        } else {
            self.test_control(ui, area, id, playback, draft.noise_isolation);
        }
        if self.output {
            let half = (w - 28.) / 2.;
            settings::slider(
                ui,
                rect(x, y + 366., half, 52.),
                "Voz dos participantes",
                &mut draft.voice_volume,
            );
            settings::slider(
                ui,
                rect(x + half + 28., y + 366., half, 52.),
                "Som do jogo",
                &mut draft.game_volume,
            );
        }
        label(
            ui,
            pos2(x, r.bottom() - 20.),
            match primary {
                Some(base) if self.inherits(draft, base) => "Padrão do Moxim",
                Some(_) => "Só neste servidor",
                None => "Ajuste local do Moxim",
            },
            12.,
            MUTED,
        );
    }

    fn inherits(&self, draft: &Settings, base: &Settings) -> bool {
        if self.output {
            draft.output == base.output
        } else {
            draft.microphone == base.microphone && draft.noise_isolation == base.noise_isolation
        }
    }

    fn test_control(&mut self, ui: &Ui, r: Rect, id: &str, output: &str, isolation: bool) {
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
                    self.meter = Some(audio::MicTest::synthetic(isolation));
                }
            } else {
                self.error = None;
                self.meter = Some(audio::MicTest::start(id.into(), output.into(), isolation));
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
                "A amostra fica na memória deste PC até você sair da aba."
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
    fn isolation_alone_is_a_local_override_even_with_the_same_device() {
        let mut panel = AudioPanel::new(true);
        let base = Settings::default();
        let draft = Settings {
            noise_isolation: false,
            ..base.clone()
        };
        assert!(!panel.inputs.inherits(&draft, &base));
        assert!(panel.outputs.inherits(&draft, &base));
        assert_eq!(
            panel.validate(&base, &draft, true).unwrap().as_deref(),
            Some("Isolamento de ruídos desativado.")
        );
    }

    #[test]
    fn changing_one_endpoint_preserves_the_other_even_if_unplugged() {
        let mut panel = AudioPanel::new(true);
        panel.inputs.refresh();
        panel.outputs.refresh();
        let mut current = Settings {
            microphone: "unplugged-headset".into(),
            ..Default::default()
        };
        let mut draft = current.clone();
        draft.output = "out-0".into();
        assert_eq!(
            panel.validate(&current, &draft, true).unwrap().as_deref(),
            Some("Saída selecionada · Fone de ouvido USB")
        );
        current = draft.clone();
        draft.microphone = "qa-1".into();
        assert!(panel.validate(&current, &draft, true).is_ok());
        draft.output = draft.microphone.clone();
        assert!(panel.validate(&current, &draft, true).is_err());
        assert_eq!(panel.tab, 1);
        draft.microphone = "out-1".into();
        assert!(panel.validate(&current, &draft, true).is_err());
        assert_eq!(panel.tab, 0);
        draft.microphone.clear();
        draft.output.clear();
        assert!(panel.validate(&current, &draft, true).is_ok());
    }
}
