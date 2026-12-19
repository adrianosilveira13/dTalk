use super::*;
mod folder;
mod network;
mod pages;
pub(in crate::ui) use folder::Folder;
mod sections;
mod sidebar;
use sections::Page;

pub(in crate::ui) struct Preferences {
    page: Page,
    visible: Option<Page>,
    changed: Instant,
    network: network::Network,
    query: String,
    name: String,
    renaming: bool,
    sound_preview: Option<audio::SoundPreview>,
    pub(super) audio: devices::AudioPanel,
}

impl Preferences {
    fn commit_name(&mut self, draft: &mut Settings) {
        if self.renaming
            && let Some(name) = clean_name(&self.name)
        {
            self.name.clone_from(&name);
            draft.profile.name = name;
            self.renaming = false;
        }
    }

    fn can_restore(&self, choices: &platform::peers::MediaOptions) -> bool {
        match self.page {
            Page::Voice => choices.voice.is_some(),
            Page::Sounds => choices.sounds.is_some(),
            Page::Mic => {
                choices.microphone.is_some()
                    || choices.voice.is_some()
                    || choices.input_volume.is_some()
            }
            Page::Output => {
                choices.output.is_some()
                    || choices.output_volume.is_some()
                    || choices.voice_volume.is_some()
                    || choices.game_volume.is_some()
            }
            Page::Video => {
                choices.quality.is_some()
                    || choices.cursor.is_some()
                    || choices.codec.is_some()
                    || choices.chat.is_some()
            }
            _ => false,
        }
    }

    fn restore(
        &mut self,
        options: &mut platform::peers::MediaOptions,
        draft: &mut Settings,
        base: &Settings,
    ) {
        match self.page {
            Page::Voice => options.voice = None,
            Page::Sounds => options.sounds = None,
            Page::Mic => {
                self.audio.stop();
                options.microphone = None;
                options.input_volume = None;
                options.voice = None;
            }
            Page::Output => {
                options.output = None;
                options.output_volume = None;
                options.game_volume = None;
                options.voice_volume = None;
            }
            Page::Video => {
                options.cursor = None;
                options.codec = None;
                options.quality = None;
                options.chat = None;
            }
            _ => return,
        }
        draft.inherit_media(base, options);
    }
}

impl App {
    pub(in crate::ui) fn network_dialog(&mut self) {
        self.open_preferences(Page::Network);
    }
    pub(super) fn diagnostics_dialog(&mut self) {
        self.network_dialog();
        if let Some(Dialog::Preferences(form)) = &mut self.dialog {
            form.network.diagnostics();
        }
    }
    pub(in crate::ui) fn settings_dialog(&mut self) {
        self.open_preferences(Page::Profile);
    }
    pub(in crate::ui) fn video_preferences(&mut self) {
        self.open_preferences(Page::Video);
    }
    pub(in crate::ui) fn microphone_dialog(&mut self) {
        self.open_preferences(Page::Mic);
    }
    pub(super) fn output_dialog(&mut self) {
        self.open_preferences(Page::Output);
    }
    pub(in crate::ui) fn updates_dialog(&mut self) {
        self.open_preferences(Page::Updates);
    }
    pub(in crate::ui) fn viewing_updates(&self) -> bool {
        matches!(&self.dialog,Some(Dialog::Preferences(form)) if form.page==Page::Updates)
    }
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn settings_page(&self) -> Option<&'static str> {
        let Some(Dialog::Preferences(form)) = &self.dialog else {
            return None;
        };
        let query = search_key(&form.query);
        Some(if form.page.matches(&query) {
            match form.page {
                Page::Profile => "profile",
                Page::Mic => "mic",
                Page::Voice => "voice",
                Page::Output => "output",
                Page::Sounds => "sounds",
                Page::Video => "video",
                Page::Keys => "keys",
                Page::Updates => "updates",
                Page::Storage => "storage",
                Page::Network => "network",
            }
        } else {
            "empty"
        })
    }
    fn open_preferences(&mut self, page: Page) {
        self.folder.refresh();
        self.dialog = Some(Dialog::Preferences(Box::new(Preferences {
            page,
            visible: Some(page),
            changed: Instant::now(),
            network: network::Network::default(),
            query: String::new(),
            name: self.prefs.profile.name.clone(),
            renaming: false,
            sound_preview: None,
            audio: devices::AudioPanel::new(
                self.qa,
                self.session
                    .as_ref()
                    .map(|s| s.reference.clone())
                    .unwrap_or_default(),
            ),
        })));
    }

    pub(super) fn apply_preferences(&mut self, next: Settings, dragging: bool) {
        if self.prefs == next {
            // The release frame can have the same value as the last drag frame.
            if !dragging {
                self.flush_prefs();
            }
            return;
        }
        let profile_changed = self.prefs.profile != next.profile;
        let global_changed = self.prefs.game_keys != next.game_keys
            || self.prefs.talk != next.talk
            || self.prefs.forward_percent != next.forward_percent
            || self.prefs.files != next.files;
        if profile_changed
            && let Some(mesh) = &self.mesh
            && let Err(e) = mesh.request(peer_rooms::Command::UpdateProfile(next.profile.clone()))
        {
            self.notify(e.to_string());
            return;
        }
        let previous = std::mem::replace(&mut self.prefs, next);
        self.apply_media_changes(Some(&previous));
        if self.mesh.is_none() || global_changed {
            self.nav = Some(Nav::Preferences);
        }
        // Never write a DPAPI file for every intermediate slider position.
        self.save_pending |= self
            .media_defaults
            .as_ref()
            .is_none_or(|base| self.prefs.local_media(base, &self.overrides) != self.overrides);
        if !dragging {
            self.flush_prefs();
        }
    }

    pub(in crate::ui) fn finish_preferences(&mut self) {
        self.quick_audio = None;
        if let Some(Dialog::Preferences(mut form)) = self.dialog.take() {
            self.finish_panel(&mut form);
        }
        self.flush_prefs();
    }

    pub(super) fn finish_panel(&mut self, form: &mut Preferences) {
        form.audio.stop();
        if form.renaming {
            let mut next = self.prefs.clone();
            form.commit_name(&mut next);
            if form.renaming {
                self.notify("Nome inválido. Mantivemos o anterior.");
            }
            self.apply_preferences(next, false);
        }
        self.flush_prefs();
    }

    pub(super) fn preferences(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        form: &mut Preferences,
        updates: impl FnOnce(&mut Ui, Rect),
    ) -> bool {
        let previous_page = form.page;
        let found = form.sidebar(self, ui, r);
        let visible = found.then_some(form.page);
        if form.visible != visible {
            form.visible = visible;
            // A category change already moves the entire page, including
            // the selected network tab and its contents.
            form.network.changed = None;
            form.changed = Instant::now();
        }
        if previous_page != Page::Storage && form.page == Page::Storage {
            self.folder.refresh();
        }
        if !found || form.page != Page::Mic {
            form.audio.stop();
        }
        if !found || form.page != Page::Sounds {
            form.sound_preview = None;
        }
        let body = Rect::from_min_max(
            r.min + vec2(sidebar::WIDTH + PANEL_INSET, 94.),
            r.max - vec2(PANEL_INSET, 88.),
        );
        let (x, y) = (body.left(), r.top());
        let dismiss = icon_btn(
            ui,
            square(pos2(body.right() - 15., y + 40.), 32.),
            "prefs-close",
            ic::X,
            "Fechar   Esc",
            SUB,
        );
        let footer_y = r.bottom() - 44.;
        line(
            ui,
            pos2(x, footer_y - 35.),
            pos2(body.right(), footer_y - 35.),
            LINE,
        );
        let close = button(
            ui,
            rect(body.right() - 120., footer_y - 20., 120., CONTROL_HEIGHT),
            "prefs-done",
            "",
            "Fechar",
            Btn::Main,
        );
        if dismiss || close {
            return true;
        }
        let mut next = self.prefs.clone();
        if previous_page == Page::Profile && (!found || form.page != Page::Profile) {
            form.commit_name(&mut next);
        }
        let bounds = Rect::from_min_max(pos2(x - 4., y), body.max + vec2(4., 6.));
        let (mut content, area) = page_content(
            ui,
            bounds,
            ("settings", visible.map(Page::title)),
            Some(form.changed),
        );
        let offset = area.min - bounds.min;
        #[cfg(debug_assertions)]
        {
            self.checks.settings_moved |= offset.y > 0.;
        }
        let page_body = body.translate(offset);
        let y = y + offset.y;
        if !found {
            let ui = &mut content;
            let c = page_body.center();
            glyph(ui, c - vec2(0., 52.), ic::MAGNIFYING_GLASS, 39., LILAC);
            middle(ui, c, "Nenhum ajuste encontrado", HEAVY, 21., FG);
            middle(
                ui,
                c + vec2(0., 32.),
                "Tente outro termo, como microfone, volume ou vídeo.",
                NORMAL,
                14.,
                SUB,
            );
            if button(
                ui,
                rect(c.x - 80., c.y + 65., 160., 37.),
                "clear-filter",
                "",
                "Limpar busca",
                Btn::Soft,
            ) {
                form.query.clear();
            }
            self.apply_preferences(next, false);
            return false;
        }
        {
            let ui = &mut content;
            let body = page_body;
            text(
                ui,
                pos2(x, y + 40.),
                Align2::LEFT_CENTER,
                form.page.title(),
                HEAVY,
                21.,
                FG,
            );
            label(
                ui,
                pos2(x, y + 70.),
                form.page.hint(self.mesh.is_some(), self.on_air()),
                13.,
                SUB,
            );
            match form.page {
                Page::Profile => {
                    if form.profile(ui, body, &mut next, self) {
                        form.commit_name(&mut next);
                    }
                }
                Page::Mic | Page::Output => {
                    let status = if self.other_call {
                        Some("Para testar sua voz, use Áudio da chamada no servidor ativo.")
                    } else if self.mic() {
                        Some("Silencie o microfone da chamada para testar sua voz.")
                    } else if self.deaf() {
                        Some("Ative o som da chamada para testar sua voz.")
                    } else {
                        None
                    };
                    form.audio
                        .show(ui, body, &mut next, form.page == Page::Output, status);
                    if let Err(error) = form.audio.validate(&self.prefs, &next) {
                        self.notify(error);
                        next.microphone.clone_from(&self.prefs.microphone);
                        next.output.clone_from(&self.prefs.output);
                    }
                }
                Page::Voice => {
                    if pages::voice(ui, body, &mut next.voice) {
                        form.query.clear();
                        form.page = Page::Mic;
                    }
                }
                Page::Video => pages::video(ui, body, &mut next),
                Page::Sounds => {
                    if let Some(cue) = pages::sounds(ui, body, &mut next.sounds)
                        && !self.qa
                    {
                        if self.deaf() {
                            self.notify("Ative o som da chamada para ouvir o aviso.");
                        } else if self.session.is_some() {
                            self.act(Action::PreviewSound(cue));
                        } else {
                            form.sound_preview = Some(audio::SoundPreview::start(
                                next.output.clone(),
                                cue,
                                next.sounds.volume,
                            ));
                        }
                    }
                    if let Some(player) = &form.sound_preview {
                        match player.playing(&next.sounds) {
                            Ok(true) => ui.ctx().request_repaint_after(Duration::from_millis(80)),
                            Ok(false) => form.sound_preview = None,
                            Err(e) => {
                                form.sound_preview = None;
                                self.notify(e.to_string());
                            }
                        }
                    }
                }
                Page::Keys => pages::shortcuts(ui, body, &mut next),
                Page::Updates => updates(ui, body),
                Page::Storage => self.folder.show(ui, body, &self.dir, self.qa),
                Page::Network => {
                    if button(
                        ui,
                        rect(body.right() - 211., y + 22., 165., 36.),
                        "network-check",
                        ic::GAUGE,
                        "Testar conexão",
                        Btn::Soft,
                    ) {
                        self.dialog = Some(Dialog::Quality);
                    }
                    self.network_preferences(ui, body, &mut next, &mut form.network);
                }
            }
        }
        if form.page == Page::Storage {
            let w = body.width() - 138.;
            let split = w * 0.46;
            for (column, row, id, title, hint, value) in [
                (
                    0,
                    0,
                    "photo-downloads",
                    "Baixar fotos de perfil",
                    "Baixa automaticamente as fotos de perfil nos seus servidores neste PC.",
                    &mut next.files.download_photos,
                ),
                (
                    1,
                    0,
                    "photo-redistribution",
                    "Compartilhar fotos em cache",
                    "Fornece cópias a membros autorizados do mesmo servidor, mesmo com o autor offline.",
                    &mut next.files.share_cached_photos,
                ),
                (
                    0,
                    1,
                    "sound-downloads",
                    "Baixar sons ao conectar",
                    "Baixa os sons automaticamente neste PC, inclusive novos envios. Se desativar, clique no cartão para baixar e clique de novo para tocar.",
                    &mut next.files.download_sounds,
                ),
                (
                    1,
                    1,
                    "sound-redistribution",
                    "Compartilhar sons em cache",
                    "Fornece sons em cache a membros autorizados do mesmo servidor. Desativar mantém os seus próprios envios disponíveis.",
                    &mut next.files.share_cached_sounds,
                ),
            ] {
                let (x, width) = if column == 0 {
                    (body.left(), split)
                } else {
                    (body.left() + split + 14., w - split - 14.)
                };
                let y = footer_y + if row == 0 { -14. } else { 16. };
                let area = rect(x, y - 15., width - 47., 30.);
                if tip(action(ui, area, (id, "label")), hint).clicked() {
                    *value = !*value;
                }
                strong(
                    ui,
                    area.left_center(),
                    &fit(ui, title, area.width(), BOLD, 13.),
                    13.,
                    FG,
                );
                switch(
                    ui,
                    rect(area.right(), area.top(), 47., area.height()),
                    id,
                    value,
                );
            }
        }
        let dragging = matches!(form.page, Page::Mic | Page::Output | Page::Sounds)
            && ui.input(|i| i.pointer.primary_down());
        self.apply_preferences(next, dragging);
        if let Some(base) = &self.media_defaults
            && form.can_restore(&self.overrides)
            && button(
                ui,
                rect(body.right() - 337., footer_y - 19., 209., 38.),
                "restore-category",
                ic::ARROW_COUNTER_CLOCKWISE,
                "Usar padrão do Manga",
                Btn::Soft,
            )
        {
            let mut restored = self.prefs.clone();
            form.restore(&mut self.overrides, &mut restored, base);
            // A pinned choice may now equal the default. Clear it on disk too.
            self.save_pending = true;
            self.apply_preferences(restored, false);
        }
        if !matches!(form.page, Page::Updates | Page::Storage) {
            if self.save_failed {
                if button(
                    ui,
                    rect(x, footer_y - 18., 207., 36.),
                    "prefs-retry",
                    ic::WARNING_CIRCLE,
                    "Tentar salvar de novo",
                    Btn::Sub,
                ) {
                    self.save_prefs();
                }
            } else {
                let pending = self.save_pending || (form.page == Page::Profile && form.renaming);
                glyph(
                    ui,
                    pos2(x + 10., footer_y),
                    if pending {
                        ic::PENCIL_SIMPLE
                    } else {
                        ic::CHECK_CIRCLE
                    },
                    18.,
                    if pending { MUTED } else { GREEN },
                );
                label(
                    ui,
                    pos2(x + 28., footer_y),
                    if pending {
                        "Editando…"
                    } else {
                        "Salvamento automático"
                    },
                    12.5,
                    SUB,
                );
            }
        }
        false
    }
    pub(super) fn volumes(&mut self, ui: &Ui, r: Rect) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let mut next = self.prefs.clone();
        slider(
            ui,
            rect(x, y + 59., w, 52.),
            "Som do jogo",
            &mut next.game_volume,
        );
        slider(
            ui,
            rect(x, y + 130., w, 52.),
            "Voz dos participantes",
            &mut next.voice_volume,
        );
        let mut isolation = next.voice.processing().isolation;
        row_switch(
            ui,
            rect(x, y + 194., w, 36.),
            "Isolamento de ruídos",
            &mut isolation,
        );
        next.voice.set_isolation(isolation);
        self.apply_preferences(next, ui.input(|i| i.pointer.primary_down()));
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
            return true;
        }
        false
    }
    pub(super) fn video_stats(&mut self, ui: &Ui, r: Rect) -> bool {
        let Some(live) = self.live() else {
            return true;
        };
        let (x, t, w) = (r.left(), r.top(), r.width());
        let stats = &self.stats;
        let mine = live.user == self.me;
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
                "Crie um servidor ou entre com um convite. Para voltar depois, clique nas iniciais do servidor na barra lateral.",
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
            ("Ctrl + K", "PV neste servidor"),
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
    slider_range(ui, r, v, title, value, 1.)
}

pub(super) fn master_slider(ui: &Ui, r: Rect, output: bool, value: &mut f32) {
    let title = if output {
        "Volume de saída"
    } else {
        "Volume de entrada"
    };
    let track = rect(r.left() + 5., r.top() + 30., r.width() - 10., 4.);
    slider_range(ui, r, track, title, value, 2.);
}

pub(in crate::ui) fn inline_slider(ui: &Ui, r: Rect, title: &str, value: &mut u8) -> bool {
    let x = r.left() + width(ui, title, BOLD, 13.5) + 15.;
    let track = rect(x, r.top() + 9., r.right() - x - 55., 4.);
    let mut gain = f32::from(*value) / 100.;
    let changed = slider_range(ui, r, track, title, &mut gain, 2.);
    *value = (gain * 100.).round() as u8;
    changed
}

fn slider_range(ui: &Ui, r: Rect, v: Rect, title: &str, value: &mut f32, max: f32) -> bool {
    let a = ui
        .interact(
            v.expand2(vec2(7., 10.)),
            ui.scope_id().with(("slider", title)),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    let before = *value;
    if a.clicked() || a.drag_started() {
        a.request_focus();
    }
    if a.double_clicked() && max == 2. {
        *value = 1.;
    } else if (a.is_pointer_button_down_on() || a.clicked())
        && let Some(p) = a.interact_pointer_pos()
    {
        *value = (((p.x - v.left()) / v.width()).clamp(0., 1.) * max * 100.).round() / 100.;
    }
    if ui.memory(|m| m.has_focus(a.id)) {
        // Keep horizontal arrows on this slider for consecutive key presses.
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                a.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            );
        });
        ui.input_mut(|input| {
            if input.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                *value -= 0.01;
            } else if input.consume_key(Modifiers::NONE, Key::ArrowRight) {
                *value += 0.01;
            } else if input.consume_key(Modifiers::NONE, Key::Home) {
                *value = 0.;
            } else if input.consume_key(Modifiers::NONE, Key::End) {
                *value = max;
            } else {
                return;
            }
            *value = (value.clamp(0., max) * 100.).round() / 100.;
        });
    }
    let pos = v.left() + *value / max * v.width();
    strong(
        ui,
        pos2(r.left(), r.top() + 11.),
        title,
        13.5,
        if max == 2. { FG } else { SUB },
    );
    text(
        ui,
        pos2(r.right(), r.top() + 11.),
        Align2::RIGHT_CENTER,
        &format!("{:.0}%", *value * 100.),
        BOLD,
        13.,
        LILAC,
    );
    bg(ui, v, 3, if max == 2. { rgb(0x505164) } else { BASE });
    bg(
        ui,
        rect(v.left(), v.top(), pos - v.left(), v.height()),
        3,
        VIOLET,
    );
    let center = pos2(pos, v.center().y);
    let radius = if a.hovered() || a.dragged() { 7. } else { 6. };
    ui.painter().circle_filled(
        center,
        radius + 2.,
        if a.has_focus() { LILAC } else { BASE },
    );
    ui.painter().circle_filled(center, radius, FG);
    if max == 2. {
        tip(a, "0% a 200% · Clique duas vezes para voltar a 100%");
    }
    before != *value
}
