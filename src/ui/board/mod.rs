//! The card triggers the current call. Only the headphone control previews a sound.
use super::*;
use form::Form;
use peer_rooms::{
    View,
    soundboard::{
        self as board_api, Clip, EMOJI, EffectAction, ICON_SIDE, Icon, Id as SoundId, Labels,
        Library, Permissions, Request, Sound,
    },
};
use player::{Player, duration};
mod effects;
pub(super) use effects::CallEffects;
mod form;
mod grid;
mod panels;
mod player;
mod trim;

type Reply = crossbeam_channel::Receiver<Result<Option<Clip>>>;

/// Keep the protocol's built-in categories stable across UI languages.
/// A member's category is user content, even if it matches a menu label.
fn category_label(name: &str) -> &str {
    if board_api::DEFAULT_CATEGORIES.contains(&name) {
        tr(name)
    } else {
        name
    }
}

enum Save {
    Add(String),
    Edit(SoundId),
    Category(String),
    Remove,
    Rules,
}

struct Trigger {
    sound: SoundId,
    kind: TriggerKind,
    reply: Reply,
}
#[derive(PartialEq)]
enum TriggerKind {
    Download,
    Play,
    Control,
}
struct Category {
    name: String,
    focus: bool,
    error: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    Call,
    Sidebar,
}

impl Origin {
    fn anchor(self, button: Rect, viewport: Rect) -> (Align2, Vec2) {
        match self {
            Self::Call => (
                Align2::CENTER_BOTTOM,
                button.center_top() - viewport.center_bottom() - vec2(0., 10.),
            ),
            Self::Sidebar => (
                Align2::LEFT_BOTTOM,
                button.right_bottom() - viewport.left_bottom() + vec2(22., 0.),
            ),
        }
    }
}

impl App {
    // The same panel follows its opener through resizing and all subdialogs.
    // The other shortcut can be visible at the same time.
    pub(super) fn soundboard_button(&mut self, button: &Response, origin: Origin) -> bool {
        if button.clicked() && self.dialog.is_none() && self.mesh.is_some() && self.voice != 0 {
            self.dialog = Some(Dialog::Soundboard(Box::new(Board::new(
                button.rect,
                origin,
            ))));
        }
        if let Some(Dialog::Soundboard(board)) = self.dialog.as_mut()
            && board.origin == origin
        {
            board.button = button.rect;
            return true;
        }
        false
    }
}

pub(super) struct Board {
    origin: Origin,
    button: Rect,
    #[cfg(debug_assertions)]
    bounds: Rect,
    filter: String,
    search: Option<String>,
    focus_first: bool,
    last_grid_focus: Option<egui::Id>,
    triggers: Vec<Trigger>,
    last_sent: Option<(SoundId, Instant)>,
    selected: Option<SoundId>,
    player: Player,
    thumbs: HashMap<SoundId, TextureHandle>,
    form: Option<Form>,
    rules: Option<Permissions>,
    removing: bool,
    creating: Option<Category>,
    saving: Option<(Reply, Save)>,
}

fn received(rx: &Reply) -> Option<Result<Option<Clip>>> {
    match rx.try_recv() {
        Ok(result) => Some(result),
        Err(crossbeam_channel::TryRecvError::Empty) => None,
        Err(crossbeam_channel::TryRecvError::Disconnected) => Some(Err(anyhow::anyhow!(tr(
            "Operação interrompida. Tente de novo."
        )))),
    }
}
fn member_name(view: &View, author: peer_rooms::PublicKey) -> &str {
    if view.device == author {
        return &view.info.profile.name;
    }
    let id = peer_rooms::short_id(view.info.server, author);
    let user = view
        .roster
        .iter()
        .find(|r| r.id == id)
        .map(|r| r.profile.name.as_str())
        .or_else(|| {
            view.members
                .iter()
                .find(|m| m.device == author)?
                .name
                .as_deref()
        });
    user.unwrap_or(tr("outro membro"))
}
fn credit(view: &View, author: peer_rooms::PublicKey) -> String {
    if view.device == author {
        interpolate("Enviado por você ({})", &[&view.info.profile.name])
    } else {
        interpolate("Enviado por {}", &[&member_name(view, author)])
    }
}
fn can_edit(view: &View) -> bool {
    view.is_owner() || view.soundboard.permissions.edit
}

fn thumbnail(ctx: &Context, icon: &Icon) -> Option<TextureHandle> {
    let bytes = icon.pixels()?;
    Some(ctx.load_texture(
        tr("Ícone do som"),
        ColorImage::from_rgba_unmultiplied([ICON_SIDE; 2], &bytes),
        TextureOptions::LINEAR,
    ))
}
fn badge(ui: &Ui, r: Rect, icon: &Icon, texture: Option<&TextureHandle>) {
    if let Some(img) = texture {
        art(ui, img, r, (r.width() * 0.24) as u8, full_uv());
    } else if let Icon::Emoji(i) = icon
        && let Some(s) = EMOJI.get(*i as usize)
    {
        middle(ui, r.center(), s, NORMAL, r.width() * 0.84, tones().fg);
    } else {
        glyph(ui, r.center(), ic::WAVEFORM, r.width() * 0.8, accent_ink());
    }
}

impl Board {
    fn new(button: Rect, origin: Origin) -> Self {
        Self {
            origin,
            button,
            #[cfg(debug_assertions)]
            bounds: Rect::ZERO,
            filter: String::new(),
            search: None,
            focus_first: false,
            last_grid_focus: None,
            triggers: Vec::new(),
            last_sent: None,
            selected: None,
            player: Player::default(),
            thumbs: HashMap::new(),
            form: None,
            rules: None,
            removing: false,
            creating: None,
            saving: None,
        }
    }
    fn select(&mut self, id: Option<SoundId>) {
        if id != self.selected {
            self.player = Player::default();
            self.selected = id;
        }
    }
    fn choose_category(&mut self, category: String) {
        self.filter = category;
        self.select(None);
    }
    fn create_category(&mut self) {
        self.player.pause();
        self.creating = Some(Category {
            name: String::new(),
            focus: true,
            error: String::new(),
        });
    }
    fn back(&mut self) -> bool {
        if self.creating.take().is_some() {
            return false;
        }
        if self.form.take().is_some() {
            self.player = Player::default();
            return false;
        }
        if self.rules.take().is_some() {
            return false;
        }
        if self.removing {
            self.removing = false;
            return false;
        }
        true
    }

    fn submit(&mut self, app: &mut App, request: Request, after: Save) {
        if self.saving.is_some() {
            return;
        }
        if let Some(mesh) = &app.mesh {
            match mesh.soundboard(request) {
                Ok(s) => self.saving = Some((s, after)),
                Err(e) => app.notify(e.to_string()),
            }
        }
    }
    fn complete(&mut self, app: &mut App, view: &View, result: Result<Option<Clip>>, after: Save) {
        if let Err(e) = result {
            if let Some(c) = &mut self.creating {
                c.error = tr(&e.to_string()).to_owned();
            } else {
                app.notify(e.to_string());
            }
            return;
        }
        let library = &view.soundboard;
        let message = match after {
            Save::Category(name) => {
                self.creating = None;
                if let Some(f) = &mut self.form {
                    f.labels.category = name;
                } else {
                    self.choose_category(name);
                }
                tr("Categoria criada.")
            }
            Save::Remove => {
                self.removing = false;
                self.select(None);
                tr("Som excluído.")
            }
            Save::Rules => {
                self.rules = None;
                tr("Permissões salvas.")
            }
            Save::Edit(id) => {
                self.form = None;
                self.player = Player::default();
                let changed = library
                    .sounds
                    .iter()
                    .find(|s| s.id.author == id.author && s.id.slot == id.slot);
                self.select(changed.map(|s| s.id));
                if let Some(sound) = changed
                    && !self.filter.is_empty()
                {
                    self.filter = sound.labels.category.clone();
                }
                tr("Alterações salvas.")
            }
            Save::Add(category) => {
                self.form = None;
                self.search = None;
                self.player = Player::default();
                if !self.filter.is_empty() {
                    self.filter = category;
                }
                self.select(
                    library
                        .sounds
                        .iter()
                        .find(|s| s.id.author == view.device)
                        .map(|s| s.id),
                );
                tr("Som adicionado.")
            }
        };
        app.notify(message);
    }
    fn poll(&mut self, app: &mut App, ctx: &Context, view: &View) {
        // Playback requests never lock the editor or serialize successive clicks.
        self.triggers.retain(|trigger| {
            let Some(result) = received(&trigger.reply) else {
                ctx.request_repaint_after(Duration::from_millis(8));
                return true;
            };
            match result {
                Ok(_) if trigger.kind == TriggerKind::Download => {
                    app.notify(tr("Som baixado. Clique no cartão para tocar."))
                }
                Ok(_) if trigger.kind == TriggerKind::Control => {}
                Ok(_) => self.last_sent = Some((trigger.sound, Instant::now())),
                Err(e) => app.notify(e.to_string()),
            }
            false
        });
        if let Some((_, at)) = self.last_sent {
            if at.elapsed() > Duration::from_millis(800) {
                self.last_sent = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }
        if let Some((rx, _)) = &self.saving {
            if let Some(result) = received(rx) {
                let (_, after) = self.saving.take().unwrap();
                // Read the snapshot after the commit notification.
                let current = app.mesh.as_ref().unwrap().view();
                self.complete(app, &current, result, after);
            }
            ctx.request_repaint_after(Duration::from_millis(30));
            return;
        }
        let library = &view.soundboard;
        if self.selected.is_some_and(|id| library.find(id).is_none()) {
            if self.form.as_ref().is_some_and(|f| f.editing.is_some()) {
                self.form = None;
                self.creating = None;
                app.notify(tr("O som mudou. Selecione-o novamente."));
            }
            self.select(None);
            self.removing = false;
        }
        if !self.filter.is_empty() && !library.has_category(&self.filter) {
            self.filter.clear();
        }
        self.thumbs.retain(|id, _| library.find(*id).is_some());
        let current = self
            .selected
            .filter(|_| self.form.as_ref().is_none_or(|f| f.editing.is_some()))
            .and_then(|id| library.find(id));
        self.player
            .poll(app, ctx, app.overrides.board.gain(current));
        if let Some(form) = self.form.as_mut() {
            form.poll(&mut self.player, ctx);
        }
    }
    pub(super) fn apply_photo(&mut self, pixels: image::RgbaImage, draft: crop::Draft) {
        if let Some(form) = self.form.as_mut() {
            form.apply_photo(pixels, draft);
        }
    }

    fn panel(&self, view: &View) -> (&'static str, f32) {
        if self.creating.is_some() {
            ("category", 223.)
        } else if self.removing {
            ("remove", 232.)
        } else if self.rules.is_some() {
            ("permissions", 433.)
        } else if let Some(form) = &self.form {
            ("form", form.height())
        } else {
            (
                "library",
                grid::height(view.soundboard.sounds.len(), self.selected.is_some()),
            )
        }
    }

    pub(super) fn show(&mut self, app: &mut App, ctx: &Context) -> bool {
        let Some(view) = app.mesh.as_ref().map(|m| m.view()) else {
            return true;
        };
        self.poll(app, ctx, &view);
        let (mode, h) = self.panel(&view);
        let r = ctx.content_rect();
        let w = 392.;
        let id = app.scope.with(("soundboard", mode));
        let (align, delta) = self.origin.anchor(self.button, r);
        let size = vec2(w, h);
        let area = Modal::default_area(id)
            .anchor(align, delta)
            .default_size(size + Vec2::splat(36.));
        let modal = Modal::new(id)
            .area(area)
            .backdrop_color(glass(tones().base, 85))
            .frame(frosted_frame(18).inner_margin(17));
        let saving = self.saving.is_some();
        let response = modal.show(ctx, |ui| {
            if saving {
                ui.disable();
            }
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            if self.creating.is_some() {
                self.category_panel(app, ui, r, &view)
            } else if self.removing {
                self.confirm_remove(app, ui, r, &view)
            } else if self.rules.is_some() {
                self.permissions(app, ui, r, &view)
            } else if self.form.is_some() {
                self.editor(app, ui, r, &view)
            } else {
                self.grid(app, ui, r, &view)
            }
        });
        #[cfg(debug_assertions)]
        {
            self.bounds = response.response.rect;
        }
        if saving {
            return false;
        }
        if response.inner || response.should_close() {
            return self.back();
        }
        false
    }
}

#[cfg(debug_assertions)]
impl Board {
    pub(super) fn rendering(&self) -> bool {
        self.player.playing() && self.player.position() >= board_api::RATE / 5
    }
    pub(super) fn record(&self, state: &mut serde_json::Value, view: &View, app: &App) {
        state["board"] = self.panel(view).0.into();
        state["boardX"] = self.bounds.center().x.into();
        state["boardButtonX"] = self.button.center().x.into();
        state["boardGap"] = (self.button.top() - self.bounds.bottom()).into();
        state["boardSidebar"] = (self.origin == Origin::Sidebar).into();
        state["boardSideGap"] = (self.bounds.left() - self.button.right()).into();
        state["boardSideOffset"] = (self.bounds.bottom() - self.button.bottom()).into();
        state["soundLocal"] = view
            .sound_status
            .values()
            .filter(|&&v| v == board_api::Availability::Local)
            .count()
            .into();
        state["soundCount"] = view.soundboard.sounds.len().into();
        state["soundError"] = false.into();
        if let Some(form) = &self.form {
            form.record(state);
        }
        let (mut live, mut own, mut held) = (0, 0, 0);
        for sound in &view.soundboard.sounds {
            let current = app.effects.activity(sound.id, view.device, app.voice);
            live += current.playing;
            own += current.mine;
            held += current.held;
        }
        state["soundLive"] = live.into();
        state["soundOwn"] = own.into();
        state["soundHeld"] = held.into();
        state["soundSearch"] = self.search.is_some().into();
        state["soundResults"] = self.results(&view.soundboard).len().into();
        state["soundOffline"] = view
            .sound_status
            .values()
            .filter(|&&v| v == board_api::Availability::Unavailable)
            .count()
            .into();
        state["soundRemote"] = view
            .sound_status
            .values()
            .filter(|&&v| v == board_api::Availability::Remote)
            .count()
            .into();
        state["categoryCount"] = view.soundboard.categories.len().into();
        state["soundState"] = self.player.status().into();
        state["soundAdjusting"] = self.selected.is_some().into();
        state["soundPosition"] = self.player.position().into();
        if let Some(sound) = self.selected.and_then(|id| view.soundboard.find(id)) {
            state["soundLevel"] = app.overrides.board.level(sound).into();
            state["soundName"] = sound.labels.name.as_str().into();
            state["soundFrames"] = sound.frames.into();
            state["soundUnchanged"] = self
                .form
                .as_ref()
                .is_some_and(|form| form.labels == sound.labels)
                .into();
        }
        state["soundOwner"] = self
            .selected
            .is_some_and(|id| id.author == view.device)
            .into();
        state["soundPhoto"] = view
            .soundboard
            .sounds
            .iter()
            .filter(|s| matches!(s.labels.icon, Icon::Photo(_)))
            .count()
            .into();
        state["soundEdit"] = can_edit(view).into();
        state["soundPerm"] = view.soundboard.permissions.edit.into();
    }
}
