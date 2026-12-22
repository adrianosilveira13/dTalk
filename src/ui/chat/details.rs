//! A read-only view of this conversation. Never request a file, load a
//! website or copy a draft to build the index. Compact windows use a dialog.
use super::{model::*, *};
use peer_rooms::{Availability, RosterMember, attachment::Info};

#[derive(Default)]
pub(in crate::ui) struct Details {
    tab: usize,
    query: String,
    index: Option<(DraftKey, u64, usize)>,
    items: Vec<Item>,
    #[cfg(debug_assertions)]
    pub count: usize,
}

enum Source {
    Private,
    File(Info),
    Link(String),
}

struct Item {
    message: u64,
    title: String,
    subtitle: String,
    search: String,
    source: Source,
}

impl Item {
    fn new(m: &Chat, title: String, detail: String, source: Source) -> Self {
        let date = platform::day_number(m.time)
            .map(feed::date_label)
            .unwrap_or_default();
        let subtitle = if detail.is_empty() {
            format!("{} · {date}", m.profile.name)
        } else {
            format!("{detail} · {}", m.profile.name)
        };
        let search = folded(&format!("{title} {subtitle} {date}"));
        Self {
            message: m.id,
            title,
            subtitle,
            search,
            source,
        }
    }
}

/// The same root and visible collection as the conversation's message list.
/// Hidden file names and concealed link destinations cannot be searched here.
fn index(rows: &[Chat], topic: Option<u64>, files: bool) -> Vec<Item> {
    let mut items = Vec::new();
    let roots = topic.map(|_| topics::roots(rows)).unwrap_or_default();
    for row in rows.iter().rev() {
        let (_, text) = split(&row.text);
        if let Some(root) = topic
            && row.id != root
            && roots.get(&row.id) != Some(&root)
        {
            continue;
        }
        if files {
            if let Some(file) = peer_rooms::hub::PrivateFile::parse(text, row.id) {
                items.push(Item::new(
                    row,
                    file.title,
                    tr("Arquivos privados").to_string(),
                    Source::Private,
                ));
            } else if let Some((_, info)) = Info::parse(text) {
                let (name, detail) = if info.spoiler {
                    (tr("Anexo oculto").to_owned(), String::new())
                } else {
                    (info.name.clone(), files::format_size(info.size))
                };
                items.push(Item::new(row, name, detail, Source::File(info)));
            }
        } else if text.contains("http") {
            let source = Info::parse(text).map_or(text, |(caption, _)| caption);
            let source = Poll::parse(source).map_or(source, |poll| poll.question);
            for (label, url) in markup::links(source) {
                let host = reqwest::Url::parse(&url)
                    .ok()
                    .and_then(|u| u.host_str().map(str::to_owned))
                    .unwrap_or_default();
                let (title, sub) = if markup::web_url(&label).as_ref() == Some(&url)
                    && let Some((_, address)) = url.split_once("://")
                {
                    (address.trim_end_matches('/').to_owned(), String::new())
                } else {
                    (label, host)
                };
                let mut item = Item::new(row, title, sub, Source::Link(url));
                if let Source::Link(dest) = &item.source {
                    item.search.push(' ');
                    item.search.push_str(&folded(dest));
                }
                items.push(item);
            }
        }
    }
    items
}

impl App {
    pub(in crate::ui) fn toggle_details(&mut self) {
        if self.chat_ui.details.take().is_none() && self.thread() != Thread::Direct(0) {
            if matches!(self.chat_ui.filter, Filter::Topic(_)) {
                self.end_search();
            }
            self.chat_ui.docked = None;
            self.chat_ui.cursor = None;
            self.chat_ui.details = Some(Box::default());
        }
    }
    pub(super) fn details_area(&mut self, r: &mut Rect, side: bool) -> Option<Rect> {
        self.chat_ui.details.as_ref()?;
        if side || r.width() < 713. || r.height() < 330. {
            if self.dialog.is_none()
                && let Some(details) = self.chat_ui.details.take()
            {
                self.chat_panel(Panel::Details(details));
            }
            return None;
        }
        let w = (r.width() * 0.31).clamp(273., 320.);
        let panel = r.with_min_x(r.right() - w).shrink2(vec2(10., 12.));
        r.max.x -= w;
        Some(panel)
    }
    pub(super) fn details_sidebar(&mut self, ui: &mut Ui, area: Rect) {
        let Some(mut details) = self.chat_ui.details.take() else {
            return;
        };
        let left = area.left() - 10.;
        line(
            ui,
            pos2(left, area.top() - 12.),
            pos2(left, area.bottom() - 3.),
            rim(),
        );
        let r = area.shrink2(vec2(4., 0.));
        strong(
            ui,
            r.left_top() + vec2(2., 15.),
            &fit(ui, tr("Detalhes da conversa"), r.width() - 40., BOLD, 14.),
            14.,
            tones().fg,
        );
        if icon_btn(
            ui,
            square(r.right_top() + vec2(-13., 15.), 27.),
            "details-close",
            ic::X,
            tr("Fechar"),
            tones().muted,
        ) {
            return;
        }
        let t = self.thread();
        details.show(self, ui, r.with_min_y(r.top() + 40.));
        if self.thread() == t && !self.hidden_chat(t) {
            self.chat_ui.details = Some(details);
        }
    }
}

impl Details {
    pub(super) fn for_thread(&self, thread: Thread) -> bool {
        self.index.is_some_and(|(k, _, _)| k.thread == thread)
    }
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn tab(&self) -> usize {
        self.tab
    }

    pub(super) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        let old = self.tab;
        let headings = [tr("Pessoas"), tr("Arquivos"), tr("Links")];
        crate::ui::dialogs::tabs(
            ui,
            r.with_max_y(r.top() + 37.),
            "details-tab",
            &headings,
            &mut self.tab,
        );
        #[cfg(debug_assertions)]
        for i in 0..3 {
            qa::target(
                format!("details-tab-{i}"),
                pos2(r.left() + r.width() * (i as f32 + 0.5) / 3., r.top() + 18.),
            );
        }
        if old != self.tab {
            self.query.clear();
        }
        let field = input(
            ui,
            rect(r.left(), r.top() + 46., r.width(), 34.),
            "details-query",
            &mut self.query,
            tr("Buscar na lista"),
            100,
        );
        let term = folded(&self.query);
        let slot = app.draft_key();
        let title = match (self.tab, slot.thread, slot.topic) {
            (0, Thread::Room(_), _) => tr("Membros do servidor"),
            (0, Thread::Direct(_), _) => tr("Conversa privada"),
            (0, Thread::Group(_), _) => tr("Participantes do grupo"),
            (1, _, Some(_)) => tr("Arquivos do tópico"),
            (2, _, Some(_)) => tr("Links do tópico"),
            _ => headings[self.tab],
        };
        let rows = r.with_min_y(r.top() + 119.);
        let mut list = ui.new_child(UiBuilder::new().max_rect(rows).id_salt("chat-details"));
        list.shrink_clip_rect(rows);
        let mut scroll = ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt((slot, self.tab));
        if field.changed() || old != self.tab {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        let mut selected = None;
        let count = if self.tab == 0 {
            let roster = app.roster();
            let mut people = roster
                .iter()
                .filter(|member| {
                    let included = match slot.thread {
                        Thread::Room(_) => true,
                        Thread::Direct(id) => {
                            member.id == app.me
                                || (member.id == id && app.chat_device(id) == Some(member.device))
                        }
                        Thread::Group(id) => app
                            .group(id)
                            .is_some_and(|g| g.members().contains(&member.device)),
                    };
                    included && (term.is_empty() || folded(&member.profile.name).contains(&term))
                })
                .collect::<Vec<_>>();
            people.sort_by_cached_key(|p| {
                (
                    match p.status {
                        Availability::Online => 0,
                        Availability::Away => 1,
                        Availability::Offline => 2,
                    },
                    !p.host,
                    folded(&p.profile.name),
                )
            });
            scroll.show_rows(&mut list, 47., people.len(), |ui, range| {
                for i in range {
                    let member = people[i];
                    let (row, _) =
                        ui.allocate_exact_size(vec2(rows.width() - 7., 47.), Sense::hover());
                    if let Some(action) = person(app, ui, row, member) {
                        selected = Some(action);
                    }
                }
            });
            people.len()
        } else {
            let key = (slot, app.chat_ui.revision, self.tab);
            if self.index != Some(key) {
                self.items = index(app.thread_messages(), slot.topic, self.tab == 1);
                self.index = Some(key);
            }
            let matches = self
                .items
                .iter()
                .filter(|item| term.is_empty() || item.search.contains(&term))
                .collect::<Vec<_>>();
            scroll.show_rows(&mut list, 58., matches.len(), |ui, range| {
                for i in range {
                    let (row, _) =
                        ui.allocate_exact_size(vec2(rows.width() - 7., 58.), Sense::hover());
                    if let Some(action) = entry(app, ui, row, matches[i], i) {
                        selected = Some(action);
                    }
                }
            });
            matches.len()
        };
        #[cfg(debug_assertions)]
        {
            self.count = count;
        }
        let header = format!("{title}  ·  {count}");
        strong(
            ui,
            r.left_top() + vec2(3., 101.),
            &fit(ui, &header, r.width() - 6., BOLD, 12.),
            12.,
            tones().sub,
        );
        if count == 0 {
            let empty = if !term.is_empty() {
                tr("Nenhum resultado.")
            } else if self.tab == 1 {
                tr("Ainda não há arquivos aqui.")
            } else {
                tr("Nenhum link visível aqui.")
            };
            paragraph(ui, rows.shrink(10.), empty, 13., tones().sub);
        }
        if let Some(action) = selected {
            match action {
                Open::Private(id) => app.open_private(Thread::Direct(id)),
                Open::Person(id) => app.dialog = Some(Dialog::Person(id)),
                Open::Message(id) => app.jump_to(id),
                Open::Picture(id) => app.chat_panel(Panel::Preview(files::Gallery::new(id))),
                Open::Link(url) => app.chat_panel(Panel::External(url)),
            }
            return true;
        }
        false
    }
}

enum Open {
    Person(Uid),
    Private(Uid),
    Picture(u64),
    Message(u64),
    Link(String),
}

fn person(app: &App, ui: &Ui, r: Rect, member: &RosterMember) -> Option<Open> {
    let id = member.id;
    let can_message = id != app.me
        && app.thread() != Thread::Direct(id)
        && app
            .local_threads()
            .any(|(thread, ..)| thread == Thread::Direct(id));
    let body = if can_message {
        r.with_max_x(r.right() - 36.)
    } else {
        r
    };
    let hit = action(ui, body, ("detail-person", id));
    let hot = hit.hovered() || hit.has_focus();
    let fill = if hot { tones().over } else { tones().field };
    if hot {
        bg(ui, r, 8, fill);
    }
    let c = r.left_center() + vec2(21., 0.);
    app.member_avatar(ui, c, 31., id, member.profile.avatar);
    let status = status_dot(ui, c + vec2(11., 11.), fill, member.status);
    let start = c + vec2(24., 0.);
    let space = (body.right() - start.x - 6.).max(42.);
    let label = &member.profile.name;
    let shown = fit(
        ui,
        label,
        space - if member.host { 22. } else { 0. },
        BOLD,
        13.,
    );
    let name = strong(ui, start - vec2(0., 8.), &shown, 13., tones().fg);
    if member.host {
        solid(
            ui,
            name.right_center() + vec2(12., 0.),
            ic::CROWN_SIMPLE,
            14.,
            GOLD,
        );
    }
    let state = tr(status);
    super::label(
        ui,
        start + vec2(0., 9.),
        &fit(ui, state, space, NORMAL, 11.),
        11.,
        tones().sub,
    );
    #[cfg(debug_assertions)]
    if can_message {
        qa::target("details-dm", r.right_center() - vec2(17., 0.));
    }
    if can_message
        && icon_btn(
            ui,
            square(r.right_center() - vec2(17., 0.), 29.),
            &format!("detail-dm-{id}"),
            ic::CHAT_CIRCLE,
            tr("Abrir conversa privada"),
            tones().muted,
        )
    {
        return Some(Open::Private(id));
    }
    let hint = format!("{label} · {state}");
    hit.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &hint));
    tip(hit, &hint).clicked().then_some(Open::Person(id))
}

fn entry(app: &App, ui: &Ui, r: Rect, item: &Item, i: usize) -> Option<Open> {
    let id = item.message;
    let click = action(
        ui,
        r.with_max_x(r.right() - 36.),
        format!("detail-open-{i}"),
    );
    let hot = click.hovered() || click.has_focus();
    bg(ui, r, 9, if hot { tones().over } else { tones().field });
    let c = r.left_center() + vec2(26., 0.);
    let b = square(c, 40.);
    let picture = if let Source::File(info) = &item.source
        && !info.spoiler
    {
        app.chat_thumbnail(id, info)
    } else {
        None
    };
    let hint = if let Some(tex) = picture {
        art(ui, tex, b, 7, cover_uv(tex, b));
        tr("Ampliar imagem")
    } else {
        let (icon, hint) = match &item.source {
            Source::Link(url) => (ic::GLOBE, url.as_str()),
            Source::File(info) if info.spoiler => (ic::EYE_SLASH, tr("Ir à mensagem")),
            Source::Private => (ic::FOLDER_LOCK, tr("Ir à mensagem")),
            Source::File(_) => (ic::FILE_TEXT, tr("Ir à mensagem")),
        };
        bg(ui, b, 7, accent_surface());
        glyph(ui, c, icon, 20., accent_ink());
        hint
    };
    let name = &item.title;
    let text = c + vec2(28., 0.);
    let room = (r.right() - text.x - 36.).max(40.);
    strong(
        ui,
        text - vec2(0., 9.),
        &fit(ui, name, room, BOLD, 13.),
        13.,
        tones().fg,
    );
    label(
        ui,
        text + vec2(0., 10.),
        &fit(ui, &item.subtitle, room, NORMAL, 11.),
        11.,
        tones().sub,
    );
    if icon_btn(
        ui,
        square(r.right_center() - vec2(18., 0.), 29.),
        &format!("detail-jump-{i}"),
        ic::ARROW_BEND_DOWN_RIGHT,
        tr("Ir à mensagem"),
        tones().sub,
    ) {
        return Some(Open::Message(id));
    }
    let help = format!("{}\n{hint}", name);
    click.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &help));
    if tip(click, &help).clicked() {
        return Some(match &item.source {
            Source::Link(url) => Open::Link(url.clone()),
            Source::File(_) if picture.is_some() => Open::Picture(id),
            Source::Private | Source::File(_) => Open::Message(id),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use peer_rooms::attachment::File;

    fn row(id: u64, text: impl Into<String>) -> Chat {
        Chat {
            id,
            author: 7,
            profile: Profile {
                name: "Inês".into(),
                avatar: 0,
            },
            time: 1735761600000,
            text: text.into(),
            edited: false,
            reactions: vec![],
            pinned: false,
        }
    }

    #[test]
    fn replies_share_one_root_without_hiding_cycles_or_cross_conversation_references() {
        let rows = [
            row(3, Reference::Reply(2, false).header() + "nested"),
            row(2, Reference::Reply(1, true).header() + "older reply"),
            row(4, Reference::TopicReply(1, 3, true).header() + "new reply"),
            row(1, "original"),
            row(5, Reference::Reply(6, true).header() + "cycle"),
            row(6, Reference::Reply(5, true).header() + "cycle"),
            row(7, Reference::Thread(99).header() + "orphan"),
            row(8, Reference::Thread(8).header() + "self"),
            row(9, Reference::Thread(4).header() + "invalid nesting"),
        ];
        let roots = topics::roots(&rows);
        assert_eq!(roots.len(), 3);
        assert_eq!(topics::index(&rows, &roots)[&1].0, 3);
        assert!(roots.values().all(|&id| id == 1));
        let links = (1..=1000)
            .map(|i| {
                if i == 1000 {
                    row(i, "original")
                } else {
                    row(i, Reference::Reply(i + 1, true).header() + "ok")
                }
            })
            .collect::<Vec<_>>();
        let chain = topics::roots(&links);
        assert_eq!(chain.len(), 999);
        assert_eq!(chain[&1], 1000);
    }

    #[test]
    fn file_index_protects_names_and_respects_the_current_topic() {
        let mut file = File::new("final-surprise.png".into(), vec![1, 2, 3]).unwrap();
        let plain = file.info().message("first");
        file.set_spoiler(true);
        let hidden = file.info().message("[foto](https://example.com/public)");
        let rows = [
            row(1, plain.clone()),
            row(2, Reference::Thread(1).header() + &hidden),
            row(3, Reference::Thread(4).header() + &plain),
            row(4, "other topic"),
        ];
        let items = index(&rows, Some(1), true);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].message, 2);
        assert!(!items[0].title.contains("surprise"));
        assert!(!items[0].subtitle.contains("surprise"));
        assert!(!items[0].search.contains("surprise"));
        assert!(items[1].search.contains("surprise"));
        assert_eq!(index(&rows, None, true).len(), 3);
        assert_eq!(index(&rows, Some(1), false)[0].title, "foto");
        assert_eq!(index(&rows, Some(4), true)[0].message, 3);
    }

    #[test]
    fn web_index_filters_hidden_destinations_and_keeps_real_hosts() {
        let rows = [
            row(
                1,
                "🧭 [L'île](https://example.com/Mapa_(Sul)) ||https://secret.invalid|| `https://code.invalid`",
            ),
            row(2, "https://example.org/one https://example.org/two"),
            row(
                3,
                "[https://shown.invalid](https://actual.example.org/dest)",
            ),
        ];
        let items = index(&rows, None, false);
        assert_eq!(items.len(), 4);
        assert!(items[0].subtitle.contains("actual.example.org"));
        assert_eq!(items[1].title, "example.org/one");
        assert_eq!(items[2].title, "example.org/two");
        assert_eq!(items[3].title, "L'île");
        assert!(items[3].search.contains(&folded("mapa_(sul)")));
        assert!(
            matches!(&items[3].source, Source::Link(dest) if dest == "https://example.com/Mapa_(Sul)")
        );
        assert!(!items[3].search.contains("secret"));
        assert!(!items[3].search.contains("code"));
    }
}
