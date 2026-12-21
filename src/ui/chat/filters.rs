//! Keep filter edits private to this form until Apply. The server-wide
//! picker gets exactly the same channel and DM scopes as the results list.
use super::{
    model::{Query, folded},
    *,
};
use crate::ui::dialogs::tabs;
use chrono::{Datelike, Local, Months, NaiveDate};
use std::collections::HashMap;

struct Person {
    name: String,
    avatar: u8,
    from: String,
    mention: String,
}

pub(in crate::ui) struct Picker {
    pub(super) query: String,
    global: bool,
    people: Vec<Person>,
    tab: usize,
    exclude: bool,
    month: NaiveDate,
    date_type: usize,
    find: String,
    overflow: bool,
}

impl Picker {
    pub(super) fn new(
        app: &App,
        query: &str,
        history: Option<&[(Uid, Vec<Chat>)]>,
        private: bool,
    ) -> Self {
        let global = history.is_some();
        let mut profiles = HashMap::new();
        if let Some(rooms) = history {
            for (room, rows) in rooms {
                if *room != app.focus && app.channel(*room).is_some() {
                    for m in rows {
                        profiles.insert(m.author, &m.profile);
                    }
                }
            }
            if private {
                for (_, _, rows, _) in app.local_threads() {
                    for m in rows {
                        profiles.insert(m.author, &m.profile);
                    }
                }
            }
        }
        for m in if global {
            &app.messages
        } else {
            app.thread_messages()
        } {
            profiles.insert(m.author, &m.profile);
        }
        let roster = app.roster();
        for p in roster.iter() {
            if global
                || match app.thread() {
                    Thread::Direct(id) => p.id == id,
                    Thread::Group(id) => app.group(id).is_some_and(|g| g.contains(p.device)),
                    Thread::Room(_) => true,
                }
            {
                profiles.insert(p.id, &p.profile);
            }
        }
        profiles.insert(app.me, &app.prefs.profile);
        let mut counts = HashMap::new();
        for p in profiles.values() {
            *counts.entry(folded(&p.name)).or_insert(0) += 1;
        }
        let mut people = profiles.into_iter().collect::<Vec<_>>();
        people.sort_by_cached_key(|(uid, p)| (*uid != app.me, folded(&p.name), *uid));
        let people = people
            .into_iter()
            .map(|(uid, p)| {
                let name = folded(&p.name);
                let tag = if uid == app.me {
                    "me".to_string()
                } else if counts[&name] > 1
                    || matches!(name.as_str(), "me" | "eu")
                    || p.name.starts_with(['@', '<'])
                {
                    format!("<@{uid}>")
                } else {
                    query::quoted(&p.name)
                };
                Person {
                    name: p.name.clone(),
                    avatar: p.avatar,
                    from: format!("from:{tag}"),
                    mention: format!("mentions:{tag}"),
                }
            })
            .collect();
        let day = Query::parse(query).selected_date();
        let (selected, date_type) = day.unwrap_or_else(|| (Local::now().date_naive(), 0));
        Self {
            query: query.to_owned(),
            global,
            people,
            tab: 0,
            exclude: false,
            month: selected.with_day(1).unwrap(),
            date_type,
            find: String::new(),
            overflow: false,
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, r: Rect, app: &App) -> bool {
        let x = r.left();
        let w = r.width();
        let y = r.top() + 45.;
        let apply = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        if input(
            ui,
            rect(x, y, w - 38., 35.),
            "filter-query",
            &mut self.query,
            tr("Buscar mensagens"),
            query::MAX,
        )
        .changed()
        {
            self.overflow = false;
        }
        if icon_btn(
            ui,
            square(pos2(r.right() - 15., y + 17.), 30.),
            "reset-filters",
            ic::X,
            tr("Limpar busca"),
            tones().sub,
        ) {
            self.query.clear();
            self.overflow = false;
        }
        let labels = [tr("Conteúdo"), tr("Pessoas"), tr("Datas"), tr("Canais")];
        tabs(
            ui,
            rect(x, y + 43., w, 36.),
            "filter-tab",
            &labels[..if self.global { 4 } else { 3 }],
            &mut self.tab,
        );
        let area = r.with_min_y(y + 89.).with_max_y(r.bottom() - 54.);
        let current = if self.global {
            Query::server(&self.query)
        } else {
            Query::parse(&self.query)
        };
        let choice = match self.tab {
            0 => self.content(ui, area, &current),
            1 | 3 => self.names(ui, area, &current, app),
            _ => self.calendar(ui, area, &current),
        };
        if let Some((tag, right)) = choice {
            let negative = self.tab != 2 && (right || self.exclude);
            if let Some(updated) = Query::toggle(&self.query, &tag, negative) {
                self.query = updated;
                self.overflow = false;
            } else {
                self.overflow = true;
            }
        }
        let y = r.bottom() - 37.;
        line(ui, pos2(x, y - 10.), pos2(r.right(), y - 10.), tones().line);
        if self.overflow {
            label(
                ui,
                pos2(x, y + 18.),
                &fit(ui, tr("Busca longa demais."), w - 146., NORMAL, 13.),
                13.,
                RED,
            );
        } else if self.tab == 2 {
            label(
                ui,
                pos2(x, y + 18.),
                tr("Datas no seu fuso horário"),
                13.,
                tones().sub,
            );
        } else {
            let mut i = usize::from(self.exclude);
            tabs(
                ui,
                rect(x, y, 246., 36.),
                "filter-polarity",
                &[tr("Incluir"), tr("Omitir")],
                &mut i,
            );
            self.exclude = i == 1;
        }
        button(
            ui,
            rect(r.right() - 135., y, 135., 36.),
            "apply-filters",
            ic::MAGNIFYING_GLASS,
            tr("Aplicar"),
            Btn::Main,
        ) || apply
    }

    fn content(&self, ui: &Ui, r: Rect, current: &Query) -> Option<(String, bool)> {
        let gap = 6.;
        let w = (r.width() - 2. * gap) / 3.;
        let h = (r.height() - 6. * gap) / 7.;
        let options = [
            ("from:me", ic::USER, tr("Minhas")),
            ("mentions:me", ic::AT, tr("Minhas menções")),
            ("has:unread", ic::TRAY, tr("Não lidas")),
            ("has:link", ic::LINK, tr("Links")),
            ("has:file", ic::PAPERCLIP, tr("Arquivos")),
            ("has:image", ic::IMAGE, tr("Imagens")),
            ("has:audio", ic::WAVEFORM, tr("Áudio")),
            ("has:video", ic::FILM_STRIP, tr("Vídeo")),
            ("has:gif", ic::IMAGES, "GIF"),
            ("has:sticker", ic::STICKER, tr("Figurinha")),
            ("has:reaction", ic::SMILEY, tr("Reações")),
            ("has:poll", ic::CHART_BAR_HORIZONTAL, tr("Enquetes")),
            ("has:reply", ic::ARROW_BEND_UP_LEFT, tr("Respostas")),
            ("has:thread", ic::CHATS_CIRCLE, tr("Tópicos")),
            ("has:spoiler", ic::EYE_SLASH, tr("Spoiler")),
            ("has:code", ic::CODE, tr("Código")),
            ("has:edited", ic::PENCIL_SIMPLE, tr("Editadas")),
            ("has:pinned", ic::PUSH_PIN, tr("Fixadas")),
            ("has:saved", ic::BOOKMARK_SIMPLE, tr("Salvas")),
            ("has:reminder", ic::BELL, tr("Lembretes")),
            ("has:offline", ic::HARD_DRIVE, tr("Cópia local")),
        ];
        let mut choice = None;
        for (i, (tag, icon, title)) in options.into_iter().enumerate() {
            let b = rect(
                r.left() + (i % 3) as f32 * (w + gap),
                r.top() + (i / 3) as f32 * (h + gap),
                w,
                h,
            );
            if let Some(right) =
                option(ui, b, ("content", i), current.active(tag), icon, title, tag)
            {
                choice = Some((tag.to_string(), right));
            }
        }
        choice
    }

    fn names(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        current: &Query,
        app: &App,
    ) -> Option<(String, bool)> {
        let channels = self.tab == 3;
        let hint = if channels {
            tr("Buscar canal")
        } else {
            tr("Buscar membros")
        };
        let changed = input(
            ui,
            r.with_max_y(r.top() + 33.),
            "filter-name",
            &mut self.find,
            hint,
            80,
        )
        .changed();
        let keyword = folded(&self.find);
        let list = r.with_min_y(r.top() + 39.);
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(("filter-list", self.tab))
                .max_rect(list),
        );
        child.shrink_clip_rect(list);
        child.spacing_mut().item_spacing.y = 2.;
        let mut scroll = ScrollArea::vertical().auto_shrink([false; 2]);
        if changed {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        let mut choice = None;
        let matches: Vec<_> = if channels {
            app.rooms
                .iter()
                .enumerate()
                .filter_map(|(i, m)| folded(&m.name).contains(&keyword).then_some(i))
                .collect()
        } else {
            self.people
                .iter()
                .enumerate()
                .filter_map(|(i, m)| folded(&m.name).contains(&keyword).then_some(i))
                .collect()
        };
        if matches.is_empty() {
            middle(
                ui,
                list.center(),
                tr("Nenhum resultado"),
                BOLD,
                14.,
                tones().muted,
            );
        }
        scroll.show_rows(&mut child, 41., matches.len(), |ui, range| {
            for &i in &matches[range] {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width() - 6., 41.), Sense::hover());
                if channels {
                    let room = &app.rooms[i];
                    let tag = format!("in:{}", query::quoted(&room.name));
                    let icon = if room.kind == Kind::Voice {
                        ic::SPEAKER_HIGH
                    } else {
                        ic::HASH
                    };
                    if let Some(right) = option(
                        ui,
                        r,
                        ("room-filter", i),
                        current.active(&tag),
                        icon,
                        &room.name,
                        &tag,
                    ) {
                        choice = Some((tag, right));
                    }
                } else {
                    let p = &self.people[i];
                    let center = r.center().y;
                    avatar(ui, pos2(r.left() + 16., center), 28., p.avatar);
                    strong(
                        ui,
                        pos2(r.left() + 39., center),
                        &fit(ui, &p.name, r.width() - 312., BOLD, 14.),
                        14.,
                        tones().fg,
                    );
                    for (j, (tag, title, icon)) in [
                        (&p.from, tr("Autor"), ic::USER),
                        (&p.mention, tr("Menciona"), ic::AT),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let b = rect(r.right() - 268. + j as f32 * 137., center - 16., 131., 32.);
                        if let Some(right) = option(
                            ui,
                            b,
                            ("people-filter", i, j),
                            current.active(tag),
                            icon,
                            title,
                            tag,
                        ) {
                            choice = Some((tag.clone(), right));
                        }
                    }
                }
            }
        });
        choice
    }

    fn calendar(&mut self, ui: &Ui, r: Rect, current: &Query) -> Option<(String, bool)> {
        let today = Local::now().date_naive();
        let modes = [
            ("on", tr("No dia")),
            ("after", tr("Depois de")),
            ("before", tr("Antes de")),
        ];
        let mut choice = None;
        let y = r.top() + 45.;
        for (i, (_, name)) in modes.iter().enumerate() {
            let kind = if i == self.date_type {
                Btn::Soft
            } else {
                Btn::Ghost
            };
            if button(
                ui,
                rect(r.left(), y + 41. * i as f32, 140., 36.),
                &format!("filter-date-{i}"),
                "",
                name,
                kind,
            ) {
                self.date_type = i;
            }
        }
        let day_tag = |date| format!("{}:{date}", modes[self.date_type].0);
        if button(
            ui,
            rect(r.left(), y + 148., 140., 36.),
            "filter-today",
            ic::CALENDAR,
            tr("Hoje"),
            Btn::Sub,
        ) {
            self.month = today.with_day(1).unwrap();
            choice = Some((day_tag(today), false));
        }
        let r = r.with_min_x(r.left() + 164.);
        let y = r.top() + 17.;
        for (i, (x, icon, title, next)) in [
            (
                r.left() + 15.,
                ic::CARET_LEFT,
                tr("Anterior"),
                self.month.checked_sub_months(Months::new(1)),
            ),
            (
                r.right() - 15.,
                ic::CARET_RIGHT,
                tr("Próximo"),
                self.month.checked_add_months(Months::new(1)),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(next) = next.filter(|d| (1970..=9999).contains(&d.year()))
                && icon_btn(
                    ui,
                    square(pos2(x, y), 30.),
                    &format!("filter-month-{i}"),
                    icon,
                    title,
                    tones().sub,
                )
            {
                self.month = next;
            }
        }
        let month = timestamp::month(self.month.month0() as usize);
        let lang = moxim::i18n::language();
        let year = self.month.year();
        let title = if matches!(lang, 4 | 5) {
            format!("{year}年{month}")
        } else {
            format!("{month}  {year}")
        };
        middle(ui, pos2(r.center().x, y), &title, HEAVY, 15., tones().fg);
        let w = r.width() / 7.;
        let h = (r.height() - 60.) / 6.;
        for i in 0..7 {
            let name = timestamp::weekday(i);
            let short = if lang == 4 {
                name.chars().last().unwrap().to_string()
            } else {
                name.chars()
                    .take(if lang == 5 { 1 } else { 3 })
                    .collect::<String>()
                    .to_uppercase()
            };
            middle(
                ui,
                pos2(r.left() + (i as f32 + 0.5) * w, y + 30.),
                &short,
                BOLD,
                11.5,
                tones().muted,
            );
        }
        for day in 1..=31 {
            let Some(date) = self.month.with_day(day) else {
                break;
            };
            let i = self.month.weekday().num_days_from_monday() + day - 1;
            let b = rect(
                r.left() + (i % 7) as f32 * w,
                r.top() + 60. + (i / 7) as f32 * h,
                w,
                h,
            )
            .shrink(2.);
            let tag = day_tag(date);
            let chosen = modes
                .iter()
                .any(|(part, _)| current.active(&format!("{part}:{date}")) == Some(false));
            let a = action(ui, b, ("calendar", day));
            if chosen {
                bg(ui, b, 8, accent_surface());
            } else if a.hovered() || a.has_focus() {
                bg(ui, b, 8, tones().over);
            }
            if date == today || a.has_focus() {
                border(ui, b, 8, accent_ink());
            }
            middle(
                ui,
                b.center(),
                &day.to_string(),
                BOLD,
                13.,
                if chosen { accent_ink() } else { tones().fg },
            );
            a.widget_info(|| WidgetInfo::labeled(Role::Button, true, date.to_string()));
            if tip(a, &tag).clicked() {
                choice = Some((tag, false));
            }
        }
        choice
    }
}

fn option(
    ui: &Ui,
    b: Rect,
    key: impl std::hash::Hash + std::fmt::Debug,
    active: Option<bool>,
    icon: &str,
    title: &str,
    tag: &str,
) -> Option<bool> {
    let hit = action(ui, b, key);
    let (ink, fill, icon) = match active {
        Some(true) => (RED, RED.gamma_multiply(0.11), ic::MINUS_CIRCLE),
        Some(false) => (accent_ink(), accent_surface(), ic::CHECK),
        None if hit.hovered() || hit.has_focus() => (tones().fg, tones().over, icon),
        None => (tones().sub, tones().field, icon),
    };
    bg(ui, b, 8, fill);
    if active.is_some() || hit.has_focus() {
        border(ui, b, 8, ink.gamma_multiply(0.6));
    }
    glyph(ui, pos2(b.left() + 19., b.center().y), icon, 17., ink);
    strong(
        ui,
        pos2(b.left() + 35., b.center().y),
        &fit(ui, title, b.width() - 40., BOLD, 12.5),
        12.5,
        ink,
    );
    let state = match active {
        Some(true) => tr("Omitir"),
        Some(false) => tr("Incluir"),
        None => "",
    };
    let info = format!("{title}  {state}  ·  {tag}");
    hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, &info));
    let hit = tip(hit, &info);
    (hit.clicked() || hit.secondary_clicked()).then_some(hit.secondary_clicked())
}
