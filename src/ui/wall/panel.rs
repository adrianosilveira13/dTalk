//! The server gallery and the private review queue are distinct from the
//! per-channel editor. A local selection is never used as a proposed upload.
use super::*;
mod jobs;
use jobs::{Change, Jobs};

pub(super) struct Panel {
    tab: usize,
    pending: usize,
    selection: Selection,
    gallery: Arc<shared::View>,
    remove: Option<String>,
    focus: Option<String>,
    message: &'static str,
    jobs: Jobs,
}

fn id(scene: &Scene) -> String {
    match scene {
        Scene::Image(hash) => hash.clone(),
        _ => shared::PRESETS[Scene::PRESETS
            .iter()
            .position(|preset| preset == scene)
            .unwrap()]
        .into(),
    }
}

impl Panel {
    pub(super) fn new(source: &Source) -> Self {
        Self {
            tab: 0,
            pending: 0,
            selection: Selection::new(source, Wallpaper::default(), 0),
            gallery: Arc::default(),
            remove: None,
            focus: None,
            message: "",
            jobs: Jobs::default(),
        }
    }
    pub(super) fn local(&self) -> bool {
        self.tab == 2
    }
    #[cfg(debug_assertions)]
    pub(super) fn has_error(&self) -> bool {
        !self.selection.error.is_empty()
    }

    /// None asks the private editor to fill in the body of the local tab.
    pub(super) fn show(
        &mut self,
        app: &mut App,
        ui: &mut Ui,
        r: Rect,
        source: &Source,
    ) -> Option<bool> {
        let Some(mesh) = app.mesh.clone() else {
            return Some(true);
        };
        let view = mesh.view();
        if view.info.server != source.server || self.poll(app, ui.ctx()) {
            return Some(true);
        }
        self.sync(ui.ctx(), &view, source);
        let (x, y, w) = (r.left(), r.top(), r.width());
        if self.saving() {
            ui.disable();
        }
        let old = self.tab;
        let waiting = self.gallery.pending.len();
        let queue = if waiting == 0 {
            "Em análise".into()
        } else {
            format!("Em análise ({waiting})")
        };
        dialogs::segments(
            ui,
            rect(x, y + 36., w, 36.),
            "wall-tabs",
            &["Servidor", &queue, "Só neste PC"],
            &[],
            &mut self.tab,
        );
        if old != self.tab {
            self.message = "";
            self.selection.error.clear();
            self.remove = None;
        }
        let title = if self.local() {
            app.channel(source.room)
                .map(|room| room.name.as_str())
                .unwrap_or_default()
        } else {
            &view.info.name
        };
        label(
            ui,
            pos2(x + 85., y + 17.),
            &fit(ui, &format!("·   {title}"), w - 130., NORMAL, 13.),
            13.,
            SUB,
        );
        if self.local() {
            self.gallery.display.as_ref()?;
            empty(
                ui,
                r,
                ic::IMAGE,
                "O fundo do servidor está ativo",
                "Suas escolhas neste PC continuam guardadas.",
                "O proprietário pode liberar os fundos locais.",
            );
            if button(
                ui,
                rect(r.center().x - 93., y + 370., 186., 38.),
                "wall-visit-server",
                ic::IMAGES,
                "Ver galeria",
                Btn::Soft,
            ) {
                self.tab = 0;
            }
        } else if !view.ready || !self.gallery.ready {
            empty(
                ui,
                r,
                ic::IMAGES,
                "Aguardando a galeria",
                if view.ready {
                    "O Manga está carregando as imagens salvas."
                } else {
                    "Conecte-se ao servidor para ver os fundos."
                },
                "As fotos deste PC continuam privadas.",
            );
        } else if self.tab == 1 {
            self.review(ui, r, &mesh, &view);
        } else if view.is_owner() {
            self.manage(app, ui, r, &mesh);
        } else {
            self.browse(app, ui, r);
        }
        Some(false)
    }

    fn status(&self, ui: &Ui, r: Rect, hint: &str) {
        let (msg, color) = if self.saving() {
            ("Atualizando a galeria…", LILAC)
        } else if !self.selection.error.is_empty() {
            (self.selection.error.as_str(), CORAL)
        } else if !self.message.is_empty() {
            (self.message, GREEN)
        } else {
            (hint, SUB)
        };
        label(
            ui,
            pos2(r.left(), r.top() + 441.),
            &fit(ui, msg, r.width(), NORMAL, 12.5),
            12.5,
            color,
        );
    }

    fn browse(&mut self, app: &App, ui: &Ui, r: Rect) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let mode = match &self.gallery.display {
            None => "Fundos locais ativos".to_owned(),
            Some(display) if display.slides.len() > 1 => {
                format!("Slides   ·   {} s", display.seconds)
            }
            Some(_) => "Imagem fixa".to_owned(),
        };
        strong(ui, pos2(x, y + 98.), "Galeria do servidor", 15., FG);
        text(
            ui,
            pos2(r.right(), y + 98.),
            Align2::RIGHT_CENTER,
            &mode,
            BOLD,
            12.5,
            LILAC,
        );
        self.selection.preview(
            ui,
            rect(x, y + 120., w, 175.),
            false,
            "Aguardando uma cópia online…",
        );
        self.selection.gallery(ui, rect(x, y + 307., w, 71.), false);
        label(
            ui,
            pos2(x, y + 400.),
            "O proprietário escolhe o fundo e a ordem dos slides.",
            13.,
            SUB,
        );
        self.status(
            ui,
            r,
            "Antes da aprovação, só você e o proprietário veem a foto.",
        );
        label(
            ui,
            pos2(x, r.bottom() - 19.),
            "PNG, JPEG ou WebP de até 16 MiB.",
            12.5,
            MUTED,
        );
        if button(
            ui,
            rect(r.right() - 148., r.bottom() - 38., 148., 38.),
            "wall-propose",
            ic::PLUS,
            "Enviar foto",
            Btn::Main,
        ) {
            self.submit(app, false);
        }
    }

    fn manage(&mut self, app: &App, ui: &Ui, r: Rect, mesh: &peer_rooms::Controller) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let bottom = r.bottom() - 38.;
        if let Some(hash) = self.remove.clone() {
            strong(ui, pos2(x, y + 104.), "Remover a foto para todos?", 16., FG);
            self.photo(ui, rect(x, y + 132., w, 230.), &hash);
            label(
                ui,
                pos2(x, y + 395.),
                "Ela sairá da galeria e dos slides do servidor.",
                13.,
                SUB,
            );
            self.status(
                ui,
                r,
                "Se era a última imagem, o fundo voltará ao padrão do Manga.",
            );
            if button(
                ui,
                rect(r.right() - 300., bottom, 125., 38.),
                "wall-keep",
                "",
                "Cancelar",
                Btn::Sub,
            ) {
                self.remove = None;
                self.selection.error.clear();
            }
            if button(
                ui,
                rect(r.right() - 165., bottom, 165., 38.),
                "wall-revoke",
                ic::TRASH,
                "Remover foto",
                Btn::Danger,
            ) {
                self.command(mesh, shared::Request::Revoke(hash), Change::Removed);
            }
            return;
        }
        self.selection.mode(ui, r);
        let frame = rect(x, y + 121., w, 116.);
        self.selection
            .preview(ui, frame, false, "Aguardando uma cópia online…");
        if let Scene::Image(hash) = &self.selection.preview {
            let c = frame.right_top() + vec2(-23., 23.);
            bg(ui, square(c, 32.), 10, Color32::from_black_alpha(180));
            if icon_btn(
                ui,
                square(c, 32.),
                "wall-remove",
                ic::TRASH,
                "Remover foto para todos",
                FG,
            ) {
                self.remove = Some(hash.clone());
                self.message = "";
            }
        }
        let count = if self.selection.slides {
            format!(
                "Slides   ·   {} de {MAX_SLIDES}",
                self.selection.draft.scenes.len()
            )
        } else {
            format!(
                "Fotos aprovadas   ·   {} de {}",
                self.gallery.images.len(),
                shared::MAX_APPROVED
            )
        };
        strong(ui, pos2(x, y + 260.), &count, 14., FG);
        if button(
            ui,
            rect(r.right() - 158., y + 244., 158., 32.),
            "wall-add",
            ic::PLUS,
            "Adicionar foto",
            Btn::Soft,
        ) {
            self.submit(app, true);
        }
        self.selection.gallery(ui, rect(x, y + 283., w, 64.), true);
        self.selection.playback(ui, r);
        let downloaded = self.selection.draft.scenes.iter().all(|scene| match scene {
            Scene::Image(hash) => self.gallery.picture(hash).is_some(),
            _ => true,
        });
        let valid = self.selection.valid() && downloaded;
        self.status(
            ui,
            r,
            if !self.selection.valid() {
                "Escolha pelo menos duas imagens para os slides."
            } else if !downloaded {
                "Aguardando uma cópia online da foto selecionada."
            } else if self.gallery.display.is_none() {
                "Fundos locais ativos. Aplique para substituir em todos os canais."
            } else {
                "O fundo se aplica a todos os canais de voz deste servidor."
            },
        );
        if self.gallery.display.is_some()
            && button(
                ui,
                rect(x, bottom, 188., 38.),
                "wall-release",
                ic::ARROW_COUNTER_CLOCKWISE,
                "Usar fundos locais",
                Btn::Ghost,
            )
        {
            self.command(
                mesh,
                shared::Request::Show {
                    slides: vec![],
                    seconds: 10,
                    shade: 10,
                },
                Change::Applied(false),
            );
        }
        let apply = rect(r.right() - 187., bottom, 187., 38.);
        if !valid {
            bg(ui, apply, 9, FIELD);
            middle(ui, apply.center(), "Aplicar a todos", BOLD, 13., MUTED);
        } else if button(
            ui,
            apply,
            "wall-apply",
            ic::CHECK,
            "Aplicar a todos",
            Btn::Main,
        ) {
            let draft = &self.selection.draft;
            self.command(
                mesh,
                shared::Request::Show {
                    slides: draft.scenes.iter().map(id).collect(),
                    seconds: draft.seconds,
                    shade: draft.shade,
                },
                Change::Applied(true),
            );
        }
    }

    // Moderation needs a view of the entire source, including the edges that
    // might be cropped out at the owner's current window aspect ratio.
    fn photo(&self, ui: &Ui, r: Rect, hash: &str) {
        bg(ui, r, 11, BODY);
        if let Some(texture) = self.selection.thumbs.get(&Scene::Image(hash.to_owned())) {
            let size = texture.resolution_vec2();
            let scale = (r.width() / size.x).min(r.height() / size.y);
            art(
                ui,
                texture,
                Rect::from_center_size(r.center(), size * scale),
                10,
                full_uv(),
            );
        } else {
            middle(ui, r.center(), "Carregando foto…", BOLD, 13., SUB);
        }
        border(ui, r, 11, Color32::from_white_alpha(36));
    }

    fn review(&mut self, ui: &Ui, r: Rect, mesh: &peer_rooms::Controller, view: &peer_rooms::View) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let n = self.gallery.pending.len();
        if n == 0 {
            empty(
                ui,
                r,
                ic::SHIELD_CHECK,
                "Nenhuma foto em análise",
                if view.is_owner() {
                    "Novos envios dos membros aparecerão aqui."
                } else {
                    "Use Enviar foto na galeria do servidor."
                },
                "Apenas o autor e o proprietário veem os envios.",
            );
            self.status(ui, r, "");
            if button(
                ui,
                rect(r.center().x - 92., r.bottom() - 38., 184., 38.),
                "wall-back",
                ic::IMAGES,
                "Ver galeria",
                Btn::Soft,
            ) {
                self.tab = 0;
                self.message = "";
            }
            return;
        }
        strong(
            ui,
            pos2(x, y + 103.),
            if view.is_owner() {
                "Fila de aprovação"
            } else {
                "Meus envios"
            },
            15.,
            FG,
        );
        let page = format!("{} de {n}", self.pending + 1);
        dialogs::cycle(
            ui,
            rect(r.right() - 142., y + 87., 142., 32.),
            "wall-queue-page",
            &page,
            n,
            &mut self.pending,
        );
        let item = &self.gallery.pending[self.pending];
        self.photo(ui, rect(x, y + 135., w, 235.), &item.image.hash);
        let caption = if view.is_owner() {
            let name = view
                .roster
                .iter()
                .find(|member| member.device == item.author)
                .map(|member| member.profile.name.clone())
                .unwrap_or_else(|| format!("Membro {}", &item.author.to_string()[..8]));
            format!("Enviado por {name}")
        } else if item.serial > self.gallery.delivered {
            "Aguardando conexão com o proprietário".into()
        } else {
            "Recebida pelo proprietário".into()
        };
        strong(
            ui,
            pos2(x, y + 397.),
            &fit(ui, &caption, w, BOLD, 14.),
            14.,
            FG,
        );
        self.status(ui, r, "Apenas o autor e o proprietário veem esta foto.");
        if view.is_owner() {
            let top = r.bottom() - 38.;
            let reject = button(
                ui,
                rect(r.right() - 288., top, 131., 38.),
                "wall-decline",
                ic::X,
                "Recusar",
                Btn::Sub,
            );
            let approve = if self
                .selection
                .thumbs
                .contains_key(&Scene::Image(item.image.hash.clone()))
            {
                button(
                    ui,
                    rect(r.right() - 146., top, 146., 38.),
                    "wall-approve",
                    ic::CHECK,
                    "Aprovar",
                    Btn::Main,
                )
            } else {
                false
            };
            if reject || approve {
                self.command(
                    mesh,
                    shared::Request::Review {
                        author: item.author,
                        serial: item.serial,
                        approve,
                    },
                    Change::Reviewed(approve),
                );
            }
        } else {
            label(
                ui,
                pos2(x, r.bottom() - 19.),
                "Quando aprovada, a foto entra na galeria de todos.",
                13.,
                SUB,
            );
        }
    }
}

fn empty(ui: &Ui, r: Rect, icon: &str, title: &str, line1: &str, line2: &str) {
    let center = r.center();
    ui.painter()
        .circle_filled(center - vec2(0., 48.), 34., SELECT);
    glyph(ui, center - vec2(0., 48.), icon, 31., LILAC);
    middle(ui, center + vec2(0., 17.), title, BOLD, 17., FG);
    middle(ui, center + vec2(0., 49.), line1, NORMAL, 13., SUB);
    middle(ui, center + vec2(0., 70.), line2, NORMAL, 13., SUB);
}
