//! Disk work, decoding and selector dialogs always stay on worker threads.
use super::*;
use anyhow::{Context as _, ensure};

type Thumbs = HashMap<Scene, TextureHandle>;
pub(super) enum Change {
    Cancel,
    Prepared(Vec<Proposal>),
    Withdrawn(u64),
    Imported { hash: String, owner: bool },
    Reviewed(bool),
    Removed,
    Applied(bool),
}

#[derive(Default)]
pub(super) struct Jobs {
    thumbnails: Option<JoinHandle<Thumbs>>,
    changed: bool,
    action: Option<JoinHandle<Result<Change>>>,
}

impl Panel {
    pub(in crate::ui::wall) fn saving(&self) -> bool {
        self.jobs.action.is_some()
    }

    #[cfg(debug_assertions)]
    pub(in crate::ui::wall) fn ready(&self) -> bool {
        self.gallery.ready && !self.saving() && self.jobs.thumbnails.is_none() && !self.jobs.changed
    }

    fn thumbnails(&mut self, ctx: &Context) {
        if self
            .jobs
            .thumbnails
            .as_ref()
            .is_some_and(JoinHandle::is_finished)
        {
            if let Ok(thumbs) = self.jobs.thumbnails.take().unwrap().join() {
                self.selection.thumbs.extend(thumbs);
            }
            self.prune();
        }
        if self.jobs.thumbnails.is_some() {
            ctx.request_repaint_after(Duration::from_millis(40));
            return;
        }
        if !std::mem::take(&mut self.jobs.changed) {
            return;
        }
        let waiting: Vec<_> = self
            .selection
            .choices
            .iter()
            .cloned()
            .chain(
                self.gallery
                    .pending
                    .iter()
                    .map(|s| Scene::Image(s.image.hash.clone())),
            )
            .filter(|scene| !self.selection.thumbs.contains_key(scene))
            .filter(|scene| match scene {
                Scene::Image(hash) => self.gallery.picture(hash).is_some(),
                _ => true,
            })
            .collect();
        if waiting.is_empty() {
            return;
        }
        let gallery = self.gallery.clone();
        ctx.request_repaint_after(Duration::from_millis(40));
        let ctx = ctx.clone();
        match thread::Builder::new()
            .name("manga-gallery-thumbnails".into())
            .spawn(move || {
                let mut thumbnails = Thumbs::new();
                for scene in waiting {
                    let bytes = match &scene {
                        Scene::Image(hash) => gallery.picture(hash).map(shared::Picture::bytes),
                        _ => scene.built_in(),
                    };
                    if let Some(bytes) = bytes
                        && let Ok(image) = ::image::load_from_memory(bytes)
                    {
                        let pixels = image.thumbnail(520, 300).into_rgba8();
                        thumbnails.insert(scene, paint::upload(&ctx, &pixels));
                    }
                }
                ctx.request_repaint();
                thumbnails
            }) {
            Ok(worker) => self.jobs.thumbnails = Some(worker),
            Err(_) => self.selection.error = tr("Não foi possível abrir as imagens.").into(),
        }
    }

    // Reconcile by actual IDs, never by a page number or a list position.
    // A queued worker may still return textures after an owner's revocation.
    fn prune(&mut self) {
        self.selection.thumbs.retain(|scene, _| match scene {
            Scene::Image(hash) => self.gallery.picture(hash).is_some(),
            _ => true,
        });
    }

    pub(super) fn sync(&mut self, ctx: &Context, view: &peer_rooms::View, source: &Source) {
        let gallery = &view.gallery;
        if !Arc::ptr_eq(gallery, &self.gallery) {
            let changed = gallery.display != self.gallery.display;
            if !view.is_owner()
                && self.tab == 1
                && let Some(old) = self.gallery.pending.get(self.pending)
                && !gallery.pending.contains(old)
            {
                self.message = if gallery.images.contains(&old.image) {
                    tr("Foto aprovada. Veja a galeria do servidor.")
                } else if self.withdrawal == Some(old.serial)
                    || gallery.withdrawing.contains(&old.serial)
                {
                    tr("Retirada solicitada. Fotos aprovadas continuam na galeria.")
                } else {
                    tr("O proprietário encerrou a análise deste envio.")
                };
            }
            if changed {
                let (draft, index) = gallery.current().map_or_else(
                    || (Wallpaper::default(), 0),
                    |(display, index, _)| (server_wall(display), index),
                );
                let mut next = Selection::new(source, draft, index);
                next.thumbs = std::mem::take(&mut self.selection.thumbs);
                self.selection = next;
            }
            self.gallery = gallery.clone();
            self.prune();
            self.jobs.changed = true;
            let selection = &mut self.selection;
            selection.choices = Scene::PRESETS.to_vec();
            selection.choices.extend(
                gallery
                    .images
                    .iter()
                    .map(|img| Scene::Image(img.hash.clone())),
            );
            selection
                .draft
                .scenes
                .retain(|scene| selection.choices.contains(scene));
            if !selection.choices.contains(&selection.preview) {
                selection.preview = selection.draft.scenes.last().cloned().unwrap_or_default();
                if !selection.slides {
                    selection.draft.scenes = vec![selection.preview.clone()];
                }
            }
            selection.first = if changed {
                selection
                    .choices
                    .iter()
                    .position(|s| s == &selection.preview)
                    .unwrap_or(0)
                    .saturating_sub(3)
            } else {
                selection
                    .first
                    .min(selection.choices.len().saturating_sub(4))
            };
            self.pending = self.pending.min(gallery.pending.len().saturating_sub(1));
            if self
                .remove
                .as_ref()
                .is_some_and(|hash| !gallery.images.iter().any(|i| i.hash == *hash))
            {
                self.remove = None;
            }
        }
        if let Some(hash) = &self.focus {
            let scene = Scene::Image(hash.clone());
            if let Some(index) = self.selection.choices.iter().position(|s| *s == scene) {
                self.selection.first = index.saturating_sub(3);
                self.selection.preview = scene.clone();
                if !self.selection.slides {
                    self.selection.draft.scenes = vec![scene];
                }
                self.focus = None;
            } else if let Some(index) = self
                .gallery
                .pending
                .iter()
                .position(|s| &s.image.hash == hash)
            {
                self.pending = index;
                self.focus = None;
            }
        }
        self.thumbnails(ctx);
    }

    fn run(&mut self, job: impl FnOnce() -> Result<Change> + Send + 'static) {
        if self.saving() {
            return;
        }
        self.selection.error.clear();
        self.message = "";
        match thread::Builder::new()
            .name("manga-gallery-edit".into())
            .spawn(job)
        {
            Ok(job) => self.jobs.action = Some(job),
            Err(_) => self.selection.error = tr("Não foi possível atualizar a galeria.").into(),
        }
    }

    pub(super) fn submit(&mut self, app: &App, ctx: &Context, owner: bool) {
        let Some(mesh) = app.mesh.clone() else { return };
        let ctx = ctx.clone();
        #[cfg(debug_assertions)]
        let fixtures = app.qa.then(|| app.checks.wall_files(&app.dir));
        self.run(move || {
            #[cfg(debug_assertions)]
            let paths = if let Some(files) = fixtures {
                files
            } else {
                platform::peers::choose_backgrounds()?
            };
            #[cfg(not(debug_assertions))]
            let paths = platform::peers::choose_backgrounds()?;
            if paths.is_empty() {
                return Ok(Change::Cancel);
            }
            ensure!(
                paths.len() <= shared::MAX_PENDING,
                "Escolha até 12 fotos por vez."
            );
            if !owner {
                let proposals = paths
                    .iter()
                    .map(|path| Proposal::prepare(&ctx, path))
                    .collect::<Result<Vec<_>>>()?;
                return Ok(Change::Prepared(proposals));
            }
            let pictures = paths
                .iter()
                .map(|path| Import::shared(path))
                .collect::<Result<Vec<_>>>()?;
            let hash = pictures.last().unwrap().description().hash.clone();
            apply(&mesh, shared::Request::Submit(pictures))?;
            Ok(Change::Imported { hash, owner })
        });
    }

    pub(super) fn command(
        &mut self,
        mesh: &peer_rooms::Controller,
        edit: shared::Request,
        outcome: Change,
    ) {
        let mesh = mesh.clone();
        self.run(move || {
            apply(&mesh, edit)?;
            Ok(outcome)
        });
    }

    pub(super) fn poll(&mut self, app: &mut App, ctx: &Context) -> bool {
        let Some(worker) = self.jobs.action.as_ref() else {
            return false;
        };
        if !worker.is_finished() {
            ctx.request_repaint_after(Duration::from_millis(40));
            return false;
        }
        let result = self
            .jobs
            .action
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|_| Err(anyhow::anyhow!(tr("Falha ao processar a imagem."))));
        match result {
            Ok(Change::Cancel) => {}
            Ok(Change::Prepared(proposals)) => {
                self.proposals = proposals;
                self.proposal_index = 0;
            }
            Ok(Change::Withdrawn(serial)) => {
                self.withdrawal = Some(serial);
                self.message = tr("Retirada solicitada. Fotos aprovadas continuam na galeria.");
            }
            Ok(Change::Imported { hash, owner }) => {
                self.proposals.clear();
                self.focus = Some(hash);
                self.tab = usize::from(!owner);
                self.message = if owner {
                    tr("Foto adicionada. O fundo em uso continua o mesmo.")
                } else {
                    tr("Envio salvo. Só você e o proprietário veem a foto.")
                };
            }
            Ok(Change::Reviewed(approve)) => {
                self.message = if approve {
                    tr("Foto aprovada e disponível para todos.")
                } else {
                    tr("Foto recusada e removida da fila.")
                };
            }
            Ok(Change::Removed) => {
                self.remove = None;
                self.message = tr("Foto removida da galeria e da apresentação.");
            }
            Ok(Change::Applied(server)) => {
                app.notify(if server {
                    tr("Fundo aplicado ao servidor.")
                } else {
                    tr("Fundos locais restaurados.")
                });
                return true;
            }
            Err(error) => self.selection.error = tr(&error.to_string()).to_owned(),
        }
        false
    }
}

fn apply(mesh: &peer_rooms::Controller, request: shared::Request) -> Result<()> {
    mesh.wall(request)?
        .recv_timeout(Duration::from_secs(30))
        .context(tr("Sem resposta. Confira a conexão e a galeria."))??;
    Ok(())
}
