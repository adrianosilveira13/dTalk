//! The server gallery and the private review queue are distinct from the
//! per-channel editor. A local selection is never used as a proposed upload.
use super::*;
mod jobs;
mod proposal;
use jobs::{Change, Jobs};
use proposal::Proposal;

pub(super) struct Panel {
    tab: usize,
    pending: usize,
    proposals: Vec<Proposal>,
    proposal_index: usize,
    withdrawal: Option<u64>,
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
        _ => shared::PRESETS[Scene::SERVER_PRESETS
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
            proposals: Vec::new(),
            proposal_index: 0,
            withdrawal: None,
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

    fn subtitle(ui: &Ui, r: Rect, name: &str) {
        let offset = width(ui, tr("Fundos"), HEAVY, 21.) + 10.;
        label(
            ui,
            r.left_top() + vec2(offset, 17.),
            &fit(
                ui,
                &format!("·   {name}"),
                r.width() - offset - 45.,
                NORMAL,
                13.,
            ),
            13.,
            tones().sub,
        );
    }
    #[cfg(debug_assertions)]
    pub(super) fn has_error(&self) -> bool {
        !self.selection.error.is_empty()
    }
    #[cfg(debug_assertions)]
    pub(super) fn proposed(&self) -> usize {
        self.proposals.len()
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
        if !self.proposals.is_empty() {
            if view.is_owner() {
                // A member's confirmation must never publish directly.
                self.proposals.clear();
            } else {
                self.confirm_proposal(app, ui, r, &mesh, &view.info.name);
                return Some(false);
            }
        }
        let old = self.tab;
        let waiting = self.gallery.pending.len();
        let queue = if !view.is_owner() {
            let label = tr("Meus envios");
            if waiting == 0 {
                label.to_owned()
            } else {
                format!("{label} ({waiting})")
            }
        } else if waiting == 0 {
            tr("Em análise").into()
        } else {
            interpolate("Em análise ({waiting})", &[&waiting])
        };
        dialogs::segments(
            ui,
            rect(x, y + 36., w, 36.),
            "wall-tabs",
            &[tr("Servidor"), &queue, tr("Só neste PC")],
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
        Self::subtitle(ui, r, title);
        if self.local() {
            self.gallery.display.as_ref()?;
            empty(
                ui,
                r,
                ic::IMAGE,
                tr("O fundo do servidor está ativo"),
                tr("Suas escolhas neste PC continuam guardadas."),
                tr("O proprietário pode liberar os fundos locais."),
            );
            if button(
                ui,
                rect(r.center().x - 93., y + 370., 186., 38.),
                "wall-visit-server",
                ic::IMAGES,
                tr("Ver galeria"),
                Btn::Soft,
            ) {
                self.tab = 0;
            }
        } else if !view.ready || !self.gallery.ready {
            empty(
                ui,
                r,
                ic::IMAGES,
                tr("Aguardando a galeria"),
                if view.ready {
                    tr("O Manga está carregando as imagens salvas.")
                } else {
                    tr("Conecte-se ao servidor para ver os fundos.")
                },
                tr("As fotos deste PC continuam privadas."),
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
            (tr("Atualizando a galeria…"), accent_ink())
        } else if !self.selection.error.is_empty() {
            (self.selection.error.as_str(), CORAL)
        } else if self.tab == 1 && !self.gallery.withdrawing.is_empty() {
            (tr("Retirada pendente. Aguardando o proprietário."), GOLD)
        } else if !self.message.is_empty() {
            (self.message, GREEN)
        } else {
            (hint, tones().sub)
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
            None => tr("Fundos locais ativos").to_owned(),
            Some(display) if display.slides.len() > 1 => {
                interpolate("Slides   ·   {} s", &[&display.seconds])
            }
            Some(_) => tr("Imagem fixa").to_owned(),
        };
        strong(
            ui,
            pos2(x, y + 98.),
            tr("Galeria do servidor"),
            15.,
            tones().fg,
        );
        text(
            ui,
            pos2(r.right(), y + 98.),
            Align2::RIGHT_CENTER,
            &mode,
            BOLD,
            12.5,
            accent_ink(),
        );
        self.selection.preview(
            ui,
            rect(x, y + 120., w, 175.),
            false,
            tr("Aguardando uma cópia online…"),
        );
        self.selection.gallery(ui, rect(x, y + 307., w, 71.), false);
        label(
            ui,
            pos2(x, y + 400.),
            tr("O proprietário escolhe o fundo e a ordem dos slides."),
            13.,
            tones().sub,
        );
        self.status(
            ui,
            r,
            tr("Antes da aprovação, só você e o proprietário veem a foto."),
        );
        label(
            ui,
            pos2(x, r.bottom() - 19.),
            tr("PNG, JPEG ou WebP de até 16 MiB."),
            12.5,
            tones().muted,
        );
        if button(
            ui,
            rect(r.right() - 148., r.bottom() - 38., 148., 38.),
            "wall-propose",
            ic::PLUS,
            tr("Enviar foto"),
            Btn::Main,
        ) {
            self.submit(app, ui.ctx(), false);
        }
    }

    fn manage(&mut self, app: &App, ui: &Ui, r: Rect, mesh: &peer_rooms::Controller) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let bottom = r.bottom() - 38.;
        if let Some(hash) = self.remove.clone() {
            strong(
                ui,
                pos2(x, y + 104.),
                tr("Remover a foto para todos?"),
                16.,
                tones().fg,
            );
            self.photo(ui, rect(x, y + 132., w, 230.), &hash);
            label(
                ui,
                pos2(x, y + 395.),
                tr("Ela sairá da galeria e dos slides do servidor."),
                13.,
                tones().sub,
            );
            self.status(
                ui,
                r,
                tr("Se era a última imagem, o fundo voltará ao padrão do Manga."),
            );
            if button(
                ui,
                rect(r.right() - 300., bottom, 125., 38.),
                "wall-keep",
                "",
                tr("Cancelar"),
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
                tr("Remover foto"),
                Btn::Danger,
            ) {
                self.command(mesh, shared::Request::Revoke(hash), Change::Removed);
            }
            return;
        }
        self.selection.mode(ui, r);
        let frame = rect(x, y + 121., w, 116.);
        self.selection
            .preview(ui, frame, false, tr("Aguardando uma cópia online…"));
        if let Scene::Image(hash) = &self.selection.preview {
            let c = frame.right_top() + vec2(-23., 23.);
            bg(ui, square(c, 32.), 10, glass(tones().base, 210));
            if icon_btn(
                ui,
                square(c, 32.),
                "wall-remove",
                ic::TRASH,
                tr("Remover foto para todos"),
                tones().fg,
            ) {
                self.remove = Some(hash.clone());
                self.message = "";
            }
        }
        let count = if self.selection.slides {
            interpolate(
                "Slides   ·   {} de {MAX_SLIDES}",
                &[&self.selection.draft.scenes.len(), &MAX_SLIDES],
            )
        } else {
            interpolate(
                "Fotos aprovadas   ·   {} de {}",
                &[&self.gallery.images.len(), &shared::MAX_APPROVED],
            )
        };
        strong(ui, pos2(x, y + 260.), &count, 14., tones().fg);
        if button(
            ui,
            rect(r.right() - 158., y + 244., 158., 32.),
            "wall-add",
            ic::PLUS,
            tr("Adicionar foto"),
            Btn::Soft,
        ) {
            self.submit(app, ui.ctx(), true);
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
                tr("Escolha pelo menos duas imagens para os slides.")
            } else if !downloaded {
                tr("Aguardando uma cópia online da foto selecionada.")
            } else if self.gallery.display.is_none() {
                tr("Fundos locais ativos. Aplique para substituir em todos os canais.")
            } else {
                tr("O fundo se aplica a todos os canais de voz deste servidor.")
            },
        );
        if self.gallery.display.is_some()
            && button(
                ui,
                rect(x, bottom, 188., 38.),
                "wall-release",
                ic::ARROW_COUNTER_CLOCKWISE,
                tr("Usar fundos locais"),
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
            bg(ui, apply, 9, tones().field);
            middle(
                ui,
                apply.center(),
                tr("Aplicar a todos"),
                BOLD,
                13.,
                tones().muted,
            );
        } else if button(
            ui,
            apply,
            "wall-apply",
            ic::CHECK,
            tr("Aplicar a todos"),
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
        Self::fit_photo(
            ui,
            r,
            self.selection.thumbs.get(&Scene::Image(hash.to_owned())),
        );
    }

    fn fit_photo(ui: &Ui, r: Rect, photo: Option<&TextureHandle>) {
        bg(ui, r, 11, tones().body);
        if let Some(texture) = photo {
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
            middle(
                ui,
                r.center(),
                tr("Carregando foto…"),
                BOLD,
                13.,
                tones().sub,
            );
        }
        border(ui, r, 11, rim());
    }

    fn review(&mut self, ui: &Ui, r: Rect, mesh: &peer_rooms::Controller, view: &peer_rooms::View) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let n = self.gallery.pending.len();
        if n == 0 {
            empty(
                ui,
                r,
                ic::SHIELD_CHECK,
                tr("Nenhuma foto em análise"),
                if view.is_owner() {
                    tr("Novos envios dos membros aparecerão aqui.")
                } else {
                    tr("Use Enviar foto na galeria do servidor.")
                },
                tr("Apenas o autor e o proprietário veem os envios."),
            );
            self.status(ui, r, "");
            if button(
                ui,
                rect(r.center().x - 92., r.bottom() - 38., 184., 38.),
                "wall-back",
                ic::IMAGES,
                tr("Ver galeria"),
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
                tr("Fila de aprovação")
            } else {
                tr("Meus envios")
            },
            15.,
            tones().fg,
        );
        let page = interpolate("{} de {n}", &[&(self.pending + 1), &n]);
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
                .unwrap_or_else(|| interpolate("Membro {}", &[&&item.author.to_string()[..8]]));
            interpolate("Enviado por {name}", &[&name])
        } else if item.serial > self.gallery.delivered {
            tr("Aguardando conexão com o proprietário").into()
        } else {
            tr("Recebida pelo proprietário").into()
        };
        strong(
            ui,
            pos2(x, y + 397.),
            &fit(ui, &caption, w, BOLD, 14.),
            14.,
            tones().fg,
        );
        self.status(ui, r, tr("Apenas o autor e o proprietário veem esta foto."));
        if view.is_owner() {
            let top = r.bottom() - 38.;
            let reject = button(
                ui,
                rect(r.right() - 288., top, 131., 38.),
                "wall-decline",
                ic::X,
                tr("Recusar"),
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
                    tr("Aprovar"),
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
        } else if item.author == view.device {
            paragraph(
                ui,
                rect(x, r.bottom() - 34., w - 195., 35.),
                tr("A retirada só vale antes da aprovação."),
                12.5,
                tones().sub,
            );
            if button(
                ui,
                rect(r.right() - 181., r.bottom() - 38., 181., 38.),
                "wall-withdraw",
                ic::TRASH,
                tr("Retirar envio"),
                Btn::Danger,
            ) {
                // Address the signed proposal, not its page. The owner can
                // race this request by approving a photo on a separate PC.
                let serial = item.serial;
                self.command(
                    mesh,
                    shared::Request::Withdraw { serial },
                    Change::Withdrawn(serial),
                );
            }
        }
    }
}

fn empty(ui: &Ui, r: Rect, icon: &str, title: &str, line1: &str, line2: &str) {
    let center = r.center();
    ui.painter()
        .circle_filled(center - vec2(0., 48.), 34., accent_surface());
    glyph(ui, center - vec2(0., 48.), icon, 31., accent_ink());
    middle(ui, center + vec2(0., 17.), title, BOLD, 17., tones().fg);
    middle(ui, center + vec2(0., 49.), line1, NORMAL, 13., tones().sub);
    middle(ui, center + vec2(0., 70.), line2, NORMAL, 13., tones().sub);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_valley_is_default_without_retargeting_saved_or_shared_slides() {
        let valley = include_bytes!("../../../assets/vale.png").as_slice();
        let sky = include_bytes!("../../../assets/sky.png").as_slice();
        let default = Wallpaper::default();
        assert_eq!(default.scenes.as_slice(), &Scene::PRESETS[..1]);
        assert_eq!(Scene::default(), Scene::PRESETS[0]);
        assert!(default.scenes[0].built_in() == Some(valley));
        assert_eq!(id(&default.scenes[0]), "vale");
        let mut unique = std::collections::HashSet::new();
        for scene in &Scene::PRESETS {
            assert!(unique.insert(scene.built_in().unwrap()));
            assert_eq!(scene_for(&id(scene)), *scene);
        }

        // Both presets were selectable in 2.0.0. A saved playlist can
        // contain both of them, a private import, and non-default settings.
        let old = serde_json::json!({
            "scenes": ["manga", "aurora", {"image":"saved"}, "farol", "valley"],
            "seconds": 30, "shade": 26
        });
        let saved: Wallpaper = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(serde_json::to_value(&saved).unwrap(), old);
        assert!(saved.scenes[0].built_in() == Some(sky));
        assert!(saved.scenes[4].built_in() == Some(valley));
        let names = ["manga", "aurora", "saved", "farol", "vale"];
        assert_eq!(saved.scenes.iter().map(id).collect::<Vec<_>>(), names);
        assert_eq!(names.map(scene_for).as_slice(), saved.scenes.as_slice());
    }
}
