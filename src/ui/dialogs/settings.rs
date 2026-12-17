use super::*;

impl App {
    pub(in crate::ui) fn settings_dialog(&mut self) {
        self.open_preferences(0);
    }
    pub(in crate::ui) fn video_preferences(&mut self) {
        self.open_preferences(2);
    }
    pub(in crate::ui) fn microphone_dialog(&mut self) {
        self.open_preferences(1);
    }
    fn open_preferences(&mut self, page: usize) {
        self.dialog = Some(Dialog::Preferences(Preferences {
            draft: self.prefs.clone(),
            page,
            audio: Box::new(devices::AudioPanel::new(self.qa)),
        }));
    }
    pub(super) fn preferences(&mut self, ui: &mut Ui, r: Rect, form: &mut Preferences) -> bool {
        let (x, t, w) = (r.left(), r.top(), r.width());
        tabs(
            ui,
            rect(x, t + 54., w, 41.),
            "prefs-pages",
            &["Meu perfil", "Áudio", "Transmissão", "Atalhos"],
            &mut form.page,
        );
        let draft = &mut form.draft;
        if form.page != 1 {
            form.audio.stop();
        }
        let t = t + 18.;
        match form.page {
            0 => {
                let c = pos2(x + 47., t + 174.);
                avatar(ui, c, 86., draft.profile.avatar);
                let tx = x + 117.;
                caption(ui, tx, t + 139., "NOME DE EXIBIÇÃO");
                input(
                    ui,
                    rect(tx, t + 156., w - 117., 44.),
                    "nick",
                    &mut draft.profile.name,
                    "Seu apelido",
                    MAX_NAME,
                );
                caption(ui, x, t + 248., "AVATAR");
                for i in 0..8 {
                    let c = pos2(x + 26. + i as f32 * 60.5, t + 299.);
                    let a = action(ui, square(c, 48.), ("ava", i));
                    avatar(ui, c, 43., i);
                    if draft.profile.avatar == i || a.hovered() {
                        ui.painter().circle_stroke(
                            c,
                            25.,
                            Stroke::new(
                                2.,
                                if draft.profile.avatar == i {
                                    LILAC
                                } else {
                                    DIM
                                },
                            ),
                        );
                    }
                    if a.clicked() {
                        draft.profile.avatar = i;
                    }
                }
                label(
                    ui,
                    pos2(x, t + 352.),
                    if self.mesh.is_some() {
                        "Seu perfil P2P fica salvo neste PC para este servidor."
                    } else {
                        "Perfil padrão para novos servidores neste PC."
                    },
                    12.5,
                    MUTED,
                );
            }
            1 => {
                let mic_status = if self.other_call {
                    Some("Para ajustar o áudio em uso, volte ao servidor da chamada.")
                } else if self.mic() {
                    Some("Silencie o microfone da chamada para testar sua voz.")
                } else if self.deaf() {
                    Some("Ative o som da chamada para testar sua voz.")
                } else {
                    None
                };
                form.audio
                    .show(ui, r, draft, mic_status, self.media_defaults.as_ref());
            }
            3 => {
                row_switch(
                    ui,
                    rect(x, t + 121., w, 34.),
                    "Usar atalhos com o jogo em foco",
                    &mut draft.game_keys,
                );
                paragraph(
                    ui,
                    rect(x, t + 168., w, 48.),
                    "Estes atalhos controlam a chamada em andamento, inclusive quando você abre outro servidor ou está jogando.",
                    13.,
                    MUTED,
                );
                for (i, (key, action)) in [
                    ("F8", "Ligar ou desligar o microfone"),
                    ("F9", "Ativar ou silenciar o som"),
                    ("F10", "Encerrar sua transmissão"),
                ]
                .into_iter()
                .enumerate()
                {
                    let y = t + 239. + i as f32 * 38.;
                    label(ui, pos2(x, y), action, 13., SUB);
                    text(
                        ui,
                        pos2(r.right(), y),
                        Align2::RIGHT_CENTER,
                        &format!("Ctrl + Shift + {key}"),
                        BOLD,
                        13.,
                        LILAC,
                    );
                }
                label(
                    ui,
                    pos2(x, t + 358.),
                    "Use F1 para consultar os atalhos da janela do Moxim.",
                    12.5,
                    MUTED,
                );
            }
            _ => {
                caption(ui, x, t + 129., "CODIFICADOR H.264");
                let mut idx = Codec::ALL
                    .iter()
                    .position(|v| *v == draft.codec)
                    .unwrap_or(0);
                cycle(
                    ui,
                    rect(x, t + 146., w, 40.),
                    "codec",
                    draft.codec.label(),
                    Codec::ALL.len(),
                    &mut idx,
                );
                draft.codec = Codec::ALL[idx];
                caption(ui, x, t + 215., "RESOLUÇÃO PADRÃO");
                caption(ui, x + 288., t + 215., "TAXA DE QUADROS");
                let mut res = match draft.quality.height {
                    720 => 0,
                    1440 => 2,
                    _ => 1,
                };
                let mut fps = usize::from(draft.quality.fps == 60);
                tabs(
                    ui,
                    rect(x, t + 231., 270., 38.),
                    "resolution",
                    &["720p", "1080p", "1440p"],
                    &mut res,
                );
                tabs(
                    ui,
                    rect(x + 288., t + 231., w - 288., 38.),
                    "fps",
                    &["30 FPS", "60 FPS"],
                    &mut fps,
                );
                draft.quality = Quality {
                    height: [720, 1080, 1440][res],
                    fps: [30, 60][fps],
                };
                row_switch(
                    ui,
                    rect(x, t + 281., w, 32.),
                    "Capturar cursor por padrão",
                    &mut draft.cursor,
                );
                paragraph(
                    ui,
                    rect(x, t + 329., w, 50.),
                    "Aplica-se à próxima transmissão. Se a placa não iniciar a codificação, o Moxim tenta usar a CPU.",
                    13.,
                    MUTED,
                );
            }
        }
        let (cancel, submit) = footer(ui, r, "Salvar");
        if submit {
            let Some(name) = clean_name(&draft.profile.name) else {
                form.page = 0;
                self.notify("Escolha um nome válido.");
                return false;
            };
            let audio_message = match form.audio.validate(&self.prefs, draft, form.page == 1) {
                Ok(message) => message,
                Err(e) => {
                    form.page = 1;
                    self.notify(e);
                    return false;
                }
            };
            form.audio.stop();
            draft.profile.name = name;
            let changed_profile = draft.profile != self.prefs.profile;
            self.prefs = draft.clone();
            self.apply_devices();
            if changed_profile {
                self.send(Client::UpdateProfile {
                    profile: self.prefs.profile.clone(),
                });
            }
            if let Some(message) = audio_message {
                self.notify(message);
            }
            self.nav = Some(Nav::Preferences);
            self.save_prefs();
            return true;
        }
        cancel
    }
    pub(super) fn volumes(&mut self, ui: &Ui, r: Rect) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let a = slider(
            ui,
            rect(x, y + 59., w, 52.),
            "Som do jogo",
            &mut self.prefs.game_volume,
        );
        let b = slider(
            ui,
            rect(x, y + 130., w, 52.),
            "Voz dos participantes",
            &mut self.prefs.voice_volume,
        );
        if a || b {
            self.act(Action::Volume(self.prefs.volume()));
        }
        let was_enabled = self.prefs.noise_isolation;
        row_switch(
            ui,
            rect(x, y + 194., w, 36.),
            "Isolamento de ruídos",
            &mut self.prefs.noise_isolation,
        );
        let isolation_changed = was_enabled != self.prefs.noise_isolation;
        if isolation_changed {
            self.act(Action::NoiseIsolation(self.prefs.noise_isolation));
        }
        if button(
            ui,
            rect(x, y + 259., w, 39.),
            "mute-sound",
            if self.deaf() {
                ic::SPEAKER_HIGH
            } else {
                ic::SPEAKER_SLASH
            },
            if self.deaf() {
                "Ativar som"
            } else {
                "Silenciar tudo"
            },
            Btn::Sub,
        ) {
            self.toggle_deaf();
            self.save_prefs();
            return true;
        }
        if isolation_changed || ui.input(|i| i.pointer.any_released()) {
            self.save_prefs();
        }
        false
    }
    pub(super) fn video_stats(&mut self, ui: &Ui, r: Rect) -> bool {
        let Some(live) = self.live() else {
            return true;
        };
        let (x, t, w) = (r.left(), r.top(), r.width());
        let stats = &self.stats;
        let mine = self.on_air();
        let fps = if mine { stats.fps } else { stats.decoded };
        let peer = self.mesh.as_ref().map(|mesh| mesh.view());
        let Some(view) = &peer else {
            return true;
        };
        let status = paths::video_status(&view.links, mine);
        let items = [
            (
                "Resolução",
                format!("{} × {}", live.quality.width(), live.quality.height),
            ),
            (
                "Perfil",
                match stats.adaptive_kbps.filter(|_| mine) {
                    Some(kbps) => format!("{} FPS · Auto {kbps} kbps", live.quality.fps),
                    None => format!("{} FPS", live.quality.fps),
                },
            ),
            (
                if mine { "Envio" } else { "Reprodução" },
                format!("{fps:.1} FPS"),
            ),
            ("Taxa de vídeo", format!("{:.2} Mbps", stats.mbps)),
            (
                "Codec",
                stats
                    .codec
                    .map(|c| format!("H.264 • {}", c.label()))
                    .unwrap_or_else(|| "H.264".into()),
            ),
            (
                "Quadros",
                if mine {
                    stats.frames
                } else {
                    stats.decoded_total
                }
                .to_string(),
            ),
            (
                if mine {
                    "Vídeo codificado"
                } else {
                    "Vídeo recebido"
                },
                format!("{:.1} MB", stats.received as f64 / 1_000_000.),
            ),
            (status.rtt_label, status.rtt),
            ("Conexão", status.route),
        ];
        let upload = peer.as_ref().map(|view| {
            (
                "Upload P2P de vídeo",
                paths::upload_label(view.video_upload_kbps),
            )
        });
        let spacing = if upload.is_some() { 30. } else { 33. };
        for (i, (label, value)) in items.iter().chain(upload.iter()).enumerate() {
            let y = t + 66. + i as f32 * spacing;
            strong(ui, pos2(x, y), label, 13., SUB);
            text(
                ui,
                pos2(r.right(), y),
                Align2::RIGHT_CENTER,
                value,
                BOLD,
                13.5,
                if i == 2 { GREEN } else { FG },
            );
            line(ui, pos2(x, y + 16.), pos2(x + w, y + 16.), LINE);
        }
        label(ui, pos2(x, t + 371.), &status.note, 12., MUTED);
        false
    }
    pub(super) fn help(&mut self, ui: &Ui, r: Rect) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let packages = self.dir.join("Pacotes").is_dir();
        let offset = if packages { 284. } else { 157. };
        if button(
            ui,
            rect(r.right() - offset, y, 118., 32.),
            "tutorial",
            ic::QUESTION,
            "Guia P2P",
            Btn::Soft,
        ) && let Err(err) = platform::open_guide(platform::Guide::Setup)
        {
            self.notify(err.to_string());
        }
        if packages
            && button(
                ui,
                rect(r.right() - 157., y, 118., 32.),
                "open-packages",
                ic::FOLDER_OPEN,
                "Pacotes",
                Btn::Sub,
            )
            && let Err(e) = platform::packages(&self.dir)
        {
            self.notify(e.to_string());
        }
        caption(ui, x, y + 64., "PARA COMEÇAR");
        let items = [
            (
                ic::LINK_SIMPLE,
                "Crie um servidor ou entre com um convite. Para voltar depois, clique no nome do servidor na barra lateral.",
            ),
            (
                ic::SPEAKER_HIGH,
                "O proprietário gera um convite por amigo. Fique online até ele entrar pela primeira vez. Depois, o acesso fica salvo no PC dele.",
            ),
            (
                ic::MONITOR_PLAY,
                "Entre em um canal de voz e clique em Transmitir. Selecione Vídeo de teste para conferir a imagem antes de exibir o jogo.",
            ),
        ];
        for (i, (icon, description)) in items.iter().enumerate() {
            let top = y + 85. + i as f32 * 61.;
            glyph(ui, pos2(x + 14., top + 13.), icon, 22., LILAC);
            paragraph(ui, rect(x + 39., top, w - 39., 52.), description, 13.5, SUB);
        }
        caption(ui, x, y + 277., "ATALHOS COM A JANELA ATIVA");
        for (i, (shortcut, desc)) in [
            ("Ctrl + Shift + M", "Microfone"),
            ("Ctrl + Shift + D", "Ativar ou silenciar o som"),
            ("Ctrl + Shift + S", "Transmitir ou encerrar"),
            ("Ctrl + Shift + H", "Sair da chamada"),
            ("Ctrl + K", "Mensagens diretas"),
            ("Shift + Enter", "Nova linha no chat"),
            ("Ctrl + F", "Pesquisar no chat"),
            ("F11 / Esc", "Entrar ou sair da tela cheia"),
        ]
        .iter()
        .enumerate()
        {
            let t = y + 305. + i as f32 * 23.;
            label(ui, pos2(x, t), desc, 13., SUB);
            text(
                ui,
                pos2(r.right(), t),
                Align2::RIGHT_CENTER,
                shortcut,
                BOLD,
                13.,
                LILAC,
            );
        }
        false
    }
}
pub(super) fn slider(ui: &Ui, r: Rect, title: &str, value: &mut f32) -> bool {
    let v = rect(r.left() + 7., r.top() + 38., r.width() - 14., 5.);
    let a = ui
        .interact(
            v.expand2(vec2(7., 10.)),
            Id::unique(("slider", title)),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    let before = *value;
    if (a.is_pointer_button_down_on() || a.clicked())
        && let Some(p) = a.interact_pointer_pos()
    {
        *value = ((p.x - v.left()) / v.width()).clamp(0., 1.);
    }
    let pos = v.left() + *value * v.width();
    strong(ui, pos2(r.left(), r.top() + 11.), title, 13.5, SUB);
    text(
        ui,
        pos2(r.right(), r.top() + 11.),
        Align2::RIGHT_CENTER,
        &format!("{:.0}%", *value * 100.),
        BOLD,
        13.,
        LILAC,
    );
    bg(ui, v, 3, BASE);
    bg(
        ui,
        rect(v.left(), v.top(), pos - v.left(), v.height()),
        3,
        VIOLET,
    );
    ui.painter().circle_filled(
        pos2(pos, v.center().y),
        if a.hovered() { 8. } else { 7. },
        FG,
    );
    before != *value
}
