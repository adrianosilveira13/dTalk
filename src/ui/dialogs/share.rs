//! The gallery owns every preview and never sends a capture command until
//! the user confirms one specific source.
use super::*;
use platform::previews::Host;
mod controls;
mod gallery;
mod live;

pub(in crate::ui) struct Picker {
    room: Uid,
    rate: usize,
    pub(super) replace: Option<u64>,
    sources: Vec<sources::Source>,
    tab: usize,
    target: Option<Target>,
    quality: Quality,
    cursor: bool,
    sound: [bool; 2],
    filter: String,
    inspected: Instant,
    changed: Instant,
    live: live::Live,
    hide_previews: bool,
    reset_scroll: bool,
}

fn source_tab(target: Option<Target>) -> usize {
    match target {
        Some(Target::Demo) => 2,
        Some(Target::Monitor { .. }) => 1,
        _ => 0,
    }
}

fn sound_defaults(active: Option<Target>, audible: bool) -> [bool; 2] {
    let mut defaults = [true, true];
    if active.is_some()
        && let Some(value) = defaults.get_mut(source_tab(active))
    {
        *value = audible;
    }
    defaults
}

fn list(qa: bool) -> Vec<sources::Source> {
    if !qa {
        return sources::list();
    }
    #[cfg(debug_assertions)]
    {
        qa::gallery::fixtures()
    }
    #[cfg(not(debug_assertions))]
    Vec::new()
}

impl App {
    pub(in crate::ui) fn show_picker(&mut self) {
        let mut sources = list(self.qa);
        let replace = self.own_screen().map(|l| l.stream);
        let active = replace.and(self.capture);
        let target = active.map(|c| c.source);
        let rate = active.map(|c| c.rate).unwrap_or_else(|| {
            if self
                .mesh
                .as_ref()
                .is_some_and(|m| m.view().info.policy != peer_rooms::Policy::Isolated)
            {
                Rate::Adaptive(0)
            } else {
                Rate::High
            }
        });
        sources.sort_by_key(|s| Some(s.target) != target);
        let audible = active.is_some_and(|c| c.audio) && self.own_screen().is_some_and(|l| l.audio);
        let form = Picker {
            room: self.voice,
            rate: rate.choice(),
            replace,
            sources,
            tab: source_tab(target),
            target,
            quality: active.map_or(self.prefs.quality, |c| c.quality),
            cursor: active.map_or(self.prefs.cursor, |c| c.cursor),
            sound: sound_defaults(target, audible),
            filter: String::new(),
            inspected: Instant::now(),
            changed: Instant::now(),
            live: live::Live::default(),
            // A gallery drawn on a shared monitor could reveal other windows.
            hide_previews: matches!(target, Some(Target::Monitor { .. })),
            reset_scroll: true,
        };
        self.dialog = Some(Dialog::Share(Box::new(form)));
    }

    pub(super) fn share_form(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        form: &mut Picker,
        host: Option<Host>,
    ) -> bool {
        if self.voice == 0
            || form.room != self.voice
            || form.replace != self.own_screen().map(|l| l.stream)
        {
            self.notify("O canal ou a transmissão mudou. Abra o seletor de novo.");
            return true;
        }
        let voice = self
            .channel(self.voice)
            .map(|r| r.name.as_str())
            .unwrap_or("canal de voz");
        let compact = r.height() < 600.;
        let line_y = r.top() + if compact { 41. } else { 46. };
        let top = r.top() + if compact { 61. } else { 70. };
        let sidebar = if r.width() < 900. { 228. } else { 240. };
        let divide = r.right() - sidebar - 20.;
        let left = rect(
            r.left(),
            top,
            divide - r.left() - 20.,
            r.bottom() - 96. - top,
        );
        let right = rect(divide + 20., top, sidebar, left.height());
        let msg = format!("Escolha o que compartilhar em {voice}.");
        label(
            ui,
            pos2(r.left(), line_y),
            &fit(ui, &msg, r.width() - 120., NORMAL, 13.),
            13.,
            MUTED,
        );
        line(ui, pos2(divide, top), pos2(divide, left.bottom()), LINE);

        form.gallery(ui, left, host, self.qa);
        form.controls(ui, right, self.mesh.is_some());
        let (cancel, submit) = form.summary(ui, r);
        if !submit {
            return cancel;
        }
        let Some(source) = form.target else {
            return false;
        };
        if !source.selectable() || (self.qa && source != Target::Demo) {
            self.notify("Fonte indisponível. Restaure a janela ou escolha outra fonte.");
            form.target = None;
            form.refresh(self.qa);
            return false;
        }
        let c = Capture {
            source,
            rate: Rate::ALL[form.rate],
            quality: form.quality,
            audio: form.audio(),
            cursor: form.cursor,
            codec: self.prefs.codec,
        };
        self.prefs.cursor = c.cursor;
        self.prefs.quality = c.quality;
        self.save_prefs();
        self.picker_label = form.title().to_owned();
        self.preview_on = !matches!(source, Target::Monitor { .. });
        if self.focus != self.voice || self.inbox.open.is_some() {
            self.choose(self.voice);
        }
        self.act(Action::Go {
            room: form.room,
            capture: c,
            replace: form.replace,
        });
        true
    }
}

impl Picker {
    fn audio(&self) -> bool {
        self.sound.get(self.tab).copied().unwrap_or(false)
    }

    fn title(&self) -> &str {
        if self.target == Some(Target::Demo) {
            return "Vídeo de teste";
        }
        self.sources
            .iter()
            .find(|s| Some(s.target) == self.target)
            .map_or("", |s| s.label.as_str())
    }

    fn refresh(&mut self, qa: bool) {
        // Keep existing cards stationary even when the z-order changes.
        let mut next = list(qa);
        let positions: HashMap<_, _> = self
            .sources
            .iter()
            .enumerate()
            .map(|(i, s)| (s.target, i))
            .collect();
        next.sort_by_key(|s| positions.get(&s.target).copied().unwrap_or(usize::MAX));
        self.sources = next;
        self.inspected = Instant::now();
    }

    #[cfg(debug_assertions)]
    pub(in crate::ui) fn observation(&self) -> serde_json::Value {
        let (windows, icons) = self.live.counts();
        serde_json::json!({"tab":self.tab,"selected":self.target.is_some(),"audio":self.audio(),
            "cursor":self.cursor,"rate":self.rate,"height":self.quality.height,
            "fps":self.quality.fps,"filter":!self.filter.is_empty(),"thumbnails":windows,"icons":icons})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fresh_sources_start_audible_and_edits_keep_deliberate_silence() {
        let window = Target::Window {
            handle: 12,
            pid: 42,
        };
        assert_eq!(sound_defaults(None, false), [true, true]);
        assert_eq!(sound_defaults(Some(window), false), [false, true]);
        assert_eq!(
            sound_defaults(Some(Target::Monitor { handle: 47 }), false),
            [true, false]
        );
        assert_eq!(sound_defaults(Some(Target::Demo), false), [true, true]);
        assert!(
            sound_defaults(None, true)
                .get(source_tab(Some(Target::Demo)))
                .is_none()
        );
    }
}
