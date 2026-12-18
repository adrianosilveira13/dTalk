use super::*;
use anyhow::ensure;
use std::collections::HashMap;

enum Outcome {
    Thumbnails(HashMap<Scene, TextureHandle>),
    Imported(Vec<(Import, TextureHandle)>),
    Saved,
}
pub(in crate::ui) struct Editor {
    source: Source,
    draft: Wallpaper,
    slides: bool,
    preview: Scene,
    choices: Vec<Scene>,
    thumbs: HashMap<Scene, TextureHandle>,
    imports: Vec<Import>,
    first: usize,
    initialized: bool,
    job: Option<JoinHandle<Result<Outcome>>>,
    saving: bool,
    error: String,
}

// A multi-select from a still starts a new sequence. Adding files to a
// sequence preserves the order already chosen, including deliberate presets.
fn imported_order(current: &[Scene], slides: bool, batch: &[Scene]) -> Result<Vec<Scene>> {
    let replace = !slides || (batch.len() > 1 && current == [Scene::Manga]);
    let mut selected = if replace {
        Vec::new()
    } else {
        current.to_vec()
    };
    for scene in batch {
        if !selected.contains(scene) {
            selected.push(scene.clone());
        }
    }
    ensure!(
        selected.len() <= MAX_SLIDES,
        "Os slides comportam até 12 imagens. Retire uma antes de incluir outras."
    );
    Ok(selected)
}

impl Editor {
    pub(super) fn new(source: Source, draft: Wallpaper, current: usize) -> Self {
        let mut choices = Scene::PRESETS.to_vec();
        choices.extend(
            draft
                .scenes
                .iter()
                .filter(|s| matches!(s, Scene::Image(_)))
                .cloned(),
        );
        let preview = draft.scenes[current].clone();
        let first = choices
            .iter()
            .position(|c| c == &preview)
            .unwrap_or(0)
            .saturating_sub(3);
        let slides = draft.scenes.len() > 1;
        let thumbs = HashMap::from([(Scene::Manga, source.fallback.full.clone())]);
        Self {
            source,
            draft,
            slides,
            preview,
            choices,
            thumbs,
            imports: vec![],
            first,
            initialized: false,
            job: None,
            saving: false,
            error: String::new(),
        }
    }
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn ready(&self) -> bool {
        self.initialized && self.job.is_none()
    }
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn record(&self, state: &mut serde_json::Value) {
        state["wallError"] = (!self.error.is_empty()).into();
        state["wallFirst"] = self.first.into();
        state["wallDraftCount"] = self.draft.scenes.len().into();
    }
    pub(in crate::ui) fn saving(&self) -> bool {
        self.saving
    }

    fn work(&mut self, job: impl FnOnce() -> Result<Outcome> + Send + 'static) {
        self.error.clear();
        match thread::Builder::new()
            .name("manga-wall-editor".into())
            .spawn(job)
        {
            Ok(thread) => self.job = Some(thread),
            Err(_) => {
                self.saving = false;
                self.error = "Não foi possível abrir as imagens.".into();
            }
        }
    }
    fn thumbnails(&mut self, ctx: &Context) {
        let ctx = ctx.clone();
        let source = self.source.clone();
        let choices = self.choices.clone();
        self.work(move || {
            let mut thumbs = HashMap::new();
            for scene in choices.into_iter().skip(1) {
                if let Ok(image) = source.vault.scene(source.server, source.room, &scene) {
                    let thumb = ::image::DynamicImage::ImageRgba8(image)
                        .thumbnail(520, 300)
                        .into_rgba8();
                    thumbs.insert(scene, paint::upload(&ctx, &thumb));
                }
            }
            Ok(Outcome::Thumbnails(thumbs))
        });
    }
    fn load(&mut self, _app: &App, ctx: &Context) {
        let ctx = ctx.clone();
        #[cfg(debug_assertions)]
        let fixtures = _app.qa.then(|| _app.checks.wall_files(&_app.dir));
        self.work(move || {
            #[cfg(debug_assertions)]
            let paths = if let Some(files) = fixtures {
                files
            } else {
                platform::peers::choose_backgrounds()?
            };
            #[cfg(not(debug_assertions))]
            let paths = platform::peers::choose_backgrounds()?;
            let mut items = vec![];
            for path in paths {
                let (file, thumb) = Import::open(&path)?;
                items.push((file, paint::upload(&ctx, &thumb)));
            }
            Ok(Outcome::Imported(items))
        });
    }
    fn select(&mut self, scene: Scene) {
        self.error.clear();
        if !self.slides {
            self.draft.scenes = vec![scene.clone()];
        } else if self.draft.scenes.contains(&scene) {
            self.draft.scenes.retain(|s| s != &scene);
            self.preview = self.draft.scenes.last().cloned().unwrap_or_default();
            return;
        } else if self.draft.scenes.len() >= MAX_SLIDES {
            self.error = "Escolha no máximo 12 imagens para os slides.".into();
            return;
        } else {
            self.draft.scenes.push(scene.clone());
        }
        self.preview = scene;
    }
    fn poll(&mut self, app: &mut App, ctx: &Context) -> bool {
        let Some(job) = &self.job else { return false };
        if !job.is_finished() {
            ctx.request_repaint_after(Duration::from_millis(40));
            return false;
        }
        self.saving = false;
        let result = self
            .job
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|_| Err(anyhow::anyhow!("Erro ao processar as imagens.")));
        match result {
            Ok(Outcome::Thumbnails(thumbs)) => self.thumbs.extend(thumbs),
            Ok(Outcome::Imported(items)) => {
                if items.is_empty() {
                    return false;
                }
                let batch: Vec<_> = items.iter().map(|(item, _)| item.scene.clone()).collect();
                match imported_order(&self.draft.scenes, self.slides, &batch) {
                    Ok(scenes) => self.draft.scenes = scenes,
                    Err(e) => {
                        self.error = e.to_string();
                        return false;
                    }
                }
                self.slides |= self.draft.scenes.len() > 1;
                // Limit drafts in memory even if the user repeatedly replaces
                // images before saving. Unselected files never reach disk.
                if self.imports.len() + batch.len() > MAX_SLIDES {
                    self.imports.retain(|item| {
                        let keep = self.draft.scenes.contains(&item.scene);
                        if !keep {
                            self.choices.retain(|s| s != &item.scene);
                            self.thumbs.remove(&item.scene);
                        }
                        keep
                    });
                }
                for (item, thumb) in items {
                    let scene = item.scene.clone();
                    if !self.choices.contains(&scene) {
                        self.choices.push(scene.clone());
                    }
                    if !self.imports.iter().any(|i| i.scene == scene) {
                        self.imports.push(item);
                    }
                    self.thumbs.insert(scene.clone(), thumb);
                    self.preview = scene.clone();
                    if let Some(i) = self.choices.iter().position(|s| s == &scene) {
                        self.first = i.saturating_sub(3);
                    }
                }
            }
            Ok(Outcome::Saved) => {
                if app.focus == self.source.room {
                    let wall = &mut app.wall;
                    wall.wall = self.draft.clone();
                    wall.loading = None;
                    wall.prepared = None;
                    wall.paused = false;
                    wall.index = 0;
                    wall.change(0);
                    wall.saved = Some(Instant::now());
                }
                return true;
            }
            Err(error) => self.error = error.to_string(),
        }
        false
    }
    fn gallery(&mut self, ui: &Ui, r: Rect) {
        let paged = self.choices.len() > 4;
        let pad = if paged { 31. } else { 0. };
        let step = (r.width() - 2. * pad + 8.) / 4.;
        if paged {
            let pages = self.choices.len() - 4;
            if icon_btn(
                ui,
                square(r.left_center() + vec2(12., 0.), 26.),
                "images-prev",
                ic::CARET_LEFT,
                "Imagens anteriores",
                SUB,
            ) {
                self.first = self.first.saturating_sub(4);
            }
            if icon_btn(
                ui,
                square(r.right_center() - vec2(12., 0.), 26.),
                "images-next",
                ic::CARET_RIGHT,
                "Próximas imagens",
                SUB,
            ) {
                self.first = (self.first + 4).min(pages);
            }
        }
        for i in self.first..(self.first + 4).min(self.choices.len()) {
            let scene = self.choices[i].clone();
            let tile = rect(
                r.left() + pad + (i - self.first) as f32 * step,
                r.top(),
                step - 8.,
                r.height(),
            );
            let a = action(ui, tile, ("wall-choice", i));
            let selected = self.draft.scenes.iter().position(|s| s == &scene);
            let title = match scene {
                Scene::Manga => "Manga".to_owned(),
                Scene::Aurora => "Aurora".to_owned(),
                Scene::Farol => "Farol".to_owned(),
                Scene::Image(_) => format!("Imagem {}", i - 2),
            };
            bg(ui, tile, 9, BODY);
            if let Some(image) = self.thumbs.get(&scene) {
                art(ui, image, tile, 9, cover_uv(image, tile));
            }
            let tag = rect(
                tile.left() + 3.,
                tile.bottom() - 22.,
                tile.width() - 6.,
                19.,
            );
            bg(ui, tag, 6, Color32::from_black_alpha(172));
            middle(ui, tag.center(), &title, BOLD, 11., FG);
            if let Some(order) = selected {
                ui.painter()
                    .rect_stroke(tile, 9, Stroke::new(2., LILAC), StrokeKind::Inside);
                let c = tile.right_top() + vec2(-15., 15.);
                ui.painter().circle_filled(c, 10., VIOLET);
                if self.slides {
                    middle(ui, c, &(order + 1).to_string(), HEAVY, 12., FG)
                } else {
                    glyph(ui, c, ic::CHECK, 14., FG)
                }
            } else if a.hovered() {
                border(ui, tile, 9, FG);
            }
            if tip(a, &title).clicked() {
                self.select(scene);
            }
        }
    }
    pub(in crate::ui) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        if app.channel(self.source.room).is_none() {
            return true;
        }
        if self.poll(app, ui.ctx()) {
            return true;
        }
        if !self.initialized {
            self.initialized = true;
            self.thumbnails(ui.ctx());
        }
        let busy = self.job.is_some();
        let (x, y, w) = (r.left(), r.top(), r.width());
        let name = app.channel(self.source.room).unwrap().name.as_str();
        label(
            ui,
            pos2(x, y + 43.),
            &fit(ui, &format!("{name}   ·   Só neste PC"), w, NORMAL, 13.),
            13.,
            SUB,
        );
        if self.saving {
            ui.disable();
        }
        let mut mode = usize::from(self.slides);
        dialogs::segments(
            ui,
            rect(x, y + 62., w, 40.),
            "wall-kind",
            &["Imagem", "Slides"],
            &[ic::IMAGE, ic::IMAGES],
            &mut mode,
        );
        if (mode == 1) != self.slides {
            self.slides = mode == 1;
            if !self.slides {
                self.draft.scenes = vec![self.preview.clone()];
            }
            self.error.clear();
        }
        let frame = rect(x, y + 114., w, 123.);
        bg(ui, frame, 11, BODY);
        if let Some(texture) = self.thumbs.get(&self.preview) {
            paint::preview(ui, frame, &self.preview, texture, self.draft.shade);
        } else {
            middle(
                ui,
                frame.center(),
                if busy {
                    "Carregando…"
                } else {
                    "Imagem indisponível"
                },
                BOLD,
                13.,
                SUB,
            );
        }
        let caption = if self.slides {
            format!("Imagens   ·   {} de {MAX_SLIDES}", self.draft.scenes.len())
        } else {
            String::from("Imagens")
        };
        strong(ui, pos2(x, y + 260.), &caption, 14., FG);
        if busy {
            label(
                ui,
                pos2(r.right() - 130., y + 260.),
                if self.saving {
                    "Salvando…"
                } else {
                    "Carregando…"
                },
                13.,
                LILAC,
            );
        } else if button(
            ui,
            rect(r.right() - 158., y + 244., 158., 32.),
            "import-wall",
            ic::PLUS,
            "Do computador",
            Btn::Soft,
        ) {
            self.load(app, ui.ctx());
        }
        self.gallery(ui, rect(x, y + 283., w, 64.));
        let info = if self.slides {
            "Selecione na ordem de exibição."
        } else {
            "A imagem cobre toda a área central do canal."
        };
        label(ui, pos2(x, y + 374.), info, 12.5, SUB);
        if self.slides {
            let mut position = INTERVALS
                .iter()
                .position(|n| *n == self.draft.seconds)
                .unwrap_or(1);
            let title = [
                "5 segundos",
                "10 segundos",
                "30 segundos",
                "1 minuto",
                "5 minutos",
            ][position];
            label(
                ui,
                pos2(r.right() - 248., y + 374.),
                "Trocar a cada",
                12.,
                SUB,
            );
            dialogs::cycle(
                ui,
                rect(r.right() - 166., y + 358., 166., 32.),
                "slide-time",
                title,
                INTERVALS.len(),
                &mut position,
            );
            self.draft.seconds = INTERVALS[position];
        }
        let track = rect(x + 93., y + 410., w - 153., 4.);
        let a = ui
            .interact(
                track.expand2(vec2(9., 10.)),
                ui.scope_id().with("wall-shade"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        if a.double_clicked() {
            self.draft.shade = 10;
        } else if (a.clicked() || a.is_pointer_button_down_on())
            && let Some(pos) = a.interact_pointer_pos()
        {
            self.draft.shade =
                (((pos.x - track.left()) / track.width()).clamp(0., 1.) * 14.).round() as u8 * 5;
        }
        let value = self.draft.shade;
        strong(ui, pos2(x, y + 412.), "Escurecer", 13., FG);
        bg(ui, track, 2, rgb(0x525267));
        let end = track.left() + track.width() * f32::from(value) / 70.;
        bg(
            ui,
            rect(track.left(), track.top(), end - track.left(), 4.),
            2,
            VIOLET,
        );
        ui.painter()
            .circle_filled(pos2(end, track.center().y), 6., FG);
        text(
            ui,
            pos2(r.right(), y + 412.),
            Align2::RIGHT_CENTER,
            &format!("{value}%"),
            BOLD,
            13.,
            LILAC,
        );
        let valid = self.draft.scenes.len() >= if self.slides { 2 } else { 1 };
        let (message, color) = if !self.error.is_empty() {
            (self.error.as_str(), CORAL)
        } else if !valid {
            ("Escolha pelo menos duas imagens para os slides.", GOLD)
        } else {
            ("PNG, JPEG ou WebP de até 16 MiB por imagem.", MUTED)
        };
        label(
            ui,
            pos2(x, y + 441.),
            &fit(ui, message, w, NORMAL, 12.5),
            12.5,
            color,
        );
        let top = r.bottom() - 38.;
        if button(
            ui,
            rect(x, top, 166., 38.),
            "wall-reset",
            ic::ARROW_COUNTER_CLOCKWISE,
            "Restaurar padrão",
            Btn::Ghost,
        ) {
            self.draft = Wallpaper::default();
            self.preview = Scene::Manga;
            self.slides = false;
            self.first = 0;
            self.error.clear();
        }
        if button(
            ui,
            rect(r.right() - 224., top, 105., 38.),
            "wall-cancel",
            "",
            "Cancelar",
            Btn::Sub,
        ) {
            return !self.saving;
        }
        let apply = rect(r.right() - 109., top, 109., 38.);
        if !valid || busy {
            bg(ui, apply, 9, FIELD);
            middle(ui, apply.center(), "Aplicar", BOLD, 13., MUTED);
        } else if button(ui, apply, "wall-save", ic::CHECK, "Aplicar", Btn::Main) {
            let source = self.source.clone();
            let wall = self.draft.clone();
            let files = self.imports.clone();
            self.saving = true;
            self.work(move || {
                source
                    .vault
                    .save_wallpaper(source.server, source.room, &wall, &files)?;
                Ok(Outcome::Saved)
            });
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn batch_import_preserves_order_and_never_silently_truncates() {
        let photos: Vec<_> = (0..MAX_SLIDES)
            .map(|i| Scene::Image(i.to_string()))
            .collect();
        for slides in [false, true] {
            assert_eq!(
                imported_order(&[Scene::Manga], slides, &photos).unwrap(),
                photos
            );
        }
        let mut picks = vec![Scene::Farol, Scene::Aurora];
        assert!(imported_order(&picks, true, &photos).is_err());
        let combined = imported_order(&picks, true, &photos[..2]).unwrap();
        picks.extend_from_slice(&photos[..2]);
        assert_eq!(combined, picks);
        assert_eq!(imported_order(&picks, true, &photos[..1]).unwrap(), picks);
        assert_eq!(
            imported_order(&picks, false, &photos[..1]).unwrap(),
            photos[..1]
        );
    }
}
