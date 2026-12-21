//! A recording never selects a recipient on its own. On completion it
//! becomes an ordinary draft attachment in the original chat and topic.
use super::*;

pub(super) struct Recording {
    pub(super) slot: DraftKey,
    capture: audio::VoiceNote,
    finishing: bool,
    levels: [f32; 54],
    seconds: f32,
}
impl App {
    pub(in crate::ui) fn recording_note(&self) -> bool {
        self.chat_ui.files.recording.is_some()
    }

    pub(in crate::ui) fn start_note(&mut self, ctx: &Context) {
        let slot = self.draft_key();
        let files = &self.chat_ui.files;
        if self.recording_note()
            || files.busy()
            || self.editing.is_some()
            || self.chat_ui.sending.is_some()
        {
            self.notify(tr("Conclua o anexo ou a edição atual primeiro."));
            return;
        }
        if files.draft_count(slot) >= MAX_BATCH {
            self.notify(tr("Você pode anexar até 4 arquivos por envio."));
            return;
        }
        if (!files.attached(slot) && files.prepared.len() >= 4) || files.remaining() < 1024 * 1024 {
            self.notify(tr("Envie ou remova um anexo de outro rascunho."));
            return;
        }
        if self.mic() {
            self.notify(tr("Silencie o microfone da chamada antes de gravar."));
            return;
        }
        if self.prefs.input_volume <= 0. {
            self.notify(tr("Seu volume de entrada está em 0%."));
            return;
        }
        let device = self.prefs.microphone.clone();
        #[cfg(debug_assertions)]
        let device = if self.qa {
            "moxim-test-tone".into()
        } else {
            device
        };
        let reference = self
            .session
            .as_ref()
            .map(|s| s.reference.clone())
            .unwrap_or_default();
        self.chat_ui.files.player = None;
        self.chat_ui.suggesting = false;
        self.chat_ui.focus = false;
        ctx.memory_mut(|m| m.surrender_focus(self.compose_id()));
        self.chat_ui.files.recording = Some(Recording {
            slot,
            finishing: false,
            levels: [0.; 54],
            seconds: 0.,
            capture: audio::VoiceNote::start(
                device,
                self.prefs.input_volume,
                self.prefs.voice.processing(),
                reference,
            ),
        });
        ctx.request_repaint();
    }
    pub(in crate::ui) fn cancel_note(&mut self) {
        self.chat_ui.files.recording = None;
    }
    pub(super) fn poll_recording(&mut self, ctx: &Context) {
        let Some(note) = &self.chat_ui.files.recording else {
            return;
        };
        if !self.chat_visible()
            || !self.foreground
            || !self.window_focused
            || !self.connected
            || self.dialog.is_some()
            || self.mic()
            || self.editing.is_some()
            || self.search.is_some()
            || note.slot != self.draft_key()
        {
            self.cancel_note();
            self.notify(tr("Gravação descartada."));
            return;
        }
        if let Some(result) = note.capture.poll() {
            self.cancel_note();
            match result {
                Err(e) => self.notify(tr(e)),
                Ok(bytes) => {
                    let name = format!("{}.ogg", tr("Mensagem de voz"));
                    self.accept_file(ctx, 1, move || Ok(Some(vec![File::new(name, bytes)?])));
                }
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
    }

    pub(in crate::ui::chat) fn note_controls(&mut self, ui: &Ui, r: Rect) {
        let Some(note) = &mut self.chat_ui.files.recording else {
            return;
        };
        let (seconds, level) = note.capture.progress();
        if seconds - note.seconds >= 0.055 {
            note.levels.rotate_left(1);
            *note.levels.last_mut().unwrap() = level.sqrt();
            note.seconds = seconds;
        }
        let y = r.center().y;
        bg(ui, r, 12, tones().field);
        border(ui, r, 12, CORAL);
        let left = r.left();
        let right = r.right();
        ui.painter().circle_filled(pos2(left + 18., y), 5., CORAL);
        strong(
            ui,
            pos2(left + 31., y),
            &format!(
                "{}:{:02} / 1:00",
                seconds as usize / 60,
                seconds as usize % 60
            ),
            12.,
            tones().fg,
        );
        let wide = r.width() > 440.;
        let mut wave = rect(left + 106., y - 13., r.width() - 202., 26.);
        if wide {
            let title = if note.finishing {
                tr("Preparando anexo…")
            } else {
                tr("Gravando…")
            };
            let w = (r.width() * 0.27).min(155.);
            label(
                ui,
                pos2(wave.left(), y),
                &fit(ui, title, w - 6., NORMAL, 13.),
                13.,
                tones().sub,
            );
            wave = wave.with_min_x(wave.left() + w);
        }
        let count = ((wave.width() / 5.) as usize).min(note.levels.len());
        for (n, amp) in note.levels[note.levels.len() - count..].iter().enumerate() {
            let h = 3. + amp * 23.;
            bg(
                ui,
                rect(wave.right() - 5. * (count - n) as f32, y - h / 2., 3., h),
                2,
                CORAL,
            );
        }
        let discard = icon_btn(
            ui,
            square(pos2(right - 65., y), 32.),
            "discard-note",
            ic::TRASH,
            tr("Descartar gravação"),
            tones().sub,
        );
        if !note.finishing
            && icon_btn(
                ui,
                square(pos2(right - 25., y), 34.),
                "finish-note",
                ic::STOP_CIRCLE,
                tr("Parar e revisar"),
                CORAL,
            )
        {
            note.capture.finish();
            note.finishing = true;
        }
        if discard {
            self.cancel_note();
            self.chat_ui.focus = true;
        }
    }
}
