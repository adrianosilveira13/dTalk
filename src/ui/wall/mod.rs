//! One visible channel, one preloaded slide and one outgoing texture during
//! the fade. File IO, decoding and downsampling stay off the redraw path.
use super::*;
use platform::peers::{
    LocalVault,
    files::wall::{INTERVALS, Import, MAX_SLIDES, Scene, Wallpaper},
};
use std::thread::{self, JoinHandle};
mod editor;
mod paint;
pub(super) use editor::Editor;
pub(super) use paint::Picture;

#[derive(Clone)]
struct Source {
    vault: LocalVault,
    server: peer_rooms::PublicKey,
    room: Uid,
    fallback: Picture,
}
impl Source {
    fn picture(&self, ctx: &Context, scene: &Scene) -> Result<Picture> {
        if *scene == Scene::Manga {
            return Ok(self.fallback.clone());
        }
        let pixels = self.vault.scene(self.server, self.room, scene)?;
        Ok(Picture::new(ctx, scene, &pixels))
    }
}

struct Loaded {
    settings: Option<Wallpaper>,
    index: usize,
    picture: Result<Picture>,
}

pub(super) struct Deck {
    source: Option<Source>,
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
            Scene::Farol => "Farol",
            Scene::Aurora => "Aurora",
            Scene::Image(_) => "Imagem",
        }
        .into();
        state["wallCount"] = self.wall.scenes.len().into();
        state["wallIndex"] = self.index.into();
        state["wallPaused"] = self.paused.into();
        state["wallRunning"] = self.running.into();
        state["wallLoaded"] = self.visible(self.wall.scenes.len(), self.index).into();
        state["wallSeconds"] = self.wall.seconds.into();
        state["wallShade"] = self.wall.shade.into();
    }
    fn load(&mut self, ctx: &Context, index: usize, initialize: bool) -> Result<()> {
        let Some(source) = self.source.clone() else {
            return Ok(());
        };
        let ctx = ctx.clone();
        let scene = self.wall.scenes[index].clone();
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
                                let image = source.picture(&ctx, &wall.scenes[0]);
                                settings = Some(wall);
                                image
                            })
                    } else {
                        source.picture(&ctx, &scene)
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
                .map_err(|_| anyhow::anyhow!("Falha ao carregar o fundo."))?;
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
        if running && self.wanted.is_none() {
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
                    anyhow::bail!("Imagem indisponível. Escolha outro fundo para este canal.");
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
                    "Fundo salvo",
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
            "Imagem anterior",
            FG,
        ) {
            self.change((i + n - 1) % n);
        }
        if icon_btn(
            ui,
            square(c + vec2(106., 0.), 29.),
            "wall-next",
            ic::CARET_RIGHT,
            "Próxima imagem",
            FG,
        ) {
            self.change((i + 1) % n);
        }
        let (symbol, hint) = if self.paused {
            (ic::PLAY, "Continuar slides")
        } else {
            (ic::PAUSE, "Pausar slides")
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
    pub(super) fn wallpaper_button(&mut self, ui: &Ui, r: Rect) {
        let Some(mesh) = &self.mesh else { return };
        let room = self.focus;
        if self
            .wall
            .source
            .as_ref()
            .is_none_or(|source| source.room != room)
        {
            let source = Source {
                vault: LocalVault(self.dir.clone()),
                server: mesh.view().info.server,
                room,
                fallback: self.art.clone(),
            };
            self.wall = Deck {
                source: Some(source),
                wanted: Some(0),
                ..Default::default()
            };
            if self.wall.load(ui.ctx(), 0, true).is_err() {
                self.wall.ready = true;
                self.wall.wanted = None;
                self.notify("Falha ao abrir o fundo do canal.");
            }
        }
        #[cfg(debug_assertions)]
        {
            self.checks.wall_button = r.center();
        }
        if icon_btn(
            ui,
            r,
            "channel-background",
            ic::IMAGE,
            "Personalizar fundo deste canal",
            SUB,
        ) {
            if !self.wall.ready {
                self.notify("Carregando o fundo do canal…");
                return;
            }
            self.wall.saved = None;
            let editor = Editor::new(
                self.wall.source.clone().unwrap(),
                self.wall.wall.clone(),
                self.wall.index,
            );
            self.dialog = Some(Dialog::Wallpaper(Box::new(editor)));
        }
    }

    pub(super) fn backdrop(&mut self, ui: &Ui, stage: Rect, card: Rect, live: bool) {
        let visible = !live && !matches!(self.dialog, Some(Dialog::Wallpaper(_)));
        if let Err(e) = self.wall.poll(ui.ctx(), visible) {
            self.notify(e.to_string());
        }
        self.wall.draw(ui, stage, card, &self.art);
        if !live {
            self.wall.controls(ui, stage);
        }
    }
}
