//! The attachment owns its playback clock. Closing the dialog, switching
//! servers, erasing the message or replacing the file drops audio and video.
use super::*;
use moxim::media::video::preview::{self, FPS};
use peer_rooms::soundboard::RATE;

pub(in crate::ui) struct Watch {
    id: u64,
    info: Info,
    load: Option<preview::Load>,
    movie: Option<preview::Movie>,
    audio: Option<audio::Audition>,
    audio_time: f32,
    texture: Option<TextureHandle>,
    displayed: usize,
    pending: bool,
    muted: bool,
    start: Option<Instant>,
    offset: f32,
    pub(in crate::ui) expanded: bool,
}

impl App {
    pub(in crate::ui::chat) fn watch_attachment(&mut self, id: u64) {
        if self.recording_note() {
            self.notify(tr("Conclua a gravação primeiro."));
            return;
        }
        let t = self.thread();
        let Some(stored) = self.chat_ui.files.find(t, id) else {
            return;
        };
        let info = stored.file.info().clone();
        if !preview::supported(&info.name) || !available(self, id, &info) {
            return;
        }
        let load = preview::Load::start(stored.file.clone());
        self.chat_ui.files.player = None;
        self.chat_panel(Panel::Watch(Box::new(Watch {
            id,
            info,
            load: Some(load),
            movie: None,
            audio: None,
            audio_time: 0.,
            texture: None,
            displayed: 0,
            pending: false,
            muted: true,
            start: None,
            offset: 0.,
            expanded: false,
        })));
    }
}

fn available(app: &App, id: u64, info: &Info) -> bool {
    let t = app.thread();
    (!info.spoiler
        || app
            .chat_ui
            .marks
            .get(&t)
            .is_some_and(|m| m.file_revealed(id)))
        && app
            .chat_ui
            .files
            .find(t, id)
            .is_some_and(|s| s.file.info() == info)
        && app
            .thread_messages()
            .iter()
            .any(|m| m.id == id && Info::parse(model::body(m)).is_some_and(|(_, f)| &f == info))
}

fn clock(s: f32) -> String {
    let s = s as usize;
    format!("{}:{:02}", s / 60, s % 60)
}

impl Watch {
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn observation(&self) -> (usize, usize, bool, bool, bool) {
        (
            self.movie.as_ref().map_or(0, |m| m.frames),
            self.displayed,
            self.start.is_some(),
            self.muted,
            self.audio.is_some(),
        )
    }
    fn position(&self) -> f32 {
        self.offset + self.start.map_or(0., |t| t.elapsed().as_secs_f32())
    }
    fn set(&mut self, app: &App, position: f32, playing: bool) {
        self.offset = position;
        self.start = playing.then(Instant::now);
        if let Some(audio) = &self.audio {
            if self.muted || !playing || position >= self.audio_time {
                audio.pause();
            } else {
                audio.seek(position / self.audio_time);
                if !audio.playing() {
                    app.act(Action::Audition(audio.play()));
                }
            }
        }
    }

    fn poll(&mut self, app: &App, ctx: &Context) {
        if let Some(load) = &self.load {
            if let Some(result) = load.poll() {
                self.load = None;
                if let Ok(mut movie) = result {
                    self.audio_time = movie.samples.len() as f32 / RATE as f32;
                    self.audio = audio::Audition::from_pcm(std::mem::take(&mut movie.samples)).ok();
                    self.movie = Some(movie);
                    self.set(app, 0., app.window_focused);
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(40));
            }
        }
        let Some(movie) = &self.movie else {
            return;
        };
        let duration = movie.frames as f32 / FPS as f32;
        if self.start.is_some() && (self.position() >= duration || !app.window_focused) {
            self.set(app, self.position().min(duration), false);
        }
        let Some(movie) = &self.movie else {
            return;
        };
        if let Some((i, frame)) = movie.image() {
            let image = ColorImage::from_rgb(
                [frame.width() as usize, frame.height() as usize],
                frame.as_raw(),
            );
            if let Some(texture) = &mut self.texture {
                texture.set(image, TextureOptions::LINEAR);
            } else {
                self.texture = Some(ctx.load_texture("local-video", image, TextureOptions::LINEAR));
            }
            self.displayed = i;
            self.pending = false;
        }
        let desired = ((self.position() * FPS as f32) as usize).min(movie.frames - 1);
        if !self.pending && self.displayed != desired {
            movie.request(desired);
            self.pending = true;
        }
        if self.pending {
            ctx.request_repaint_after(Duration::from_millis(8));
        } else if self.start.is_some() {
            ctx.request_repaint_after(Duration::from_millis(20));
        }
    }

    pub(in crate::ui::chat) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        if !app.foreground || !available(app, self.id, &self.info) {
            return true;
        }
        self.poll(app, ui.ctx());
        let area = r.with_min_y(r.top() + 43.).with_max_y(r.bottom() - 87.);
        bg(ui, area, 9, Color32::BLACK);
        let y = r.bottom() - 18.;
        let caption = format!("{}  ·  {}", self.info.name, format_size(self.info.size));
        label(
            ui,
            pos2(r.left(), y),
            &fit(ui, &caption, r.width() - 147., NORMAL, 13.),
            13.,
            tones().sub,
        );
        if button(
            ui,
            rect(r.right() - 126., y - 18., 126., 36.),
            "movie-save",
            ic::DOWNLOAD_SIMPLE,
            tr("Salvar"),
            Btn::Sub,
        ) {
            app.open_file(ui.ctx(), self.id);
            return true;
        }
        let (Some(texture), Some(movie)) = (&self.texture, &self.movie) else {
            let info = if self.load.is_some() {
                tr("Carregando prévia…")
            } else {
                tr("Prévia de vídeo indisponível.")
            };
            middle(ui, area.center(), info, BOLD, 15., tones().fg);
            middle(
                ui,
                pos2(r.center().x, r.bottom() - 60.),
                tr("Prévia de até 1 minuto com FFmpeg"),
                NORMAL,
                13.,
                tones().sub,
            );
            return false;
        };
        let size = texture.resolution_vec2();
        let scale = (area.width() / size.x).min(area.height() / size.y);
        let frame = Rect::from_center_size(area.center(), size * scale);
        art(ui, texture, frame, 6, full_uv());
        let duration = movie.frames as f32 / FPS as f32;
        let pos = self.position().min(duration);
        let ended = pos >= duration;
        let playing = self.start.is_some();
        let play_label = if playing {
            tr("Pausar")
        } else {
            tr("Reproduzir")
        };
        let play_icon = if playing {
            ic::PAUSE
        } else if ended {
            ic::ARROW_COUNTER_CLOCKWISE
        } else {
            ic::PLAY
        };
        let screen = action(ui, area, "movie-screen");
        screen.widget_info(|| WidgetInfo::labeled(Role::Button, true, play_label));
        if !playing || screen.hovered() {
            ui.painter()
                .circle_filled(area.center(), 25., glass(Color32::BLACK, 180));
            solid(ui, area.center(), play_icon, 27., Color32::WHITE);
        }
        let left = r.left();
        let right = r.right();
        let y = r.bottom() - 63.;
        let key = |key| ui.ctx().input_mut(|i| i.consume_key(Modifiers::NONE, key));
        let toggle = icon_btn(
            ui,
            square(pos2(left + 15., y), 30.),
            "movie-play",
            play_icon,
            play_label,
            tones().fg,
        ) || screen.clicked()
            || key(Key::Space);
        let sound = self.audio.is_some();
        let volume = icon_btn(
            ui,
            square(pos2(left + 54., y), 30.),
            "movie-mute",
            if self.muted {
                ic::SPEAKER_SLASH
            } else {
                ic::SPEAKER_HIGH
            },
            if !sound {
                tr("Sem áudio")
            } else {
                tr("Ativar ou silenciar o som")
            },
            if !sound {
                tones().dim
            } else if self.muted {
                tones().sub
            } else {
                accent_ink()
            },
        );
        let track = rect(left + 81., y - 13., r.width() - 228., 26.);
        let seek = ui
            .interact(
                track,
                ui.scope_id().with("movie-seek"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        #[cfg(debug_assertions)]
        qa::target("movie-seek", track.center());
        seek.widget_info(|| WidgetInfo::labeled(Role::Slider, true, tr("Posição do vídeo")));
        let base = rect(track.left(), y - 2., track.width(), 4.);
        let head = track.left() + track.width() * pos / duration;
        bg(ui, base, 2, tones().line);
        bg(ui, base.with_max_x(head), 2, accent_ink());
        ui.painter().circle_filled(
            pos2(head, y),
            if seek.hovered() { 6. } else { 4. },
            accent_ink(),
        );
        let position = |x: f32| ((x - track.left()) / track.width()).clamp(0., 1.) * duration;
        if let Some(at) = seek.hover_pos() {
            tip(seek.clone(), &clock(position(at.x)));
        }
        let readout = format!("{} / {}", clock(pos), clock(duration.ceil()));
        middle(ui, pos2(right - 90., y), &readout, NORMAL, 12., tones().sub);
        if movie.frames == FPS * 60 {
            let chip = rect(area.left() + 9., area.top() + 9., 188., 25.);
            bg(ui, chip, 6, glass(Color32::BLACK, 180));
            middle(
                ui,
                chip.center(),
                tr("Prévia de até 1 minuto"),
                BOLD,
                12.,
                Color32::WHITE,
            );
        }
        if icon_btn(
            ui,
            square(pos2(right - 16., y), 30.),
            "movie-expand",
            if self.expanded {
                ic::CORNERS_IN
            } else {
                ic::CORNERS_OUT
            },
            if self.expanded {
                tr("Reduzir vídeo")
            } else {
                tr("Ampliar vídeo")
            },
            tones().sub,
        ) {
            self.expanded = !self.expanded;
            ui.ctx().request_repaint();
        }
        let mut new_pos = pos;
        let mut play = playing;
        if volume && sound {
            self.muted = !self.muted;
        }
        if toggle {
            if ended {
                new_pos = 0.;
            }
            play = !playing;
        }
        if let Some(at) = seek.interact_pointer_pos()
            && (seek.clicked() || seek.dragged())
        {
            new_pos = position(at.x);
        } else if key(Key::ArrowRight) {
            new_pos = (pos + 5.).min(duration);
        } else if key(Key::ArrowLeft) {
            new_pos = (pos - 5.).max(0.);
        } else if key(Key::Home) {
            new_pos = 0.;
        }
        if volume || toggle || new_pos != pos {
            self.set(app, new_pos, play && new_pos < duration);
            ui.ctx().request_repaint();
        }
        false
    }
}
