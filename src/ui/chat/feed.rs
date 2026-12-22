use super::{
    markup::{Document, Names, Target},
    model::*,
    *,
};
use std::collections::HashMap;
mod controls;

const PILL_STEP: f32 = 55.;
const REACTION_LINE: f32 = 32.;

// Keep geometry only, never a second copy of the conversation. Unlike the
// editor and the rich text widgets, this cache can skip work on clipped rows.
#[derive(Default)]
pub(super) struct Heights {
    scope: Option<u64>,
    rows: HashMap<u64, Measurement>,
    #[cfg(debug_assertions)]
    pub(super) skipped: usize,
}
struct Measurement {
    time: u64,
    day: u32,
    key: u64,
    height: f32,
}
impl Heights {
    fn start(&mut self, scope: u64) {
        if self.scope != Some(scope) || self.rows.len() > platform::peers::chat::LIMIT {
            self.rows.clear();
            self.scope = Some(scope);
        }
        #[cfg(debug_assertions)]
        {
            self.skipped = 0;
        }
    }
}

struct Feed<'a> {
    app: &'a App,
    names: Names,
    by_id: HashMap<u64, &'a Chat>,
    topics: HashMap<u64, (usize, &'a Chat)>,
    marks: &'a Marks,
    side: bool,
    results: bool,
    filter: Filter,
    #[cfg(debug_assertions)]
    active: bool,
    query: Query,
    intent: Option<Intent>,
    focused: Option<u64>,
}

pub(super) fn date_label(day: u32) -> String {
    if Some(day) == platform::day_number(now()) {
        return tr("Hoje").into();
    }
    let (year, month, date) = (day / 10000, day / 100 % 100, day % 100);
    match moxim::i18n::language() {
        1 => format!("{month:02}/{date:02}/{year}"),
        4 | 5 => format!("{year}/{month:02}/{date:02}"),
        _ => format!("{date:02}/{month:02}/{year}"),
    }
}

fn only_emoji(text: &str) -> bool {
    let mut n = 0;
    for c in text.chars() {
        if c == ' ' || c == '\u{fe0f}' || matches!(c, '\u{1f3fb}'..='\u{1f3ff}') {
            continue;
        }
        if n >= 6 || !emoji::pictograph(c) {
            return false;
        }
        n += 1;
    }
    n > 0
}

fn divider(ui: &Ui, b: Rect, title: &str, unread: bool) {
    let color = if unread { CORAL } else { tones().muted };
    let c = b.center();
    let half = (width(ui, title, BOLD, 11.) * 0.5 + 12.).min(b.width() * 0.45);
    let stroke = if unread {
        glass(CORAL, 140)
    } else {
        tones().line
    };
    line(ui, b.left_center(), c - vec2(half, 0.), stroke);
    line(ui, c + vec2(half, 0.), b.right_center(), stroke);
    middle(ui, c, title, BOLD, 11., color);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Navigate {
    Older,
    Newer,
    First,
    Last,
}
impl App {
    fn scroll_key(&self, ui: &Ui) -> Option<Navigate> {
        if self.dialog.is_some()
            || self.chat_ui.suggesting
            || !self.foreground
            || !ui.is_enabled()
            || ui.memory(|m| m.focused().is_some_and(|id| id != self.compose_id()))
        {
            return None;
        }
        let empty = self
            .drafts
            .get(&self.draft_key())
            .is_none_or(String::is_empty);
        ui.input_mut(|i| {
            if empty && i.consume_key(Modifiers::COMMAND, Key::Home) {
                Some(Navigate::First)
            } else if empty && i.consume_key(Modifiers::COMMAND, Key::End) {
                Some(Navigate::Last)
            } else if i.consume_key(Modifiers::NONE, Key::PageUp) {
                Some(Navigate::Older)
            } else if i.consume_key(Modifiers::NONE, Key::PageDown) {
                Some(Navigate::Newer)
            } else {
                None
            }
        })
    }
    pub(super) fn timeline(
        &mut self,
        ui: &mut Ui,
        b: Rect,
        side: bool,
        room: &str,
        filter: Filter,
    ) {
        if b.height() <= 8. || b.width() <= 8. {
            return;
        }
        let t = self.thread();
        let active = filter == self.chat_ui.filter;
        let navigation = active.then(|| self.scroll_key(ui)).flatten();
        if navigation == Some(Navigate::First) {
            self.chat_ui.limit = platform::peers::chat::LIMIT;
        }
        if navigation.is_some() {
            self.chat_ui.bottom = false;
            self.chat_ui.jump = None;
        }
        let mut cursor = self.chat_ui.cursor.filter(|_| active);
        let mut heights = std::mem::take(self.chat_ui.heights_for(filter));
        let term = if active {
            self.search.as_deref().unwrap_or_default().trim()
        } else {
            ""
        };
        let query = Query::parse(term);
        let results = !term.is_empty() || !matches!(filter, Filter::All | Filter::Topic(_));
        let marks = &self.chat_ui.marks[&t];
        let all = self.thread_messages();
        let names = Names::new(self);
        let by_id = all.iter().map(|m| (m.id, m)).collect::<HashMap<_, _>>();
        let roots = topics::roots(all);
        let topics = topics::index(all, &roots);
        let mut feed = Feed {
            app: self,
            names,
            by_id,
            topics,
            marks,
            side,
            #[cfg(debug_assertions)]
            active,
            filter,
            results,
            query,
            intent: None,
            focused: None,
        };
        let mut selected: Vec<_> = all
            .iter()
            .filter(|m| {
                let (_, raw) = split(&m.text);
                let pass = match filter {
                    Filter::All => results || !roots.contains_key(&m.id),
                    Filter::Topic(id) => m.id == id || roots.get(&m.id) == Some(&id),
                    Filter::Saved => marks.saved.contains(&m.id),
                    Filter::Pinned => m.pinned || marks.pinned.contains(&m.id),
                    Filter::Files => {
                        raw.contains("manga://file/")
                            || peer_rooms::hub::PrivateFile::parse(raw, m.id).is_some()
                            || raw
                                .split_whitespace()
                                .any(|s| s.starts_with("https://") || s.starts_with("http://"))
                    }
                    Filter::Mentions => feed.mentioned(m),
                };
                pass && (term.is_empty()
                    || feed
                        .query
                        .matches(m, self.me, &self.prefs.profile.name, marks))
            })
            .collect();
        let pad = if side { 10. } else { 18. };
        let inner = b.shrink2(vec2(pad, 0.));
        heights.start(egui::epaint::util::hash((
            t,
            inner.width().to_bits(),
            ui.ctx().pixels_per_point().to_bits(),
            side,
            matches!(filter, Filter::Topic(_)),
            &feed.names,
            self.prefs.appearance.reading,
            moxim::i18n::language(),
            platform::day_number(now()),
        )));
        let count = selected.len();
        let hidden = if !results && filter == Filter::All {
            count.saturating_sub(self.chat_ui.limit.max(MAX_CHAT))
        } else {
            0
        };
        if hidden > 0 {
            selected.drain(..hidden);
        }
        if results && !self.chat_ui.ascending {
            selected.reverse()
        }
        let mut list = b;
        if results {
            let txt = if count == 1 {
                tr("1 mensagem").to_owned()
            } else {
                interpolate("{} mensagens", &[&count])
            };
            strong(
                ui,
                pos2(inner.left(), b.top() + 12.),
                &txt,
                12.,
                tones().muted,
            );
            if count > 0 && !side {
                text(
                    ui,
                    pos2(inner.right(), b.top() + 12.),
                    Align2::RIGHT_CENTER,
                    tr("Clique para ir à mensagem"),
                    NORMAL,
                    12.,
                    tones().muted,
                );
            }
            list.min.y += 26.;
        }
        if selected.is_empty() {
            let c = list.center();
            if results || filter != Filter::All {
                glyph(
                    ui,
                    c - vec2(0., 24.),
                    ic::MAGNIFYING_GLASS,
                    31.,
                    tones().dim,
                );
                middle(
                    ui,
                    c + vec2(0., 17.),
                    tr("Nenhum resultado"),
                    BOLD,
                    15.,
                    tones().sub,
                );
            } else if side {
                chat_art(ui, c - vec2(0., 36.));
                middle(
                    ui,
                    c + vec2(0., 29.),
                    tr("Comece a conversa"),
                    HEAVY,
                    16.,
                    tones().fg,
                );
                middle(
                    ui,
                    c + vec2(0., 53.),
                    &fit(
                        ui,
                        tr("Envie uma mensagem para a sala."),
                        inner.width(),
                        NORMAL,
                        12.,
                    ),
                    NORMAL,
                    12.,
                    tones().muted,
                );
            } else {
                welcome(self, ui, inner.with_max_y(list.bottom() - 10.), room, true);
            }
            if cursor.is_some() {
                self.return_to_input();
            }
            *self.chat_ui.heights_for(filter) = heights;
            return;
        }
        // Keep the original at the top if the first reply arrived over a
        // faster link or a different participant's clock is ahead.
        if let Filter::Topic(root) = filter
            && !results
            && let Some(at) = selected.iter().position(|m| m.id == root)
        {
            selected[..=at].rotate_right(1);
        }
        let mut key_jump = None;
        if let Some(cursor) = &mut cursor {
            if cursor.resolve(&selected, results) {
                key_jump = cursor.id;
            }
            feed.focused = cursor.id;
            if list.height() > 100. {
                let row = rect(inner.left(), list.top() + 1., inner.width(), 28.);
                bg(ui, row, 8, accent_surface());
                glyph(
                    ui,
                    row.left_center() + vec2(17., 0.),
                    ic::KEYBOARD,
                    17.,
                    accent_ink(),
                );
                let hints = if side {
                    tr("↑ ↓   Navegar    ·    Esc   Voltar")
                } else {
                    tr(
                        "↑ ↓   Navegar    ·    R   Responder    ·    Q   Citar    ·    +   Reagir    ·    Esc   Voltar",
                    )
                };
                strong(
                    ui,
                    row.left_center() + vec2(34., 0.),
                    &fit(ui, hints, row.width() - 43., BOLD, 12.),
                    12.,
                    accent_ink(),
                );
                list.min.y += 35.;
            }
        }
        let mut child = ui.new_child(UiBuilder::new().id_salt("chat-thread").max_rect(list));
        child.shrink_clip_rect(list);
        let mut older = false;
        let jump = key_jump.or(self.chat_ui.jump.filter(|_| active));
        let over_menu = self.chat_ui.suggesting
            && self
                .chat_ui
                .popup
                .is_some_and(|popup| ui.rect_contains_pointer(popup));
        let scroll = ScrollArea::vertical()
            .scroll_source(egui::scroll_area::ScrollSource {
                mouse_wheel: !over_menu,
                ..Default::default()
            })
            .id_salt(("messages", t, results, filter))
            .auto_shrink([false, false])
            .stick_to_bottom(!results && jump.is_none() && navigation.is_none() && cursor.is_none())
            .animated(!self.chat_ui.bottom && jump.is_none() && navigation.is_none())
            .show(&mut child, |ui| {
                let start = ui.max_rect().top();
                let mut y = start + 5.;
                let mut prior: Option<(Uid, u64)> = None;
                let mut day = 0;
                if hidden > 0 {
                    older = button(
                        ui,
                        rect(inner.left(), y, inner.width(), 32.),
                        "older-messages",
                        ic::ARROW_UP,
                        tr("Carregar anteriores"),
                        Btn::Sub,
                    );
                    y += 40.;
                } else if !side && !results && filter == Filter::All {
                    y += welcome(self, ui, inner.with_min_y(y), room, false);
                }
                for m in &selected {
                    let previous = heights.rows.get(&m.id).filter(|h| h.time == m.time);
                    let current = previous.map_or_else(
                        || platform::day_number(m.time).unwrap_or_default(),
                        |h| h.day,
                    );
                    let unread = !results && marks.unread == Some(m.id);
                    if day != current || unread {
                        let b = rect(inner.left(), y, inner.width(), 29.);
                        if ui.is_rect_visible(b) {
                            let title = if unread {
                                tr("Novas mensagens").to_string()
                            } else {
                                date_label(current)
                            };
                            divider(ui, b, &title, unread);
                        }
                        day = current;
                        y += 29.;
                        prior = None;
                    }
                    let plain = match split(&m.text).0 {
                        None => true,
                        Some(Reference::Thread(id)) => filter == Filter::Topic(id),
                        _ => false,
                    };
                    let joined = !results
                        && prior.is_some_and(|(id, time)| {
                            id == m.author && m.time.abs_diff(time) < 300_000
                        })
                        && plain
                        && !contents(&m.text).1;
                    let start_y = y;
                    let delivery = (m.author == self.me)
                        .then(|| self.group_delivery(m.id))
                        .flatten();
                    let key = egui::epaint::util::hash((
                        &m.text,
                        m.edited,
                        if m.text.contains("<t:") {
                            now() / 10000
                        } else {
                            0
                        },
                        joined,
                        m.reactions.len(),
                        delivery,
                        marks.revealed.get(&m.id),
                        feed.topics.contains_key(&m.id) && filter != Filter::Topic(m.id),
                        if m.text.contains("manga://file/") {
                            self.chat_ui.files.revision
                        } else {
                            0
                        },
                    ));
                    if let Some(old) = previous.filter(|h| h.key == key)
                        && (y > ui.clip_rect().bottom() + 4.
                            || y + old.height < ui.clip_rect().top() - 4.)
                    {
                        y += old.height;
                        #[cfg(debug_assertions)]
                        {
                            heights.skipped += 1;
                        }
                    } else {
                        let height = feed.row(ui, inner, y, m, joined, delivery);
                        heights.rows.insert(
                            m.id,
                            Measurement {
                                time: m.time,
                                day: current,
                                key,
                                height,
                            },
                        );
                        y += height;
                    }
                    if jump == Some(m.id) {
                        ui.scroll_to_rect(
                            rect(
                                inner.left(),
                                start_y,
                                10.,
                                (y - start_y).min(list.height() * 0.7),
                            ),
                            Some(Align::Center),
                        );
                    }
                    prior = Some((m.author, m.time));
                }
                ui.set_min_height((y - start + 7.).max(1.));
                if let Some(key) = navigation {
                    let stride = (list.height() * 0.84).max(1.);
                    let next = match key {
                        Navigate::First => start,
                        Navigate::Last => y + 6.,
                        Navigate::Older => list.top() - stride,
                        Navigate::Newer => list.top() + stride,
                    };
                    ui.scroll_to_rect(rect(inner.left(), next, 1., 1.), Some(Align::TOP));
                } else if active && self.chat_ui.bottom && !results {
                    ui.scroll_to_rect(rect(inner.left(), y + 6., 1., 1.), Some(Align::BOTTOM));
                }
            });
        let distance =
            scroll.content_size.y - scroll.inner_rect.height() - scroll.state.clamped_offset().y;
        let away = distance > 22.;
        #[cfg(debug_assertions)]
        let keyboard_position = scroll.state.clamped_offset().y;
        if navigation == Some(Navigate::Older)
            && hidden > 0
            && scroll.state.clamped_offset().y <= 1.
        {
            older = true;
        }
        if results
            && ui.input(|i| i.key_pressed(Key::Enter))
            && self.dialog.is_none()
            && !ui.memory(|mem| mem.has_focus(self.compose_id()))
        {
            feed.intent = Some(Intent::Jump(selected[0].id));
        }
        let next = if older {
            selected.first().map(|m| m.id)
        } else {
            None
        };
        let mut go_bottom = false;
        let mut mark_all = false;
        if away && !results {
            let button_rect = square(pos2(list.right() - 30., list.bottom() - 24.), 34.);
            ui.painter()
                .circle_filled(button_rect.center(), 18., tones().panel);
            border(ui, button_rect, 17, rim());
            go_bottom = icon_btn(
                ui,
                button_rect,
                "last-message",
                ic::ARROW_LINE_DOWN,
                tr("Ir para o fim"),
                tones().fg,
            );
        }
        let topic_update = (filter == Filter::All && !marks.manual_unread)
            .then(|| {
                marks
                    .activity
                    .iter()
                    .filter(|(root, _)| feed.topics.contains_key(root))
                    .filter_map(|(_, id)| feed.by_id.get(id))
                    .min_by_key(|m| m.time)
                    .map(|m| m.id)
            })
            .flatten();
        let away_unread = marks
            .unread
            .filter(|_| marks.manual_unread || marks.away && away && self.unread_count(t) > 0);
        if !results
            && let Some(id) = away_unread.or(topic_update)
            && feed.by_id.contains_key(&id)
        {
            let b = rect(inner.left(), list.top() + 4., inner.width(), 30.);
            bg(ui, b, 8, accent_fill());
            let hit = action(ui, b.with_max_x(b.right() - 36.), "new-messages");
            strong(
                ui,
                b.left_center() + vec2(10., 0.),
                &fit(
                    ui,
                    if Some(id) == topic_update {
                        tr("Novas respostas em tópicos")
                    } else if marks.manual_unread {
                        tr("Marcada como não lida")
                    } else {
                        tr("Novas mensagens")
                    },
                    b.width() - 53.,
                    BOLD,
                    12.,
                ),
                12.,
                tones().fg,
            );
            if tip(hit, tr("Ir à primeira não lida")).clicked() {
                feed.intent = Some(Intent::Jump(id))
            }
            if icon_btn(
                ui,
                square(b.right_center() - vec2(16., 0.), 25.),
                "read-to-end",
                ic::CHECKS,
                tr("Marcar como lida"),
                tones().fg,
            ) {
                mark_all = true
            }
        }
        let intent = feed.intent;
        *self.chat_ui.heights_for(filter) = heights;
        if !active {
            if older || mark_all || go_bottom || intent.is_some() {
                self.focus_pane(filter);
                if older {
                    self.chat_ui.limit = platform::peers::chat::LIMIT;
                    self.chat_ui.jump = next;
                }
                if mark_all {
                    self.read_to_end();
                }
                if go_bottom {
                    self.scroll_to_latest();
                }
                if let Some(intent) = intent {
                    self.chat_intent(ui.ctx(), intent);
                }
            }
            return;
        }
        self.chat_ui.cursor = cursor;
        #[cfg(debug_assertions)]
        {
            self.chat_ui.qa_scroll = keyboard_position;
        }
        if !results && filter == Filter::All {
            let marks = self.chat_ui.marks.entry(t).or_default();
            let was_away = marks.away;
            marks.away = away;
            if !away
                && self.chat_ui.jump.is_none()
                && self.foreground
                && self.window_focused
                && self.dialog.is_none()
            {
                if was_away && marks.pending.is_empty() {
                    marks.unread = None;
                }
                self.acknowledge_view(t, None);
            }
        } else if !results && let Filter::Topic(root) = filter {
            self.chat_ui.topic_away = away;
            if !away && self.foreground && self.window_focused && self.dialog.is_none() {
                self.acknowledge_view(t, Some(root));
            }
        }
        self.chat_ui.jump = next;
        if next.is_some() {
            self.chat_ui.limit = self.chat_ui.limit.max(MAX_CHAT) + MAX_CHAT;
        }
        self.chat_ui.bottom = false;
        if mark_all {
            self.read_to_end()
        } else if go_bottom {
            self.scroll_to_latest()
        }
        if let Some(intent) = intent {
            self.chat_intent(ui.ctx(), intent)
        }
    }
}

impl Feed<'_> {
    fn marker(&mut self, ui: &Ui, p: Pos2, m: &Chat) {
        let id = m.id;
        if let Some(&when) = self.marks.reminders.get(&id) {
            let due = self.marks.due.contains(&id);
            let mut label = timestamp::deadline(when).unwrap_or_default();
            if due {
                label = interpolate("Pendente · {}", &[&label]);
            }
            #[cfg(debug_assertions)]
            qa::target("reminder-marker", p);
            let control = action(ui, square(p, 16.), ("marker", id));
            solid(
                ui,
                p,
                ic::CLOCK,
                13.,
                if due || control.hovered() {
                    GOLD
                } else {
                    accent_ink()
                },
            );
            if tip(control, &label).clicked() {
                self.intent = Some(Intent::Remind(id));
            }
        } else {
            let (icon, label) = if m.pinned {
                (ic::PUSH_PIN_SIMPLE, tr("Fixada no canal"))
            } else if self.marks.pinned.contains(&id) {
                (ic::PUSH_PIN, tr("Fixada para mim"))
            } else {
                (ic::BOOKMARK_SIMPLE, tr("Mensagens salvas"))
            };
            solid(ui, p, icon, 13., GOLD);
            tip(
                ui.interact(
                    square(p, 16.),
                    ui.scope_id().with(("marker", id)),
                    Sense::hover(),
                ),
                label,
            );
        }
    }

    fn mentioned(&self, m: &Chat) -> bool {
        let (reference, raw) = split(&m.text);
        m.author != self.app.me
            && (mentions(raw, &self.app.prefs.profile.name, self.app.me)
                || !self.app.prefs.appearance.reading.ignore_broadcast
                    && audience(self.app.thread(), m).is_some()
                || reference.and_then(Reference::ping).is_some_and(|id| {
                    self.by_id
                        .get(&id)
                        .is_some_and(|other| other.author == self.app.me)
                }))
    }

    fn row(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        y: f32,
        m: &Chat,
        joined: bool,
        delivery: Option<(usize, usize)>,
    ) -> f32 {
        let side = self.side;
        let reading = self.app.prefs.appearance.reading;
        let clock_w = if side { 34. } else { 44. };
        let compact = reading.compact && area.width() >= 217.;
        let compact_font = if side { 12. } else { 13.5 };
        let author_width = if compact {
            width(ui, &m.profile.name, HEAVY, compact_font).min(area.width() * 0.21)
        } else {
            0.
        };
        let (reference, silent, body) = contents(&m.text);
        let marker_width = if m.pinned
            || self.marks.pinned.contains(&m.id)
            || self.marks.saved.contains(&m.id)
            || self.marks.reminders.contains_key(&m.id)
        {
            17.
        } else {
            0.
        };
        let indent = if compact {
            clock_w + author_width + marker_width + 10. + if silent { 17. } else { 0. }
        } else if side {
            38.
        } else {
            53.
        };
        let x = area.left() + indent;
        let w = (area.right() - x - 2.).max(38.);
        let size = reading.size(side);
        let id = m.id;
        let reference = reference.filter(|r| self.filter != Filter::Topic(r.id()));
        let poll = Poll::parse(body);
        let file = peer_rooms::attachment::Info::parse(body);
        let private = if self.app.thread().private() {
            peer_rooms::hub::PrivateFile::parse(body, id)
        } else {
            None
        };
        let content = if private.is_some() {
            ""
        } else {
            file.as_ref().map_or_else(
                || poll.as_ref().map_or(body, |p| p.question),
                |(caption, _)| *caption,
            )
        };
        let (content, stamp) = if poll.is_none() {
            stickers::split(content)
        } else {
            (content, None)
        };
        let revealed = self.marks.file_revealed(id);
        let size =
            if !reading.small_emoji && file.is_none() && poll.is_none() && only_emoji(content) {
                if side { 25. } else { 34. }
            } else {
                size
            };
        let mut document = Document::for_row(
            content,
            size,
            w - 12.,
            &self.names,
            self.marks.disclosure(id),
            m.edited,
            audience(self.app.thread(), m),
        );
        self.query.highlight(&mut document.job);
        let galley = ui.painter().layout_job(std::mem::take(&mut document.job));
        let gap = if joined {
            2.
        } else if compact {
            (f32::from(reading.gap) * 0.5).max(3.)
        } else {
            f32::from(reading.gap).max(6.)
        };
        let header = if joined || compact { 0. } else { 22. };
        let quote = if reference.is_some() { 23. } else { 0. };
        let code_padding = if !document.blocks.is_empty() { 14. } else { 0. };
        let reaction_cols = ((w + 4.) / PILL_STEP).floor().max(1.) as usize;
        let reacts = if let Some(p) = &poll {
            p.options.len() as f32 * 35. + 32.
        } else {
            m.reactions.len().div_ceil(reaction_cols) as f32 * REACTION_LINE
        };
        let children = self.topics.get(&id).map_or(0, |v| v.0);
        let topic = if children > 0 && self.filter != Filter::Topic(id) {
            31.
        } else {
            0.
        };
        let file_height = if private.is_some() {
            70.
        } else {
            file.as_ref()
                .map_or(0., |(_, info)| self.app.file_height(id, info, revealed, w))
        };
        let text_height = if content.is_empty() {
            0.
        } else {
            galley.size().y + code_padding + 3.
        };
        let sticker_height = if stamp.is_some() {
            w.min(if side { 104. } else { 154. }) + 4.
        } else {
            0.
        };
        // Reserve the avatar's full diameter even with a small font or a
        // single short line. Keep hit testing and painting on the same bounds.
        let face = !joined && !compact;
        let inset = if face { 5. } else { 1. };
        let pending = delivery.filter(|(received, total)| received < total);
        let receipt_height = if pending.is_some() { 21. } else { 0. };
        let content_height =
            header + text_height + sticker_height + file_height + reacts + topic + receipt_height;
        let height = gap + quote + content_height.max(if face { 40. } else { 0. }) + inset;
        let row = rect(
            area.left() - 7.,
            y + gap - inset,
            area.width() + 14.,
            height - gap + inset,
        );
        if !ui.is_rect_visible(row) {
            return height;
        }
        let hot = ui.rect_contains_pointer(row)
            && !self
                .app
                .chat_ui
                .popup
                .is_some_and(|menu| ui.rect_contains_pointer(menu));
        let marked = self.mentioned(m);
        let pinned = m.pinned || self.marks.pinned.contains(&id);
        let flash = self
            .app
            .chat_ui
            .flash
            .is_some_and(|(k, at)| k == id && at.elapsed() < Duration::from_millis(1600));
        if flash {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        if hot || marked || flash || pinned {
            let fill = if marked {
                glass(GOLD, if hot { 38 } else { 21 })
            } else if flash {
                glass(accent(), 61)
            } else if hot {
                glass(tones().over, 152)
            } else {
                glass(accent(), 17)
            };
            bg(ui, row, 6, fill);
            if marked || pinned || flash {
                bg(
                    ui,
                    row.with_max_x(row.left() + 3.),
                    2,
                    if marked { GOLD } else { accent() },
                );
            }
        }
        let focused = self.focused == Some(id);
        if focused {
            border(ui, row, 6, accent_ink());
        }
        let hit = action(ui, row, ("msg", id));
        if focused && self.app.dialog.is_none() && ui.is_enabled() {
            hit.request_focus();
        }
        #[cfg(debug_assertions)]
        qa::target(
            if self.active {
                "visible-message"
            } else {
                "other-message"
            },
            pos2(area.right() - 7., row.intersect(ui.clip_rect()).center().y),
        );
        hit.widget_info(|| {
            WidgetInfo::labeled(
                Role::Button,
                ui.is_enabled(),
                format!("{} · {}", m.profile.name, galley.text()),
            )
        });
        if hit.clicked() && ui.input(|i| i.modifiers.alt) {
            self.intent = Some(Intent::Mark(id));
        } else if hit.clicked() && self.results {
            self.intent = Some(Intent::Jump(id));
        } else if hit.secondary_clicked() || hit.clicked() {
            // The selectable text, avatar and inline controls consume their
            // own clicks. Keep the empty row area usable on touchscreens.
            self.intent = Some(Intent::Menu(id));
        }
        let mut top = y + gap;
        if let Some(reference) = reference {
            let target = reference.id();
            let q = rect(x - 22., top - 2., w + 22., 21.);
            let link = action(ui, q, ("quote", id));
            let col = if link.hovered() {
                accent_ink()
            } else {
                tones().muted
            };
            line(ui, pos2(x - 26., top + 16.), pos2(x - 26., top + 8.), col);
            line(ui, pos2(x - 26., top + 8.), pos2(x - 9., top + 8.), col);
            let preview = self.by_id.get(&target).map_or_else(
                || tr("Mensagem indisponível.").to_string(),
                |other| format!("{}   {}", other.profile.name, short_text(other)),
            );
            if link.clicked() {
                self.intent = Some(if self.results {
                    Intent::Topic(id)
                } else {
                    Intent::Jump(target)
                });
            }
            let txt = if matches!(reference, Reference::Thread(_)) {
                format!("{} · {preview}", tr("Tópico"))
            } else {
                preview
            };
            label(
                ui,
                pos2(x, top + 8.),
                &fit(ui, &txt, w, NORMAL, 12.),
                12.,
                col,
            );
            tip(link, tr("Ir à mensagem"));
            top += quote;
        }
        let clock = platform::formatted_time(m.time);
        let quiet_icon = |ui: &Ui, c: Pos2| {
            glyph(ui, c, ic::BELL_SLASH, 14., tones().muted);
            tip(
                ui.interact(
                    square(c, 16.),
                    ui.scope_id().with(("silent", id)),
                    Sense::hover(),
                ),
                tr("Enviada sem som"),
            );
        };
        if compact {
            let pos = top + (size * 0.68).clamp(9., 16.);
            label(
                ui,
                pos2(area.left(), pos),
                &clock,
                if side { 9. } else { 10.5 },
                tones().muted,
            );
            let name = fit(ui, &m.profile.name, author_width + 0.5, HEAVY, compact_font);
            let title = text(
                ui,
                pos2(area.left() + clock_w, pos),
                Align2::LEFT_CENTER,
                &name,
                HEAVY,
                compact_font,
                accent_ink(),
            );
            if tip(action(ui, title, ("author", id)), &m.profile.name).clicked() {
                self.intent = Some(Intent::Follow(id, Target::User(m.author)));
            }
            if marker_width > 0. {
                self.marker(ui, pos2(x - 14., pos), m);
            }
            if silent {
                quiet_icon(ui, pos2(x - 14. - marker_width, pos));
            }
        } else if !joined {
            let c = pos2(area.left() + if side { 14.5 } else { 19. }, top + 20.);
            let diameter = if side { 29. } else { 38. };
            self.app
                .member_avatar(ui, c, diameter, m.author, m.profile.avatar);
            let face = action(ui, square(c, diameter), ("face", id));
            if tip(face, tr("Ver perfil")).clicked() {
                self.intent = Some(Intent::Follow(id, Target::User(m.author)))
            }
            let title_space = (w - 53. - marker_width - if silent { 17. } else { 0. }).max(29.);
            let name_size = if side { 13. } else { 14.5 };
            let name = fit(ui, &m.profile.name, title_space, HEAVY, name_size);
            let title = text(
                ui,
                pos2(x, top + 8.),
                Align2::LEFT_CENTER,
                &name,
                HEAVY,
                name_size,
                accent_ink(),
            );
            if tip(action(ui, title, ("author", id)), tr("Ver perfil")).clicked() {
                self.intent = Some(Intent::Follow(id, Target::User(m.author)))
            }
            let time = label(
                ui,
                pos2(title.right() + 8., top + 9.),
                &clock,
                11.,
                tones().muted,
            );
            if marker_width > 0. {
                self.marker(ui, time.right_center() + vec2(13., 0.), m);
            }
            if silent {
                quiet_icon(ui, time.right_center() + vec2(13. + marker_width, 0.));
            }
            top += header;
        } else if hot {
            middle(
                ui,
                pos2(area.left() + indent * 0.42, top + 10.),
                &clock,
                NORMAL,
                if side { 9. } else { 10. },
                tones().muted,
            );
        }
        if !content.is_empty() {
            let text_y = top + code_padding * 0.5;
            let line_x = if document.quoted || !document.blocks.is_empty() {
                x + 9.
            } else {
                x
            };
            if document.quoted {
                bg(ui, rect(x, top, 3., galley.size().y), 2, tones().dim);
            }
            for (index, code) in document.blocks.iter().enumerate() {
                let y_for = |i| galley.pos_from_cursor(egui::text::CCursor::new(i));
                let first_y = y_for(code.span.start).top();
                let last_y = y_for(code.span.end.saturating_sub(1)).bottom();
                let margin = if code.span.start == 0 { 6. } else { 2. };
                let block = rect(
                    x,
                    text_y + first_y - margin,
                    w.min(620.),
                    (last_y - first_y + margin + 3.).max(26.),
                );
                bg(ui, block, 7, tones().base);
                border(ui, block, 7, tones().line);
                let b = square(block.right_top() + vec2(-16., 14.), 24.);
                #[cfg(debug_assertions)]
                qa::target("copy-block", b.center());
                let hint = if code.lang.is_empty() || code.lang.len() > 16 {
                    tr("Copiar código").to_owned()
                } else {
                    format!("{} · {}", tr("Copiar código"), code.lang)
                };
                if icon_btn(
                    ui,
                    b,
                    &format!("copy-code-{id}-{index}"),
                    ic::COPY,
                    &hint,
                    tones().sub,
                ) {
                    self.intent = Some(Intent::CopyCode(code.source.clone()));
                }
            }
            let origin = pos2(line_x, text_y);
            if content.contains(":R>") && content.contains("<t:") {
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            }
            #[cfg(debug_assertions)]
            for (n, i) in document.hidden_spans().enumerate() {
                let cursor = galley.pos_from_cursor(egui::text::CCursor::new(i));
                qa::target(
                    format!("text-spoiler-{n}"),
                    origin + cursor.center().to_vec2(),
                );
            }
            #[cfg(debug_assertions)]
            if let Some(i) = document.web_link() {
                let cursor = galley.pos_from_cursor(egui::text::CCursor::new(i));
                qa::target(
                    "web-destination",
                    origin + cursor.center().to_vec2() + vec2(4., 0.),
                );
            }
            #[cfg(debug_assertions)]
            if let Some(i) = document.message_link() {
                let cursor = galley.pos_from_cursor(egui::text::CCursor::new(i));
                qa::target(
                    "message-link",
                    origin + cursor.center().to_vec2() + vec2(4., 0.),
                );
            }
            #[cfg(debug_assertions)]
            if let Some(i) = document.timestamp() {
                let cursor = galley.pos_from_cursor(egui::text::CCursor::new(i));
                qa::target(
                    "timestamp",
                    origin + cursor.center().to_vec2() + vec2(4., 0.),
                );
            }
            let label_box = Rect::from_min_size(origin, galley.size());
            let mut edit = ui.new_child(UiBuilder::new().id_salt(("rich", id)).max_rect(label_box));
            let label = edit.add(
                egui::Label::new(galley.clone())
                    .selectable(true)
                    .sense(Sense::click()),
            );
            let pointed = label
                .hover_pos()
                .or_else(|| label.interact_pointer_pos())
                .and_then(|point| {
                    let rel = point - origin;
                    if !galley.rows.iter().any(|r| r.rect().contains(rel.to_pos2())) {
                        return None;
                    }
                    let index = galley.cursor_from_pos(rel).index.0;
                    document
                        .at(index)
                        .or_else(|| index.checked_sub(1).and_then(|i| document.at(i)))
                        .cloned()
                });
            if label.secondary_clicked() {
                self.intent = Some(Intent::Menu(id));
            } else if label.clicked() && ui.input(|i| i.modifiers.alt) {
                self.intent = Some(Intent::Mark(id));
            } else if label.clicked() {
                if let Some(t) = pointed.clone() {
                    self.intent = Some(Intent::Follow(id, t))
                } else if self.results {
                    self.intent = Some(Intent::Jump(id))
                }
            }
            if let Some(target) = pointed {
                let hint = match &target {
                    Target::Link(url) | Target::Time(_, url) => url,
                    Target::Reveal(_) => tr("Revelar spoiler"),
                    Target::Hide => tr("Ocultar spoiler"),
                    Target::Channel(_) => tr("Canal"),
                    Target::User(_) => tr("Ver perfil"),
                    Target::Jump(_) => tr("Ir à mensagem"),
                };
                tip(label.on_hover_cursor(CursorIcon::PointingHand), hint);
            }
            top += text_height;
        }
        if let Some(i) = stamp {
            let size = sticker_height - 4.;
            let tile = rect(x, top, size, size);
            stickers::draw(ui, tile, i);
            let hit = ui.interact(
                tile,
                ui.scope_id().with(("chat-sticker", id)),
                Sense::hover(),
            );
            let title = stickers::name(i);
            hit.widget_info(|| WidgetInfo::labeled(Role::Image, ui.is_enabled(), title));
            tip(hit, title);
            if m.edited && content.is_empty() && w > size + 80. {
                label(
                    ui,
                    tile.right_bottom() + vec2(5., -10.),
                    tr("(editada)"),
                    11.,
                    tones().muted,
                );
            }
            top += sticker_height;
        }
        if let Some(private) = &private {
            if self
                .app
                .private_card(ui, rect(x, top, w, file_height), m, private)
            {
                self.intent = Some(Intent::PrivateFile(m.author, id));
            }
            top += file_height;
        }
        let mut spoiler = document.spoiler;
        if let Some((_, info)) = &file {
            spoiler |= info.spoiler;
            if let Some(intent) =
                self.app
                    .file_card(ui, rect(x, top, w, file_height), m, info, revealed)
            {
                self.intent = Some(intent);
            }
            top += file_height;
        }
        if let Some(p) = &poll {
            spoiler |= p.options.iter().any(|s| s.contains("||"));
            self.poll(ui, rect(x, top, w, reacts), m, p);
        } else {
            self.reactions(ui, rect(x, top, w, reacts), m, reaction_cols);
        }
        if topic > 0. {
            let target = rect(x, top + reacts, w.min(490.), 27.);
            #[cfg(debug_assertions)]
            qa::target("open-topic", target.center());
            let a = action(ui, target, ("topic", id));
            bg(
                ui,
                target,
                7,
                if a.hovered() {
                    tones().over
                } else {
                    tones().field
                },
            );
            glyph(
                ui,
                target.left_center() + vec2(14., 0.),
                ic::CHATS_CIRCLE,
                17.,
                accent_ink(),
            );
            let fresh = self.marks.activity.contains_key(&id);
            let s = if children == 1 {
                tr("1 resposta").to_owned()
            } else {
                interpolate("{} respostas", &[&children])
            };
            let title_w = width(ui, &s, BOLD, 12.).min(130.);
            if target.width() > title_w + 143.
                && let Some((_, last)) = self.topics.get(&id)
            {
                let p = target.left_center() + vec2(41. + title_w, 0.);
                let preview = format!("{}  ·  {}", last.profile.name, short_text(last));
                label(
                    ui,
                    p,
                    &fit(ui, &preview, target.width() - title_w - 68., NORMAL, 12.),
                    12.,
                    tones().sub,
                );
            }
            if fresh {
                ui.painter()
                    .circle_filled(target.left_center() + vec2(7., -8.), 4., CORAL);
            }
            strong(
                ui,
                target.left_center() + vec2(28., 0.),
                &fit(ui, &s, (target.width() - 50.).min(130.), BOLD, 12.),
                12.,
                accent_ink(),
            );
            glyph(
                ui,
                target.right_center() - vec2(14., 0.),
                ic::CARET_RIGHT,
                15.,
                tones().muted,
            );
            a.widget_info(|| {
                WidgetInfo::labeled(
                    Role::Button,
                    ui.is_enabled(),
                    format!("{} · {s}", tr("Abrir tópico")),
                )
            });
            if tip(a, tr("Abrir tópico")).clicked() {
                self.intent = Some(Intent::Topic(id))
            }
        }
        if let Some((received, total)) = pending {
            let status = if received == 0 {
                tr("Entrega pendente").to_string()
            } else {
                interpolate("Entregue a {} de {}", &[&received, &total])
            };
            let p = pos2(x, top + reacts + topic + 10.);
            glyph(ui, p + vec2(7., 0.), ic::CLOCK, 14., tones().muted);
            let b = label(
                ui,
                p + vec2(20., 0.),
                &fit(ui, &status, w - 22., NORMAL, 11.5),
                11.5,
                tones().muted,
            );
            tip(
                ui.interact(b, ui.scope_id().with(("delivery", id)), Sense::hover()),
                tr(
                    "Quem estiver offline receberá a mensagem ao se conectar a alguém com uma cópia.",
                ),
            );
        }
        if hot || focused || hit.has_focus() {
            self.actions(ui, row, m, spoiler && self.marks.revealed.contains_key(&id));
        }
        height
    }
}
