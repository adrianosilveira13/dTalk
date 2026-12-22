//! The channel, voice sidebar and private inbox share one conversation UI.
mod actions;
pub(super) mod composer;
mod details;
mod drafts;
pub(in crate::ui) mod emoji;
mod feed;
mod files;
mod filters;
mod forward;
mod keyboard;
mod markup;
pub(super) mod model;
mod navigate;
mod outgoing;
mod panels;
mod panes;
mod permalink;
mod polls;
mod query;
mod state;
pub(in crate::ui) mod stickers;
mod timestamp;
mod topics;
mod travel;
use super::*;
pub(super) use actions::Intent;
use model::Filter;
pub(super) use panels::Panel;
pub(super) use state::State;

impl App {
    pub(super) fn chat(&mut self, ui: &mut Ui, r: Rect, side: bool) {
        let Some(channel) = self.channel(self.focus).cloned() else {
            return;
        };
        self.remember_visit();
        let mut r = r;
        let thread = self.thread();
        let details = self.details_area(&mut r, side);
        let pad = if side { 12. } else { 21. };
        let x = r.left() + pad;
        let w = r.width() - 2. * pad;
        let mut top = r.top();
        self.chat_ui.marks.entry(thread).or_default();
        if side {
            let y = r.top() + 25.;
            glyph(ui, pos2(x + 9., y), ic::CHAT_TEXT, 19., tones().sub);
            let name = if w < 269. {
                tr("Chat")
            } else {
                tr("Chat da sala")
            };
            strong(
                ui,
                pos2(x + 26., y),
                &fit(ui, name, (w - 179.).max(25.), BOLD, 14.),
                14.,
                tones().fg,
            );
            self.chat_tools(ui, x + w - 94., y, false);
            if icon_btn(
                ui,
                square(pos2(x + w - 78., y), 29.),
                "voice-chat-expand",
                ic::CORNERS_OUT,
                tr("Ampliar chat"),
                tones().muted,
            ) {
                self.chat_ui.expanded = Some(self.focus);
            }
            if icon_btn(
                ui,
                square(pos2(x + w - 46., y), 29.),
                "search-side",
                ic::MAGNIFYING_GLASS,
                tr("Buscar no chat   Ctrl+F"),
                tones().muted,
            ) {
                if self.search.is_some() {
                    self.close_filter()
                } else {
                    self.start_search()
                }
            }
            if icon_btn(
                ui,
                square(pos2(x + w - 13., y), 29.),
                "chat-close",
                ic::X,
                tr("Fechar chat"),
                tones().muted,
            ) {
                self.toggle_chat();
                ui.ctx().request_repaint();
            }
            line(
                ui,
                pos2(r.left(), r.top() + 50.),
                pos2(r.right(), r.top() + 50.),
                tones().line,
            );
            top += 50.;
        }
        self.chat_panes(ui, r.with_min_y(top), side, &channel.name);
        if let Some(area) = details
            && self.thread() == thread
        {
            self.details_sidebar(ui, area);
        }
        if !side
            && self.live().is_some()
            && self.search.is_none()
            && !self.chat_ui.split
            && self.chat_ui.filter == Filter::All
        {
            self.mini_video(ui, rect(r.right() - 218., top + 4., 201., 113.));
        }
    }

    fn search_panel(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        let x = area.left();
        let mut y = area.top();
        let w = area.width();
        if let Some(query) = &mut self.search {
            let response = input(
                ui,
                rect(x, y, w - 135., 35.),
                "query",
                query,
                tr("Buscar mensagens"),
                query::MAX,
            );
            if self.search_focus {
                response.request_focus();
                self.search_focus = false
            }
            if icon_btn(
                ui,
                square(pos2(x + w - 114., y + 17.), 29.),
                "chat-filters",
                ic::FUNNEL_SIMPLE,
                tr("Filtros de busca"),
                tones().sub,
            ) {
                let filters = filters::Picker::new(
                    self,
                    self.search.as_deref().unwrap_or_default(),
                    None,
                    false,
                );
                self.chat_panel(Panel::Filters(Box::new(filters)));
            }
            if icon_btn(
                ui,
                square(pos2(x + w - 81., y + 17.), 29.),
                "find-server",
                ic::STACK,
                tr("Buscar no servidor   Ctrl+Shift+F"),
                tones().sub,
            ) {
                self.open_finder(ui.ctx(), false);
            }
            if icon_btn(
                ui,
                square(pos2(x + w - 48., y + 17.), 29.),
                "chat-sort",
                ic::ARROWS_DOWN_UP,
                if self.chat_ui.ascending {
                    tr("Mais recentes primeiro")
                } else {
                    tr("Mais antigas primeiro")
                },
                tones().sub,
            ) {
                self.chat_ui.ascending = !self.chat_ui.ascending;
            }
            if icon_btn(
                ui,
                square(pos2(x + w - 13., y + 17.), 28.),
                "clear-query",
                ic::X,
                tr("Sair da busca"),
                tones().sub,
            ) {
                self.close_filter();
                return 0.;
            }
            y += 40.;
            let mut left = x;
            let query = model::Query::parse(self.search.as_deref().unwrap_or_default());
            for (i, (tag, value)) in [
                (tr("Minhas"), "from:me"),
                (tr("Links"), "has:link"),
                (tr("Reações"), "has:reaction"),
                (tr("Enquetes"), "has:poll"),
                (tr("Imagens"), "has:image"),
                (tr("Respostas"), "has:reply"),
                (tr("Menções"), "mentions:me"),
            ]
            .into_iter()
            .enumerate()
            {
                let pill = rect(left, y, width(ui, tag, BOLD, 12.) + 21., 24.);
                if pill.right() > x + w {
                    break;
                }
                let hit = action(ui, pill, ("chat-filter", i));
                let q = self.search.as_deref().unwrap_or_default();
                let on = query.active(value) == Some(false);
                bg(
                    ui,
                    pill,
                    8,
                    if on {
                        accent_surface()
                    } else if hit.hovered() {
                        tones().over
                    } else {
                        tones().field
                    },
                );
                middle(
                    ui,
                    pill.center(),
                    tag,
                    BOLD,
                    12.,
                    if on { accent_ink() } else { tones().sub },
                );
                hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, tag));
                let hit = tip(hit, value);
                if hit.clicked() || hit.secondary_clicked() {
                    if let Some(updated) = model::Query::toggle(q, value, hit.secondary_clicked()) {
                        self.search = Some(updated);
                        self.search_focus = true;
                    } else {
                        self.notify(tr("Busca longa demais."));
                    }
                }
                left = pill.right() + 6.;
            }
            y += 30.;
        }
        if self.chat_ui.filter != Filter::All && !self.chat_ui.split {
            let f = self.chat_ui.filter;
            let (icon, title) = match f {
                Filter::Saved => (ic::BOOKMARK_SIMPLE, tr("Mensagens salvas").to_string()),
                Filter::Pinned => (ic::PUSH_PIN, tr("Mensagens fixadas").into()),
                Filter::Mentions => (ic::AT, tr("Minhas menções").into()),
                Filter::Files => (ic::PAPERCLIP, tr("Arquivos e mídia").into()),
                Filter::Topic(id) => (
                    ic::CHATS_CIRCLE,
                    self.thread_messages()
                        .iter()
                        .find(|m| m.id == id)
                        .map_or_else(
                            || tr("Tópico").to_string(),
                            |m| format!("{}  ·  {}", tr("Tópico"), model::short_text(m)),
                        ),
                ),
                Filter::All => unreachable!(),
            };
            let b = rect(x, y, w, 35.);
            bg(ui, b, 9, glass(accent_surface(), 195));
            glyph(ui, pos2(x + 17., y + 17.), icon, 17., accent_ink());
            strong(
                ui,
                pos2(x + 34., y + 17.),
                &fit(
                    ui,
                    &title,
                    w - if matches!(f, Filter::Topic(_)) {
                        116.
                    } else {
                        80.
                    },
                    BOLD,
                    13.,
                ),
                13.,
                tones().fg,
            );
            if let Filter::Topic(root) = f {
                let off = self
                    .chat_ui
                    .marks
                    .get(&self.thread())
                    .is_some_and(|m| m.muted_topics.contains(&root));
                if topics::bell(ui, pos2(b.right() - 52., y + 17.), root, off) {
                    self.mute_topic(root);
                }
            }
            if icon_btn(
                ui,
                square(pos2(b.right() - 18., y + 17.), 27.),
                "close-filter",
                ic::X,
                tr("Voltar à conversa"),
                tones().sub,
            ) {
                self.close_filter()
            }
            y += 40.;
        }
        y - area.top()
    }

    fn mini_video(&mut self, ui: &Ui, r: Rect) {
        let Some(live) = self.live() else { return };
        let mine = self.me == live.user;
        if mine && !self.preview_on {
            return;
        }
        let frame = self.frame();
        let Some(f) = frame else {
            return;
        };
        self.renderer.paint(ui, r, f);
        border(ui, r, 0, accent_fill());
        shell::live_badge(ui, pos2(r.left() + 37., r.top() + 17.));
        let a = action(ui, r.with_max_x(r.right() - 34.), "mini-preview");
        a.widget_info(|| {
            WidgetInfo::labeled(Role::Button, ui.is_enabled(), tr("Voltar à chamada"))
        });
        if a.hovered() || a.has_focus() {
            bg(ui, r, 0, Color32::from_black_alpha(65));
        }
        let expand = square(r.right_top() + vec2(-52., 17.), 29.);
        let close = square(r.right_top() + vec2(-18., 17.), 29.);
        bg(ui, expand.union(close), 9, glass(tones().base, 213));
        glyph(ui, expand.center(), ic::ARROWS_OUT, 18., Color32::WHITE);
        if a.clicked() {
            self.choose(self.voice);
        }
        if icon_btn(
            ui,
            close,
            "mini-close",
            ic::X,
            if mine {
                tr("Ocultar prévia")
            } else {
                tr("Parar de assistir")
            },
            tones().fg,
        ) {
            if mine {
                self.preview_on = false;
                self.act(Action::Preview(false));
            } else {
                self.send(Client::SelectScreen {
                    room: self.voice,
                    screen: None,
                });
            }
        }
    }
}

pub(super) fn chat_art(ui: &Ui, c: Pos2) {
    let p = ui.painter();
    p.circle_filled(c, 47., glass(tones().sub, 14));
    let back = accent().lerp_to_gamma(accent_ink(), 0.16);
    solid(ui, c + vec2(12., 5.), ic::CHAT_CIRCLE, 59., back);
    solid(ui, c + vec2(-10., -8.), ic::CHAT_CIRCLE, 62., accent_ink());
    for i in -1..=1 {
        p.circle_filled(c + vec2(-10. + i as f32 * 9., -8.), 2.7, accent_surface());
    }
    solid(ui, c + vec2(45., -25.), ic::SPARKLE, 17., accent_ink());
    solid(ui, c + vec2(-44., 19.), ic::SPARKLE, 13., back);
    p.circle_filled(c + vec2(-42., -28.), 2., accent_ink());
}
// Measure both descriptions at the actual column width. Narrow conversations
// need a second line, especially when a thread or a details panel is open.
fn welcome(app: &App, ui: &Ui, r: Rect, name: &str, bottom: bool) -> f32 {
    let person = app.direct_profile();
    let voice = app
        .channel(app.focus)
        .is_some_and(|r| r.kind == Kind::Voice);
    let (intro, privacy, size) = if person.is_some() {
        let intro = if matches!(app.thread(), Thread::Group(_)) {
            tr("Só as pessoas deste grupo recebem as mensagens.")
        } else {
            tr("As mensagens vão apenas para essa pessoa.")
        };
        (
            intro,
            Some(tr(
                "Histórico salvo somente nos dispositivos dos participantes.",
            )),
            13.,
        )
    } else if voice {
        (
            tr("Leia e escreva aqui mesmo sem entrar na chamada."),
            None,
            14.,
        )
    } else {
        (tr("Este é o início do canal de texto."), None, 14.)
    };
    let height = |s: &str| {
        ui.painter()
            .layout(s.to_owned(), font(NORMAL, size), tones().sub, r.width())
            .size()
            .y
    };
    let intro_y = if person.is_some() { 107. } else { 113. };
    let privacy_y = intro_y + height(intro) + 3.;
    let h = (privacy_y + privacy.map_or(0., height) + 6.).max(150.);
    let y = if bottom { r.bottom() - h } else { r.top() };
    if !ui.is_rect_visible(rect(r.left(), y, r.width(), h)) {
        return h;
    }
    let c = pos2(r.left() + 29., y + 34.);
    let title = if let Some(person) = person {
        app.private_avatar(ui, c, 58., person.avatar);
        person.name.clone()
    } else {
        ui.painter().circle_filled(c, 29., tones().field);
        glyph(
            ui,
            c,
            if voice { ic::SPEAKER_HIGH } else { ic::HASH },
            34.,
            accent_ink(),
        );
        interpolate(
            if voice {
                "Chat de {name}"
            } else {
                "Boas-vindas a #{name}!"
            },
            &[&name],
        )
    };
    text(
        ui,
        pos2(r.left(), y + 90.),
        Align2::LEFT_CENTER,
        &fit(ui, &title, r.width() - 8., HEAVY, 24.),
        HEAVY,
        24.,
        tones().fg,
    );
    paragraph(ui, r.with_min_y(y + intro_y), intro, size, tones().sub);
    if let Some(privacy) = privacy {
        paragraph(
            ui,
            r.with_min_y(y + privacy_y),
            privacy,
            size,
            tones().muted,
        );
    }
    h
}
