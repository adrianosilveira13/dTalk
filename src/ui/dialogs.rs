use super::*;
use crate::platform::Network;
mod devices;
pub(super) use devices::quick::{AudioButton, QuickAudio};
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
    Kick(Uid),
    StopGuest(Screen),
}
pub(super) struct Edit {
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
    ServerMenu,
    Volume,
    Person(Uid),
    Help,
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
            Self::PeerReports(_) => ("peer-reports", "Métricas locais", 606., 500.),
            Self::PeerRecovery(_) => ("peer-recover", "Reconectar ao servidor", 606., 500.),
            Self::PeerLive(_) => ("peer-live", "Painel P2P", 606., 500.),
            Self::PeerPanel(_) => ("peers", "Opções do servidor", 456., 390.),
            Self::PeerRelays(_) => ("peer-relays", "Relay próprio", 606., 500.),
            Self::PeerSetup(s) => ("peer-setup", s.title(), 606., s.height()),
            Self::ServerMenu => ("server", "Servidor", 352., 310.),
            Self::Share(f) => (
                "share",
                if f.replace.is_some() {
                    "Ajustar transmissão"
                } else {
                    "Transmitir tela"
                },
                950.,
                690.,
            ),
            Self::Join { .. } => ("join", "Entrar com convite", 458., 268.),
            Self::Create(e) if e.kind.is_some() => (
                "channel",
                if e.id.is_none() {
                    "Criar canal"
                } else {
                    "Editar canal"
                },
                424.,
                if e.id.is_none() { 296. } else { 244. },
            ),
            Self::Create(e) => (
                "guild",
                if e.id.is_none() {
                    "Criar servidor"
                } else {
                    "Editar servidor"
                },
                424.,
                300.,
            ),
            Self::Confirm(_) => ("confirm", "Confirmar ação", 426., 192.),
            Self::Preferences(_) => ("prefs", "Configurações", 998., 658.),
            Self::Volume => ("volume", "Áudio da chamada", 386., 298.),
            Self::Wallpaper(_) => ("wallpaper", "Fundo do canal", 468., 506.),
            Self::Person(_) => ("person", "Participante", 345., 420.),
            Self::Help => ("help", "Ajuda e atalhos", 507., 478.),
            Self::Quality => ("quality", "Qualidade da conexão", 620., 436.),
            Self::Stats => ("stats", "Estatísticas de vídeo", 424., 393.),
            Self::Emoji => ("emoji", "Inserir emoji", 382., 228.),
            Self::Message(_) => ("message", "Mensagem", 343., 294.),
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
                ("offline-member", "Participante", 345., 202.)
            }
            _ => dialog.frame(),
        };
        let panel = matches!(dialog, Dialog::Preferences(_));
        let mut close = false;
        let modal = Modal::new(self.scope.with(("dialog", key)))
            .backdrop_color(Color32::from_black_alpha(165))
            .frame(
                egui::Frame::NONE
                    .fill(PANEL)
                    .corner_radius(17)
                    .inner_margin(if panel { 0 } else { PANEL_INSET as i8 })
                    .stroke(Stroke::new(1., rgb(0x41424d))),
            );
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
            text(
                ui,
                pos2(x, y + 16.),
                Align2::LEFT_CENTER,
                title,
                HEAVY,
                21.,
                FG,
            );
            if icon_btn(
                ui,
                square(pos2(r.right() - 12., y + 16.), 29.),
                "close-modal",
                ic::X,
                "Fechar   Esc",
                SUB,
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
                Dialog::ServerMenu => self.server_menu(ui, r),
                Dialog::Person(id) => self.member_info(ui, r, *id),
                Dialog::Wallpaper(editor) => editor.show(self, ui, r),
                Dialog::Preferences(_) | Dialog::Soundboard(_) => unreachable!(),
                Dialog::Volume => self.volumes(ui, r),
                Dialog::Quality => {
                    quality(ui, r);
                    false
                }
                Dialog::Stats => self.video_stats(ui, r),
                Dialog::Help => self.help(ui, r),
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
            if a.hovered() {
                bg(ui, a.rect, 8, OVER);
            }
            middle(ui, c, s, NORMAL, 22., if a.hovered() { FG } else { LILAC });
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
            avatar_colors(m.profile.avatar).0,
        );
        label(
            ui,
            pos2(who.right() + 12., t + 51.),
            &platform::formatted_time(m.time),
            12.,
            MUTED,
        );
        for idx in 0..6 {
            let c = pos2(x + 25. + idx as f32 * 58.5, t + 94.);
            let a = action(
                ui,
                Rect::from_center_size(c, vec2(50., 40.)),
                ("reaction", idx),
            );
            bg(ui, a.rect, 9, if a.hovered() { OVER } else { FIELD });
            solid(ui, c, reaction_symbol(idx), 22., reaction_color(idx));
            if a.clicked() {
                self.chat_action(DirectAction::React { id, icon: idx });
                return true;
            }
        }
        let mut y = t + 130.;
        for (i, ico, title) in [
            (0, ic::COPY, "Copiar texto"),
            (1, ic::ARROW_BEND_UP_LEFT, "Responder"),
            (2, ic::PENCIL_SIMPLE, "Editar"),
            (3, ic::TRASH, "Excluir mensagem"),
        ] {
            if (i == 2 || i == 3 && (!self.admin() || self.inbox.open.is_some()))
                && m.author != self.me
            {
                continue;
            }
            if menu_row(
                ui,
                rect(x, y, w, 37.),
                title,
                ico,
                if i == 3 { CORAL } else { SUB },
            ) {
                match i {
                    0 => {
                        ui.ctx().copy_text(m.text.clone());
                        self.notify("Texto copiado.");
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
                    _ => self.chat_action(DirectAction::Remove { id }),
                }
                return true;
            }
            y += 40.;
        }
        false
    }
}

fn menu_row(ui: &Ui, r: Rect, title: &str, ico: &str, col: Color32) -> bool {
    let a = action(ui, r, ("menu", title));
    if a.hovered() {
        bg(ui, r, 8, OVER);
    }
    glyph(ui, pos2(r.left() + 19., r.center().y), ico, 19., col);
    strong(
        ui,
        pos2(r.left() + 41., r.center().y),
        title,
        13.5,
        if a.hovered() && col == SUB { FG } else { col },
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
    text(ui, pos2(x, y), Align2::LEFT_CENTER, s, HEAVY, 11.5, MUTED);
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
    bg(ui, r, 10, BASE);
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
        let base = BASE.lerp_to_gamma(FIELD, hover);
        bg(ui, b, 7, base.lerp_to_gamma(SELECT, amount));
        if amount > 0. {
            border(ui, b, 7, rgb(0x634e8b).gamma_multiply(amount));
        }
        let color = SUB.lerp_to_gamma(FG, hover).lerp_to_gamma(LILAC, amount);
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
    strong(ui, pos2(r.left(), r.center().y), title, 13.5, FG);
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
        "Cancelar",
        Btn::Ghost,
    );
    let submit = button(ui, rect(x, y, 145., 39.), "submit", "", ok, Btn::Main);
    (cancel, submit)
}
pub(super) fn cycle(ui: &Ui, r: Rect, id: &str, name: &str, n: usize, active: &mut usize) {
    bg(ui, r, 9, BASE);
    border(ui, r, 9, LINE);
    let c = r.center();
    let a = action(ui, r, ("cycle", id));
    let col = if a.hovered() { FG } else { SUB };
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
