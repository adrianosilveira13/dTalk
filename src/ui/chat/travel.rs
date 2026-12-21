//! One in-memory back/forward list per open server. Keep identifiers and the
//! size of the visible history only. Do not copy names, text or search terms.
use super::{model::DraftKey, *};

const MAX_VISITS: usize = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::ui) struct Visit {
    key: DraftKey,
    limit: usize,
}

/// A channel gets its timeline asynchronously, after the focus event.
#[derive(Clone, Copy)]
pub(in crate::ui) enum Destination {
    Message(u64),
    Visit(Visit),
}

#[derive(Default)]
pub(in crate::ui) struct Travel {
    visits: Vec<Visit>,
    current: Option<usize>,
}

impl Travel {
    fn record(&mut self, page: Visit) {
        if let Some(index) = self.current {
            if self.visits[index].key == page.key {
                self.visits[index] = page;
                return;
            }
            self.visits.truncate(index + 1);
        }
        if self.visits.len() == MAX_VISITS {
            self.visits.remove(0);
        }
        self.current = Some(self.visits.len());
        self.visits.push(page);
    }

    pub(in crate::ui) fn forget(&mut self, thread: Thread) {
        let current = self.current.take();
        let mut kept = Vec::with_capacity(self.visits.len());
        for (i, page) in self.visits.drain(..).enumerate() {
            if page.key.thread != thread {
                if kept.last().is_none_or(|p: &Visit| p.key != page.key) {
                    kept.push(page);
                }
                if current == Some(i) {
                    self.current = Some(kept.len() - 1);
                }
            } else if current == Some(i) {
                // A hidden or deleted page must never reopen via Forward.
                break;
            }
        }
        self.visits = kept;
    }

    fn next(&self, forward: bool, allowed: impl Fn(Thread) -> bool) -> Option<usize> {
        let index = self.current.unwrap_or(self.visits.len());
        let valid = |i: &usize| {
            let dst = self.visits[*i];
            self.visits.get(index).is_none_or(|p| p.key != dst.key) && allowed(dst.key.thread)
        };
        if forward {
            (index + 1..self.visits.len()).find(valid)
        } else {
            (0..index).rev().find(valid)
        }
    }
}

fn navigation_key(event: &Event, talk: PushToTalk) -> Option<bool> {
    match event {
        Event::Key {
            key,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } => match key {
            Key::BrowserBack | Key::BrowserForward if modifiers.is_none() => {
                Some(*key == Key::BrowserForward)
            }
            // Preserve Option + Arrow word editing in the macOS composer.
            Key::ArrowLeft | Key::ArrowRight
                if !cfg!(target_os = "macos") && modifiers.matches_exact(Modifiers::ALT) =>
            {
                Some(*key == Key::ArrowRight)
            }
            Key::OpenBracket | Key::CloseBracket if modifiers.matches_exact(Modifiers::COMMAND) => {
                Some(*key == Key::CloseBracket)
            }
            _ => None,
        },
        Event::PointerButton {
            button,
            pressed: true,
            modifiers,
            ..
        } if modifiers.is_none() => {
            let free = |key| !talk.enabled || talk.key != key;
            match button {
                PointerButton::Extra1 if free(TalkKey::Mouse4) => Some(false),
                PointerButton::Extra2 if free(TalkKey::Mouse5) => Some(true),
                _ => None,
            }
        }
        _ => None,
    }
}

impl App {
    pub(super) fn remember_visit(&mut self) {
        if self.chat_ui.browse.is_none()
            && self.chat_visible()
            && self.thread() != Thread::Direct(0)
            && !self.hidden_chat(self.thread())
        {
            self.chat_ui.travel.record(Visit {
                key: self.draft_key(),
                limit: self.chat_ui.limit,
            });
        }
    }

    fn next_visit(&self, forward: bool) -> Option<usize> {
        self.chat_ui.travel.next(forward, |t| match t {
            Thread::Room(id) => self.channel(id).is_some(),
            _ => !self.hidden_chat(t) && self.local_threads().any(|(peer, ..)| peer == t),
        })
    }

    pub(in crate::ui) fn finish_browse(&mut self, destination: Destination) {
        match destination {
            Destination::Message(id) => self.jump_to(id),
            Destination::Visit(page) => {
                if self.thread() != page.key.thread {
                    return;
                }
                if let Some(root) = page.key.topic {
                    self.open_topic(root);
                    self.chat_ui.bottom = false;
                }
                self.chat_ui.limit = self.chat_ui.limit.max(page.limit);
                self.chat_ui.focus = true;
            }
        }
    }

    fn travel_to(&mut self, index: usize) {
        let page = self.chat_ui.travel.visits[index];
        self.chat_ui.travel.current = Some(index);
        let t = page.key.thread;
        self.cancel_edit();
        self.browse_chat(t, None);
        let destination = Destination::Visit(page);
        if let Thread::Room(room) = t
            && self.focus != room
        {
            self.chat_ui.browse = Some((room, destination, Instant::now()));
        } else {
            self.finish_browse(destination);
        }
    }

    pub(in crate::ui) fn travel_keys(&mut self, ctx: &Context) -> bool {
        if self.fullscreen || self.recording_note() {
            return false;
        }
        let direction = ctx.input_mut(|input| {
            let index = input
                .events
                .iter()
                .position(|ev| navigation_key(ev, self.prefs.talk).is_some())?;
            navigation_key(&input.events.remove(index), self.prefs.talk)
        });
        let Some(forward) = direction else {
            return false;
        };
        if self.chat_ui.browse.is_none()
            && let Some(index) = self.next_visit(forward)
        {
            self.travel_to(index);
        }
        true
    }

    pub(in crate::ui) fn travel_bar(&mut self, ui: &Ui, r: Rect) {
        if !self.connected || self.guilds.is_empty() || r.width() < 114. {
            return;
        }
        let active = !self.recording_note() && self.chat_ui.browse.is_none();
        let y = r.center().y;
        let search = (r.width() - 135.).clamp(0., 294.);
        let field = search >= 150.;
        let left = r.center().x - if field { search * 0.5 + 40. } else { 34. };
        for (i, (id, icon, name)) in [
            (
                "chat-back",
                ic::ARROW_LEFT,
                if cfg!(target_os = "macos") {
                    tr("Voltar   ⌘+[")
                } else {
                    tr("Voltar   Alt+←")
                },
            ),
            (
                "chat-forward",
                ic::ARROW_RIGHT,
                if cfg!(target_os = "macos") {
                    tr("Avançar   ⌘+]")
                } else {
                    tr("Avançar   Alt+→")
                },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let b = square(pos2(left + 16. + i as f32 * 34., y), 31.);
            if let Some(index) = active.then(|| self.next_visit(i == 1)).flatten() {
                if icon_btn(ui, b, id, icon, name, tones().sub) {
                    self.travel_to(index);
                }
            } else {
                glyph(ui, b.center(), icon, 19., tones().dim);
            }
        }
        if field {
            let b = rect(left + 78., y - 16., search, 32.);
            let name = tr("Buscar no servidor");
            let resp = action(ui, b, "bar-find");
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
            bg(ui, b, 10, glass(tones().field, 195));
            let hot = resp.hovered() || resp.has_focus();
            border(ui, b, 10, if hot { accent_ink() } else { rim() });
            glyph(
                ui,
                b.left_center() + vec2(17., 0.),
                ic::MAGNIFYING_GLASS,
                16.,
                tones().sub,
            );
            let shortcut = if cfg!(target_os = "macos") {
                "⌘ ⇧ F"
            } else {
                "Ctrl+Shift+F"
            };
            let spare = b.width() - width(ui, name, BOLD, 12.) - 51.;
            let extra = width(ui, shortcut, NORMAL, 11.);
            if spare > extra {
                label(
                    ui,
                    b.right_center() - vec2(12. + extra, 0.),
                    shortcut,
                    11.,
                    tones().muted,
                );
            }
            strong(
                ui,
                b.left_center() + vec2(33., 0.),
                &fit(ui, name, b.width() - 42., BOLD, 12.),
                12.,
                tones().sub,
            );
            if tip(resp, tr("Buscar no servidor   Ctrl+Shift+F")).clicked() {
                self.open_finder(ui.ctx(), false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visit(thread: Thread, topic: Option<u64>) -> Visit {
        Visit {
            key: DraftKey { thread, topic },
            limit: 200,
        }
    }
    fn move_to(trail: &mut Travel, forward: bool) -> Option<Visit> {
        let index = trail.next(forward, |_| true)?;
        trail.current = Some(index);
        Some(trail.visits[index])
    }

    #[test]
    fn pages_are_scoped_to_chat_and_topic_and_new_navigation_forks() {
        let mut trail = Travel::default();
        let main = visit(Thread::Room(9), None);
        let topic = visit(Thread::Room(9), Some(55));
        let direct = visit(Thread::Direct(9), None);
        let later = Visit {
            limit: 800,
            ..direct
        };
        for page in [main, main, topic, direct, later] {
            trail.record(page);
        }
        assert_eq!(move_to(&mut trail, false), Some(topic));
        assert_eq!(move_to(&mut trail, true), Some(later));
        assert_eq!(move_to(&mut trail, false), Some(topic));
        let group = visit(Thread::Group([2; 32]), None);
        trail.record(group);
        assert!(move_to(&mut trail, true).is_none());
        assert_eq!(move_to(&mut trail, false), Some(topic));
        assert_eq!(move_to(&mut trail, false), Some(main));
        assert!(move_to(&mut trail, false).is_none());
        assert_eq!(trail.next(true, |t| t != Thread::Room(9)), Some(2));
    }

    #[test]
    fn hiding_or_forgetting_a_private_chat_removes_all_its_visits() {
        let mut trail = Travel::default();
        let main = visit(Thread::Room(7), None);
        let dm = visit(Thread::Direct(7), None);
        for page in [main, dm, main, visit(Thread::Direct(7), Some(1)), dm] {
            trail.record(page);
        }
        trail.forget(dm.key.thread);
        assert_eq!(trail.visits, vec![main]);
        assert_eq!(move_to(&mut trail, false), Some(main));
        assert!(move_to(&mut trail, true).is_none());
        for i in 0..200 {
            trail.record(visit(Thread::Room(i), None));
        }
        assert_eq!(trail.visits.len(), MAX_VISITS);
        assert_eq!(trail.current, Some(MAX_VISITS - 1));
    }

    #[test]
    fn push_to_talk_keeps_the_reserved_side_button() {
        let button = |button| Event::PointerButton {
            pos: Pos2::ZERO,
            button,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        let mut talk = PushToTalk {
            enabled: true,
            key: TalkKey::Mouse4,
        };
        assert_eq!(navigation_key(&button(PointerButton::Extra1), talk), None);
        assert_eq!(
            navigation_key(&button(PointerButton::Extra2), talk),
            Some(true)
        );
        talk.key = TalkKey::Mouse5;
        assert_eq!(
            navigation_key(&button(PointerButton::Extra1), talk),
            Some(false)
        );
        assert_eq!(navigation_key(&button(PointerButton::Extra2), talk), None);
        assert_eq!(navigation_key(&button(PointerButton::Primary), talk), None);
    }
}
