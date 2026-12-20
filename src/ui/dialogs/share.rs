//! The gallery owns every preview and never sends a capture command until
//! the user confirms one specific source.
use super::*;
use platform::previews::Host;
mod controls;
mod gallery;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod linux;
#[cfg(windows)]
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
    #[cfg(windows)]
    inspected: Instant,
    changed: Instant,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    linux: linux::Gallery,
    #[cfg(windows)]
    live: live::Live,
    #[cfg(windows)]
    hide_previews: bool,
    #[cfg(windows)]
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
    let mut defaults = [cfg!(windows); 2];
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
            #[cfg(windows)]
            cursor: active.map_or(self.prefs.cursor, |c| c.cursor),
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            cursor: self.prefs.cursor,
            sound: sound_defaults(target, audible),
            filter: String::new(),
            #[cfg(windows)]
            inspected: Instant::now(),
            changed: Instant::now(),
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            linux: linux::Gallery::new(matches!(target, Some(Target::Monitor { .. }))),
            #[cfg(windows)]
            live: live::Live::default(),
            // A gallery drawn on a shared monitor could reveal other windows.
            #[cfg(windows)]
            hide_previews: matches!(target, Some(Target::Monitor { .. })),
            #[cfg(windows)]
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
            self.notify(tr(
                "O canal ou a transmissão mudou. Abra o seletor de novo.",
            ));
            return true;
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if form.awaiting_portal(ui, r) {
            return false;
        }
        let voice = self
            .channel(self.voice)
            .map(|r| r.name.as_str())
            .unwrap_or(tr("canal de voz"));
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
        let msg = interpolate("Escolha o que compartilhar em {voice}.", &[&voice]);
        label(
            ui,
            pos2(r.left(), line_y),
            &fit(ui, &msg, r.width() - 120., NORMAL, 13.),
            13.,
            tones().muted,
        );
        line(
            ui,
            pos2(divide, top),
            pos2(divide, left.bottom()),
            tones().line,
        );

        form.gallery(ui, left, host, self.qa);
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let previous_cursor = form.cursor;
        form.controls(ui, right, self.mesh.is_some());
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if previous_cursor != form.cursor && form.tab != 2 {
            if form.target.is_some() {
                self.notify(tr("O cursor mudou. Escolha a fonte de novo no sistema."));
            }
            form.linux.clear();
            form.target = None;
        }
        let (cancel, submit) = form.summary(ui, r);
        if !submit {
            return cancel;
        }
        let Some(source) = form.target else {
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            form.choose_source(false, self.qa);
            return false;
        };
        if !source.selectable() || (self.qa && source != Target::Demo) {
            self.notify(tr(
                "Fonte indisponível. Restaure a janela ou escolha outra fonte.",
            ));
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
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if source != Target::Demo {
            if !form.linux.ready() {
                self.notify(tr("A prévia ainda não está disponível."));
                return false;
            }
            let Some(grant) = form.linux.grant() else {
                return false;
            };
            self.start_share(form, c, Some(grant));
            return true;
        }
        self.start_share(
            form,
            c,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            None,
        );
        true
    }

    fn start_share(
        &mut self,
        form: &Picker,
        c: Capture,
        #[cfg(any(target_os = "linux", target_os = "macos"))] grant: Option<sources::Grant>,
    ) {
        self.prefs.cursor = c.cursor;
        self.prefs.quality = c.quality;
        self.save_prefs();
        self.picker_label = form.title().to_owned();
        self.preview_on = !matches!(c.source, Target::Monitor { .. });
        if self.focus != self.voice || self.inbox.open.is_some() {
            self.choose(self.voice);
        }
        self.act(Action::Go {
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            grant,
            room: form.room,
            capture: c,
            replace: form.replace,
        });
    }
}

impl Picker {
    fn audio(&self) -> bool {
        self.sound.get(self.tab).copied().unwrap_or(false)
    }

    fn title(&self) -> &str {
        if self.target == Some(Target::Demo) {
            return tr("Vídeo de teste");
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(label) = self.linux.title() {
            return label;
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
        #[cfg(windows)]
        {
            self.inspected = Instant::now();
        }
    }

    #[cfg(debug_assertions)]
    pub(in crate::ui) fn observation(&self) -> serde_json::Value {
        #[cfg(windows)]
        let (windows, icons) = self.live.counts();
        let filtering = !self.filter.is_empty();
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let (windows, icons) = self.linux.counts();
        serde_json::json!({"tab":self.tab,"selected":self.target.is_some(),"audio":self.audio(),
            "cursor":self.cursor,"rate":self.rate,"height":self.quality.height,
            "fps":self.quality.fps,"filter":filtering,"thumbnails":windows,"icons":icons})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn system_audio_requires_an_explicit_choice() {
        assert_eq!(sound_defaults(None, false), [false, false]);
        assert_eq!(
            sound_defaults(Some(Target::Monitor { handle: 0 }), true),
            [false, true]
        );
    }

    #[test]
    #[cfg(windows)]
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
