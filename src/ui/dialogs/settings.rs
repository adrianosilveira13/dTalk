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
    privacy: privacy::Panel,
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
    pub(in crate::ui) fn privacy_dialog(&mut self) {
        self.open_preferences(Page::Privacy);
        if let Some(mesh) = &self.mesh
            && let Some(Dialog::Preferences(form)) = &mut self.dialog
        {
            form.privacy.attention(&mesh.view());
        }
    }
    pub(in crate::ui) fn storage_dialog(&mut self) {
        self.open_preferences(Page::Storage);
    }
    pub(in crate::ui) fn chat_settings(&mut self) {
        self.open_preferences(Page::Chat);
    }
    pub(in crate::ui) fn keys_dialog(&mut self) {
        self.open_preferences(Page::Keys);
    }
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
    pub(in crate::ui) fn output_dialog(&mut self) {
        self.open_preferences(Page::Output);
    }
    pub(in crate::ui) fn updates_dialog(&mut self) {
        self.open_preferences(Page::Updates);
    }
    pub(in crate::ui) fn viewing_updates(&self) -> bool {
        matches!(&self.dialog,Some(Dialog::Preferences(form)) if form.page==Page::Updates)
    }
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn privacy_screen(&self) -> Option<&'static str> {
        if let Some(Dialog::Preferences(form)) = &self.dialog
            && form.visible == Some(Page::Privacy)
        {
            return Some(form.privacy.test_screen());
        }
        None
    }
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn settings_page(&self) -> Option<&'static str> {
        let Some(Dialog::Preferences(form)) = &self.dialog else {
            return None;
        };
        let query = search_key(&form.query);
        Some(if form.page.matches(&query) {
            match form.page {
                Page::Privacy => "privacy",
                Page::Appearance => "appearance",
                Page::Language => "language",
                Page::Chat => "chat",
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
            privacy: privacy::Panel::default(),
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
            || self.prefs.files != next.files
            || self.prefs.appearance != next.appearance;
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
                self.notify(tr("Nome inválido. Mantivemos o anterior."));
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
            if visible != Some(Page::Privacy) {
                form.privacy = privacy::Panel::default();
            }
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
            tr("Fechar   Esc"),
            tones().sub,
        );
        let footer_y = r.bottom() - 44.;
        line(
            ui,
            pos2(x, footer_y - 35.),
            pos2(body.right(), footer_y - 35.),
            tones().line,
        );
        let close = button(
            ui,
            rect(body.right() - 120., footer_y - 20., 120., CONTROL_HEIGHT),
            "prefs-done",
            "",
            tr("Fechar"),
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
            glyph(
                ui,
                c - vec2(0., 52.),
                ic::MAGNIFYING_GLASS,
                39.,
                accent_ink(),
            );
            middle(
                ui,
                c,
                tr("Nenhum ajuste encontrado"),
                HEAVY,
                21.,
                tones().fg,
            );
            middle(
                ui,
                c + vec2(0., 32.),
                tr("Tente outro termo, como microfone, volume ou vídeo."),
                NORMAL,
                14.,
                tones().sub,
            );
            if button(
                ui,
                rect(c.x - 80., c.y + 65., 160., 37.),
                "clear-filter",
                "",
                tr("Limpar busca"),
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
            glyph(
                ui,
                pos2(x + 11., y + 40.),
                form.page.icon(),
                24.,
                accent_ink(),
            );
            text(
                ui,
                pos2(x + 33., y + 40.),
                Align2::LEFT_CENTER,
                form.page.title(),
                HEAVY,
                21.,
                tones().fg,
            );
            let hint = form.page.hint(self.mesh.is_some(), self.on_air());
            if width(ui, hint, NORMAL, 13.) > body.width() {
                paragraph(
                    ui,
                    rect(x, y + 55., body.width(), 36.),
                    hint,
                    13.,
                    tones().sub,
                );
            } else {
                label(ui, pos2(x, y + 70.), hint, 13., tones().sub);
            }
            match form.page {
                Page::Profile => {
                    if form.profile(ui, body, &mut next, self) {
                        form.commit_name(&mut next);
                    }
                }
                Page::Mic | Page::Output => {
                    let status = if self.other_call {
                        Some(tr(
                            "Para testar sua voz, use Áudio da chamada no servidor ativo.",
                        ))
                    } else if self.mic() {
                        Some(tr("Silencie o microfone da chamada para testar sua voz."))
                    } else if self.deaf() {
                        Some(tr("Ative o som da chamada para testar sua voz."))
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
                            self.notify(tr("Ative o som da chamada para ouvir o aviso."));
                        } else if self.session.is_some() {
                            self.act(Action::LocalSound(cue));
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
                Page::Privacy => form.privacy.show(self, ui, body, &mut next),
                Page::Appearance => appearance::colors(ui, body, &mut next.appearance),
                Page::Language => appearance::languages(ui, body, &mut next.appearance),
                Page::Chat => next.appearance.reading.show(ui, body),
                Page::Keys => pages::shortcuts(ui, body, &mut next),
                Page::Updates => updates(ui, body),
                Page::Storage => self.folder.show(ui, body, &self.dir, self.qa),
                Page::Network => {
                    if button(
                        ui,
                        rect(body.right() - 211., y + 22., 165., 36.),
                        "network-check",
                        ic::GAUGE,
                        tr("Testar conexão"),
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
            let split = (w - 14.) / 2.;
            for (column, row, id, title, hint, value) in [
                (
                    0,
                    0,
                    "photo-downloads",
                    tr("Baixar fotos de perfil"),
                    tr("Baixa automaticamente as fotos de perfil nos seus servidores neste PC."),
                    &mut next.files.download_photos,
                ),
                (
                    1,
                    0,
                    "photo-redistribution",
                    tr("Compartilhar fotos em cache"),
                    tr(
                        "Fornece cópias a membros autorizados do mesmo servidor, mesmo com o autor offline.",
                    ),
                    &mut next.files.share_cached_photos,
                ),
                (
                    0,
                    1,
                    "sound-downloads",
                    tr("Baixar sons ao conectar"),
                    tr(
                        "Baixa os sons automaticamente neste PC, inclusive novos envios. Se desativar, clique no cartão para baixar e clique de novo para tocar.",
                    ),
                    &mut next.files.download_sounds,
                ),
                (
                    1,
                    1,
                    "sound-redistribution",
                    tr("Compartilhar sons em cache"),
                    tr(
                        "Fornece sons em cache a membros autorizados do mesmo servidor. Desativar mantém os seus próprios envios disponíveis.",
                    ),
                    &mut next.files.share_cached_sounds,
                ),
            ] {
                let (x, column_width) = if column == 0 {
                    (body.left(), split)
                } else {
                    (body.left() + split + 14., w - split - 14.)
                };
                let y = footer_y + if row == 0 { -14. } else { 16. };
                let area = rect(x, y - 15., column_width - 47., 30.);
                let label = switch_label(ui, area, (id, "label"));
                if label.clicked() {
                    *value = !*value;
                }
                label.on_hover_text(RichText::new(hint).font(font(BOLD, 12.)).color(tones().fg));
                if width(ui, title, BOLD, 13.) <= area.width() {
                    strong(ui, area.left_center(), title, 13., tones().fg);
                } else {
                    let mut job = egui::text::LayoutJob::simple(
                        title.into(),
                        font(BOLD, 12.),
                        tones().fg,
                        area.width(),
                    );
                    job.sections[0].format.line_height = Some(13.);
                    job.wrap.max_rows = 2;
                    let title = ui.painter().layout_job(job);
                    let offset = vec2(0., title.size().y / 2.);
                    ui.painter()
                        .galley(area.left_center() - offset, title, tones().fg);
                }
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
                tr("Usar padrão do Manga"),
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
                    tr("Tentar salvar de novo"),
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
                    if pending { tones().muted } else { GREEN },
                );
                label(
                    ui,
                    pos2(x + 28., footer_y),
                    if pending {
                        tr("Editando…")
                    } else {
                        tr("Salvamento automático")
                    },
                    12.5,
                    tones().sub,
                );
            }
        }
        false
    }
    pub(super) fn volumes(&mut self, ui: &Ui, r: Rect) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let mut next = self.prefs.clone();
        for (i, (icon, title, value, limit)) in [
            (ic::MICROPHONE, tr("Entrada"), &mut next.input_volume, 2.),
            (ic::USERS, tr("Participantes"), &mut next.voice_volume, 1.),
            (
                ic::GAME_CONTROLLER,
                tr("Som do jogo"),
                &mut next.game_volume,
                1.,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let cy = y + 61. + i as f32 * 39.;
            glyph(ui, pos2(x + 9., cy), icon, 18., accent_ink());
            let track = rect(x + 136., cy - 2.5, w - 194., 5.);
            #[cfg(debug_assertions)]
            gain_targets(["input-gain", "voice-volume", "game-volume"][i], track);
            slider_range(
                ui,
                rect(x + 27., cy - 11., w - 27., 22.),
                track,
                title,
                value,
                limit,
            );
        }
        line(ui, pos2(x, y + 169.), pos2(r.right(), y + 169.), rim());
        glyph(ui, pos2(x + 9., y + 202.), ic::WAVEFORM, 18., accent_ink());
        let title = tr("Isolamento de ruídos");
        strong(ui, pos2(x + 29., y + 192.), title, 14., tones().fg);
        label(
            ui,
            pos2(x + 29., y + 212.),
            tr("Só no seu microfone"),
            12.5,
            tones().sub,
        );
        let mut isolation = next.voice.processing().isolation;
        named_switch(
            ui,
            rect(r.right() - 44., y + 187., 44., 29.),
            "call-isolation",
            title,
            &mut isolation,
        );
        next.voice.set_isolation(isolation);
        self.apply_preferences(next, ui.input(|i| i.pointer.primary_down()));
        if button(
            ui,
            rect(x, y + 235., w, 37.),
            "call-audio-settings",
            ic::GEAR_SIX,
            tr("Abrir configurações de áudio"),
            Btn::Soft,
        ) {
            self.microphone_dialog();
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
                tr("Resolução"),
                format!("{} × {}", live.quality.width(), live.quality.height),
            ),
            (
                tr("Perfil"),
                match stats.adaptive_kbps.filter(|_| mine) {
                    Some(kbps) => {
                        interpolate("{} FPS · Auto {kbps} kbps", &[&live.quality.fps, &kbps])
                    }
                    None => format!("{} FPS", live.quality.fps),
                },
            ),
            (
                if mine {
                    tr("Envio")
                } else {
                    tr("Reprodução")
                },
                moxim::i18n::decimal(format!("{fps:.1} FPS")),
            ),
            (
                tr("Taxa de vídeo"),
                moxim::i18n::decimal(format!("{:.2} Mbps", stats.mbps)),
            ),
            (
                tr("Codec"),
                stats
                    .codec
                    .map(|c| format!("H.264 • {}", c.label()))
                    .unwrap_or_else(|| "H.264".into()),
            ),
            (
                tr("Quadros"),
                if mine {
                    stats.frames
                } else {
                    stats.decoded_total
                }
                .to_string(),
            ),
            (
                if mine {
                    tr("Vídeo codificado")
                } else {
                    tr("Vídeo recebido")
                },
                moxim::i18n::decimal(format!("{:.1} MB", stats.received as f64 / 1_000_000.)),
            ),
            (status.rtt_label, status.rtt),
            (tr("Conexão"), status.route),
        ];
        let upload = peer.as_ref().map(|view| {
            (
                tr("Upload P2P de vídeo"),
                paths::upload_label(view.video_upload_kbps),
            )
        });
        let spacing = if upload.is_some() { 30. } else { 33. };
        for (i, (label, value)) in items.iter().chain(upload.iter()).enumerate() {
            let y = t + 66. + i as f32 * spacing;
            strong(ui, pos2(x, y), label, 13., tones().sub);
            text(
                ui,
                pos2(r.right(), y),
                Align2::RIGHT_CENTER,
                value,
                BOLD,
                13.5,
                if i == 2 { GREEN } else { tones().fg },
            );
            line(ui, pos2(x, y + 16.), pos2(x + w, y + 16.), tones().line);
        }
        label(ui, pos2(x, t + 371.), &status.note, 12., tones().muted);
        false
    }
}
// The synthetic input driver resolves tracks against the preceding frame,
// so the same scenario covers normal, compact and scaled windows.
#[cfg(debug_assertions)]
fn gain_targets(id: &str, track: Rect) {
    for pct in [0, 25, 40, 50, 100] {
        qa::target(
            format!("{id}-{pct}"),
            track
                .left_center()
                .lerp(track.right_center(), pct as f32 / 100.),
        );
    }
}

// A click on the caption toggles the same control. Only the switch is
// focusable so the row has one tab stop and one accessible action.
fn switch_label(ui: &Ui, r: Rect, id: impl std::hash::Hash + std::fmt::Debug) -> Response {
    #[cfg(debug_assertions)]
    if ui.is_rect_visible(r) {
        qa::target(&id, r.center());
    }
    ui.interact(r, ui.scope_id().with(id), Sense::CLICK)
        .on_hover_cursor(CursorIcon::PointingHand)
}

// Synthetic input targets stay stable across locales. The switch itself
// carries the localized title for screen readers.
fn named_switch(ui: &Ui, r: Rect, _id: &str, title: &str, value: &mut bool) {
    #[cfg(debug_assertions)]
    if ui.is_rect_visible(r) {
        qa::target(_id, r.center());
    }
    switch(ui, r, title, value);
}

pub(super) fn toggle(ui: &Ui, r: Rect, id: &str, title: &str, value: &mut bool) {
    strong(ui, r.left_center(), title, 13.5, tones().fg);
    named_switch(
        ui,
        Rect::from_center_size(r.right_center() - vec2(20., 0.), vec2(44., 29.)),
        id,
        title,
        value,
    );
}

pub(super) fn slider(ui: &Ui, r: Rect, title: &str, value: &mut f32) -> bool {
    let v = rect(r.left() + 7., r.top() + 38., r.width() - 14., 5.);
    #[cfg(debug_assertions)]
    if title == tr("Volume dos avisos") {
        gain_targets("alert-volume", v);
    } else if title == tr("Som do jogo") {
        gain_targets("game-volume", v);
    } else if title == tr("Voz dos participantes") {
        gain_targets("voice-volume", v);
    }
    slider_range(ui, r, v, title, value, 1.)
}

pub(super) fn master_slider(ui: &Ui, r: Rect, output: bool, value: &mut f32) {
    let title = if output {
        tr("Volume de saída")
    } else {
        tr("Volume de entrada")
    };
    let track = rect(r.left() + 5., r.top() + 30., r.width() - 10., 4.);
    #[cfg(debug_assertions)]
    gain_targets(if output { "output-gain" } else { "input-gain" }, track);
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

// Expose the same percent scale as the keyboard and the visible label.
fn accessible_gain(a: &Response, title: &str, value: &mut f32, max: f32) {
    use egui::accesskit::{Action, ActionData};

    let limit = f64::from(max * 100.);
    let original = f64::from((*value * 100.).round());
    let mut pct = original;
    if a.enabled() {
        a.ctx.input(|i| {
            for request in i.accesskit_action_requests(a.id, Action::SetValue) {
                if let Some(ActionData::NumericValue(n)) = request.data
                    && n.is_finite()
                {
                    pct = n.round();
                }
            }
            pct += i.accesskit_action_requests(a.id, Action::Increment).count() as f64;
            pct -= i.accesskit_action_requests(a.id, Action::Decrement).count() as f64;
        });
        pct = pct.clamp(0., limit);
        if pct != original {
            *value = pct as f32 / 100.;
        }
    }
    a.widget_info(|| WidgetInfo::slider(a.enabled(), pct, title));
    a.ctx.accesskit_node_builder(a.id, |node| {
        node.set_min_numeric_value(0.);
        node.set_max_numeric_value(limit);
        node.set_numeric_value_step(1.);
        node.set_value(format!("{pct:.0}%"));
        if a.enabled() {
            node.add_action(Action::SetValue);
            if pct > 0. {
                node.add_action(Action::Decrement);
            }
            if pct < limit {
                node.add_action(Action::Increment);
            }
        }
    });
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
    accessible_gain(&a, title, value, max);
    let pos = v.left() + *value / max * v.width();
    strong(
        ui,
        pos2(r.left(), r.top() + 11.),
        title,
        13.5,
        if max == 2. { tones().fg } else { tones().sub },
    );
    text(
        ui,
        pos2(r.right(), r.top() + 11.),
        Align2::RIGHT_CENTER,
        &format!("{:.0}%", *value * 100.),
        BOLD,
        13.,
        accent_ink(),
    );
    bg(
        ui,
        v,
        3,
        if max == 2. {
            tones().line
        } else {
            tones().base
        },
    );
    bg(
        ui,
        rect(v.left(), v.top(), pos - v.left(), v.height()),
        3,
        accent(),
    );
    let center = pos2(pos, v.center().y);
    let radius = if a.hovered() || a.dragged() { 7. } else { 6. };
    ui.painter().circle_filled(
        center,
        radius + 2.,
        if a.has_focus() {
            accent_ink()
        } else {
            tones().base
        },
    );
    ui.painter().circle_filled(center, radius, tones().fg);
    if max == 2. {
        tip(a, tr("0% a 200% · Clique duas vezes para voltar a 100%"));
    }
    before != *value
}

#[cfg(test)]
mod gain_tests {
    use super::*;
    use egui::accesskit::{Action, ActionData, ActionRequest, TreeId};

    #[test]
    fn reader_uses_percent_and_does_not_mutate_idle_or_disabled_gain() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        let id = Id::unique("test-gain");
        let mut value = 0.783;
        let mut run = |request: Option<(Action, Option<f64>)>, enabled: bool| {
            let mut input = RawInput::default();
            if let Some((action, number)) = request {
                input
                    .events
                    .push(egui::Event::AccessKitActionRequest(ActionRequest {
                        target_tree: TreeId::ROOT,
                        target_node: id.accesskit_id(),
                        action,
                        data: number.map(ActionData::NumericValue),
                    }));
            }
            let mut frame = ctx.run_ui(input, |ui| {
                if !enabled {
                    ui.disable();
                }
                let a = ui.interact(rect(4., 4., 120., 24.), id, Sense::click_and_drag());
                accessible_gain(&a, "Gain", &mut value, 2.);
            });
            frame.textures_delta.clear();
            let update = frame.platform_output.accesskit_update.unwrap();
            let (_, node) = update
                .nodes
                .iter()
                .find(|(key, _)| *key == id.accesskit_id())
                .unwrap();
            assert_eq!(node.role(), Role::Slider);
            assert_eq!(node.min_numeric_value(), Some(0.));
            assert_eq!(node.max_numeric_value(), Some(200.));
            assert_eq!(node.numeric_value_step(), Some(1.));
            assert_eq!(
                node.numeric_value(),
                Some(f64::from((value * 100.).round()))
            );
            value
        };
        assert_eq!(run(None, true), 0.783);
        assert_eq!(run(Some((Action::SetValue, Some(137.))), true), 1.37);
        assert_eq!(run(Some((Action::Increment, None)), true), 1.38);
        assert_eq!(run(Some((Action::Decrement, None)), true), 1.37);
        assert_eq!(run(Some((Action::SetValue, Some(0.))), false), 1.37);
        assert_eq!(run(Some((Action::SetValue, Some(240.))), true), 2.);
        assert_eq!(run(Some((Action::SetValue, Some(-10.))), true), 0.);
    }
}
