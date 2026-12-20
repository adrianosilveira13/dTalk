use super::*;
use crate::platform::Network;
mod devices;
pub(super) use devices::quick::{AudioButton, QuickAudio};
mod guide;
mod invites;
mod manage;
mod peers;
mod settings;
pub(super) use settings::{Folder, inline_slider};
mod share;

pub(super) enum Confirm {
    Switch(Uid),
    Transfer {
        from: peer_rooms::PublicKey,
        room: Uid,
        message: String,
    },
    Leave,
    Clear,
    DeleteRoom(Uid),
    DeleteMessage {
        thread: Thread,
        id: u64,
    },
    Kick(Uid),
    StopGuest(Screen),
}
pub(super) struct Edit {
    photo: Option<Box<manage::Photo>>,
    id: Option<Uid>,
    name: String,
    icon: u8,
    kind: Option<Kind>,
    focus: bool,
}
pub(super) enum Dialog {
    Soundboard(Box<board::Board>),
    Wallpaper(Box<wall::Editor>),
    PeerPanel(Box<peers::Panel>),
    PeerRelays(Box<peers::Relays>),
    PeerReports(Box<peers::Reports>),
    PeerLive(Box<peers::Live>),
    PeerRecovery(peers::Recovery),
    PeerSetup(Box<peers::Setup>),
    Confirm(Confirm),
    ServerMenu(Pos2),
    Volume { anchor: Pos2, video: bool },
    Person(Uid),
    Help,
    Guide,
    Packages,
    Stats,
    Quality,
    Emoji,
    Message(u64),
    Create(Edit),
    Preferences(Box<settings::Preferences>),
    Share(Box<share::Picker>),
    Join { code: String, focus: bool },
}

impl Dialog {
    #[cfg(debug_assertions)]
    pub(super) fn test_phase(&self) -> Option<audio::TestPhase> {
        if let Self::Preferences(form) = self {
            form.audio.test_phase()
        } else {
            None
        }
    }

    fn frame(&self) -> (&'static str, &'static str, f32, f32) {
        match self {
            Self::Soundboard(_) => unreachable!(),
            Self::PeerReports(_) => ("peer-reports", tr("Métricas locais"), 606., 500.),
            Self::PeerRecovery(_) => ("peer-recover", tr("Reconectar ao servidor"), 606., 500.),
            Self::PeerLive(_) => ("peer-live", tr("Painel P2P"), 606., 500.),
            Self::PeerPanel(_) => ("peers", tr("Opções do servidor"), 456., 390.),
            Self::PeerRelays(_) => ("peer-relays", tr("Relay próprio"), 606., 500.),
            Self::PeerSetup(s) => ("peer-setup", s.title(), 606., s.height()),
            Self::ServerMenu(_) => ("server", tr("Servidor"), 264., 326.),
            Self::Share(f) => (
                "share",
                if f.replace.is_some() {
                    tr("Ajustar transmissão")
                } else {
                    tr("Transmitir tela")
                },
                950.,
                690.,
            ),
            Self::Join { .. } => ("join", tr("Entrar com convite"), 458., 268.),
            Self::Create(e) if e.kind.is_some() => (
                "channel",
                if e.id.is_none() {
                    tr("Criar canal")
                } else {
                    tr("Editar canal")
                },
                424.,
                if e.id.is_none() { 296. } else { 244. },
            ),
            Self::Create(e) => (
                "guild",
                if e.id.is_none() {
                    tr("Criar servidor")
                } else {
                    tr("Editar servidor")
                },
                424.,
                382.,
            ),
            Self::Confirm(_) => ("confirm", tr("Confirmar ação"), 456., 220.),
            Self::Preferences(_) => ("prefs", tr("Configurações"), 998., 658.),
            Self::Volume { .. } => ("volume", tr("Áudio da chamada"), 344., 272.),
            Self::Wallpaper(_) => ("wallpaper", tr("Fundos"), 468., 506.),
            Self::Person(_) => ("person", tr("Participante"), 345., 420.),
            Self::Help => ("help", tr("Ajuda e atalhos"), 642., 432.),
            Self::Guide => ("guide", tr("Guia do Manga"), 672., 458.),
            Self::Packages => ("packages", tr("Arquivos desta versão"), 672., 444.),
            Self::Quality => ("quality", tr("Qualidade da conexão"), 620., 436.),
            Self::Stats => ("stats", tr("Estatísticas de vídeo"), 424., 393.),
            Self::Emoji => ("emoji", tr("Inserir emoji"), 382., 228.),
            Self::Message(_) => ("message", tr("Mensagem"), 343., 294.),
        }
    }
}
impl App {
    pub(super) fn dialogs(
        &mut self,
        ctx: &Context,
        host: Option<platform::previews::Host>,
        updates: impl FnOnce(&mut Ui, Rect),
        quality: impl FnOnce(&mut Ui, Rect),
    ) {
        let Some(mut dialog) = self.dialog.take() else {
            self.crop = None;
            return;
        };
        if self.crop.is_some() {
            self.show_crop(ctx, &mut dialog);
            self.dialog = Some(dialog);
            return;
        }
        if let Dialog::Soundboard(board) = &mut dialog {
            if self.voice != 0 && !board.show(self, ctx) {
                self.dialog = Some(dialog);
            }
            return;
        }
        if matches!(dialog, Dialog::PeerLive(_)) && !self.admin() {
            self.peer_code = None;
            return;
        }
        let (key, title, w, h) = match &dialog {
            Dialog::Person(id) if self.person(*id).is_none() => {
                ("offline-member", tr("Participante"), 345., 202.)
            }
            _ => dialog.frame(),
        };
        let audio = matches!(dialog, Dialog::Volume { .. });
        let server = matches!(dialog, Dialog::ServerMenu(_));
        let h = if server && !self.admin() { 206. } else { h };
        let panel = matches!(dialog, Dialog::Preferences(_));
        let mut close = false;
        let id = self.scope.with(("dialog", key));
        let inset = if panel {
            0
        } else if server || audio {
            18
        } else {
            PANEL_INSET as i8
        };
        let mut modal = Modal::new(id)
            .backdrop_color(glass(tones().base, 160))
            .frame(frosted_frame(if audio || server { 16 } else { 20 }).inner_margin(inset));
        let outer = vec2(w, h) + Vec2::splat(2. * inset as f32 + 2.);
        let anchor = match dialog {
            Dialog::Volume { anchor, .. } => Some(anchor - vec2(outer.x * 0.60, outer.y + 16.)),
            Dialog::ServerMenu(point) => Some(point),
            _ => None,
        };
        if let Some(anchor) = anchor {
            let screen = ctx.content_rect().shrink(8.);
            let top = anchor.min(screen.max - outer).max(screen.min);
            modal = modal.backdrop_color(Color32::TRANSPARENT).area(
                Modal::default_area(id).anchor(Align2::LEFT_TOP, top - ctx.content_rect().min),
            );
        }
        let response = modal.show(ctx, |ui| {
            if let Dialog::Preferences(form) = &mut dialog {
                let size = vec2(w, h).min(ctx.content_rect().size() - vec2(40., 40.));
                let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                close = self.preferences(ui, r, form, updates);
                return;
            }
            let size = if matches!(dialog, Dialog::Share(_)) {
                vec2(w, h).min(ctx.content_rect().size() - vec2(78., 76.))
            } else {
                vec2(w, h)
            };
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            let (x, y) = (r.left(), r.top());
            if audio {
                glyph(ui, pos2(x + 9., y + 16.), ic::FADERS, 18., accent_ink());
            }
            let title = if server {
                self.guild().map_or(title, |g| g.name.as_str())
            } else {
                title
            };
            let offset = if audio { 29. } else { 0. };
            let font_size = if server || audio { 17. } else { 21. };
            text(
                ui,
                pos2(x + offset, y + 16.),
                Align2::LEFT_CENTER,
                &fit(ui, title, w - offset - 32., HEAVY, font_size),
                HEAVY,
                font_size,
                tones().fg,
            );
            if icon_btn(
                ui,
                square(pos2(r.right() - 12., y + 16.), 29.),
                "close-modal",
                ic::X,
                tr("Fechar   Esc"),
                tones().sub,
            ) {
                close = true;
            }
            if close || (!Popup::is_any_open(ctx) && ui.input(|i| i.key_pressed(Key::Escape))) {
                close = true;
                return;
            }
            let result = match &mut dialog {
                Dialog::PeerReports(form) => self.peer_reports(ui, r, form),
                Dialog::PeerRecovery(form) => self.peer_recovery(ui, r, form),
                Dialog::PeerLive(form) => self.live_panel(ui, r, form),
                Dialog::PeerPanel(form) => self.server_details(ui, r, form),
                Dialog::PeerRelays(form) => self.relay_form(ui, r, form),
                Dialog::PeerSetup(form) => self.setup_peer(ui, r, form),
                Dialog::Share(form) => self.share_form(ui, r, form, host),
                Dialog::Join { code, focus } => self.join_form(ui, r, code, focus),
                Dialog::Create(edit) => self.create_form(ui, r, edit),
                Dialog::Confirm(kind) => self.confirm(ui, r, kind),
                Dialog::ServerMenu(_) => self.server_menu(ui, r),
                Dialog::Person(id) => self.member_info(ui, r, *id),
                Dialog::Wallpaper(editor) => editor.show(self, ui, r),
                Dialog::Preferences(_) | Dialog::Soundboard(_) => unreachable!(),
                Dialog::Volume { .. } => self.volumes(ui, r),
                Dialog::Quality => {
                    quality(ui, r);
                    false
                }
                Dialog::Stats => self.video_stats(ui, r),
                Dialog::Help => self.help(ui, r),
                Dialog::Guide => self.guide(ui, r),
                Dialog::Packages => self.packages_dialog(ui, r),
                Dialog::Emoji => self.emojis(ui, r),
                Dialog::Message(id) => self.message_menu(ui, r, *id),
            };
            close |= result;
        });
        let saving = matches!(&dialog, Dialog::Wallpaper(editor) if editor.saving());
        if (saving || (!close && !response.should_close())) && self.dialog.is_none() {
            self.dialog = Some(dialog);
        } else if let Dialog::Preferences(mut form) = dialog {
            self.finish_panel(&mut form);
        } else {
            self.flush_prefs();
        }
    }

    fn emojis(&mut self, ui: &Ui, r: Rect) -> bool {
        let options = [
            "😀", "😄", "😂", "😎", "😉", "😍", "😅", "😮", "😊", "😱", "😢", "😡", "😴", "😈",
            "👻", "💀", "👍", "👎", "👏", "👋", "✌", "❤", "💜", "🔥", "💯", "⭐", "🚀", "🎮", "🎉",
            "⚡", "🎵", "✅",
        ];
        for (i, s) in options.iter().enumerate() {
            let c = pos2(
                r.left() + 24. + (i % 8) as f32 * 47.5,
                r.top() + 68. + (i / 8) as f32 * 44.,
            );
            let a = action(ui, square(c, 40.), ("em", i));
            a.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), *s));
            if a.hovered() {
                bg(ui, a.rect, 8, tones().over);
            }
            middle(
                ui,
                c,
                s,
                NORMAL,
                22.,
                if a.hovered() {
                    tones().fg
                } else {
                    accent_ink()
                },
            );
            if a.clicked() {
                let draft = self.drafts.entry(self.thread()).or_default();
                if draft.chars().count() < MAX_TEXT {
                    draft.push_str(s);
                }
                ui.memory_mut(|mem| mem.request_focus(self.scope.with(("compose", self.thread()))));
                return true;
            }
        }
        false
    }
    fn message_menu(&mut self, ui: &Ui, r: Rect, id: u64) -> bool {
        let Some(m) = self.thread_messages().iter().find(|m| m.id == id).cloned() else {
            return true;
        };
        let x = r.left();
        let t = r.top();
        let w = r.width();
        let who = strong(
            ui,
            pos2(x, t + 51.),
            &fit(ui, &m.profile.name, w - 80., BOLD, 13.),
            13.,
            accent_ink(),
        );
        label(
            ui,
            pos2(who.right() + 12., t + 51.),
            &platform::formatted_time(m.time),
            12.,
            tones().muted,
        );
        for idx in 0..6 {
            let c = pos2(x + 25. + idx as f32 * 58.5, t + 94.);
            let a = action(
                ui,
                Rect::from_center_size(c, vec2(50., 40.)),
                ("reaction", idx),
            );
            bg(
                ui,
                a.rect,
                9,
                if a.hovered() {
                    tones().over
                } else {
                    tones().field
                },
            );
            solid(ui, c, reaction_symbol(idx), 22., reaction_color(idx));
            if a.clicked() {
                self.chat_action(DirectAction::React { id, icon: idx });
                return true;
            }
        }
        let mut y = t + 130.;
        for (i, ico, title) in [
            (0, ic::COPY, tr("Copiar texto")),
            (1, ic::ARROW_BEND_UP_LEFT, tr("Responder")),
            (2, ic::PENCIL_SIMPLE, tr("Editar")),
            (3, ic::TRASH, tr("Excluir mensagem")),
        ] {
            if (i == 2 || i == 3 && (!self.admin() || self.inbox.open.is_some()))
                && m.author != self.me
            {
                continue;
            }
            #[cfg(debug_assertions)]
            qa::target(format!("message-action-{i}"), pos2(x + w / 2., y + 18.5));
            if menu_row(
                ui,
                rect(x, y, w, 37.),
                title,
                ico,
                if i == 3 { CORAL } else { tones().sub },
            ) {
                match i {
                    0 => {
                        ui.ctx().copy_text(m.text.clone());
                        self.notify(tr("Texto copiado."));
                    }
                    1 | 2 => {
                        if i == 2 {
                            self.editing = Some(id);
                        }
                        self.drafts.insert(
                            self.thread(),
                            if i == 2 {
                                m.text.clone()
                            } else {
                                format!("@{} ", m.profile.name)
                            },
                        );
                        ui.memory_mut(|mem| {
                            mem.request_focus(self.scope.with(("compose", self.thread())))
                        });
                    }
                    _ => {
                        self.dialog = Some(Dialog::Confirm(Confirm::DeleteMessage {
                            thread: self.thread(),
                            id,
                        }))
                    }
                }
                return true;
            }
            y += 40.;
        }
        false
    }
}

pub(super) fn menu_row(ui: &Ui, r: Rect, title: &str, ico: &str, col: Color32) -> bool {
    let a = action(ui, r, ("menu", title));
    a.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), title));
    if a.hovered() || a.has_focus() {
        bg(ui, r, 8, accent_surface());
    }
    glyph(ui, pos2(r.left() + 19., r.center().y), ico, 19., col);
    strong(
        ui,
        pos2(r.left() + 41., r.center().y),
        title,
        13.5,
        if a.hovered() && col == tones().sub {
            tones().fg
        } else {
            col
        },
    );
    a.clicked()
}
// Shared by the live gallery and the settings pages. Only incoming content
// moves, so invisible controls from a previous page can never receive input.
const PANEL_INSET: f32 = 24.;
const CONTROL_HEIGHT: f32 = 40.;
const SECTION_GAP: f32 = 14.;

fn page_content(
    ui: &mut Ui,
    bounds: Rect,
    key: impl std::hash::Hash + std::fmt::Debug,
    changed: Option<Instant>,
) -> (Ui, Rect) {
    let amount = match changed {
        Some(start) if ui.ctx().global_style().animation_time > 0. => {
            (start.elapsed().as_secs_f32() / 0.18).min(1.)
        }
        _ => 1.,
    };
    if amount < 1. {
        ui.ctx().request_repaint();
    }
    let area = bounds.translate(vec2(0., 8. * (1. - amount).powi(2)));
    let mut content = ui.new_child(UiBuilder::new().max_rect(area).id_salt(key));
    content.shrink_clip_rect(bounds);
    content.multiply_opacity(0.3 + 0.7 * amount);
    (content, area)
}

fn caption(ui: &Ui, x: f32, y: f32, s: &str) {
    text(
        ui,
        pos2(x, y),
        Align2::LEFT_CENTER,
        s,
        HEAVY,
        11.5,
        tones().muted,
    );
}
fn tabs(ui: &Ui, r: Rect, key: &str, labels: &[&str], active: &mut usize) {
    segments(ui, r, key, labels, &[], active);
}

pub(super) fn segments(
    ui: &Ui,
    r: Rect,
    key: &str,
    labels: &[&str],
    icons: &[&str],
    active: &mut usize,
) {
    const GAP: f32 = 5.;
    bg(ui, r, 10, tones().base);
    let inner = r.shrink(4.);
    let mut x = inner.left();
    let extra = if icons.is_empty() { 0. } else { 34. };
    let each = (inner.width() - GAP * (labels.len() - 1) as f32 - extra) / labels.len() as f32;
    for (i, s) in labels.iter().enumerate() {
        let w = each + if i + 1 == labels.len() { extra } else { 0. };
        let b = rect(x, inner.top(), w, inner.height());
        x += w + GAP;
        let a = action(ui, b, (key, i));
        if a.clicked() {
            *active = i;
        }
        let amount = transition(ui.ctx(), a.id.with("selected"), *active == i, 0.16);
        let hover = transition(ui.ctx(), a.id.with("hover"), a.hovered(), 0.11);
        let base = tones().base.lerp_to_gamma(tones().field, hover);
        bg(ui, b, 7, base.lerp_to_gamma(accent_surface(), amount));
        if amount > 0. {
            border(ui, b, 7, accent_ink().gamma_multiply(amount * 0.55));
        }
        let color = tones()
            .sub
            .lerp_to_gamma(tones().fg, hover)
            .lerp_to_gamma(accent_ink(), amount);
        let mut center = b.center();
        if let Some(icon) = icons.get(i) {
            glyph(
                ui,
                center - vec2(width(ui, s, BOLD, 13.) * 0.5 + 4., 0.),
                icon,
                17.,
                color,
            );
            center.x += 11.5;
        }
        middle(ui, center, s, BOLD, 13., color);
    }
}
fn row_switch(ui: &Ui, r: Rect, title: &str, v: &mut bool) {
    strong(ui, pos2(r.left(), r.center().y), title, 13.5, tones().fg);
    switch(
        ui,
        Rect::from_center_size(pos2(r.right() - 20., r.center().y), vec2(44., 29.)),
        title,
        v,
    );
}
fn footer(ui: &Ui, r: Rect, ok: &str) -> (bool, bool) {
    let y = r.bottom() - 39.;
    let x = r.right() - 145.;
    let cancel = button(
        ui,
        rect(x - 110., y, 99., 39.),
        "cancel",
        "",
        tr("Cancelar"),
        Btn::Ghost,
    );
    let submit = button(ui, rect(x, y, 145., 39.), "submit", "", ok, Btn::Main);
    (cancel, submit)
}
pub(super) fn cycle(ui: &Ui, r: Rect, id: &str, name: &str, n: usize, active: &mut usize) {
    bg(ui, r, 9, tones().base);
    border(ui, r, 9, tones().line);
    let c = r.center();
    let a = action(ui, r, ("cycle", id));
    a.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
    #[cfg(debug_assertions)]
    if ui.is_rect_visible(r) {
        qa::target(format!("{id}-prev"), r.left_center() + vec2(16., 0.));
        qa::target(format!("{id}-next"), r.right_center() - vec2(16., 0.));
    }
    let col = if a.hovered() { tones().fg } else { tones().sub };
    glyph(ui, pos2(r.left() + 18., c.y), ic::CARET_LEFT, 15., col);
    glyph(ui, pos2(r.right() - 18., c.y), ic::CARET_RIGHT, 15., col);
    middle(
        ui,
        c,
        &fit(ui, name, r.width() - 70., BOLD, 13.),
        BOLD,
        13.,
        col,
    );
    if n > 0 && a.clicked() {
        if a.interact_pointer_pos().is_some_and(|p| p.x < c.x) {
            *active = (*active + n - 1) % n;
        } else {
            *active = (*active + 1) % n;
        }
    }
}
