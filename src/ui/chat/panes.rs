//! One active editor, two independently scrollable timelines. A click in
//! the other composer changes the destination without moving its draft.
use super::{model::DraftKey, *};

impl App {
    pub(super) fn focus_pane(&mut self, filter: Filter) {
        if self.chat_ui.filter == filter || self.recording_note() {
            return;
        }
        let saved_root = self.draft_key().topic;
        self.cancel_edit();
        self.search = None;
        self.search_focus = false;
        self.chat_ui.docked = if filter == Filter::All {
            saved_root
        } else {
            None
        };
        self.chat_ui.reset_undo.insert(self.thread());
        self.chat_ui.cursor = None;
        self.chat_ui.filter = filter;
        self.chat_ui.jump = None;
        self.chat_ui.input_range = None;
        self.chat_ui.selection = None;
        self.chat_ui.suggesting = false;
        self.chat_ui.popup = None;
        self.chat_ui.format = false;
        self.chat_ui.focus = true;
    }

    pub(super) fn chat_panes(&mut self, ui: &mut Ui, area: Rect, side: bool, room: &str) {
        if self.chat_ui.filter == Filter::All
            && self.search.is_none()
            && let Some(id) = self.chat_ui.jump
            && self.topic_root(id).is_some()
        {
            self.jump_to(id);
        }
        let root = self.draft_key().topic.or(self.chat_ui.docked);
        let valid = root.filter(|&id| self.thread_messages().iter().any(|m| m.id == id));
        if root.is_some() && valid.is_none() {
            self.end_search();
            self.notify(tr("A mensagem original não está mais disponível."));
        }
        self.chat_ui.split =
            valid.is_some() && !side && area.width() >= 688. && area.height() >= 318.;
        if !self.chat_ui.split {
            self.chat_ui.docked = None;
            self.active_pane(ui, area, side, room);
            return;
        }
        let root = valid.unwrap();
        let width = (area.width() * 0.37).clamp(327., 440.);
        let split = area.right() - width;
        let main = area.with_max_x(split - 1.);
        let thread = area.with_min_x(split + 1.);
        let header = thread.with_max_y(thread.top() + 45.);
        let right = thread.with_min_y(header.bottom());
        bg(
            ui,
            thread.shrink2(vec2(1., 2.)),
            10,
            glass(tones().base, 70),
        );
        line(
            ui,
            pos2(split, area.top()),
            pos2(split, area.bottom() - 10.),
            rim(),
        );
        line(
            ui,
            header.left_bottom(),
            header.right_bottom(),
            tones().line,
        );
        let count = topics::roots(self.thread_messages())
            .values()
            .filter(|&&id| id == root)
            .count();
        let heading = if count == 0 {
            tr("Respostas").to_owned()
        } else {
            format!("{}  ·  {count}", tr("Respostas"))
        };
        glyph(
            ui,
            header.left_center() + vec2(23., 0.),
            ic::CHATS_CIRCLE,
            19.,
            accent_ink(),
        );
        strong(
            ui,
            header.left_center() + vec2(42., 0.),
            &fit(ui, &heading, width - 132., BOLD, 14.),
            14.,
            tones().fg,
        );
        let muted = self.chat_ui.marks[&self.thread()]
            .muted_topics
            .contains(&root);
        if topics::bell(ui, header.right_center() - vec2(58., 0.), root, muted) {
            self.mute_topic(root);
        }
        if icon_btn(
            ui,
            square(header.right_center() - vec2(23., 0.), 28.),
            "close-filter",
            ic::X,
            tr("Voltar à conversa"),
            tones().sub,
        ) {
            if self.chat_ui.docked.take().is_none() {
                self.search = None;
                self.close_filter();
            }
            ui.ctx().request_repaint();
        }
        let active = self.chat_ui.filter;
        let (background, background_filter, foreground, reply) = if active == Filter::Topic(root) {
            (main, Filter::All, right, true)
        } else {
            (right, Filter::Topic(root), main, false)
        };
        self.other_pane(ui, background, background_filter, room);
        if self.chat_ui.filter != active {
            ui.ctx().request_repaint();
            return;
        }
        self.active_pane(ui, foreground, reply, room);
    }

    // Keep each scroll area and its widget IDs stable as the active editor
    // switches columns or the other pane opens and closes.
    fn pane_ui(ui: &mut Ui, r: Rect, reply: bool) -> Ui {
        let mut pane = ui.new_child(
            UiBuilder::new()
                .id_salt(if reply {
                    "reply-pane"
                } else {
                    "main-chat-pane"
                })
                .max_rect(r),
        );
        pane.shrink_clip_rect(r);
        pane
    }

    fn other_pane(&mut self, ui: &mut Ui, r: Rect, filter: Filter, room: &str) {
        let topic = match filter {
            Filter::Topic(id) => Some(id),
            _ => None,
        };
        let reply = topic.is_some();
        let thread = self.thread();
        let key = DraftKey { thread, topic };
        let pad = if reply { 12. } else { 21. };
        let mut panel = Self::pane_ui(ui, r, reply);
        let editor = r.shrink2(vec2(pad, if reply { 13. } else { 18. }));
        let editor = editor.with_min_y(editor.bottom() - if reply { 44. } else { 50. });
        let list = r.shrink2(vec2(3., 6.)).with_max_y(editor.top() - 6.);
        self.timeline(&mut panel, list, reply, room, filter);
        let hint = if reply {
            tr("Responder no tópico")
        } else {
            tr("Voltar à conversa")
        };
        let hit = action(ui, editor, "activate-composer");
        bg(ui, editor, 13, glass(tones().field, 157));
        border(
            ui,
            editor,
            13,
            if hit.hovered() || hit.has_focus() {
                accent_ink()
            } else {
                rim()
            },
        );
        glyph(
            ui,
            editor.left_center() + vec2(22., 0.),
            ic::PENCIL_SIMPLE,
            17.,
            tones().sub,
        );
        let text = self
            .drafts
            .get(&key)
            .map(String::as_str)
            .filter(|s| !s.is_empty());
        let size = self.prefs.appearance.reading.editor(reply);
        label(
            ui,
            editor.left_center() + vec2(42., 0.),
            &fit(
                ui,
                text.unwrap_or(hint).lines().next().unwrap_or(hint),
                editor.width() - 80.,
                NORMAL,
                size,
            ),
            size,
            if text.is_some() {
                tones().sub
            } else {
                tones().muted
            },
        );
        if self.chat_ui.files.attached(key) {
            glyph(
                ui,
                editor.right_center() - vec2(21., 0.),
                ic::PAPERCLIP,
                17.,
                tones().sub,
            );
        }
        hit.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), hint));
        if tip(hit.on_hover_cursor(CursorIcon::Text), hint).clicked() {
            self.focus_pane(filter);
        }
    }

    fn active_pane(&mut self, ui: &mut Ui, r: Rect, side: bool, room: &str) {
        let ui = &mut Self::pane_ui(ui, r, matches!(self.chat_ui.filter, Filter::Topic(_)));
        let pad = if side { 12. } else { 21. };
        let mut top = r.top() + 6.;
        let x = r.left() + pad;
        let w = r.width() - pad * 2.;
        top += self.search_panel(ui, rect(x, top, w, 1.));
        let bottom = r.bottom() - if side { 13. } else { 18. };
        let editor = self.compose_rect(ui, rect(x, top, w, bottom - top), side);
        let end = self.composer_header(ui, editor, side, top);
        let area = rect(r.left() + 3., top, r.width() - 6., end - top - 6.);
        let filter = self.chat_ui.filter;
        self.timeline(ui, area, side, room, filter);
        if self.chat_ui.filter == filter {
            self.chat_ui.anchor = Some((self.draft_key(), r, editor));
            self.composer(ui, editor, r, side, room);
        } else {
            ui.ctx().request_repaint();
        }
    }
}
