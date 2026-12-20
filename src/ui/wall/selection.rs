//! Shared controls for the private channel editor and the owner’s server
//! gallery. Each editor has an independent selection and texture collection.
use super::*;

pub(super) struct Selection {
    pub(super) draft: Wallpaper,
    pub(super) slides: bool,
    pub(super) preview: Scene,
    pub(super) choices: Vec<Scene>,
    pub(super) thumbs: HashMap<Scene, TextureHandle>,
    pub(super) first: usize,
    pub(super) error: String,
}
impl Selection {
    pub(super) fn new(source: &Source, draft: Wallpaper, current: usize) -> Self {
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
            draft,
            slides,
            preview,
            choices,
            thumbs,
            first,
            error: String::new(),
        }
    }
    fn select(&mut self, scene: Scene) {
        self.error.clear();
        if !self.slides {
            self.draft.scenes = vec![scene.clone()];
        } else if self.draft.scenes.contains(&scene) {
            self.draft.scenes.retain(|s| s != &scene);
            // Keep the tile just clicked in the preview. The owner's
            // remove button must never target an unrelated slide.
        } else if self.draft.scenes.len() >= MAX_SLIDES {
            self.error = tr("Escolha no máximo 12 imagens para os slides.").into();
            return;
        } else {
            self.draft.scenes.push(scene.clone());
        }
        self.preview = scene;
    }
    pub(super) fn gallery(&mut self, ui: &Ui, r: Rect, editable: bool) {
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
                tr("Imagens anteriores"),
                tones().sub,
            ) {
                self.first = self.first.saturating_sub(4);
            }
            if icon_btn(
                ui,
                square(r.right_center() - vec2(12., 0.), 26.),
                "images-next",
                ic::CARET_RIGHT,
                tr("Próximas imagens"),
                tones().sub,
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
                Scene::Aurora => tr("Aurora").to_owned(),
                Scene::Sky => tr("Céu").to_owned(),
                Scene::Farol => tr("Farol").to_owned(),
                Scene::Image(_) => interpolate("Imagem {}", &[&(i + 1 - Scene::PRESETS.len())]),
            };
            bg(ui, tile, 9, tones().body);
            if let Some(image) = self.thumbs.get(&scene) {
                art(ui, image, tile, 9, cover_uv(image, tile));
            }
            let tag = rect(
                tile.left() + 3.,
                tile.bottom() - 22.,
                tile.width() - 6.,
                19.,
            );
            bg(ui, tag, 6, glass(tones().base, 210));
            middle(ui, tag.center(), &title, BOLD, 11., tones().fg);
            if let Some(order) = selected {
                ui.painter().rect_stroke(
                    tile,
                    9,
                    Stroke::new(2., accent_ink()),
                    StrokeKind::Inside,
                );
                let c = tile.right_top() + vec2(-15., 15.);
                ui.painter().circle_filled(c, 10., accent_fill());
                if self.slides {
                    middle(ui, c, &(order + 1).to_string(), HEAVY, 12., tones().fg)
                } else {
                    glyph(ui, c, ic::CHECK, 14., tones().fg)
                }
            } else if a.hovered() {
                border(ui, tile, 9, tones().fg);
            }
            if tip(a, &title).clicked() {
                if editable {
                    self.select(scene);
                } else {
                    self.preview = scene;
                }
            }
        }
    }

    pub(super) fn mode(&mut self, ui: &Ui, r: Rect) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let mut mode = usize::from(self.slides);
        dialogs::segments(
            ui,
            rect(x, y + 78., w, 35.),
            "wall-kind",
            &[tr("Imagem"), tr("Slides")],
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
    }
    pub(super) fn preview(&self, ui: &Ui, frame: Rect, busy: bool, absent: &str) {
        bg(ui, frame, 11, tones().body);
        if let Some(texture) = self.thumbs.get(&self.preview) {
            paint::preview(ui, frame, &self.preview, texture, self.draft.shade);
        } else {
            middle(
                ui,
                frame.center(),
                if busy { tr("Carregando…") } else { absent },
                BOLD,
                13.,
                tones().sub,
            );
        }
    }
    pub(super) fn playback(&mut self, ui: &Ui, r: Rect) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let info = if self.slides {
            tr("Selecione na ordem de exibição.")
        } else {
            tr("A imagem cobre toda a área central do canal.")
        };
        label(ui, pos2(x, y + 374.), info, 12.5, tones().sub);
        if self.slides {
            let mut position = INTERVALS
                .iter()
                .position(|n| *n == self.draft.seconds)
                .unwrap_or(1);
            let title = [
                tr("5 segundos"),
                tr("10 segundos"),
                tr("30 segundos"),
                tr("1 minuto"),
                tr("5 minutos"),
            ][position];
            label(
                ui,
                pos2(r.right() - 248., y + 374.),
                tr("Trocar a cada"),
                12.,
                tones().sub,
            );
            dialogs::cycle(
                ui,
                rect(r.right() - 166., y + 358., 166., 32.),
                "slide-time",
                title,
                INTERVALS.len(),
                &mut position,
            );
            #[cfg(debug_assertions)]
            qa::target("slide-time-previous", pos2(r.right() - 148., y + 374.));
            self.draft.seconds = INTERVALS[position];
        }
        let track = rect(x + 93., y + 410., w - 153., 4.);
        #[cfg(debug_assertions)]
        qa::target("wall-shade", track.lerp_inside(vec2(5. / 14., 0.5)));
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
        strong(ui, pos2(x, y + 412.), tr("Escurecer"), 13., tones().fg);
        bg(ui, track, 2, tones().line);
        let end = track.left() + track.width() * f32::from(value) / 70.;
        bg(
            ui,
            rect(track.left(), track.top(), end - track.left(), 4.),
            2,
            accent_fill(),
        );
        ui.painter()
            .circle_filled(pos2(end, track.center().y), 6., tones().fg);
        text(
            ui,
            pos2(r.right(), y + 412.),
            Align2::RIGHT_CENTER,
            &format!("{value}%"),
            BOLD,
            13.,
            accent_ink(),
        );
    }
    pub(super) fn valid(&self) -> bool {
        self.draft.scenes.len() >= if self.slides { 2 } else { 1 }
    }
}
