//! Listen only after an explicit click. A download or a completed decoder
//! must never start playing in a different conversation or draft.
use super::*;
use peer_rooms::soundboard::RATE;

pub(super) struct Player {
    pub(super) slot: DraftKey,
    pub(super) id: Option<u64>,
    token: u64,
    preview: Option<Box<audio::Audition>>,
    frames: usize,
}

pub(super) fn playable(info: &Info) -> bool {
    info.name.rsplit_once('.').is_some_and(|(_, ext)| {
        ["mp3", "wav", "ogg"]
            .iter()
            .any(|e| ext.eq_ignore_ascii_case(e))
    })
}

fn clock(frames: usize) -> String {
    let s = frames / RATE;
    format!("{}:{:02}", s / 60, s % 60)
}

impl Files {
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn preview_state(&self) -> (bool, bool, usize) {
        let Some(p) = &self.player else {
            return (false, false, 0);
        };
        let Some(a) = &p.preview else {
            return (false, false, 0);
        };
        (true, a.playing(), a.position() * 100 / p.frames)
    }
    pub(super) fn audio_controls(&self, ui: &Ui, area: Rect, id: Option<u64>) -> bool {
        let p = self.player.as_ref().filter(|p| p.id == id);
        let audio = p.and_then(|p| p.preview.as_deref());
        let playing = audio.is_some_and(audio::Audition::playing);
        let button = square(area.left_center() + vec2(22., 0.), 30.);
        let hit = action(
            ui,
            if audio.is_none() { area } else { button },
            ("listen", id),
        );
        #[cfg(debug_assertions)]
        qa::target(
            if id.is_some() {
                "listen-file"
            } else {
                "listen-draft"
            },
            button.center(),
        );
        bg(ui, area, 9, tones().field);
        ui.painter().circle_filled(
            button.center(),
            14.,
            if hit.hovered() {
                accent_hover()
            } else {
                accent_fill()
            },
        );
        let loading = p.is_some() && audio.is_none();
        centered_ink(
            ui,
            button.center()
                + if playing || loading {
                    Vec2::ZERO
                } else {
                    vec2(1., 0.)
                },
            if playing {
                ic::PAUSE
            } else if loading {
                ic::X
            } else {
                ic::PLAY
            },
            SOLID,
            16.,
            tones().fg,
        );
        let hint = if playing {
            tr("Pausar prévia")
        } else if loading {
            tr("Cancelar")
        } else {
            tr("Ouvir prévia privada")
        };
        hit.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), hint));
        let inner = area.shrink2(vec2(8., 6.)).with_min_x(area.left() + 44.);
        if let (Some(audio), Some(p)) = (audio, p) {
            let wave = inner.with_max_x(inner.right() - 85.);
            if wave.width() > 12. {
                waveform::paint(
                    ui,
                    wave,
                    Some(audio),
                    p.frames,
                    ("chat-seek", id),
                    "chat-seek",
                );
            }
            middle(
                ui,
                inner.right_center() - vec2(39., 0.),
                &format!("{} / {}", clock(audio.position()), clock(p.frames)),
                NORMAL,
                11.,
                tones().sub,
            );
            if playing {
                ui.ctx().request_repaint_after(Duration::from_millis(45));
            }
        } else {
            let hint = if loading {
                tr("Carregando…")
            } else {
                tr("Ouvir prévia privada")
            };
            label(
                ui,
                inner.left_center(),
                &fit(ui, hint, inner.width(), NORMAL, 12.),
                12.,
                tones().sub,
            );
        }
        tip(hit, hint).clicked()
    }
}

impl App {
    fn audio_file(&self, id: Option<u64>) -> Option<&File> {
        let files = &self.chat_ui.files;
        let slot = self.draft_key();
        let file = if let Some(id) = id {
            let stored = files.find(slot.thread, id)?;
            let m = self.thread_messages().iter().find(|m| m.id == id)?;
            let (_, info) = Info::parse(model::body(m))?;
            if stored.file.info() != &info
                || (info.spoiler
                    && !self
                        .chat_ui
                        .marks
                        .get(&slot.thread)
                        .is_some_and(|m| m.file_revealed(id)))
            {
                return None;
            }
            &stored.file
        } else {
            if self.editing.is_some() || files.sending(slot.thread) {
                return None;
            }
            let batch = files.prepared.get(&slot)?;
            let f = &batch.files.get(batch.selected)?.file;
            if f.info().spoiler {
                return None;
            }
            f
        };
        playable(file.info()).then_some(file)
    }

    pub(in crate::ui::chat) fn listen(&mut self, ctx: &Context, id: Option<u64>) {
        if self.recording_note() {
            return;
        }
        if self.deaf() {
            self.notify(tr("Ative o som da chamada para ouvir a prévia."));
            return;
        }
        let slot = self.draft_key();
        let Some(file) = self.audio_file(id).cloned() else {
            return;
        };
        let token = file.info().token();
        if let Some(p) = self
            .chat_ui
            .files
            .player
            .as_ref()
            .filter(|p| p.slot == slot && p.id == id && p.token == token)
        {
            if let Some(audio) = &p.preview {
                if audio.playing() {
                    audio.pause();
                } else {
                    self.act(Action::Audition(audio.play()));
                }
            } else {
                self.chat_ui.files.player = None;
            }
            return;
        }
        if self.chat_ui.files.job.is_some() {
            self.notify(tr("Aguarde a transferência atual."));
            return;
        }
        self.chat_ui.files.player = Some(Player {
            slot,
            id,
            token,
            preview: None,
            frames: 0,
        });
        let mut job = file_job(ctx, slot.thread, id, move || {
            let pcm = peers::files::chat_audio(&file)?;
            Ok(Work::Audio(
                pcm.len(),
                Box::new(audio::Audition::from_pcm(pcm)?),
            ))
        });
        job.audio = true;
        self.chat_ui.files.job = Some(job);
    }

    pub(super) fn finish_audio(&mut self, decoded: Option<(usize, Box<audio::Audition>)>) {
        if !self
            .chat_ui
            .files
            .player
            .as_ref()
            .is_some_and(|p| p.preview.is_none())
        {
            return;
        }
        match decoded {
            Some((n, audio)) => {
                self.act(Action::Audition(audio.play()));
                let player = self.chat_ui.files.player.as_mut().unwrap();
                player.frames = n;
                player.preview = Some(audio);
            }
            None => {
                self.chat_ui.files.player = None;
                self.notify(tr(
                    "Prévia indisponível. Use MP3, WAV ou OGG de até 1 minuto.",
                ));
            }
        }
    }

    pub(super) fn poll_chat_audio(&mut self) {
        if let Some(p) = &self.chat_ui.files.player
            && (!self.foreground
                || p.slot != self.draft_key()
                || self.deaf()
                || !self.chat_visible()
                || self
                    .audio_file(p.id)
                    .is_none_or(|f| f.info().token() != p.token))
        {
            self.chat_ui.files.player = None;
        }
    }
}
