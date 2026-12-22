//! Local navigation and cross-channel search. Opening a search result in
//! voice chat must never connect audio or interrupt an existing call.
use super::{model::*, *};
use crate::ui::dialogs::tabs;
use std::{cmp::Reverse, thread::JoinHandle};

const REMINDERS: usize = 7;

type History = Vec<(Uid, Vec<Chat>)>;

#[derive(Default)]
pub(in crate::ui) struct Finder {
    loading: Option<JoinHandle<Option<History>>>,
    history: Option<History>,
    tab: usize,
    query: String,
    private: bool,
    focus: bool,
    selection: usize,
    results: Vec<Hit>,
    messages: Vec<Found>,
    parsed: Query,
    revision: u64,
    filter: usize,
    picker: Option<Box<filters::Picker>>,
    ascending: bool,
}

/// Keep only identities, never thousands of user-visible strings. Resolve
/// the excerpt and Markdown only for rows in the scroll viewport.
struct Found {
    thread: Thread,
    id: u64,
    display: u64,
    time: u64,
}

struct Hit {
    thread: Thread,
    id: Option<u64>,
    time: u64,
    title: String,
    preview: String,
    icon: &'static str,
    unread: u32,
}

impl App {
    pub(in crate::ui) fn cycle_chats(&mut self, backwards: bool, unread_only: bool) {
        let current = self.thread();
        let mut items = Vec::new();
        for kind in [Kind::Voice, Kind::Text] {
            for room in self.rooms.iter().filter(|r| r.kind == kind) {
                items.push((
                    Thread::Room(room.id),
                    self.unread.get(&room.id).copied().unwrap_or_default(),
                ));
            }
        }
        let mut directs = self
            .local_threads()
            .filter(|(id, ..)| !self.hidden_chat(*id))
            .filter(|(id, _, rows, _)| !rows.is_empty() || self.has_draft(*id) || current == *id)
            .collect::<Vec<_>>();
        directs.sort_by_key(|(_, _, rows, _)| Reverse(rows.last().map_or(0, |m| m.time)));
        items.extend(directs.into_iter().map(|(id, _, _, count)| (id, count)));
        if backwards {
            items.reverse();
        }
        let skip = items
            .iter()
            .position(|(t, _)| *t == current)
            .map_or(0, |at| at + 1);
        let target = items[skip..]
            .iter()
            .chain(&items[..skip])
            .find_map(|&(thread, unread)| {
                (thread != current && (!unread_only || unread > 0)).then_some(thread)
            });
        if let Some(t) = target {
            self.browse_chat(t, None);
        } else if unread_only {
            self.notify(tr("Nenhuma outra conversa não lida."));
        }
    }

    pub(in crate::ui) fn open_unread(&mut self, ctx: &Context) {
        self.inbox_filter(ctx, 6)
    }
    pub(in crate::ui) fn open_reminders(&mut self, ctx: &Context) {
        self.inbox_filter(ctx, REMINDERS)
    }
    fn inbox_filter(&mut self, ctx: &Context, filter: usize) {
        let mut finder = Finder {
            tab: 1,
            filter,
            ascending: filter == REMINDERS,
            focus: true,
            private: self.inbox.open.is_some(),
            ..Default::default()
        };
        finder.refresh(self, ctx);
        self.chat_panel(Panel::Find(Box::new(finder)));
    }
    pub(in crate::ui) fn open_finder(&mut self, ctx: &Context, quick: bool) {
        let mut finder = Finder {
            tab: usize::from(!quick),
            query: if quick {
                String::new()
            } else {
                self.search.clone().unwrap_or_default()
            },
            focus: true,
            ..Default::default()
        };
        if !quick {
            finder.refresh(self, ctx);
        }
        self.chat_panel(Panel::Find(Box::new(finder)));
    }

    pub(in crate::ui) fn browse_chat(&mut self, thread: Thread, jump: Option<u64>) {
        self.hub.open = false;
        self.chat_ui.browse = None;
        match thread {
            Thread::Direct(_) | Thread::Group(_) => {
                self.open_private(thread);
                if self.inbox.open != Some(thread) {
                    self.notify(tr("Participante desconectado."));
                    return;
                }
            }
            Thread::Room(room) => {
                let Some(kind) = self.channel(room).map(|r| r.kind) else {
                    self.notify(tr("Canal indisponível."));
                    return;
                };
                self.close_inbox();
                self.members_open = false;
                self.chat_ui.expanded = (kind == Kind::Voice).then_some(room);
                if self.focus != room {
                    self.chat_ui.browse =
                        jump.map(|id| (room, travel::Destination::Message(id), Instant::now()));
                    self.send(Client::Browse { room });
                    return;
                }
            }
        }
        self.end_search();
        if let Some(id) = jump {
            self.jump_to(id);
        } else {
            self.chat_ui.focus = true;
        }
    }
}

impl Finder {
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn observation(&self) -> (usize, bool) {
        (self.count(), self.private)
    }

    fn count(&self) -> usize {
        if self.tab == 0 {
            self.results.len()
        } else {
            self.messages.len()
        }
    }

    fn describe(&self, app: &App, item: &Found) -> Option<Hit> {
        let (title, rows, icon) = match item.thread {
            Thread::Room(id) => {
                let source = app.channel(id)?;
                let rows = if app.focus == id {
                    &app.messages
                } else {
                    self.history
                        .as_ref()?
                        .iter()
                        .find(|(k, _)| *k == id)
                        .map_or(&[][..], |(_, rows)| rows.as_slice())
                };
                let icon = if source.kind == Kind::Voice {
                    ic::SPEAKER_HIGH
                } else {
                    ic::HASH
                };
                (&source.name, rows, icon)
            }
            other => {
                let (_, profile, rows, _) = app.local_threads().find(|(t, ..)| *t == other)?;
                let icon = if matches!(other, Thread::Group(_)) {
                    ic::USERS_THREE
                } else {
                    ic::LOCK_SIMPLE
                };
                (&profile.name, rows, icon)
            }
        };
        let Some(selected) = rows.iter().rev().find(|m| m.id == item.display) else {
            return self.reminders().then(|| Hit {
                thread: item.thread,
                id: None,
                time: item.time,
                title: title.to_owned(),
                preview: tr("A mensagem original não está mais disponível.").into(),
                icon,
                unread: 0,
            });
        };
        Some(Hit {
            thread: item.thread,
            id: Some(item.id),
            time: item.time,
            title: match item.thread {
                Thread::Direct(sender)
                    if sender == selected.author && title == &selected.profile.name =>
                {
                    title.to_owned()
                }
                _ => format!("{title}   ·   {}", selected.profile.name),
            },
            preview: self.parsed.excerpt(selected),
            icon,
            unread: 0,
        })
    }

    fn refresh(&mut self, app: &App, ctx: &Context) {
        if self.loading.is_some() {
            return;
        }
        self.history = None;
        self.results.clear();
        self.messages.clear();
        let Some(rx) = app.mesh.as_ref().and_then(|m| m.chat_history().ok()) else {
            return;
        };
        let ctx = ctx.clone();
        self.loading = std::thread::Builder::new()
            .name("chat-search".into())
            .spawn(move || {
                let rows = rx
                    .recv_timeout(Duration::from_secs(4))
                    .ok()
                    .map(|s| s.messages());
                ctx.request_repaint();
                rows
            })
            .ok();
    }

    fn quick(&mut self, app: &App) {
        let term = self.query.trim();
        if let Some((link, "")) = permalink::MessageLink::parse(term) {
            if let Some(thread) = link.destination(app) {
                let name = match thread {
                    Thread::Room(id) => app.channel(id).map(|r| &r.name),
                    _ => app.direct_profile().map(|p| &p.name),
                };
                if let Some(name) = name {
                    self.results.push(Hit {
                        thread,
                        time: 0,
                        id: Some(link.id),
                        icon: ic::LINK,
                        title: name.clone(),
                        preview: tr("Ir à mensagem").into(),
                        unread: 0,
                    });
                }
            }
            return;
        }
        let key = folded(term.trim_start_matches(['#', '@']));
        if !term.starts_with('@') {
            for r in &app.rooms {
                if !folded(&r.name).contains(&key) {
                    continue;
                }
                let t = Thread::Room(r.id);
                let preview = if app.has_draft(t) {
                    tr("Rascunho")
                } else if r.kind == Kind::Voice {
                    tr("Abrir chat sem entrar na voz")
                } else {
                    tr("Canal de texto")
                };
                self.results.push(Hit {
                    thread: t,
                    time: 0,
                    id: None,
                    icon: if r.kind == Kind::Voice {
                        ic::SPEAKER_HIGH
                    } else {
                        ic::HASH
                    },
                    title: r.name.clone(),
                    preview: preview.into(),
                    unread: app.unread.get(&r.id).copied().unwrap_or_default(),
                });
            }
        }
        if !term.starts_with('#') {
            for (id, profile, messages, unread) in app.local_threads() {
                if (key.is_empty() && app.hidden_chat(id)) || !folded(&profile.name).contains(&key)
                {
                    continue;
                }
                let t = id;
                let preview = if app.has_draft(t) {
                    tr("Rascunho")
                } else if app.can_send_to(t) {
                    tr("Mensagens diretas")
                } else {
                    tr("Offline")
                };
                self.results.push(Hit {
                    thread: t,
                    time: messages.last().map_or(0, |m| m.time),
                    id: None,
                    icon: if matches!(t, Thread::Group(_)) {
                        ic::USERS_THREE
                    } else {
                        ic::AT
                    },
                    title: profile.name.clone(),
                    preview: preview.into(),
                    unread,
                });
            }
        }
        self.results.sort_by_cached_key(|h| {
            (
                !folded(&h.title).starts_with(&key),
                h.unread == 0,
                !app.is_favorite(h.thread),
                h.thread == app.thread(),
                Reverse(h.time),
            )
        });
    }

    fn collect(&mut self, app: &App) {
        self.selection = 0;
        self.revision = app.chat_ui.revision;
        self.results.clear();
        self.messages.clear();
        if self.tab == 0 {
            self.quick(app);
            return;
        }
        self.parsed = Query::server(&self.query);
        let query = &self.parsed;
        let empty = Marks::default();
        let results = &mut self.messages;
        let filter = self.filter;
        let mut add = |thread: Thread, title: &str, rows: &[Chat]| {
            if !query.includes(title) {
                return;
            }
            let marks = app.chat_ui.marks.get(&thread).unwrap_or(&empty);
            let name = &app.prefs.profile.name;
            let mut seen = std::collections::HashSet::new();
            let roots = if filter == 5 {
                topics::roots(rows)
            } else {
                Default::default()
            };
            for row in rows.iter().rev() {
                let (reference, raw) = split(&row.text);
                let mut selected = row;
                match filter {
                    1 if !marks.saved.contains(&row.id) => continue,
                    2 if !row.pinned && !marks.pinned.contains(&row.id) => continue,
                    3 if row.author == app.me
                        || !(mentions(raw, name, app.me)
                            || !app.prefs.appearance.reading.ignore_broadcast
                                && audience(thread, row).is_some()
                            || reference.and_then(Reference::ping).is_some_and(|id| {
                                rows.iter().any(|r| r.id == id && r.author == app.me)
                            })) =>
                    {
                        continue;
                    }
                    4 if peer_rooms::attachment::Info::parse(raw).is_none() => continue,
                    6 if !marks.pending.iter().any(|(id, _)| *id == row.id) => continue,
                    REMINDERS if !marks.reminders.contains_key(&row.id) => continue,
                    5 => {
                        let Some(&id) = roots.get(&row.id) else {
                            continue;
                        };
                        let Some(parent) = rows.iter().find(|r| r.id == id) else {
                            continue;
                        };
                        if seen.contains(&id) {
                            continue;
                        }
                        selected = parent;
                    }
                    _ => {}
                }
                let display = if query.matches(selected, app.me, name, marks) {
                    selected.id
                } else if selected.id != row.id && query.matches(row, app.me, name, marks) {
                    row.id
                } else {
                    continue;
                };
                if filter == 5 {
                    seen.insert(selected.id);
                }
                results.push(Found {
                    thread,
                    time: if filter == REMINDERS {
                        marks.reminders[&row.id]
                    } else {
                        row.time
                    },
                    id: row.id,
                    display,
                });
            }
        };
        if let Some(history) = &self.history {
            for (id, rows) in history {
                if let Some(room) = app.channel(*id) {
                    add(
                        Thread::Room(*id),
                        &room.name,
                        if app.focus == *id {
                            &app.messages
                        } else {
                            rows
                        },
                    );
                }
            }
        }
        if self.private {
            for (id, profile, rows, _) in app.local_threads() {
                add(id, &profile.name, rows);
            }
        }
        // A channel can rotate out a message before the reader visits it.
        // Never erase a bookmark from an asynchronous search snapshot. Let
        // its owner close the reminder even if its text is no longer present.
        if filter == REMINDERS && self.history.is_some() && self.query.trim().is_empty() {
            let seen = results
                .iter()
                .map(|h| (h.thread, h.id))
                .collect::<std::collections::HashSet<_>>();
            for room in &app.rooms {
                let thread = Thread::Room(room.id);
                if let Some(marks) = app.chat_ui.marks.get(&thread) {
                    for (&id, &time) in &marks.reminders {
                        if !seen.contains(&(thread, id)) {
                            results.push(Found {
                                thread,
                                id,
                                time,
                                display: id,
                            });
                        }
                    }
                }
            }
        }
        results.sort_by_key(|h| Reverse(h.time));
        if self.ascending {
            results.reverse();
        }
    }

    pub(in crate::ui) fn reminders(&self) -> bool {
        self.filter == REMINDERS && self.tab != 0
    }

    pub(super) fn picking(&self) -> bool {
        self.picker.is_some()
    }
    pub(super) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        if let Some(picker) = &mut self.picker {
            if picker.show(ui, r, app) {
                self.query = std::mem::take(&mut picker.query);
                self.picker = None;
                self.focus = true;
            }
            return false;
        }
        let x = r.left();
        let w = r.width();
        let mut y = r.top() + 46.;
        let before = self.tab;
        tabs(
            ui,
            rect(x, y, w - 41., 36.),
            "find-mode",
            &[tr("Canais e pessoas"), tr("Mensagens")],
            &mut self.tab,
        );
        if icon_btn(
            ui,
            square(pos2(r.right() - 15., y + 18.), 30.),
            "refresh-find",
            ic::ARROWS_CLOCKWISE,
            tr("Atualizar"),
            tones().sub,
        ) {
            self.focus = true;
            if self.tab != 0 {
                self.refresh(app, ui.ctx());
            }
        }
        if self.tab != before {
            self.query.clear();
            self.focus = true;
            if self.tab != 0 && self.history.is_none() {
                self.refresh(app, ui.ctx());
            }
        }
        let mut changed = self.focus || self.revision != app.chat_ui.revision;
        if self.loading.as_ref().is_some_and(|job| job.is_finished()) {
            self.history = self.loading.take().unwrap().join().ok().flatten();
            changed = true;
        } else if self.loading.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
        let quick = self.tab == 0;
        y += 44.;
        let key = |key| ui.ctx().input_mut(|i| i.consume_key(Modifiers::NONE, key));
        let down = key(Key::ArrowDown);
        let up = key(Key::ArrowUp);
        let enter = key(Key::Enter);
        let hint = if quick {
            tr("Buscar canal ou pessoa")
        } else {
            tr("Texto, de:alguém, em:#canal, tem:link")
        };
        let response = input(
            ui,
            rect(x, y, if quick { w } else { w - 76. }, 36.),
            "find-input",
            &mut self.query,
            hint,
            query::MAX,
        );
        if self.focus || down || up {
            response.request_focus();
            self.focus = false;
        }
        changed |= response.changed();
        y += 42.;
        if !quick {
            if icon_btn(
                ui,
                square(pos2(r.right() - 51., y - 24.), 30.),
                "find-filters",
                ic::FUNNEL_SIMPLE,
                tr("Filtros de busca"),
                tones().sub,
            ) {
                self.picker = Some(Box::new(filters::Picker::new(
                    app,
                    &self.query,
                    Some(self.history.as_deref().unwrap_or_default()),
                    self.private,
                )));
                return false;
            }
            if icon_btn(
                ui,
                square(pos2(r.right() - 15., y - 24.), 30.),
                "find-sort",
                ic::ARROWS_DOWN_UP,
                if self.ascending {
                    tr("Mais recentes primeiro")
                } else {
                    tr("Mais antigas primeiro")
                },
                tones().sub,
            ) {
                self.ascending = !self.ascending;
                changed = true;
            }
            for (i, (icon, tooltip)) in [
                (ic::CHAT_TEXT, tr("Mensagens")),
                (ic::BOOKMARK_SIMPLE, tr("Mensagens salvas")),
                (ic::PUSH_PIN, tr("Mensagens fixadas")),
                (ic::AT, tr("Minhas menções")),
                (ic::PAPERCLIP, tr("Arquivos e mídia")),
                (ic::CHATS_CIRCLE, tr("Tópicos")),
                (ic::TRAY, tr("Mensagens não lidas")),
                (ic::CLOCK, tr("Lembretes   Ctrl+Shift+R")),
            ]
            .into_iter()
            .enumerate()
            {
                let b = rect(x + i as f32 * 34., y, 31., 31.);
                let on = self.filter == i;
                let due = i == REMINDERS && app.due_reminders() > 0;
                if on {
                    bg(ui, b, 8, accent_surface());
                }
                if icon_btn(
                    ui,
                    b,
                    &format!("find-filter-{i}"),
                    icon,
                    tooltip,
                    if due {
                        GOLD
                    } else if on {
                        accent_ink()
                    } else {
                        tones().muted
                    },
                ) {
                    if i != self.filter {
                        self.ascending = i == REMINDERS;
                    }
                    self.filter = i;
                    changed = true;
                }
            }
            let b = rect(x + 271., y, w - 271., 31.);
            changed |= switch(ui, b, "find-private", &mut self.private);
            let p = b.center() + vec2(28., 0.);
            label(
                ui,
                p,
                &fit(ui, tr("Incluir privadas"), b.right() - p.x, NORMAL, 12.),
                12.,
                tones().sub,
            );
            tip(
                ui.interact(b, ui.scope_id().with("private-tooltip"), Sense::hover()),
                tr("Incluir mensagens privadas deste dispositivo"),
            );
            y += 36.;
        }
        if changed {
            self.collect(app);
        }
        let count = self.count();
        let list = r.with_min_y(y).with_max_y(r.bottom() - 33.);
        line(ui, pos2(x, y - 1.), pos2(r.right(), y - 1.), tones().line);
        if count == 0 {
            let msg = if !quick && self.loading.is_some() {
                tr("Carregando…")
            } else if !quick && self.history.is_none() {
                tr("Busca indisponível. Tente atualizar.")
            } else if self.reminders() && self.query.is_empty() {
                if !self.private
                    && app
                        .chat_ui
                        .marks
                        .iter()
                        .any(|(t, m)| t.private() && !m.reminders.is_empty())
                {
                    tr("Ative Incluir privadas para ver seus lembretes de conversas privadas.")
                } else {
                    tr("Você não tem lembretes aqui.")
                }
            } else if self.filter == 6 && !quick && self.query.is_empty() {
                tr("Nenhuma mensagem não lida aqui.")
            } else {
                tr("Nenhum resultado")
            };
            if width(ui, msg, BOLD, 14.) <= list.width() {
                middle(ui, list.center(), msg, BOLD, 14., tones().muted);
            } else {
                paragraph(
                    ui,
                    list.shrink(18.).with_min_y(list.center().y - 19.),
                    msg,
                    14.,
                    tones().muted,
                );
            }
            return false;
        }
        if up {
            self.selection = (self.selection + count - 1) % count;
        }
        if down {
            self.selection = (self.selection + 1) % count;
        }
        let mut chosen = enter.then_some(self.selection);
        let reminders = self.reminders();
        let current = now();
        let mut update = None;
        let mut child = ui.new_child(UiBuilder::new().id_salt("find-results").max_rect(list));
        child.shrink_clip_rect(list);
        child.spacing_mut().item_spacing.y = 2.;
        let mut scroll = ScrollArea::vertical().auto_shrink([false; 2]);
        if changed {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        if up || down {
            scroll = scroll.vertical_scroll_offset(
                (self.selection as f32 * 54. + 27. - list.height() * 0.5).max(0.),
            );
        }
        scroll.show_rows(&mut child, 52., count, |ui, range| {
            for i in range {
                let (b, _) = ui.allocate_exact_size(vec2(w - 10., 52.), Sense::hover());
                let message;
                let h = if quick {
                    &self.results[i]
                } else {
                    let Some(description) = self.describe(app, &self.messages[i]) else {
                        continue;
                    };
                    message = description;
                    &message
                };
                let due = reminders && h.time <= current;
                let b = if reminders {
                    let a = b.right_center();
                    for (offset, suffix, icon, label, snooze) in [
                        (
                            51.,
                            "later",
                            ic::CLOCK_CLOCKWISE,
                            tr("Adiar por uma hora"),
                            true,
                        ),
                        (
                            18.,
                            "done",
                            ic::CHECK,
                            tr("Concluir e manter a mensagem salva"),
                            false,
                        ),
                    ] {
                        if snooze && h.id.is_none() {
                            continue;
                        }
                        let control = square(a - vec2(offset, 0.), 30.);
                        if icon_btn(
                            ui,
                            control,
                            &format!("reminder-{suffix}-{i}"),
                            icon,
                            label,
                            if snooze { tones().sub } else { GREEN },
                        ) {
                            update = Some((h.thread, self.messages[i].id, snooze));
                        }
                    }
                    b.with_max_x(b.right() - 70.)
                } else {
                    b
                };
                let res = action(ui, b, ("result", h.thread, h.id, i));
                res.widget_info(|| WidgetInfo::labeled(Role::Button, true, &h.title));
                #[cfg(debug_assertions)]
                if ui.is_rect_visible(b) {
                    qa::target(format!("find-result-{i}"), b.center());
                }
                let on = i == self.selection;
                if on || res.hovered() {
                    bg(ui, b, 9, if on { accent_surface() } else { tones().over });
                }
                glyph(
                    ui,
                    b.left_center() + vec2(20., 0.),
                    h.icon,
                    19.,
                    if on { accent_ink() } else { tones().sub },
                );
                let stamp = if reminders {
                    let when = timestamp::deadline(h.time).unwrap_or_default();
                    if due {
                        interpolate("Pendente · {}", &[&when])
                    } else {
                        when
                    }
                } else if h.id.is_some() && !quick {
                    let date = platform::day_number(h.time)
                        .map(feed::date_label)
                        .unwrap_or_default();
                    format!("{date}  {}", platform::formatted_time(h.time))
                } else {
                    String::new()
                };
                let gap = width(ui, &stamp, NORMAL, 11.5).max(25.);
                let left = b.left() + 40.;
                strong(
                    ui,
                    pos2(left, b.top() + 16.),
                    &fit(ui, &h.title, b.width() - 62. - gap, BOLD, 13.5),
                    13.5,
                    tones().fg,
                );
                let value = fit(ui, &h.preview, b.width() - 57., NORMAL, 12.5);
                let at = pos2(left, b.top() + 35.);
                if quick {
                    label(ui, at, &value, 12.5, tones().sub);
                } else {
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        value,
                        font(NORMAL, 12.5),
                        tones().sub,
                    );
                    self.parsed.highlight(&mut job);
                    let galley = ui.painter().layout_job(job);
                    let area = Align2::LEFT_CENTER.anchor_size(at, galley.size());
                    spoken_text(ui, area, galley.text());
                    ui.painter().galley(area.min, galley, tones().sub);
                }
                if h.unread > 0 {
                    inbox::unread_dot(ui, b.right_center() - vec2(20., 0.), h.unread);
                } else {
                    text(
                        ui,
                        b.right_top() + vec2(-10., 16.),
                        Align2::RIGHT_CENTER,
                        &stamp,
                        NORMAL,
                        11.5,
                        if due { GOLD } else { tones().muted },
                    );
                }
                if res.clicked() {
                    chosen = Some(i);
                }
            }
        });
        if let Some((thread, id, snooze)) = update
            && let Some(marks) = app.chat_ui.marks.get_mut(&thread)
            && marks.reminders.contains_key(&id)
        {
            marks.set_reminder(id, snooze.then_some(current + 3_600_000));
            app.persist_chat(thread);
            self.collect(app);
            ui.ctx().request_repaint();
            return false;
        }
        let footer = r.bottom() - 12.;
        label(
            ui,
            pos2(x, footer),
            tr("↑↓ escolher    Enter abrir    Esc fechar"),
            12.,
            tones().muted,
        );
        text(
            ui,
            pos2(r.right() - 8., footer),
            Align2::RIGHT_CENTER,
            &format!("{} / {count}", self.selection + 1),
            BOLD,
            12.,
            tones().sub,
        );
        if let Some(i) = chosen {
            if quick {
                app.browse_chat(self.results[i].thread, self.results[i].id);
            } else {
                let row = &self.messages[i];
                if self.reminders() && self.describe(app, row).and_then(|h| h.id).is_none() {
                    app.notify(tr("A mensagem original não está mais disponível."));
                    return false;
                }
                app.browse_chat(row.thread, Some(row.id));
            }
            return true;
        }
        false
    }
}
