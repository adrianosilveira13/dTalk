use super::*;
use peer_rooms::{Availability, RosterMember};

const ROW: f32 = 34.;
const MAX_ROWS: usize = 6;
const HEAD: f32 = 27.;

#[derive(Clone)]
pub(super) struct Suggestion {
    range: Range<usize>,
    label: String,
    value: String,
    icon: &'static str,
    help: &'static str,
    face: Option<(Uid, u8, Availability)>,
}

/// Keep catalog positions and roster entries until a visible row or a
/// keyboard choice actually needs a formatted string.
#[derive(Default)]
pub(super) struct Menu {
    heading: &'static str,
    range: Range<usize>,
    fixed: Vec<Suggestion>,
    roster: Arc<[RosterMember]>,
    people: Vec<usize>,
    emoji: Vec<usize>,
    tone: usize,
}

impl Menu {
    pub(super) fn len(&self) -> usize {
        self.fixed.len() + self.people.len() + self.emoji.len()
    }
    pub(super) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(super) fn choice(&self, index: usize) -> Suggestion {
        if let Some(row) = self.fixed.get(index) {
            return row.clone();
        }
        let i = index - self.fixed.len();
        if let Some(&person) = self.people.get(i) {
            let p = &self.roster[person];
            let name = &p.profile.name;
            let mut label = format!("@{name}");
            let ambiguous = self.roster.iter().any(|other| {
                let n = &other.profile.name;
                other.id != p.id
                    && (moxim::core::reference::name_span(name, n).is_some()
                        || moxim::core::reference::name_span(n, name).is_some())
            });
            let value = if ambiguous
                || label == SILENT
                || Audience::parse(&label).is_some()
                || name.contains(['`', '|', '*', '\\', '<', '>'])
            {
                format!("<@{}> ", p.id)
            } else {
                format!("{label} ")
            };
            if ambiguous {
                label.push_str(&format!(" · {:04x}", p.id & 0xffff));
            }
            return Suggestion {
                range: self.range.clone(),
                label,
                value,
                icon: ic::AT,
                help: tr("Mencionar"),
                face: Some((p.id, p.profile.avatar, p.status)),
            };
        }
        let item = &emoji::catalog()[self.emoji[i - self.people.len()]];
        let icon = item.symbol(self.tone);
        Suggestion {
            range: self.range.clone(),
            label: format!(":{}:", item.code),
            value: format!("{icon} "),
            icon: ic::SMILEY,
            help: item.name,
            face: None,
        }
    }
}

pub(super) fn rows(anchor: Rect, chat: Rect) -> usize {
    (((anchor.top() - chat.top() - HEAD - 20.) / ROW).floor() as usize).clamp(1, MAX_ROWS)
}

fn commands() -> [(&'static str, &'static str); 24] {
    [
        ("/poll", tr("Criar enquete")),
        ("/spoiler", tr("Spoiler")),
        ("/me", tr("Itálico")),
        ("/shrug", tr("Dar de ombros")),
        ("/tableflip", tr("Virar a mesa")),
        ("/unflip", tr("Arrumar a mesa")),
        ("/search", tr("Buscar mensagens")),
        ("/saved", tr("Mensagens salvas")),
        ("/help", tr("Atalhos do chat")),
        ("/emoji", tr("Inserir emoji")),
        ("/sticker", tr("Figurinhas e GIFs")),
        ("/gif", "GIFs"),
        ("/pins", tr("Mensagens fixadas")),
        ("/mentions", tr("Minhas menções")),
        ("/files", tr("Arquivos e mídia")),
        ("/unread", tr("Não lidas")),
        ("/code", tr("Bloco de código")),
        ("/quote", tr("Citação")),
        ("/time", tr("Inserir horário")),
        ("/threads", tr("Tópicos")),
        ("/details", tr("Detalhes da conversa")),
        ("/drafts", tr("Rascunhos")),
        ("/server", tr("Buscar no servidor")),
        ("/reminders", tr("Lembretes")),
    ]
}

fn fragment(s: &str, pos: usize) -> Option<(usize, char, &str)> {
    let part = &s[..byte(s, pos)];
    let token = part.rsplit(char::is_whitespace).next()?;
    let count = token.chars().count();
    if count == 0 || count > 33 {
        return None;
    }
    let prefix = token.chars().next()?;
    if !matches!(prefix, '#' | '@' | ':' | '/') || prefix == '/' && token != part {
        return None;
    }
    Some((part.chars().count() - count, prefix, &token[1..]))
}

impl App {
    pub(super) fn suggestions(&self, ctx: &Context) -> Menu {
        let thread = self.thread();
        if self.chat_ui.dismissed || self.dialog.is_some() {
            return Menu::default();
        }
        let Some(text) = self.drafts.get(&self.draft_key()).filter(|v| !v.is_empty()) else {
            return Menu::default();
        };
        let selected = self.selected_text(ctx);
        if !selected.is_empty() {
            return Menu::default();
        }
        let Some((start, prefix, value)) = fragment(text, selected.start) else {
            return Menu::default();
        };
        let mut list = Menu {
            heading: match prefix {
                '@' => tr("Mencionar"),
                '#' => tr("Canais"),
                ':' => tr("Inserir emoji"),
                _ => tr("Comandos do chat"),
            },
            range: start..selected.start,
            tone: self.chat_ui.emoji_tone,
            ..Default::default()
        };
        let q = search_key(value.trim_end_matches(':'));
        let mut add = |label: String, value: String, icon, help| {
            list.fixed.push(Suggestion {
                range: start..selected.start,
                label,
                value,
                icon,
                help,
                face: None,
            })
        };
        match prefix {
            '@' => {
                if start == 0 && self.editing.is_none() && !q.is_empty() && "silent".starts_with(&q)
                {
                    add(
                        SILENT.to_owned(),
                        format!("{SILENT} "),
                        ic::BELL_SLASH,
                        tr("Enviar sem som"),
                    );
                }
                let leading = self.drafts.get(&self.draft_key()).is_some_and(|d| {
                    let before = d.chars().take(start).collect::<String>();
                    before.trim().is_empty() || before.trim() == SILENT
                });
                if leading
                    && self.editing.is_none()
                    && !thread.private()
                    && self.admin()
                    && !q.is_empty()
                {
                    for (tag, aliases, help) in [
                        (
                            Audience::Everyone,
                            ["everyone", "todos"],
                            tr("Todos no canal"),
                        ),
                        (Audience::Here, ["here", "aqui"], tr("Disponíveis agora")),
                    ] {
                        if aliases.iter().any(|alias| alias.starts_with(&q)) {
                            let token = tag.token();
                            add(token.to_owned(), format!("{token} "), ic::USERS_THREE, help);
                        }
                    }
                }
                list.roster = self.roster();
                for (i, p) in list.roster.iter().enumerate() {
                    let included = match thread {
                        Thread::Direct(id) => p.id == id || p.id == self.me,
                        Thread::Group(id) => self.group(id).is_some_and(|g| g.contains(p.device)),
                        Thread::Room(_) => true,
                    };
                    if included && (q.is_empty() || search_key(&p.profile.name).contains(&q)) {
                        list.people.push(i);
                    }
                }
            }
            '#' => {
                for room in &self.rooms {
                    if search_key(&room.name).contains(&q) {
                        let title = format!("#{}", room.name);
                        add(title.clone(), format!("{title} "), ic::HASH, tr("Canal"));
                    }
                }
            }
            ':' => {
                list.emoji = emoji::find(emoji::default_order(), value, 0);
            }
            '/' if self.editing.is_none()
                && selected.start == text.chars().count()
                && !self.chat_ui.files.attached(self.draft_key()) =>
            {
                let mut all = commands();
                all.sort_by_key(|(key, _)| !key[1..].starts_with(&q));
                for (key, label) in all {
                    if key[1..].starts_with(&q) || search_key(label).contains(&q) {
                        add(key.into(), format!("{key} "), ic::COMMAND, label);
                    }
                }
            }
            _ => {}
        }
        list
    }
    pub(super) fn complete(&mut self, ctx: &Context, item: Suggestion) {
        let cmd = item.value.trim();
        if matches!(
            cmd,
            "/poll"
                | "/help"
                | "/saved"
                | "/search"
                | "/emoji"
                | "/sticker"
                | "/gif"
                | "/pins"
                | "/mentions"
                | "/files"
                | "/unread"
                | "/time"
                | "/threads"
                | "/details"
                | "/drafts"
                | "/server"
                | "/reminders"
        ) {
            self.drafts.remove(&self.draft_key());
            self.command_text(ctx, &mut cmd.to_string());
        } else {
            if item.icon == ic::SMILEY
                && let Some(icon) = item.value.chars().next()
            {
                self.remember_emoji(icon.encode_utf8(&mut [0; 4]));
            }
            self.substitute(item.range, &item.value, "", false);
        }
        self.chat_ui.suggestion = 0;
        self.chat_ui.suggesting = false;
    }
    pub(super) fn suggestion_list(
        &mut self,
        ui: &mut Ui,
        anchor: Rect,
        chat: Rect,
        items: Menu,
        reveal: bool,
    ) {
        let count = items.len();
        let shown = rows(anchor, chat).min(count);
        let header = if count > shown { HEAD } else { 0. };
        let height = ROW * shown as f32 + 12. + header;
        let area = rect(
            anchor.left(),
            anchor.top() - height - 6.,
            anchor.width().min(430.),
            height,
        );
        self.chat_ui.popup = Some(area);
        let list = area.shrink(6.).with_min_y(area.top() + 6. + header);
        // Claim gaps and the header too, so a click can't follow a link behind the menu.
        let shield = ui.interact(
            area,
            ui.scope_id().with("completion-surface"),
            Sense::click(),
        );
        if shield.clicked() || shield.secondary_clicked() {
            ui.memory_mut(|mem| mem.request_focus(self.compose_id()));
        }
        bg(ui, area, 11, tones().panel);
        border(ui, area, 11, rim());
        let selected = self.chat_ui.suggestion % count;
        if header > 0. {
            let y = area.top() + 17.;
            let pos = format!("{} / {count}", selected + 1);
            let gap = width(ui, &pos, BOLD, 12.) + 23.;
            let hints = "↑↓   PgUp   PgDn   Tab";
            let hint_w = width(ui, hints, NORMAL, 11.5);
            let heading = items.heading;
            let title = fit(ui, heading, area.width() - gap - 19., BOLD, 12.);
            strong(ui, pos2(area.left() + 14., y), &title, 12., accent_ink());
            if width(ui, &title, BOLD, 12.) + gap + hint_w + 43. < area.width() {
                text(
                    ui,
                    pos2(area.right() - gap, y),
                    Align2::RIGHT_CENTER,
                    hints,
                    NORMAL,
                    11.5,
                    tones().muted,
                );
            }
            text(
                ui,
                pos2(area.right() - 14., y),
                Align2::RIGHT_CENTER,
                &pos,
                BOLD,
                12.,
                tones().sub,
            );
            line(
                ui,
                pos2(list.left() + 4., list.top() - 3.),
                pos2(list.right() - 4., list.top() - 3.),
                tones().line,
            );
        }
        let mut child = ui.new_child(UiBuilder::new().max_rect(list).id_salt("suggestions"));
        child.shrink_clip_rect(list);
        child.spacing_mut().item_spacing.y = 1.;
        let mut scroll = ScrollArea::vertical()
            .auto_shrink([false; 2])
            .animated(false);
        if reveal {
            let first = selected.saturating_sub(shown / 2).min(count - shown);
            scroll = scroll.vertical_scroll_offset(first as f32 * ROW);
        }
        let mut pick = None;
        let scrolled = scroll.show_rows(&mut child, ROW - 1., count, |ui, range| {
            for i in range {
                let (b, _) = ui.allocate_exact_size(
                    vec2(
                        list.width() - if count > shown { 10. } else { 0. },
                        ROW - 1.,
                    ),
                    Sense::hover(),
                );
                let item = items.choice(i);
                let hit = action(ui, b, ("suggest", i));
                hit.widget_info(|| {
                    WidgetInfo::labeled(
                        Role::ListBoxOption,
                        hit.enabled(),
                        format!("{}  {}", item.label, item.help),
                    )
                });
                hit.ctx
                    .accesskit_node_builder(hit.id, |node| node.set_selected(i == selected));
                let fill = if i == selected {
                    accent_surface()
                } else if hit.hovered() {
                    tones().over
                } else {
                    tones().panel
                };
                bg(ui, b, 7, fill);
                let c = b.left_center() + vec2(17., 0.);
                if let Some((id, avatar, status)) = item.face {
                    self.member_avatar(ui, c, 23., id, avatar);
                    status_dot(ui, c + vec2(8., 8.), fill, status);
                } else if item.icon == ic::SMILEY {
                    middle(ui, c, item.value.trim(), NORMAL, 19., tones().fg);
                } else {
                    glyph(ui, c, item.icon, 16., accent_ink());
                }
                let wide = b.width() > 275. && !item.help.is_empty();
                let max = if wide {
                    b.width() * 0.48 - 10.
                } else {
                    b.width() - 44.
                };
                strong(
                    ui,
                    b.left_center() + vec2(36., 0.),
                    &fit(ui, &item.label, max, BOLD, 13.),
                    13.,
                    tones().fg,
                );
                if wide {
                    text(
                        ui,
                        b.right_center() - vec2(10., 0.),
                        Align2::RIGHT_CENTER,
                        &fit(ui, item.help, b.width() * 0.52 - 45., NORMAL, 12.),
                        NORMAL,
                        12.,
                        tones().muted,
                    );
                }
                let truncated = !wide || width(ui, item.help, NORMAL, 12.) > b.width() * 0.52 - 45.;
                let hit = if truncated { tip(hit, item.help) } else { hit };
                if hit.clicked() {
                    pick = Some(item);
                }
            }
        });
        if !reveal {
            let first = (scrolled.state.clamped_offset().y / ROW).round() as usize;
            let active = selected.clamp(first, first + shown - 1).min(count - 1);
            if active != selected {
                self.chat_ui.suggestion = active;
                ui.ctx().request_repaint();
            }
        }
        #[cfg(debug_assertions)]
        {
            self.chat_ui.qa_suggestions = (count, shown, scrolled.state.clamped_offset().y);
        }
        if let Some(item) = pick {
            self.complete(ui.ctx(), item);
        }
    }
    pub(super) fn command_text(&mut self, ctx: &Context, text: &mut String) -> bool {
        let (cmd, rest) = text.split_once(' ').unwrap_or((text.as_str(), ""));
        let value = rest.trim();
        let slot = self.draft_key();
        let result = match cmd {
            "/reminders" | "/lembretes" if value.is_empty() => {
                self.open_reminders(ctx);
                None
            }
            "/details" | "/detalhes" if value.is_empty() => {
                self.toggle_details();
                None
            }
            "/drafts" | "/rascunhos" if value.is_empty() => {
                self.open_chat_drafts();
                None
            }
            "/server" | "/servidor" if value.is_empty() => {
                self.open_finder(ctx, false);
                None
            }
            "/threads" | "/topicos" if value.is_empty() => {
                self.show_topics();
                None
            }
            "/time" | "/hora" if value.is_empty() => {
                self.chat_panel(Panel::Time(timestamp::Form::new(None, None)));
                None
            }
            "/poll" | "/enquete" => {
                let mut panel = Panel::poll();
                if let Panel::Poll(form) = &mut panel {
                    form.question = value.chars().take(200).collect()
                }
                self.chat_panel(panel);
                None
            }
            "/help" | "/ajuda" => {
                self.chat_panel(Panel::Help);
                None
            }
            "/saved" | "/salvas" => {
                self.filter_messages(Filter::Saved);
                None
            }
            "/emoji" if value.is_empty() => {
                self.emoji_picker(None);
                None
            }
            "/sticker" | "/figurinha" if value.is_empty() => {
                self.open_stickers(ctx);
                None
            }
            "/gif" if value.is_empty() => {
                self.open_collection(ctx, 2);
                None
            }
            "/pins" | "/fixadas" if value.is_empty() => {
                self.filter_messages(Filter::Pinned);
                None
            }
            "/mentions" | "/mencoes" if value.is_empty() => {
                self.filter_messages(Filter::Mentions);
                None
            }
            "/files" | "/arquivos" if value.is_empty() => {
                self.filter_messages(Filter::Files);
                None
            }
            "/unread" | "/naolidas" if value.is_empty() => {
                self.open_unread(ctx);
                None
            }
            "/quote" | "/citar" if !value.is_empty() => Some(
                value
                    .lines()
                    .map(|line| format!("> {line}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            "/code" | "/codigo" if !value.is_empty() => Some(format!("```\n{value}\n```")),
            "/search" | "/buscar" => {
                self.start_search();
                self.search = Some(value.into());
                None
            }
            "/me" if !value.is_empty() => Some(format!("*{value}*")),
            "/spoiler" if !value.is_empty() => Some(format!("||{value}||")),
            "/shrug" => Some(format!(r"{value} ¯\\_(ツ)_/¯")),
            "/tableflip" => Some(format!("{value} (╯°□°）╯︵ ┻━┻")),
            "/unflip" => Some(format!("{value} ┬─┬ ノ( ゜-゜ノ)")),
            _ => return false,
        };
        if let Some(s) = result {
            *text = s.trim().to_owned();
            false
        } else {
            self.drafts.remove(&slot);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_menu_reaches_the_last_result_without_changing_the_character_range() {
        let menu = Menu {
            range: 3..4,
            emoji: emoji::default_order().to_vec(),
            ..Default::default()
        };
        assert_eq!(menu.len(), emoji::catalog().len());
        let last = menu.choice(menu.len() - 1);
        assert_eq!(last.range, 3..4);
        assert_eq!(
            last.value.trim(),
            emoji::catalog()[*menu.emoji.last().unwrap()].base
        );
        let names = commands().map(|(name, _)| name);
        for (i, name) in names.iter().enumerate() {
            assert!(name.starts_with('/') && !names[..i].contains(name));
        }
    }

    #[test]
    fn popup_is_for_the_token_under_the_cursor_not_for_urls_or_email() {
        assert_eq!(fragment("🌐 olha @Zo", 10), Some((7, '@', "Zo")));
        assert_eq!(fragment("oi #café!", 8), Some((3, '#', "café")));
        assert!(fragment("nome@x", 6).is_none());
        assert!(fragment("https://example.org", 19).is_none());
        assert!(fragment("text /me", 8).is_none());
    }
}
