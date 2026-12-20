//! One visible channel, one preloaded slide and one outgoing texture during
//! the fade. File IO, decoding and downsampling stay off the redraw path.
use super::*;
use peer_rooms::wall as shared;
use platform::peers::{
    LocalVault,
    files::wall::{INTERVALS, Import, MAX_SLIDES, Scene, Wallpaper},
};
use std::thread::{self, JoinHandle};
mod editor;
mod paint;
mod panel;
mod selection;
pub(super) use editor::Editor;
pub(super) use paint::Picture;
use selection::Selection;

#[derive(Clone)]
struct Source {
    vault: LocalVault,
    server: peer_rooms::PublicKey,
    room: Uid,
    fallback: Picture,
}
impl Source {
    fn picture(
        &self,
        ctx: &Context,
        scene: &Scene,
        gallery: Option<&shared::View>,
    ) -> Result<Picture> {
        if *scene == Scene::Manga {
            return Ok(self.fallback.clone());
        }
        if let (Some(gallery), Scene::Image(hash)) = (gallery, scene) {
            let Some(picture) = gallery.picture(hash) else {
                // No holder online yet. Never look up a public ID in the
                // private collection, even if an ID happens to collide.
                return Ok(self.fallback.clone());
            };
            let pixels =
                ::image::load_from_memory_with_format(picture.bytes(), ::image::ImageFormat::Jpeg)?
                    .into_rgba8();
            return Ok(Picture::new(ctx, scene, &pixels));
        }
        let pixels = self.vault.scene(self.server, self.room, scene)?;
        Ok(Picture::new(ctx, scene, &pixels))
    }
}

fn scene_for(hash: &str) -> Scene {
    shared::PRESETS
        .iter()
        .position(|&item| item == hash)
        .map_or_else(
            || Scene::Image(hash.to_owned()),
            |index| Scene::PRESETS[index].clone(),
        )
}

fn server_wall(display: &shared::Display) -> Wallpaper {
    Wallpaper {
        scenes: display.slides.iter().map(|hash| scene_for(hash)).collect(),
        seconds: display.seconds,
        shade: display.shade,
    }
}

struct Loaded {
    settings: Option<Wallpaper>,
    index: usize,
    picture: Result<Picture>,
}

pub(super) struct Deck {
    source: Option<Source>,
    gallery: Arc<shared::View>,
    wall: Wallpaper,
    ready: bool,
    paused: bool,
    running: bool,
    saved: Option<Instant>,
    index: usize,
    wanted: Option<usize>,
    displayed: Option<Picture>,
    previous: Option<Picture>,
    prepared: Option<(usize, Result<Picture>)>,
    loading: Option<JoinHandle<Loaded>>,
    started: Instant,
    since: Instant,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            source: None,
            gallery: Arc::default(),
            wall: Wallpaper::default(),
            ready: false,
            paused: false,
            running: false,
            saved: None,
            index: 0,
            wanted: None,
            displayed: None,
            previous: None,
            prepared: None,
            loading: None,
            started: Instant::now(),
            since: Instant::now(),
        }
    }
}

impl Deck {
    // A replacement drops the outgoing texture and any in-flight load. A
    // revoked background cannot resurface in the fade or the preloaded slide.
    fn sync(&mut self, ctx: &Context, source: Source, gallery: Arc<shared::View>) -> Result<()> {
        let same_room = self
            .source
            .as_ref()
            .is_some_and(|s| s.server == source.server && s.room == source.room);
        if same_room && self.gallery.display == gallery.display {
            if !Arc::ptr_eq(&self.gallery, &gallery) && gallery.display.is_some() {
                let arrived = |index: usize| {
                    matches!(
                        &self.wall.scenes[index], Scene::Image(hash)
                        if self.gallery.picture(hash).is_none() && gallery.picture(hash).is_some()
                    )
                };
                let wanted = self.wanted.unwrap_or(self.index);
                if arrived(wanted) {
                    self.prepared = None;
                    self.loading = None;
                    self.change(wanted);
                } else {
                    // A prefetch may have decoded the temporary fallback.
                    let next = (self.index + 1) % self.wall.scenes.len();
                    if arrived(next) {
                        self.prepared = None;
                        if self.wanted.is_none() {
                            self.loading = None;
                        }
                    }
                }
            }
            self.gallery = gallery;
            return Ok(());
        }
        if let Some((display, index, _)) = gallery.current() {
            *self = Self {
                source: Some(source),
                wall: server_wall(display),
                ready: true,
                index,
                wanted: Some(index),
                gallery,
                ..Default::default()
            };
        } else {
            *self = Self {
                source: Some(source),
                gallery,
                wanted: Some(0),
                ..Default::default()
            };
            if let Err(error) = self.load(ctx, 0, true) {
                self.ready = true;
                self.wanted = None;
                return Err(error);
            }
        }
        Ok(())
    }
    #[cfg(debug_assertions)]
    pub(super) fn visible(&self, n: usize, i: usize) -> bool {
        self.ready
            && self.wanted.is_none()
            && self.previous.is_none()
            && self.displayed.is_some()
            && self.wall.scenes.len() == n
            && self.index == i
    }
    #[cfg(debug_assertions)]
    pub(super) fn record(&self, state: &mut serde_json::Value) {
        state["wallKind"] = match self.wall.scenes[self.index] {
            Scene::Manga => "Manga",
            Scene::Valley => tr("Vale"),
            Scene::Farol => tr("Farol"),
            Scene::Aurora => tr("Aurora"),
            Scene::Image(_) => tr("Imagem"),
        }
        .into();
        state["wallCount"] = self.wall.scenes.len().into();
        state["wallIndex"] = self.index.into();
        state["wallPaused"] = self.paused.into();
        state["wallRunning"] = self.running.into();
        state["wallLoaded"] = self.visible(self.wall.scenes.len(), self.index).into();
        state["wallSeconds"] = self.wall.seconds.into();
        state["wallShared"] = self.gallery.display.is_some().into();
        state["wallApproved"] = self.gallery.images.len().into();
        state["wallPending"] = self.gallery.pending.len().into();
        state["wallShade"] = self.wall.shade.into();
    }
    fn load(&mut self, ctx: &Context, index: usize, initialize: bool) -> Result<()> {
        let Some(source) = self.source.clone() else {
            return Ok(());
        };
        let ctx = ctx.clone();
        let scene = self.wall.scenes[index].clone();
        let gallery = self.gallery.display.as_ref().map(|_| self.gallery.clone());
        self.loading = Some(
            thread::Builder::new()
                .name("manga-wallpaper".into())
                .spawn(move || {
                    let mut settings = None;
                    let picture = if initialize {
                        source
                            .vault
                            .wallpaper(source.server, source.room)
                            .and_then(|wall| {
                                let image = source.picture(&ctx, &wall.scenes[0], None);
                                settings = Some(wall);
                                image
                            })
                    } else {
                        source.picture(&ctx, &scene, gallery.as_deref())
                    };
                    ctx.request_repaint();
                    Loaded {
                        settings,
                        index,
                        picture,
                    }
                })?,
        );
        Ok(())
    }
    fn change(&mut self, index: usize) {
        self.wanted = Some(index);
        self.since = Instant::now();
    }
    fn poll(&mut self, ctx: &Context, visible: bool) -> Result<()> {
        if self.loading.as_ref().is_some_and(JoinHandle::is_finished) {
            let job = self.loading.take().unwrap();
            self.ready = true;
            let loaded = job
                .join()
                .map_err(|_| anyhow::anyhow!(tr("Falha ao carregar o fundo.")))?;
            if let Some(wall) = loaded.settings {
                self.wall = wall;
            }
            self.prepared = Some((loaded.index, loaded.picture));
        }
        let count = self.wall.scenes.len();
        let running = visible && !self.paused && self.ready && count > 1;
        if self.running != running {
            self.running = running;
            self.since = Instant::now();
        }
        let next = (self.index + 1) % count;
        let delay = Duration::from_secs(u64::from(self.wall.seconds));
        if running && let Some((_, index, left)) = self.gallery.current() {
            if self.wanted.unwrap_or(self.index) != index {
                self.change(index);
            }
            ctx.request_repaint_after(Duration::from_millis(left));
        } else if running && self.wanted.is_none() {
            let left = delay.saturating_sub(self.since.elapsed());
            if left.is_zero() {
                self.change(next)
            } else {
                ctx.request_repaint_after(left);
            }
        }
        if let Some(index) = self.wanted {
            if self.prepared.as_ref().is_some_and(|(i, _)| *i == index) {
                let (_, picture) = self.prepared.take().unwrap();
                self.index = index;
                self.wanted = None;
                self.since = Instant::now();
                self.started = self.since;
                if let Ok(picture) = picture {
                    self.previous = self.displayed.replace(picture);
                } else {
                    self.previous = None;
                    self.displayed = None;
                    self.saved = None;
                    anyhow::bail!(tr(
                        "Imagem indisponível. Escolha outro fundo para este canal."
                    ));
                }
                ctx.request_repaint();
            } else if self.loading.is_none() {
                self.prepared = None;
                self.load(ctx, index, false)?;
            }
        } else if running
            && self.prepared.is_none()
            && self.loading.is_none()
            && self.previous.is_none()
        {
            self.load(ctx, next, false)?;
        }
        if self.loading.is_some() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        Ok(())
    }
    fn controls(&mut self, ui: &Ui, stage: Rect) {
        if self.gallery.display.is_some() {
            return;
        }
        // The confirmation belongs to the image. Leave the call controls
        // at the bottom usable, even in the smallest window.
        if let Some(at) = self.saved {
            let left = Duration::from_millis(2200).saturating_sub(at.elapsed());
            if left.is_zero() {
                self.saved = None;
            } else {
                let pill = rect(stage.right() - 153., stage.top() + 15., 137., 36.);
                bg(
                    ui,
                    pill,
                    12,
                    Color32::from_rgba_unmultiplied(15, 13, 30, 220),
                );
                border(ui, pill, 12, Color32::from_white_alpha(40));
                glyph(
                    ui,
                    pill.left_center() + vec2(21., 0.),
                    ic::CHECK,
                    18.,
                    GREEN,
                );
                middle(
                    ui,
                    pill.center() + vec2(12., 0.),
                    tr("Fundo salvo"),
                    BOLD,
                    13.,
                    FG,
                );
                ui.ctx().request_repaint_after(left);
            }
        }
        let n = self.wall.scenes.len();
        if n <= 1 {
            return;
        }
        let r = rect(stage.left() + 16., stage.top() + 15., 158., 36.);
        bg(ui, r, 12, Color32::from_rgba_unmultiplied(15, 13, 30, 211));
        border(ui, r, 12, Color32::from_white_alpha(40));
        let i = self.wanted.unwrap_or(self.index);
        let c = r.left_center();
        middle(
            ui,
            c + vec2(62., 0.),
            &format!("{} / {n}", i + 1),
            BOLD,
            12.5,
            FG,
        );
        if icon_btn(
            ui,
            square(c + vec2(19., 0.), 29.),
            "wall-prev",
            ic::CARET_LEFT,
            tr("Imagem anterior"),
            FG,
        ) {
            self.change((i + n - 1) % n);
        }
        if icon_btn(
            ui,
            square(c + vec2(106., 0.), 29.),
            "wall-next",
            ic::CARET_RIGHT,
            tr("Próxima imagem"),
            FG,
        ) {
            self.change((i + 1) % n);
        }
        let (symbol, hint) = if self.paused {
            (ic::PLAY, tr("Continuar slides"))
        } else {
            (ic::PAUSE, tr("Pausar slides"))
        };
        if icon_btn(
            ui,
            square(c + vec2(138., 0.), 29.),
            "wall-pause",
            symbol,
            hint,
            FG,
        ) {
            self.paused = !self.paused;
        }
    }
}

impl App {
    fn sync_wallpaper(&mut self, ui: &Ui) {
        let Some(mesh) = &self.mesh else { return };
        let view = mesh.view();
        let source = Source {
            vault: LocalVault(self.dir.clone()),
            server: view.info.server,
            room: self.focus,
            fallback: self.art.clone(),
        };
        if self
            .wall
            .sync(ui.ctx(), source, view.gallery.clone())
            .is_err()
        {
            self.notify(tr("Falha ao abrir o fundo do canal."));
        }
    }
    pub(super) fn wallpaper_button(&mut self, ui: &Ui, r: Rect) {
        let Some(mesh) = &self.mesh else {
            return;
        };
        let view = mesh.view();
        let pending = view.is_owner() && !view.gallery.pending.is_empty();
        let clicked = icon_btn(
            ui,
            r,
            "channel-background",
            ic::IMAGE,
            if pending {
                tr("Fundos · Fotos em análise")
            } else {
                tr("Fundos do servidor e deste PC")
            },
            SUB,
        );
        if pending {
            ui.painter()
                .circle_filled(r.right_top() + vec2(-5., 5.), 4., accent_ink());
        }
        if clicked {
            if !self.wall.ready {
                self.notify(tr("Carregando o fundo do canal…"));
                return;
            }
            self.wall.saved = None;
            let editor = Editor::new(
                self.wall.source.clone().unwrap(),
                if view.gallery.display.is_some() {
                    0
                } else {
                    self.wall.index
                },
            );
            self.dialog = Some(Dialog::Wallpaper(Box::new(editor)));
        }
    }

    pub(super) fn paint_wallpaper(&mut self, ui: &Ui, stage: Rect) {
        if self.connected && self.focus != 0 {
            self.sync_wallpaper(ui);
        }
        let visible = self.live().is_none() && !matches!(self.dialog, Some(Dialog::Wallpaper(_)));
        if let Err(e) = self.wall.poll(ui.ctx(), visible) {
            self.notify(e.to_string());
        }
        self.wall.draw(ui, stage, &self.art);
    }

    pub(super) fn backdrop(&mut self, ui: &Ui, stage: Rect, card: Rect, live: bool) {
        self.glass(ui, card, 20);
        if !live {
            self.wall.controls(ui, stage);
        }
    }
}
