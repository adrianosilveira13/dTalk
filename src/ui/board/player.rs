use super::*;
use audio::Audition;
use std::thread::{self, JoinHandle};

#[derive(Default)]
pub(super) struct Player {
    requested: Option<Reply>,
    decoding: Option<JoinHandle<Result<Audition>>>,
    pub audio: Option<Audition>,
    pending_play: bool,
}

fn clock(frames: usize) -> String {
    let s = frames / board_api::RATE;
    format!("{}:{:02}", s / 60, s % 60)
}
pub(super) fn duration(frames: u32) -> String {
    let ms = frames as usize * 1000 / board_api::RATE;
    if ms < 1000 {
        interpolate("{} ms", &[&ms.max(1)])
    } else {
        clock(frames as usize)
    }
}
impl Player {
    pub fn paused(&self) -> bool {
        self.audio
            .as_ref()
            .is_some_and(|a| !a.playing() && a.position() > 0 && !a.finished())
    }
    pub fn time(&self, frames: u32) -> String {
        let at = self.position();
        let elapsed = if (frames as usize) < board_api::RATE {
            interpolate("{} ms", &[&(at * 1000 / board_api::RATE)])
        } else {
            clock(at)
        };
        format!("{elapsed} / {}", duration(frames))
    }
    pub fn loading(&self) -> bool {
        self.decoding.is_some() || self.requested.is_some()
    }
    pub fn playing(&self) -> bool {
        self.audio.as_ref().is_some_and(Audition::playing) || (self.loading() && self.pending_play)
    }
    pub fn position(&self) -> usize {
        self.audio.as_ref().map_or(0, Audition::position)
    }
    pub fn toggle(&mut self, app: &mut App, id: Option<SoundId>) {
        if app.deaf() {
            app.notify(tr("Ative o som da chamada para ouvir a prévia."));
            return;
        }
        if let Some(audio) = &self.audio {
            if audio.playing() {
                audio.pause();
            } else {
                app.act(Action::Audition(audio.play()));
            }
        } else if self.loading() {
            self.pending_play = !self.pending_play;
        } else if let Some(id) = id
            && let Some(mesh) = app.mesh.as_ref()
        {
            match mesh.soundboard(Request::Preview(id)) {
                Ok(reply) => {
                    self.requested = Some(reply);
                    self.pending_play = true;
                }
                Err(e) => app.notify(e.to_string()),
            }
        }
    }
    pub fn pause(&mut self) {
        self.pending_play = false;
        if let Some(audio) = &self.audio {
            audio.pause();
        }
    }

    pub fn poll(&mut self, app: &mut App, ctx: &Context, gain: f32) {
        if let Some(audio) = &self.audio {
            audio.set_gain(gain);
        }
        if let Some(reply) = self.requested.as_ref()
            && let Some(result) = received(reply)
        {
            self.requested = None;
            match result {
                Ok(Some(clip)) => match thread::Builder::new()
                    .name("manga-decode-sound".into())
                    .spawn(move || Audition::decode(&clip))
                {
                    Ok(job) => self.decoding = Some(job),
                    Err(_) => app.notify(tr("Não foi possível iniciar a prévia.")),
                },
                Ok(None) => app.notify(tr("Som indisponível.")),
                Err(e) => app.notify(e.to_string()),
            }
        }
        if self.decoding.as_ref().is_some_and(JoinHandle::is_finished) {
            match self.decoding.take().unwrap().join() {
                Ok(Ok(audio)) => {
                    audio.set_gain(gain);
                    if self.pending_play && !app.deaf() {
                        app.act(Action::Audition(audio.play()));
                    }
                    self.audio = Some(audio);
                }
                _ => app.notify(tr("O áudio está incompleto ou danificado.")),
            }
        }
        if self.loading() || self.playing() {
            ctx.request_repaint_after(Duration::from_millis(32));
        }
    }

    pub fn play_button(&mut self, app: &mut App, ui: &Ui, r: Rect, id: Option<SoundId>) {
        let a = action(ui, r, "toggle-sound");
        let playing = self.playing();
        let title = if playing {
            tr("Pausar prévia")
        } else if self.paused() {
            tr("Continuar prévia")
        } else {
            tr("Ouvir prévia privada")
        };
        a.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), title));
        if a.has_focus() {
            ui.painter().circle_stroke(
                r.center(),
                r.width() / 2. + 2.,
                Stroke::new(1.5, tones().fg),
            );
        }
        ui.painter().circle_filled(
            r.center(),
            r.width() / 2.,
            if a.hovered() {
                accent_hover()
            } else {
                accent_fill()
            },
        );
        solid(
            ui,
            r.center() + vec2(if playing { 0. } else { 1. }, 0.),
            if playing { ic::PAUSE } else { ic::PLAY },
            18.,
            tones().fg,
        );
        if tip(a, title).clicked() {
            self.toggle(app, id);
        }
    }
    pub fn waveform(&self, ui: &Ui, r: Rect, frames: u32) {
        if let Some(audio) = &self.audio {
            #[cfg(debug_assertions)]
            qa::target("board-seek", r.lerp_inside(vec2(0.7, 0.5)));
            let scrub = ui
                .interact(
                    r,
                    ui.scope_id().with("scrub-sound"),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            if (scrub.clicked() || scrub.is_pointer_button_down_on())
                && let Some(p) = scrub.interact_pointer_pos()
            {
                audio.seek((p.x - r.left()) / r.width());
            }
            if scrub.has_focus() {
                border(ui, r.expand(2.), 5, accent_ink());
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        scrub.id,
                        egui::EventFilter {
                            horizontal_arrows: true,
                            ..Default::default()
                        },
                    );
                });
                ui.input_mut(|input| {
                    let at = self.position() as f32 / frames as f32;
                    let step = (board_api::RATE as f32 / frames as f32).min(0.1);
                    if input.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                        audio.seek(at - step);
                    } else if input.consume_key(Modifiers::NONE, Key::ArrowRight) {
                        audio.seek(at + step);
                    } else if input.consume_key(Modifiers::NONE, Key::Home) {
                        audio.seek(0.);
                    } else if input.consume_key(Modifiers::NONE, Key::End) {
                        audio.seek(1.);
                    }
                });
            }
        }
        let n = (r.width() / 6.).max(1.) as usize;
        let step = r.width() / n as f32;
        let played = self.position() as f32 / frames as f32;
        for k in 0..n {
            let pct = (k as f32 + 0.5) / n as f32;
            let height = self
                .audio
                .as_ref()
                .map_or(0., |a| a.envelope[k * a.envelope.len() / n]);
            let h = (2. + height * 15.).min(r.height());
            let color = if pct < played {
                accent_ink()
            } else if self.audio.is_some() {
                tones().dim.lerp_to_gamma(tones().line, 0.28)
            } else {
                tones().dim
            };
            bg(
                ui,
                rect(
                    r.left() + pct * r.width() - 2.,
                    r.center().y - h / 2.,
                    (step - 2.).max(2.),
                    h,
                ),
                2,
                color,
            );
        }
    }
    pub fn status(&self) -> &'static str {
        if self.loading() {
            tr("Carregando…")
        } else if self.playing() {
            tr("Reproduzindo")
        } else if self.paused() {
            tr("Pausado")
        } else {
            tr("Prévia privada")
        }
    }
}
