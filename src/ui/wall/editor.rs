use super::*;
use anyhow::ensure;

enum Outcome {
    Thumbnails(Box<Selection>),
    Imported(Vec<(Import, TextureHandle)>),
    Saved,
}
pub(in crate::ui) struct Editor {
    source: Source,
    local: Selection,
    current: usize,
    panel: panel::Panel,
    imports: Vec<Import>,
    initialized: bool,
    job: Option<JoinHandle<Result<Outcome>>>,
    saving: bool,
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
    pub(super) fn new(source: Source, current: usize) -> Self {
        Self {
            local: Selection::new(&source, Wallpaper::default(), 0),
            panel: panel::Panel::new(&source),
            source,
            current,
            imports: vec![],
            initialized: false,
            job: None,
            saving: false,
        }
    }
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn ready(&self) -> bool {
        if self.panel.local() {
            self.initialized && self.job.is_none()
        } else {
            self.panel.ready()
        }
    }
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn record(&self, state: &mut serde_json::Value) {
        state["wallError"] = (!self.local.error.is_empty() || self.panel.has_error()).into();
        state["wallFirst"] = self.local.first.into();
        state["wallDraftCount"] = self.local.draft.scenes.len().into();
        state["wallProposals"] = self.panel.proposed().into();
    }
    pub(in crate::ui) fn saving(&self) -> bool {
        self.saving || self.panel.saving()
    }

    fn work(&mut self, job: impl FnOnce() -> Result<Outcome> + Send + 'static) {
        self.local.error.clear();
        match thread::Builder::new()
            .name("manga-wall-editor".into())
            .spawn(job)
        {
            Ok(thread) => self.job = Some(thread),
            Err(_) => {
                self.saving = false;
                self.local.error = tr("Não foi possível abrir as imagens.").into();
            }
        }
    }
    fn thumbnails(&mut self, ctx: &Context) {
        let ctx = ctx.clone();
        let source = self.source.clone();
        let current = self.current;
        self.work(move || {
            let draft = source.vault.wallpaper(source.server, source.room)?;
            let current = current.min(draft.scenes.len() - 1);
            let mut selection = Selection::new(&source, draft, current);
            for scene in selection.choices.iter().skip(1) {
                if let Ok(image) = source.vault.scene(source.server, source.room, scene) {
                    let thumb = ::image::DynamicImage::ImageRgba8(image)
                        .thumbnail(520, 300)
                        .into_rgba8();
                    selection
                        .thumbs
                        .insert(scene.clone(), paint::upload(&ctx, &thumb));
                }
            }
            Ok(Outcome::Thumbnails(Box::new(selection)))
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
            .unwrap_or_else(|_| Err(anyhow::anyhow!(tr("Erro ao processar as imagens."))));
        match result {
            Ok(Outcome::Thumbnails(selection)) => self.local = *selection,
            Ok(Outcome::Imported(items)) => {
                if items.is_empty() {
                    return false;
                }
                let batch: Vec<_> = items.iter().map(|(item, _)| item.scene.clone()).collect();
                match imported_order(&self.local.draft.scenes, self.local.slides, &batch) {
                    Ok(scenes) => self.local.draft.scenes = scenes,
                    Err(e) => {
                        self.local.error = tr(&e.to_string()).to_owned();
                        return false;
                    }
                }
                self.local.slides |= self.local.draft.scenes.len() > 1;
                // Limit drafts in memory even if the user repeatedly replaces
                // images before saving. Unselected files never reach disk.
                if self.imports.len() + batch.len() > MAX_SLIDES {
                    self.imports.retain(|item| {
                        let keep = self.local.draft.scenes.contains(&item.scene);
                        if !keep {
                            self.local.choices.retain(|s| s != &item.scene);
                            self.local.thumbs.remove(&item.scene);
                        }
                        keep
                    });
                }
                for (item, thumb) in items {
                    let scene = item.scene.clone();
                    if !self.local.choices.contains(&scene) {
                        self.local.choices.push(scene.clone());
                    }
                    if !self.imports.iter().any(|i| i.scene == scene) {
                        self.imports.push(item);
                    }
                    self.local.thumbs.insert(scene.clone(), thumb);
                    self.local.preview = scene.clone();
                    if let Some(i) = self.local.choices.iter().position(|s| s == &scene) {
                        self.local.first = i.saturating_sub(3);
                    }
                }
            }
            Ok(Outcome::Saved) => {
                if app.focus == self.source.room && app.wall.gallery.display.is_none() {
                    let wall = &mut app.wall;
                    wall.wall = self.local.draft.clone();
                    wall.loading = None;
                    wall.prepared = None;
                    wall.paused = false;
                    wall.index = 0;
                    wall.change(0);
                    wall.saved = Some(Instant::now());
                }
                return true;
            }
            Err(error) => self.local.error = tr(&error.to_string()).to_owned(),
        }
        false
    }
    pub(in crate::ui) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        if app.channel(self.source.room).is_none() {
            return true;
        }
        if self.poll(app, ui.ctx()) {
            return true;
        }
        if self.saving {
            ui.disable();
        }
        if let Some(done) = self.panel.show(app, ui, r, &self.source) {
            return done;
        }
        if !self.initialized {
            self.initialized = true;
            self.thumbnails(ui.ctx());
        }
        let busy = self.job.is_some();
        let (x, y, w) = (r.left(), r.top(), r.width());
        if busy {
            ui.disable();
        }
        self.local.mode(ui, r);
        self.local.preview(
            ui,
            rect(x, y + 121., w, 116.),
            busy,
            tr("Imagem indisponível"),
        );
        let caption = if self.local.slides {
            interpolate(
                "Imagens   ·   {} de {MAX_SLIDES}",
                &[&self.local.draft.scenes.len(), &MAX_SLIDES],
            )
        } else {
            String::from(tr("Imagens"))
        };
        strong(ui, pos2(x, y + 260.), &caption, 14., tones().fg);
        if busy {
            label(
                ui,
                pos2(r.right() - 130., y + 260.),
                if self.saving {
                    tr("Salvando…")
                } else {
                    tr("Carregando…")
                },
                13.,
                accent_ink(),
            );
        } else if button(
            ui,
            rect(r.right() - 158., y + 244., 158., 32.),
            "import-wall",
            ic::PLUS,
            tr("Do computador"),
            Btn::Soft,
        ) {
            self.load(app, ui.ctx());
        }
        self.local.gallery(ui, rect(x, y + 283., w, 64.), true);
        self.local.playback(ui, r);
        let valid = self.local.valid();
        let (message, color) = if !self.local.error.is_empty() {
            (self.local.error.as_str(), CORAL)
        } else if !valid {
            (tr("Escolha pelo menos duas imagens para os slides."), GOLD)
        } else {
            (
                tr("PNG, JPEG ou WebP de até 16 MiB por imagem."),
                tones().muted,
            )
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
            tr("Restaurar padrão"),
            Btn::Ghost,
        ) {
            self.local.draft = Wallpaper::default();
            self.local.preview = Scene::Manga;
            self.local.slides = false;
            self.local.first = 0;
            self.local.error.clear();
        }
        if button(
            ui,
            rect(r.right() - 224., top, 105., 38.),
            "wall-cancel",
            "",
            tr("Cancelar"),
            Btn::Sub,
        ) {
            return !self.saving;
        }
        let apply = rect(r.right() - 109., top, 109., 38.);
        if !valid || busy {
            bg(ui, apply, 9, tones().field);
            middle(ui, apply.center(), tr("Aplicar"), BOLD, 13., tones().muted);
        } else if button(ui, apply, "wall-save", ic::CHECK, tr("Aplicar"), Btn::Main) {
            let source = self.source.clone();
            let wall = self.local.draft.clone();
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
