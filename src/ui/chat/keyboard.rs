//! Explicit message focus is separate from text selection in the composer.
//! Resolve movement against the displayed rows (including filtered results),
//! then keep the message ID stable as new rows arrive.
use super::{model::*, *};

#[derive(Default, Clone, Copy)]
enum Motion {
    #[default]
    Start,
    First,
    Last,
    Step(isize),
    Still,
}
#[derive(Clone, Copy, Default)]
pub(in crate::ui) struct Cursor {
    pub(in crate::ui) id: Option<u64>,
    motion: Motion,
}
impl Cursor {
    pub(super) fn resolve(&mut self, rows: &[&Chat], results: bool) -> bool {
        let current = self.id.and_then(|id| rows.iter().position(|m| m.id == id));
        let old = current.unwrap_or(if results { 0 } else { rows.len() - 1 });
        let index = match self.motion {
            Motion::First => 0,
            Motion::Last => rows.len() - 1,
            Motion::Step(by) => old.saturating_add_signed(by).min(rows.len() - 1),
            _ => old,
        };
        let moved = !matches!(self.motion, Motion::Still) || current.is_none();
        self.motion = Motion::Still;
        self.id = Some(rows[index].id);
        moved
    }
}

// F6 doubles as the default push-to-talk key. F8 is never a talk button,
// including on platforms where the media loop reads the key globally.
fn reserved(talk: PushToTalk) -> bool {
    talk.enabled && talk.key == TalkKey::F6
}
fn focus_event(event: &Event, talk: PushToTalk) -> bool {
    matches!(event,Event::Key{key,pressed:true,repeat:false,modifiers,..}
        if (*key==Key::F8 || (*key==Key::F6 && !reserved(talk)))
        && !modifiers.ctrl && !modifiers.command && !modifiers.alt && !modifiers.mac_cmd)
}
pub(super) fn focus_hint(talk: PushToTalk) -> &'static str {
    if reserved(talk) {
        "F8  ·  ↑ ↓"
    } else {
        "F6  ·  ↑ ↓"
    }
}

fn consume_text(ctx: &Context) {
    // A physical key also creates a Text event in the same frame. An action
    // that returns focus to the composer must not insert its shortcut.
    ctx.input_mut(|i| {
        i.events
            .retain(|e| !matches!(e, Event::Text(_) | Event::Copy))
    });
}

impl App {
    fn focus_messages(&mut self, ctx: &Context) {
        self.chat_ui.cursor = Some(Cursor::default());
        self.chat_ui.limit = platform::peers::chat::LIMIT;
        self.chat_ui.focus = false;
        self.chat_ui.suggesting = false;
        self.search_focus = false;
        self.chat_ui.bottom = false;
        self.chat_ui.jump = None;
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id)
            }
        });
    }

    pub(in crate::ui) fn return_to_input(&mut self) {
        self.chat_ui.cursor = None;
        self.chat_ui.focus = self.search.is_none();
        self.search_focus = self.search.is_some();
    }

    pub(in crate::ui) fn message_keys(&mut self, ctx: &Context) -> bool {
        let key = |mods, key| ctx.input_mut(|i| i.consume_key(mods, key));
        let plain = |k| key(Modifiers::NONE, k);
        if !self.chat_visible() || self.recording_note() || ctx.input(|i| i.pointer.any_pressed()) {
            self.chat_ui.cursor = None;
            return false;
        }
        if ctx.input_mut(|input| {
            let start = input.events.iter().any(|e| focus_event(e, self.prefs.talk));
            if start {
                input.events.retain(|e| !focus_event(e, self.prefs.talk));
            }
            start
        }) {
            if self.chat_ui.cursor.is_some() {
                self.return_to_input();
            } else {
                self.focus_messages(ctx);
            }
            return true;
        }
        if self.chat_ui.cursor.is_none()
            && self.search.is_some()
            && !ctx.memory(|m| m.has_focus(self.compose_id()))
            && plain(Key::ArrowDown)
        {
            self.focus_messages(ctx);
            return true;
        }
        let Some(cursor) = &mut self.chat_ui.cursor else {
            return false;
        };
        if plain(Key::Escape) || plain(Key::Tab) {
            self.return_to_input();
            return true;
        }
        for (k, action) in [
            (Key::ArrowUp, Motion::Step(-1)),
            (Key::ArrowDown, Motion::Step(1)),
            (Key::PageUp, Motion::Step(-8)),
            (Key::PageDown, Motion::Step(8)),
            (Key::Home, Motion::First),
            (Key::End, Motion::Last),
        ] {
            if plain(k) {
                cursor.motion = action;
                return true;
            }
        }
        let Some(id) = cursor.id else {
            return false;
        };
        let Some(row) = self.thread_messages().iter().find(|m| m.id == id) else {
            return false;
        };
        let live = self.live_message(id);
        let poll = Poll::parse(body(row)).is_some();
        let mine = row.author == self.me;
        let intent = if key(Modifiers::ALT, Key::Enter) {
            Intent::Mark(id)
        } else if key(Modifiers::COMMAND, Key::C)
            || ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Copy)))
        {
            Intent::Copy(id)
        } else if plain(Key::Enter) {
            if self.search.is_some()
                || !matches!(self.chat_ui.filter, Filter::All | Filter::Topic(_))
            {
                Intent::Jump(id)
            } else {
                self.chat_ui.cursor = None;
                self.dialog = Some(Dialog::Message(id, None));
                return true;
            }
        } else if plain(Key::R) {
            Intent::Reply(id)
        } else if plain(Key::Q) {
            Intent::Quote(id)
        } else if plain(Key::F) {
            Intent::Forward(id)
        } else if plain(Key::S) {
            Intent::Save(id)
        } else if plain(Key::P) {
            Intent::Pin(id)
        } else if plain(Key::M) {
            Intent::Remind(id)
        } else if plain(Key::T) {
            Intent::Topic(id)
        } else if plain(Key::E) {
            if !live || !mine || poll {
                consume_text(ctx);
                self.notify(tr("Esta mensagem não pode ser editada."));
                return true;
            }
            Intent::Edit(id)
        } else if plain(Key::Plus)
            || key(Modifiers::SHIFT, Key::Equals)
            || key(Modifiers::SHIFT, Key::Plus)
            || ctx.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e,Event::Text(t) if t=="+"))
            })
        {
            if !live || poll {
                consume_text(ctx);
                self.notify(tr("Reações indisponíveis."));
                return true;
            }
            if self.more_reactions() {
                Intent::ChooseReaction(id)
            } else {
                Intent::Menu(id)
            }
        } else if plain(Key::Backspace) || plain(Key::Delete) {
            if live && (mine || self.inbox.open.is_none() && self.admin()) {
                Intent::Delete(id)
            } else if self.inbox.open.is_some() {
                Intent::EraseLocal(id)
            } else {
                return true;
            }
        } else {
            if ctx.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, Event::Text(_) | Event::Paste(_) | Event::PasteImage(_)))
            }) {
                self.return_to_input();
            }
            return false;
        };
        consume_text(ctx);
        if !matches!(intent, Intent::Copy(_) | Intent::Pin(_) | Intent::Save(_)) {
            self.chat_ui.cursor = None;
        }
        self.chat_intent(ctx, intent);
        true
    }

    pub(super) fn quote_message(&mut self, ctx: &Context, id: u64) {
        let Some(row) = self.thread_messages().iter().find(|m| m.id == id) else {
            return;
        };
        let text = readable(row, false);
        let mut quote = format!("> {}\n", text.replace('\n', "\n> "));
        if self.search.is_some() {
            self.search = None;
            self.search_focus = false;
        }
        if !matches!(self.chat_ui.filter, Filter::All | Filter::Topic(_)) {
            self.end_search();
        }
        let range = self.selected_text(ctx);
        if self
            .drafts
            .get(&self.draft_key())
            .and_then(|d| d.chars().take(range.start).last())
            .is_some_and(|c| c != '\n')
        {
            quote.insert(0, '\n');
        }
        self.insert_text(ctx, &quote);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hold_to_talk_never_moves_message_focus() {
        let press = |key, repeat| Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat,
            modifiers: Modifiers::NONE,
        };
        let f6 = press(Key::F6, false);
        let f8 = press(Key::F8, false);
        assert!(focus_event(&f6, PushToTalk::default()));
        assert!(!focus_event(&press(Key::F6, true), PushToTalk::default()));
        for key in TalkKey::ALL {
            let talk = PushToTalk { enabled: true, key };
            assert_eq!(focus_event(&f6, talk), key != TalkKey::F6);
            assert!(focus_event(&f8, talk));
            assert_eq!(focus_hint(talk).starts_with("F8"), key == TalkKey::F6);
        }
    }
}
