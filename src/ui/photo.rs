//! The private source selection is separate from what this membership
//! publishes. Only a verified, current thumbnail may replace an avatar.
use super::*;
use crate::platform::peers::{
    self, LocalVault,
    files::{PhotoChange, Portrait, pixels},
};
use std::thread::{self, JoinHandle};

#[derive(Default)]
pub(super) struct Photo {
    texture: Option<TextureHandle>,
    shared: bool,
    pending: Option<Option<peer_rooms::Photo>>,
    downloads: Option<bool>,
    sharing_cache: Option<bool>,
    members: HashMap<Uid, ([u8; 32], TextureHandle)>,
    roster: Arc<[peer_rooms::RosterMember]>,
    job: Option<JoinHandle<Result<Option<Portrait>>>>,
    loaded: bool,
    custom: bool,
    unavailable: bool,
    editing: bool,
    pub(super) changed: bool,
}

impl Photo {
    pub(super) fn invalidate_default(&mut self) {
        if !self.custom {
            self.loaded = false;
            self.pending = None;
        }
    }

    pub(super) fn draw(&self, ui: &Ui, c: Pos2, size: f32, fallback: u8) {
        if let Some(texture) = &self.texture {
            draw_texture(ui, c, size, texture);
        } else {
            avatar(ui, c, size, fallback);
        }
    }

    #[cfg(debug_assertions)]
    pub(super) fn observation(&self) -> (bool, bool, usize) {
        (self.texture.is_some(), self.shared, self.members.len())
    }
}

fn draw_texture(ui: &Ui, c: Pos2, size: f32, texture: &TextureHandle) {
    ui.painter().circle_filled(c, size * 0.5, PANEL);
    ui.painter().image(
        texture.id(),
        square(c, size),
        rect(0., 0., 1., 1.),
        Color32::WHITE,
    );
}

fn texture(ctx: &Context, image: &peer_rooms::Photo) -> TextureHandle {
    ctx.load_texture("Foto de perfil", pixels(image), TextureOptions::LINEAR)
}

impl App {
    pub(super) fn member_avatar(&self, ui: &Ui, c: Pos2, size: f32, id: Uid, fallback: u8) {
        if id == self.me {
            self.photo.draw(ui, c, size, fallback);
        } else if let Some((_, handle)) = self.photo.members.get(&id) {
            draw_texture(ui, c, size, handle);
        } else {
            avatar(ui, c, size, fallback);
        }
    }

    fn start_photo(&mut self, action: Option<PhotoChange>) {
        if self.photo.job.is_some() {
            return;
        }
        let vault = LocalVault(self.dir.clone());
        let server = self.mesh.as_ref().map(|mesh| mesh.view().info.server);
        let share = self.photo.shared;
        let loading = matches!(action, Some(PhotoChange::Load));
        self.photo.loaded = true;
        self.photo.editing = !loading;
        #[cfg(debug_assertions)]
        let qa = self.qa;
        let job = thread::Builder::new()
            .name("manga-photo".into())
            .spawn(move || {
                let action = if let Some(change) = action {
                    change
                } else {
                    #[cfg(debug_assertions)]
                    let selected = if qa {
                        Some(vault.0.join("qa-photo.png"))
                    } else {
                        peers::choose_photo()?
                    };
                    #[cfg(not(debug_assertions))]
                    let selected = peers::choose_photo()?;
                    let Some(path) = selected else {
                        return Ok(None);
                    };
                    PhotoChange::Choose(path, share)
                };
                vault.photo(server, action).map(Some)
            });
        match job {
            Ok(handle) => self.photo.job = Some(handle),
            Err(_) => self.notify("Não foi possível abrir a foto."),
        }
    }

    pub(super) fn poll_photo(&mut self, ctx: &Context) {
        self.poll_selection(ctx);
        let Some(mesh) = &self.mesh else { return };
        let view = mesh.view();
        if !view.ready {
            self.photo.members.clear();
            self.photo.roster = Arc::default();
            return;
        }
        let sharing = self.prefs.share_cached_photos;
        if self.photo.sharing_cache != Some(sharing) {
            if self.photo.sharing_cache.is_none() && view.share_cached_photos == sharing
                || mesh
                    .request(peer_rooms::Command::ShareCachedPhotos(sharing))
                    .is_ok()
            {
                self.photo.sharing_cache = Some(sharing);
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        let enabled = self.prefs.download_photos;
        if self.photo.downloads != Some(enabled) {
            if self.photo.downloads.is_none() && view.download_photos == enabled
                || mesh
                    .request(peer_rooms::Command::DownloadPhotos(enabled))
                    .is_ok()
            {
                self.photo.downloads = Some(enabled);
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        if let Some(choice) = &self.photo.pending {
            if mesh
                .request(peer_rooms::Command::SetPhoto(choice.clone()))
                .is_ok()
            {
                self.photo.pending = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        if Arc::ptr_eq(&view.roster, &self.photo.roster) {
            return;
        }
        // Each page owns its textures. Never key a photo by a name, a
        // standard avatar number or a short ID shared across memberships.
        let mut previous = std::mem::take(&mut self.photo.members);
        for member in view.roster.iter().filter(|m| m.id != self.me) {
            if let Some(image) = &member.photo {
                let hash = image.sha256();
                let item = previous
                    .remove(&member.id)
                    .filter(|(old, _)| *old == hash)
                    .unwrap_or_else(|| (hash, texture(ctx, image)));
                self.photo.members.insert(member.id, item);
            }
        }
        self.photo.roster = view.roster;
    }

    fn poll_selection(&mut self, ctx: &Context) {
        if !self.photo.loaded && self.photo.job.is_none() {
            self.start_photo(Some(PhotoChange::Load));
        }
        let Some(job) = &self.photo.job else { return };
        if !job.is_finished() {
            ctx.request_repaint_after(Duration::from_millis(80));
            return;
        }
        let result = self
            .photo
            .job
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|_| Err(anyhow::anyhow!("Não foi possível ler a foto.")));
        match result {
            Ok(Some(portrait)) => {
                self.photo.custom = portrait.custom;
                self.photo.unavailable = portrait.unavailable;
                if !self.photo.loaded {
                    // The inherited selection changed while this read was in flight.
                    ctx.request_repaint();
                    return;
                }
                // New selections show the sharing choice before opening the picker.
                // A pre-upgrade photo stays private until the user opts in.
                self.photo.shared =
                    portrait.shared || (portrait.image.is_none() && !portrait.unavailable);
                self.photo.texture = portrait.image.as_ref().map(|image| texture(ctx, image));
                if self.mesh.is_some() && (!portrait.unavailable || !portrait.shared) {
                    self.photo.pending = Some(if portrait.shared {
                        portrait.image
                    } else {
                        None
                    });
                }
                self.photo.changed = self.photo.editing;
                if portrait.unavailable {
                    self.notify("Foto indisponível. Usando o avatar padrão.");
                }
            }
            Ok(None) => {}
            Err(e) => {
                if !self.photo.editing {
                    self.photo.texture = None;
                }
                self.notify(format!("Foto de perfil · {e}"));
            }
        }
    }

    pub(super) fn photo_controls(&mut self, ui: &Ui, area: Rect) {
        let active = self.photo.texture.is_some() || self.photo.unavailable;
        let custom = self.photo.custom && self.mesh.is_some();
        let mut x = area.right() - 12.;
        let y = area.center().y;
        if self.photo.job.is_some() {
            text(
                ui,
                pos2(x, y),
                Align2::RIGHT_CENTER,
                "Aguarde…",
                BOLD,
                13.,
                SUB,
            );
            return;
        }
        let mut change = None;
        {
            let r = rect(area.right() - 222., area.top() - 52., 210., 40.);
            bg(ui, r, 10, Color32::from_black_alpha(203));
            let mut on = self.photo.shared;
            let label_area = rect(r.left(), r.top(), r.width() - 55., r.height());
            let label = action(ui, label_area, "share-label");
            strong(
                ui,
                r.left_center() + vec2(13., 0.),
                "Compartilhar foto",
                13.5,
                FG,
            );
            if label.clicked() {
                on = !on;
            }
            label.on_hover_text(if self.mesh.is_some() {
                "Membros autorizados deste servidor podem receber a foto e fornecer cópias mesmo quando você estiver offline."
            } else {
                "Vale para os servidores que usam a foto geral. Membros autorizados podem fornecer cópias mesmo quando você estiver offline."
            });
            switch(
                ui,
                rect(r.right() - 54., r.top(), 48., r.height()),
                "share-photo",
                &mut on,
            );
            if self.photo.shared != on {
                if active {
                    change = Some(PhotoChange::Share(on));
                } else {
                    self.photo.shared = on;
                }
            }
        }
        if custom {
            x -= 36.;
            if icon_btn(
                ui,
                square(pos2(x + 18., y), 34.),
                "restore-photo",
                ic::ARROW_COUNTER_CLOCKWISE,
                "Usar a foto do perfil geral",
                FG,
            ) {
                change = Some(PhotoChange::Restore);
            }
        }
        if active {
            x -= 38.;
            if icon_btn(
                ui,
                square(pos2(x + 18., y), 34.),
                "remove-photo",
                ic::TRASH,
                "Remover foto e usar o avatar padrão",
                CORAL,
            ) {
                change = Some(PhotoChange::Remove);
            }
        }
        if let Some(action) = change {
            self.start_photo(Some(action));
        } else if button(
            ui,
            rect(x - 150., y - 17., 150., 34.),
            "choose-photo",
            ic::CAMERA,
            if active {
                "Trocar foto"
            } else {
                "Adicionar foto"
            },
            Btn::Soft,
        ) {
            self.start_photo(None);
        }
    }
}
