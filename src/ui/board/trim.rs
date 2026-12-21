//! Non-destructive Soundboard trim. All positions are native source frames,
//! including the exclusive end. Only a prepared selection can be submitted.
use super::*;
use crate::platform::peers::files::SoundSource;
use std::{
    ops::Range,
    thread::{self, JoinHandle},
};

pub(super) struct Prepared {
    pub clip: Clip,
    pub audio: audio::Audition,
}
impl Prepared {
    pub fn render(source: &SoundSource, range: Range<usize>) -> Result<Self> {
        let clip = source.clip(range)?;
        let audio = audio::Audition::decode(&clip)?;
        Ok(Self { clip, audio })
    }
}

struct Render {
    range: Range<usize>,
    worker: JoinHandle<Result<Prepared>>,
}

#[derive(Clone, Copy)]
enum Drag {
    Start,
    End,
    Move(usize),
}

pub(super) struct Trim {
    source: Arc<SoundSource>,
    range: Range<usize>,
    visible: Range<usize>,
    bars: [f32; 96],
    drag: Option<(Drag, f32)>,
    changed: Option<Instant>,
    render: Option<Render>,
}

fn timestamp(seconds: f64) -> String {
    let ms = (seconds * 1000.).round() as u64;
    moxim::i18n::decimal(format!(
        "{}:{:02}.{:03}",
        ms / 60000,
        ms / 1000 % 60,
        ms % 1000
    ))
}

fn parse_time(value: &str) -> Option<f64> {
    let text = value.trim().replace(',', ".");
    let (minutes, seconds) = if let Some((m, s)) = text.split_once(':') {
        (m.parse::<u32>().ok()? as f64, s)
    } else {
        (0., text.as_str())
    };
    let secs = seconds.parse::<f64>().ok()?;
    (secs.is_finite() && secs >= 0. && (!text.contains(':') || secs < 60.))
        .then_some(minutes * 60. + secs)
}

fn selected_range(
    before: Range<usize>,
    drag: Drag,
    at: usize,
    frames: usize,
    rate: usize,
) -> Range<usize> {
    let min = rate.div_ceil(1000).min(before.len());
    let max = 60 * rate;
    match drag {
        Drag::Move(grab) => {
            let start = at.saturating_sub(grab).min(frames - before.len());
            start..start + before.len()
        }
        Drag::Start => {
            let start = at.min(frames - min);
            let end = if start >= before.end {
                (start + before.len()).min(frames)
            } else {
                before.end.min(start + max)
            };
            start.min(end - min)..end
        }
        Drag::End => {
            let end = at.clamp(min, frames);
            let start = if end <= before.start {
                end.saturating_sub(before.len())
            } else {
                before.start.max(end.saturating_sub(max))
            };
            start..end.max(start + min)
        }
    }
}

impl Trim {
    pub fn new(source: SoundSource) -> Self {
        Self {
            range: source.initial(),
            visible: 0..source.frames,
            bars: source.envelope(0..source.frames),
            source: Arc::new(source),
            drag: None,
            changed: None,
            render: None,
        }
    }

    #[cfg(debug_assertions)]
    pub fn record(&self, state: &mut serde_json::Value) {
        state["trimFromMs"] = (self.range.start * 1000 / self.source.rate).into();
        state["trimToMs"] = (self.range.end * 1000 / self.source.rate).into();
        state["trimFrames"] = self.frames().into();
        state["trimZoom"] = (self.visible.len() < self.source.frames).into();
    }

    pub fn frames(&self) -> u32 {
        let rate = self.source.rate;
        ((self.range.len() * board_api::RATE + rate / 2) / rate).max(1) as u32
    }

    pub fn total(&self) -> String {
        timestamp(self.source.frames as f64 / self.source.rate as f64)
    }

    pub fn progress(&self, position: usize) -> String {
        let elapsed = timestamp(position as f64 / board_api::RATE as f64);
        let length = timestamp(self.range.len() as f64 / self.source.rate as f64);
        format!("{elapsed} / {length}")
    }

    pub fn busy(&self) -> bool {
        self.render.is_some() || self.changed.is_some()
    }

    // Coalesce drags and keep at most one encoder active for this selection.
    // A stale worker cannot supply either the private preview or the upload.
    pub fn poll(&mut self, ctx: &Context) -> Option<Result<Prepared>> {
        if !self.busy() {
            return None;
        }
        ctx.request_repaint_after(Duration::from_millis(32));
        if let Some(job) = &self.render {
            if !job.worker.is_finished() {
                return None;
            }
            let job = self.render.take().unwrap();
            let ready = job.worker.join();
            if job.range == self.range {
                self.changed = None;
                return Some(
                    ready.unwrap_or_else(|_| {
                        Err(anyhow::anyhow!("Não foi possível preparar o som."))
                    }),
                );
            }
        }
        if self.changed?.elapsed() < Duration::from_millis(120) || self.drag.is_some() {
            return None;
        }
        self.changed = None;
        let source = self.source.clone();
        let range = self.range.clone();
        match thread::Builder::new()
            .name("manga-trim-audio".into())
            .spawn(move || Prepared::render(&source, range))
        {
            Ok(worker) => {
                self.render = Some(Render {
                    range: self.range.clone(),
                    worker,
                })
            }
            Err(_) => return Some(Err(anyhow::anyhow!("Não foi possível preparar o som."))),
        }
        None
    }

    fn zoom_bounds(&self) -> Range<usize> {
        let margin = (self.range.len() / 5).max(self.source.rate / 100);
        self.range.start.saturating_sub(margin)..(self.range.end + margin).min(self.source.frames)
    }

    fn zoom(&mut self, selection: bool) {
        self.visible = if selection {
            self.zoom_bounds()
        } else {
            0..self.source.frames
        };
        self.bars = self.source.envelope(self.visible.clone());
    }

    fn set(&mut self, drag: Drag, at: usize) {
        self.range = selected_range(
            self.range.clone(),
            drag,
            at,
            self.source.frames,
            self.source.rate,
        );
    }

    fn time_field(&mut self, ui: &mut Ui, r: Rect, start: bool) {
        let (title, frame, drag) = if start {
            (tr("Início do trecho"), self.range.start, Drag::Start)
        } else {
            (tr("Fim do trecho"), self.range.end, Drag::End)
        };
        let rate = self.source.rate as f64;
        let mut seconds = frame as f64 / rate;
        let id = if start { "trim-start" } else { "trim-end" };
        #[cfg(debug_assertions)]
        qa::target(id, r.center());
        let response = ui
            .scope_builder(UiBuilder::new().id_salt(id).max_rect(r), |ui| {
                ui.style_mut().drag_value_text_style = TextStyle::Body;
                ui.spacing_mut().interact_size = r.size();
                ui.place(
                    r,
                    DragValue::new(&mut seconds)
                        .speed(0.01)
                        .range(0.0..=self.source.frames as f64 / rate)
                        .custom_formatter(|n, _| timestamp(n))
                        .custom_parser(parse_time)
                        .update_while_editing(false),
                )
            })
            .inner;
        ui.ctx()
            .accesskit_node_builder(response.id, |n| n.set_label(title));
        if response.changed() {
            self.set(drag, (seconds * rate).round() as usize);
        }
        tip(response, title);
    }

    fn waveform(&mut self, ui: &Ui, r: Rect, player: &Player) {
        let track = r.shrink2(vec2(9., 0.));
        let first = self.visible.start;
        let n = self.visible.len();
        let x = |frame: usize| {
            track.left() + track.width() * ((frame - first) as f64 / n as f64) as f32
        };
        let frame = |p: Pos2| {
            first
                + ((p.x - track.left()) as f64 / track.width() as f64 * n as f64)
                    .round()
                    .clamp(0., n as f64) as usize
        };
        let hit = ui.interact(
            r,
            ui.scope_id().with("trim-waveform"),
            Sense::click_and_drag(),
        );
        let left = x(self.range.start);
        let right = x(self.range.end);
        let handle = |p: Pos2| {
            if (p.x - left).abs().min((p.x - right).abs()) <= 11. {
                Some(if p.x < (left + right) / 2. {
                    Drag::Start
                } else {
                    Drag::End
                })
            } else {
                None
            }
        };
        let over = hit.hover_pos().and_then(handle);
        if hit.drag_started()
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
        {
            self.drag = Some(match handle(p) {
                Some(Drag::Start) => (Drag::Start, left - p.x),
                Some(Drag::End) => (Drag::End, right - p.x),
                _ => {
                    let at = frame(p);
                    let grab = if self.range.contains(&at) {
                        at - self.range.start
                    } else {
                        self.range.len() / 2
                    };
                    (Drag::Move(grab), 0.)
                }
            });
        }
        if let Some(p) = hit.interact_pointer_pos() {
            if let Some((drag, dx)) = self.drag {
                let p = p + vec2(dx, 0.);
                // Keep a moving handle on its own side of the other one.
                let at = match drag {
                    Drag::Start => frame(p).min(self.range.end - 1),
                    Drag::End => frame(p).max(self.range.start + 1),
                    Drag::Move(grab) => {
                        frame(p).clamp(first + grab, first + n - self.range.len() + grab)
                    }
                };
                self.set(drag, at);
            } else if hit.clicked() && handle(p).is_none() {
                let at = frame(p);
                if self.range.contains(&at) {
                    if let Some(audio) = &player.audio {
                        audio.seek((at - self.range.start) as f32 / self.range.len() as f32);
                    }
                } else {
                    let grab = self.range.len() / 2;
                    self.set(
                        Drag::Move(grab),
                        at.clamp(first + grab, first + n - self.range.len() + grab),
                    );
                }
            }
        }
        if !hit.is_pointer_button_down_on() {
            self.drag = None;
        }
        let cursor = match self.drag.map(|(drag, _)| drag).or(over) {
            Some(Drag::Start | Drag::End) => CursorIcon::ResizeHorizontal,
            Some(Drag::Move(_)) => CursorIcon::Grabbing,
            None => CursorIcon::Grab,
        };
        hit.on_hover_cursor(cursor);
        let left = x(self.range.start);
        let right = x(self.range.end);
        #[cfg(debug_assertions)]
        {
            qa::target("trim-left", pos2(left, track.center().y));
            qa::target("trim-right", pos2(right, track.center().y));
            qa::target("trim-tail", track.lerp_inside(vec2(0.95, 0.5)));
            qa::target("trim-quarter", track.lerp_inside(vec2(0.25, 0.5)));
        }
        bg(ui, r, 8, tones().base);
        let selected = Rect::from_x_y_ranges(left..=right, track.y_range());
        bg(ui, selected, 3, accent_surface());
        for (index, &level) in self.bars.iter().enumerate() {
            let cx = track.left() + (index as f32 + 0.5) * track.width() / self.bars.len() as f32;
            let h = 2. + level * (track.height() - 12.);
            let color = if (left..=right).contains(&cx) {
                accent_ink()
            } else {
                tones().dim
            };
            bg(
                ui,
                rect(cx - 1.2, track.center().y - h / 2., 2.4, h),
                1,
                color,
            );
        }
        border(ui, selected, 3, accent_ink());
        for edge in [left - 4.5, right + 4.5] {
            let handle = rect(edge - 5., r.top(), 10., r.height());
            bg(ui, handle, 5, accent_fill());
            for dx in [-1.5, 1.5] {
                let c = handle.center() + vec2(dx, 0.);
                line(ui, c - vec2(0., 6.), c + vec2(0., 6.), Color32::WHITE);
            }
        }
        if player.position() > 0 {
            let played = player.position() as f32 / self.frames() as f32;
            let at = left + (right - left) * played.min(1.);
            bg(ui, rect(at - 1., r.top(), 2., r.height()), 1, tones().fg);
        }
    }

    pub fn show(&mut self, ui: &mut Ui, r: Rect, player: &Player, error: &str) -> bool {
        let old = self.range.clone();
        let (x, y) = (r.left(), r.top());
        glyph(ui, pos2(x + 9., y + 10.), ic::SCISSORS, 17., accent_ink());
        let title = format!(
            "{}  ·  {}",
            tr("Cortar áudio"),
            timestamp(self.range.len() as f64 / self.source.rate as f64)
        );
        strong(ui, pos2(x + 24., y + 10.), &title, 13., tones().fg);
        let zoomed = self.visible.len() < self.source.frames;
        if (zoomed || self.zoom_bounds().len() < self.source.frames)
            && icon_btn(
                ui,
                rect(r.right() - 63., y - 4., 28., 28.),
                "trim-zoom",
                if zoomed {
                    ic::MAGNIFYING_GLASS_MINUS
                } else {
                    ic::MAGNIFYING_GLASS_PLUS
                },
                if zoomed {
                    tr("Ver áudio inteiro")
                } else {
                    tr("Ampliar trecho")
                },
                accent_ink(),
            )
        {
            self.zoom(!zoomed);
        }
        if icon_btn(
            ui,
            rect(r.right() - 28., y - 4., 28., 28.),
            "trim-reset",
            ic::ARROW_COUNTER_CLOCKWISE,
            tr("Redefinir corte"),
            accent_ink(),
        ) {
            self.range = self.source.initial();
            self.zoom(false);
        }
        self.waveform(ui, rect(x, y + 28., r.width(), 43.), player);
        for start in [true, false] {
            let left = if start { x } else { x + r.width() / 2. + 6. };
            let label = if start {
                tr("Início do trecho")
            } else {
                tr("Fim do trecho")
            };
            strong(ui, pos2(left, y + 89.), label, 12., tones().sub);
            self.time_field(ui, rect(left, y + 102., r.width() / 2. - 6., 31.), start);
        }
        let help = if error.is_empty() {
            tr("Arraste as alças ou edite os tempos. Máximo de 1 minuto.")
        } else {
            error
        };
        let color = if error.is_empty() { tones().sub } else { CORAL };
        let line = label(
            ui,
            pos2(x, y + 149.),
            &fit(ui, help, r.width(), NORMAL, 12.),
            12.,
            color,
        );
        tip(
            ui.interact(line, ui.scope_id().with("trim-help"), Sense::hover()),
            help,
        );
        if self.range != old {
            if self.range.start < self.visible.start || self.range.end > self.visible.end {
                self.zoom(true);
            }
            self.changed = Some(Instant::now());
            ui.ctx().request_repaint();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_support_localized_seconds_and_minutes() {
        for s in ["1:12,250", "1:12.25", "72.250", " 72,25 "] {
            assert_eq!(parse_time(s), Some(72.25));
        }
        for s in [
            "", ":", "-1", "1:60", "1:2:3", "-1:20", "NaN", "inf", "1:-2",
        ] {
            assert_eq!(parse_time(s), None);
        }
        for t in [0., 0.001, 1.23, 60., 313.725, 7211.384] {
            assert!((parse_time(&timestamp(t)).unwrap() - t).abs() < 0.000_001);
        }
    }

    #[test]
    fn selection_moves_past_the_first_minute_and_preserves_grab_offset() {
        let select = |r, drag, at| selected_range(r, drag, at, 105_000, 1000);
        let r = select(0..60_000, Drag::Move(15_000), 90_000);
        assert_eq!(r, 45_000..105_000);
        let r = select(r, Drag::Start, 72_250);
        let r = select(r, Drag::End, 74_750);
        assert_eq!(r, 72_250..74_750);
        assert_eq!(select(r.clone(), Drag::Move(100), 4_000), 3_900..6_400);
        assert_eq!(select(r, Drag::Move(100), 0), 0..2_500);
        assert_eq!(select(0..60_000, Drag::End, 105_000), 45_000..105_000);
        assert_eq!(select(45_000..105_000, Drag::Start, 0), 0..60_000);
        assert_eq!(select(0..60_000, Drag::Start, 72_250), 72_250..105_000);
    }

    #[test]
    fn handles_keep_a_nonempty_bounded_selection_even_for_submillisecond_sources() {
        for rate in [8_000, 44_100, 48_000, 192_000] {
            for frames in [1, 8, 48, rate - 1, 60 * rate, 60 * rate + 1, rate * 105] {
                let mut r = 0..frames.min(60 * rate);
                for at in [0, 1, frames / 2, frames - 1, frames, frames + 1, 0] {
                    for drag in [Drag::Start, Drag::End, Drag::Move(r.len() / 2)] {
                        r = selected_range(r, drag, at, frames, rate);
                        assert!(r.end <= frames);
                        assert!(r.len() >= frames.min(rate.div_ceil(1000)));
                        assert!(r.len() <= rate * 60);
                    }
                }
            }
        }
    }
}
