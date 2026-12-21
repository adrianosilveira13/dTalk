use super::*;
use crate::platform::peers::{self, files::import_sound};
use std::thread::{self, JoinHandle};
use trim::{Prepared, Trim};

struct Imported {
    file: String,
    proposed: Option<String>,
    trim: Trim,
    prepared: Prepared,
}

pub(super) struct Form {
    pub editing: Option<SoundId>,
    pub labels: Labels,
    trim: Option<Trim>,
    prepared: Option<Clip>,
    file: String,
    frames: u32,
    loading: Option<JoinHandle<Result<Option<Imported>>>>,
    error: String,
    photo: Option<Icon>,
    draft: Option<crop::Draft>,
    texture: Option<TextureHandle>,
    emoji: u8,
}
impl Form {
    #[cfg(debug_assertions)]
    pub(super) fn record(&self, state: &mut serde_json::Value) {
        state["soundError"] = (!self.error.is_empty()).into();
        if let Some(trim) = &self.trim {
            trim.record(state);
            state["trimReady"] = self.prepared.is_some().into();
        }
    }

    pub fn height(&self) -> f32 {
        if self.trim.is_some() && self.loading.is_none() {
            556.
        } else {
            472.
        }
    }

    pub fn add(category: &str) -> Self {
        let category = if category.is_empty() {
            board_api::DEFAULT_CATEGORIES[0]
        } else {
            category
        };
        Self {
            editing: None,
            labels: Labels {
                name: String::new(),
                category: category.into(),
                icon: Icon::Emoji(0),
            },
            trim: None,
            prepared: None,
            file: String::new(),
            frames: 0,
            loading: None,
            error: String::new(),
            photo: None,
            draft: None,
            texture: None,
            emoji: 0,
        }
    }
    pub fn edit(sound: &Sound) -> Self {
        let mut form = Self::add(&sound.labels.category);
        form.editing = Some(sound.id);
        form.labels = sound.labels.clone();
        match &form.labels.icon {
            Icon::Photo(_) => form.photo = Some(form.labels.icon.clone()),
            Icon::Emoji(i) => form.emoji = *i,
        }
        form.file = sound.labels.name.clone();
        form.frames = sound.frames;
        form
    }
    pub fn apply_photo(&mut self, pixels: image::RgbaImage, draft: crop::Draft) {
        if let Ok(icon) = Icon::photo(&pixels) {
            self.labels.icon = icon.clone();
            self.photo = Some(icon);
            self.draft = Some(draft);
            self.texture = None;
        }
    }

    fn choose(&mut self, app: &App) {
        if self.loading.is_some() || self.editing.is_some() {
            return;
        }
        #[cfg(debug_assertions)]
        let test =
            (app.qa && !app.checks.interactive_preview()).then(|| app.dir.join("qa-sound.wav"));
        #[cfg(not(debug_assertions))]
        let _ = app;
        let job = thread::Builder::new()
            .name("manga-import-audio".into())
            .spawn(move || {
                #[cfg(debug_assertions)]
                let path = if test.is_some() {
                    test
                } else {
                    peers::choose_sound()?
                };
                #[cfg(not(debug_assertions))]
                let path = peers::choose_sound()?;
                let Some(path) = path else { return Ok(None) };
                let source = import_sound(&path)?;
                let prepared = Prepared::render(&source, source.initial())?;
                let file = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let proposed = path
                    .file_stem()
                    .and_then(|v| v.to_str())
                    .and_then(|s| board_api::clean(s, 32));
                Ok(Some(Imported {
                    file,
                    proposed,
                    trim: Trim::new(source),
                    prepared,
                }))
            });
        match job {
            Ok(job) => self.loading = Some(job),
            Err(_) => self.error = tr("Não foi possível escolher o áudio.").into(),
        }
    }

    pub fn poll(&mut self, player: &mut Player, ctx: &Context) {
        let Some(job) = &self.loading else {
            if let Some(trim) = &mut self.trim
                && let Some(result) = trim.poll(ctx)
            {
                match result {
                    Ok(ready) => self.accept(ready, player),
                    Err(e) => self.error = tr(&e.to_string()).to_owned(),
                }
            }
            return;
        };
        ctx.request_repaint_after(Duration::from_millis(50));
        if !job.is_finished() {
            return;
        }
        let result = self.loading.take().unwrap().join().unwrap_or_else(|_| {
            Err(anyhow::anyhow!(tr(
                "O áudio está incompleto ou danificado."
            )))
        });
        match result {
            Ok(Some(upload)) => {
                self.error.clear();
                if self.labels.name.trim().is_empty()
                    && let Some(name) = upload.proposed
                {
                    self.labels.name = name;
                }
                self.file = upload.file;
                self.trim = Some(upload.trim);
                self.accept(upload.prepared, player);
            }
            Ok(None) => (),
            Err(e) => {
                self.error = tr(&e.to_string()).to_owned();
                // A failed replacement leaves the previous selection intact.
            }
        }
    }

    fn accept(&mut self, ready: Prepared, player: &mut Player) {
        self.frames = ready.clip.frames();
        self.prepared = Some(ready.clip);
        player.audio = Some(ready.audio);
    }

    fn file_row(&mut self, ui: &Ui, r: Rect, app: &mut App, player: &mut Player) {
        let add = self.editing.is_none();
        let busy = self.loading.is_some();
        let empty = self.frames == 0;
        let (x, y) = (r.left(), r.top());
        strong(ui, pos2(x, y + 10.), tr("Áudio"), 13., tones().sub);
        let file = rect(x, y + 26., r.width(), 54.);
        let mut choose = false;
        if add && !busy {
            let title = if empty {
                tr("Escolher do PC")
            } else {
                tr("Trocar arquivo")
            };
            let w = width(ui, title, BOLD, 13.) + 29.;
            let a = action(ui, rect(r.right() - w, y - 4., w, 26.), "browse-sound");
            let color = if a.hovered() {
                tones().fg
            } else {
                accent_ink()
            };
            glyph(
                ui,
                a.rect.left_center() + vec2(13., 0.),
                ic::FILE_AUDIO,
                16.,
                color,
            );
            text(
                ui,
                a.rect.right_center(),
                Align2::RIGHT_CENTER,
                title,
                BOLD,
                13.,
                color,
            );
            choose = a.clicked();
        }
        bg(ui, file, 10, tones().body);
        border(
            ui,
            file,
            10,
            if self.error.is_empty() {
                tones().line
            } else {
                CORAL
            },
        );
        let c = pos2(x + 28., file.center().y);
        if busy {
            glyph(ui, c, ic::WAVEFORM, 22., accent_ink());
            strong(
                ui,
                c + vec2(26., 0.),
                tr("Preparando áudio…"),
                13.,
                tones().sub,
            );
        } else if empty {
            let a = action(ui, file, "choose-sound");
            if a.hovered() {
                border(ui, file, 10, accent_ink());
            }
            glyph(ui, c, ic::FILE_AUDIO, 23., accent_ink());
            strong(
                ui,
                c + vec2(24., 0.),
                tr("Escolher arquivo de áudio"),
                13.,
                tones().fg,
            );
            glyph(
                ui,
                file.right_center() - vec2(24., 0.),
                ic::FOLDER_OPEN,
                19.,
                tones().sub,
            );
            choose |= a.clicked();
        } else {
            let preparing = self.trim.as_ref().is_some_and(Trim::busy);
            if preparing || (add && self.prepared.is_none()) {
                glyph(ui, c, ic::WAVEFORM, 22., accent_ink());
            } else {
                player.play_button(app, ui, square(c, 34.), self.editing);
            }
            strong(
                ui,
                c + vec2(26., -10.),
                &fit(ui, &self.file, r.width() - 144., BOLD, 13.5),
                13.5,
                tones().fg,
            );
            let status = if preparing {
                tr("Preparando trecho…")
            } else {
                player.status()
            };
            let time = if let Some(trim) = &self.trim {
                trim.progress(player.position())
            } else {
                player.time(self.frames)
            };
            let w = width(ui, &time, NORMAL, 12.);
            label(
                ui,
                c + vec2(26., 10.),
                &fit(ui, status, r.width() - w - 78., NORMAL, 12.),
                12.,
                tones().sub,
            );
            if let Some(trim) = &self.trim {
                text(
                    ui,
                    file.right_center() - vec2(13., 10.),
                    Align2::RIGHT_CENTER,
                    &trim.total(),
                    NORMAL,
                    12.,
                    tones().sub,
                );
            }
            text(
                ui,
                file.right_center() + vec2(-13., 10.),
                Align2::RIGHT_CENTER,
                &time,
                NORMAL,
                12.,
                tones().sub,
            );
        }
        if choose {
            player.pause();
            self.choose(app);
        }
        if self.trim.is_some() && !busy {
            return;
        }
        let desc = if !self.error.is_empty() {
            self.error.as_str()
        } else if add {
            tr("MP3, WAV ou OGG · Corte um trecho de até 1 minuto")
        } else {
            tr("A edição mantém o áudio original e a autoria.")
        };
        let color = if self.error.is_empty() {
            tones().muted
        } else {
            CORAL
        };
        let line = label(
            ui,
            pos2(x, y + 96.),
            &fit(ui, desc, r.width(), NORMAL, 12.5),
            12.5,
            color,
        );
        if !self.error.is_empty() {
            tip(
                ui.interact(line, ui.scope_id().with("import-error"), Sense::hover()),
                desc,
            );
        }
    }
}

impl Form {
    fn fields(&mut self, ui: &mut Ui, r: Rect, view: &View) -> bool {
        let library = &view.soundboard;
        let x = r.left();
        let y = r.top();
        strong(ui, pos2(x, y + 9.), tr("Nome do som"), 13., tones().sub);
        input(
            ui,
            rect(x, y + 25., 184., 37.),
            "sound-name",
            &mut self.labels.name,
            tr("Nome"),
            32,
        );
        let x = x + 198.;
        strong(ui, pos2(x, y + 9.), tr("Categoria"), 13., tones().sub);
        let field = rect(x, y + 25., r.right() - x - 43., 37.);
        let a = action(ui, field, "form-category");
        bg(ui, field, 8, tones().base);
        border(
            ui,
            field,
            8,
            if a.hovered() {
                tones().dim
            } else {
                tones().line
            },
        );
        let name = fit(
            ui,
            category_label(&self.labels.category),
            field.width() - 37.,
            NORMAL,
            13.,
        );
        label(
            ui,
            field.left_center() + vec2(10., 0.),
            &name,
            13.,
            tones().fg,
        );
        glyph(
            ui,
            field.right_center() - vec2(17., 0.),
            ic::CARET_DOWN,
            15.,
            tones().sub,
        );
        if let Some(name) = grid::categories(&a, 214., &library.categories, &self.labels.category) {
            self.labels.category = name;
        }
        grid::plus(ui, square(field.right_center() + vec2(25., 0.), 36.), view)
    }

    fn icon_picker(&mut self, app: &mut App, ui: &Ui, r: Rect) {
        let (x, y) = (r.left(), r.top());
        if self.texture.is_none()
            && let Some(photo) = self.photo.as_ref()
        {
            self.texture = thumbnail(ui.ctx(), photo);
        }
        strong(ui, pos2(x, y + 14.), tr("Ícone"), 13., tones().sub);
        let picture = matches!(self.labels.icon, Icon::Photo(_));
        let mut pick = false;
        let mut adjust = false;
        let tabs = rect(r.right() - 174., y - 2., 174., 32.);
        bg(ui, tabs, 8, tones().base);
        for (i, (title, symbol)) in [(tr("Emoji"), ic::SMILEY), (tr("Foto"), ic::CAMERA)]
            .into_iter()
            .enumerate()
        {
            let tab = rect(tabs.left() + 87. * i as f32, tabs.top(), 87., 32.).shrink(3.);
            let a = action(ui, tab, ("icon-type", i));
            let active = picture == (i == 1);
            if active || a.hovered() {
                bg(
                    ui,
                    tab,
                    6,
                    if active {
                        accent_surface()
                    } else {
                        tones().field
                    },
                );
            }
            let fg = if active { accent_ink() } else { tones().sub };
            glyph(ui, tab.center() - vec2(21., 0.), symbol, 15., fg);
            middle(ui, tab.center() + vec2(10., 0.), title, BOLD, 12.5, fg);
            if a.clicked() {
                if i == 0 {
                    self.labels.icon = Icon::Emoji(self.emoji);
                } else if let Some(photo) = &self.photo {
                    self.labels.icon = photo.clone();
                } else {
                    pick = true;
                }
            }
        }
        let row = rect(x, y + 40., r.width(), 72.);
        if picture {
            bg(ui, row, 10, tones().body);
            badge(
                ui,
                square(row.left_center() + vec2(38., 0.), 48.),
                &self.labels.icon,
                self.texture.as_ref(),
            );
            let y = row.center().y - 18.;
            pick |= button(
                ui,
                rect(x + 89., y, 139., 36.),
                "replace-icon",
                ic::CAMERA,
                tr("Trocar foto"),
                Btn::Sub,
            );
            adjust = button(
                ui,
                rect(x + 240., y, 138., 36.),
                "crop-icon",
                ic::CROP,
                tr("Ajustar"),
                Btn::Soft,
            );
        } else {
            let step = (row.width() + 4.) / 8.;
            for (i, icon) in EMOJI.iter().enumerate() {
                let item = rect(
                    x + (i % 8) as f32 * step,
                    row.top() + (i / 8) as f32 * 38.,
                    step - 4.,
                    34.,
                );
                let a = action(ui, item, ("emoji-choice", i));
                let current = self.emoji as usize == i;
                bg(
                    ui,
                    item,
                    7,
                    if current {
                        accent_surface()
                    } else if a.hovered() {
                        tones().over
                    } else {
                        tones().body
                    },
                );
                if current {
                    border(ui, item, 7, accent_ink());
                }
                middle(ui, item.center(), icon, NORMAL, 20., tones().fg);
                if a.clicked() {
                    self.emoji = i as u8;
                    self.labels.icon = Icon::Emoji(self.emoji);
                }
            }
        }
        if pick || adjust {
            let title =
                board_api::clean(&self.labels.name, 32).unwrap_or_else(|| tr("Novo som").into());
            if adjust {
                app.edit_sound_photo(title, self.draft.clone(), self.labels.icon.pixels());
            } else {
                app.edit_sound_photo(title, None, None);
            }
        }
        if self.trim.is_some() && self.loading.is_none() {
            return;
        }
        let sample = rect(x, y + 125., r.width(), 49.);
        bg(ui, sample, 10, tones().field);
        badge(
            ui,
            square(sample.left_center() + vec2(27., 0.), 32.),
            &self.labels.icon,
            if picture { self.texture.as_ref() } else { None },
        );
        let name =
            board_api::clean(&self.labels.name, 32).unwrap_or_else(|| tr("Nome do som").into());
        strong(
            ui,
            sample.left_center() + vec2(54., -9.),
            &fit(ui, &name, 218., BOLD, 13.),
            13.,
            tones().fg,
        );
        let desc = if self.frames > 0 {
            format!(
                "{} · {}",
                category_label(&self.labels.category),
                duration(self.frames)
            )
        } else {
            category_label(&self.labels.category).to_owned()
        };
        label(
            ui,
            sample.left_center() + vec2(54., 9.),
            &fit(ui, &desc, 218., NORMAL, 12.),
            12.,
            tones().sub,
        );
        text(
            ui,
            sample.right_center() - vec2(12., 0.),
            Align2::RIGHT_CENTER,
            tr("Na biblioteca"),
            NORMAL,
            12.,
            tones().sub,
        );
    }
}

impl Board {
    pub(super) fn editor(&mut self, app: &mut App, ui: &mut Ui, r: Rect, view: &View) -> bool {
        let mut form = self.form.take().unwrap();
        let editing = form.editing;
        let title = if editing.is_some() {
            tr("Editar som")
        } else {
            tr("Adicionar som")
        };
        let limit = view.soundboard.sound_limit(view.device);
        let caption = if let Some(id) = editing {
            credit(view, id.author)
        } else if let Some(reason) = &limit {
            reason.to_owned()
        } else {
            interpolate("Envio de {}", &[&view.info.profile.name])
        };
        let caption = if editing.is_none() && limit.is_some() {
            caption
        } else {
            format!("{} · {caption}", view.info.name)
        };
        let close = panels::header(ui, r, title, &caption, 37.);
        let row = |offset| rect(r.left(), r.top() + offset, r.width(), 0.);
        form.file_row(ui, row(52.), app, &mut self.player);
        let offset = if form.loading.is_none()
            && let Some(trim) = form.trim.as_mut()
        {
            if trim.show(ui, row(144.), &self.player, &form.error) {
                self.player = Player::default();
                form.prepared = None;
                form.frames = trim.frames();
                form.error.clear();
            }
            144.
        } else {
            0.
        };
        if form.fields(ui, row(166. + offset), view) {
            self.create_category();
        }
        form.icon_picker(app, ui, row(244. + offset));
        if app.crop.is_some() {
            self.player.pause();
        }
        let name = board_api::clean(&form.labels.name, 32);
        let enabled = form.loading.is_none()
            && name.is_some()
            && if editing.is_some() {
                can_edit(view)
            } else {
                form.prepared.is_some() && limit.is_none()
            };
        let (cancel, save) = panels::footer(
            ui,
            r,
            if editing.is_some() {
                tr("Salvar alterações")
            } else {
                tr("Adicionar som")
            },
            if editing.is_some() {
                ic::CHECK
            } else {
                ic::PLUS
            },
            Btn::Main,
            enabled,
        );
        if save {
            self.player.pause();
            let mut labels = form.labels.clone();
            labels.name = name.unwrap();
            if let Some(id) = editing {
                self.submit(app, Request::Edit(id, labels), Save::Edit(id));
            } else if let Some(clip) = form.prepared.clone() {
                let category = labels.category.clone();
                self.submit(app, Request::Add(labels, clip), Save::Add(category));
            }
        }
        self.form = Some(form);
        close || cancel
    }
}

#[cfg(debug_assertions)]
impl Board {
    pub(in crate::ui) fn imported(&self) -> bool {
        self.form.as_ref().is_some_and(|f| f.prepared.is_some())
    }
}
