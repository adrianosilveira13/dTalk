//! One level of threads in the current conversation. Missing or nested roots
//! never hide messages from the main feed.
use super::{model::*, *};
use std::collections::{HashMap, HashSet};

/// Resolve older inline reply chains once, including out-of-order messages.
/// A missing target, a cycle or a nested thread stays visible in the feed.
pub(super) fn roots(rows: &[Chat]) -> HashMap<u64, u64> {
    let links: HashMap<_, _> = rows.iter().map(|m| (m.id, split(&m.text).0)).collect();
    let mut resolved = HashMap::new();
    let mut path = Vec::new();
    for (&start, link) in &links {
        if link.is_none() || resolved.contains_key(&start) {
            continue;
        }
        let mut at = start;
        let root = loop {
            if let Some(&known) = resolved.get(&at) {
                break known;
            }
            let Some(&link) = links.get(&at) else {
                break None;
            };
            let Some(reference) = link else {
                break Some(at);
            };
            // Mark a visit before following a link. A second visit within
            // this path returns None, even when the cycle excludes start.
            resolved.insert(at, None);
            path.push(at);
            at = reference.topic().unwrap_or_else(|| reference.id());
            if reference.topic().is_some()
                && links
                    .get(&at)
                    .copied()
                    .flatten()
                    .and_then(Reference::topic)
                    .is_some()
            {
                break None;
            }
        };
        for id in path.drain(..) {
            resolved.insert(id, root);
        }
    }
    resolved
        .into_iter()
        .filter_map(|(id, root)| Some((id, root?)))
        .collect()
}

pub(super) fn index<'a>(
    all: &'a [Chat],
    roots: &HashMap<u64, u64>,
) -> HashMap<u64, (usize, &'a Chat)> {
    let mut topics = HashMap::new();
    for message in all {
        if let Some(&id) = roots.get(&message.id) {
            let item = topics.entry(id).or_insert((0, message));
            item.0 += 1;
            item.1 = message;
        }
    }
    topics
}

impl App {
    pub(super) fn show_topics(&mut self) {
        self.chat_panel(Panel::Topics(List {
            focus: true,
            ..Default::default()
        }));
    }

    pub(super) fn mute_topic(&mut self, root: u64) {
        let t = self.thread();
        let marks = self.chat_ui.marks.entry(t).or_default();
        if marks.muted_topics.insert(root) {
            let reset = marks.pending.first().is_some_and(|(_, r)| *r == Some(root));
            marks.pending.retain(|(_, r)| *r != Some(root));
            if reset {
                marks.manual_unread = false;
                marks.unread = None;
            }
            marks.update_pending();
            self.sync_unread(t);
        } else {
            marks.muted_topics.remove(&root);
        }
        self.set_chat_alert(t);
        self.persist_chat(t);
    }
}

pub(super) fn bell(ui: &Ui, center: Pos2, root: u64, muted: bool) -> bool {
    #[cfg(debug_assertions)]
    qa::target("topic-bell", center);
    icon_btn(
        ui,
        square(center, 28.),
        &format!("topic-alert-{root}"),
        if muted { ic::BELL_SLASH } else { ic::BELL },
        if muted {
            tr("Reativar avisos do tópico")
        } else {
            tr("Silenciar tópico")
        },
        if muted { tones().muted } else { tones().sub },
    )
}

#[derive(Default)]
pub(in crate::ui) struct List {
    query: String,
    tab: usize,
    focus: bool,
    selection: usize,
    #[cfg(debug_assertions)]
    pub(in crate::ui) count: usize,
}

impl List {
    pub(super) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        let x = r.left();
        let y = r.top() + 50.;
        let w = r.width();
        let key = |k| ui.ctx().input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let up = key(Key::ArrowUp);
        let down = key(Key::ArrowDown);
        let enter = key(Key::Enter);
        let response = input(
            ui,
            rect(x, y, w, 36.),
            "topics-query",
            &mut self.query,
            tr("Buscar tópico ou participante"),
            96,
        );
        if self.focus || up || down {
            response.request_focus();
        }
        let initial = self.tab;
        crate::ui::dialogs::tabs(
            ui,
            rect(x, y + 45., w, 36.),
            "topics-mode",
            &[tr("Todos"), tr("Não lidos"), tr("Participo")],
            &mut self.tab,
        );
        let reset = response.changed() || self.focus || initial != self.tab;
        self.focus = false;

        let all = app.thread_messages();
        let marks = app.chat_ui.marks.get(&app.thread());
        let by_id = all.iter().map(|m| (m.id, m)).collect::<HashMap<_, _>>();
        let roots = roots(all);
        let topics = index(all, &roots);
        let query = folded(&self.query);
        let mut matched = HashSet::new();
        let mut participating = HashSet::new();
        for row in all {
            let id = roots.get(&row.id).copied().unwrap_or(row.id);
            if !topics.contains_key(&id) {
                continue;
            }
            if row.author == app.me {
                participating.insert(id);
            }
            if !query.is_empty()
                && !matched.contains(&id)
                && (folded(&row.profile.name).contains(&query)
                    || folded(&readable(row, false)).contains(&query))
            {
                matched.insert(id);
            }
        }
        let unread = |root: &u64| marks.is_some_and(|m| m.activity.contains_key(root));
        let mut results = topics
            .into_iter()
            .filter(|(id, _)| {
                (query.is_empty() || matched.contains(id))
                    && match self.tab {
                        1 => unread(id),
                        2 => participating.contains(id),
                        _ => true,
                    }
            })
            .collect::<Vec<_>>();
        results.sort_unstable_by_key(|(id, (_, last))| {
            std::cmp::Reverse((unread(id), last.time, *id))
        });
        let count = results.len();
        #[cfg(debug_assertions)]
        {
            self.count = count;
        }
        let area = r.with_min_y(y + 94.).with_max_y(r.bottom() - 28.);
        if count == 0 {
            let empty = if self.tab == 0 && query.is_empty() {
                tr("Nenhum tópico nesta conversa.")
            } else {
                tr("Nenhum resultado")
            };
            glyph(
                ui,
                area.center() - vec2(0., 25.),
                ic::CHATS_CIRCLE,
                22.,
                accent_ink(),
            );
            middle(
                ui,
                area.center() + vec2(0., 9.),
                empty,
                BOLD,
                14.,
                tones().sub,
            );
            if self.tab == 0 && query.is_empty() {
                middle(
                    ui,
                    area.center() + vec2(0., 34.),
                    tr("Abra o menu de uma mensagem para iniciar um tópico."),
                    NORMAL,
                    13.,
                    tones().muted,
                );
            }
            self.selection = 0;
            return false;
        }
        if reset {
            self.selection = 0;
        }
        self.selection = self.selection.min(count - 1);
        if up {
            self.selection = (self.selection + count - 1) % count;
        }
        if down {
            self.selection = (self.selection + 1) % count;
        }
        let mut selected = enter.then_some(results[self.selection].0);
        let mut toggle = None;
        let mut child = ui.new_child(UiBuilder::new().id_salt("topics").max_rect(area));
        child.shrink_clip_rect(area);
        child.spacing_mut().item_spacing.y = 4.;
        let mut scroll = ScrollArea::vertical().auto_shrink([false; 2]);
        if reset {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        if up || down {
            scroll = scroll.vertical_scroll_offset(
                (self.selection as f32 * 67. + 31. - area.height() / 2.).max(0.),
            );
        }
        scroll.show_rows(&mut child, 63., count, |ui, range| {
            for i in range {
                let (root, (n, last)) = results[i];
                let parent = by_id[&root];
                let (b, _) = ui.allocate_exact_size(vec2(w - 12., 63.), Sense::hover());
                let a = action(ui, b.with_max_x(b.right() - 40.), ("open-topic", root));
                #[cfg(debug_assertions)]
                if ui.is_rect_visible(b) {
                    qa::target(format!("topic-row-{i}"), b.center());
                }
                let active = i == self.selection;
                if active || a.hovered() {
                    bg(
                        ui,
                        b,
                        10,
                        if active {
                            accent_surface()
                        } else {
                            tones().over
                        },
                    );
                }
                let off = marks.is_some_and(|m| m.muted_topics.contains(&root));
                if bell(ui, b.right_center() - vec2(19., 0.), root, off) {
                    toggle = Some(root);
                }
                let left = b.left() + 40.;
                glyph(
                    ui,
                    b.left_center() + vec2(19., 0.),
                    ic::CHATS_CIRCLE,
                    20.,
                    if active { accent_ink() } else { tones().sub },
                );
                if unread(&root) {
                    ui.painter()
                        .circle_filled(b.left_center() + vec2(27., -8.), 4., CORAL);
                }
                let title = format!("{}  ·  {}", parent.profile.name, short_text(parent));
                let stamp = format!(
                    "{}  ·  {}",
                    interpolate("{} no tópico", &[&n]),
                    platform::formatted_time(last.time)
                );
                let latest = format!("{}  ·  {}", last.profile.name, short_text(last));
                let width = b.width() - 89.;
                let reserve = super::width(ui, &stamp, NORMAL, 11.5) + 12.;
                strong(
                    ui,
                    pos2(left, b.top() + 19.),
                    &fit(ui, &title, width - reserve, BOLD, 14.),
                    14.,
                    tones().fg,
                );
                text(
                    ui,
                    pos2(b.right() - 45., b.top() + 19.),
                    Align2::RIGHT_CENTER,
                    &stamp,
                    NORMAL,
                    11.5,
                    tones().sub,
                );
                label(
                    ui,
                    pos2(left, b.top() + 42.),
                    &fit(ui, &latest, width, NORMAL, 13.),
                    13.,
                    tones().sub,
                );
                a.widget_info(|| WidgetInfo::labeled(Role::Button, true, &title));
                if a.clicked() {
                    selected = Some(root);
                }
            }
        });
        middle(
            ui,
            pos2(r.center().x, r.bottom() - 10.),
            tr("↑ ↓   Navegar    ·    Enter   Abrir tópico"),
            NORMAL,
            12.,
            tones().muted,
        );
        if let Some(root) = toggle {
            app.mute_topic(root);
        }
        if let Some(root) = selected {
            app.open_topic(root);
            return true;
        }
        false
    }
}
