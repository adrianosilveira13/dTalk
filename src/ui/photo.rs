//! User-selected photos stay on this PC. The small built-in avatar is
//! independent and remains usable on other devices and during decoding.
use super::*;
use crate::platform::peers::{
    self, LocalVault,
    files::{PhotoChange, Portrait},
};
use std::thread::{self, JoinHandle};

#[derive(Default)]
pub(super) struct Photo {
    texture: Option<TextureHandle>,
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
        }
    }

    pub(super) fn draw(&self, ui: &Ui, c: Pos2, size: f32, fallback: u8) {
        if let Some(texture) = &self.texture {
            ui.painter().circle_filled(c, size * 0.5, PANEL);
            ui.painter().image(
                texture.id(),
                square(c, size),
                rect(0., 0., 1., 1.),
                Color32::WHITE,
            );
        } else {
            avatar(ui, c, size, fallback);
        }
    }

    #[cfg(debug_assertions)]
    pub(super) fn visible(&self) -> bool {
        self.texture.is_some()
    }
}

impl App {
    pub(super) fn member_avatar(&self, ui: &Ui, c: Pos2, size: f32, id: Uid, fallback: u8) {
        if id == self.me {
            self.photo.draw(ui, c, size, fallback);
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
                    PhotoChange::Choose(path)
                };
                vault.photo(server, action).map(Some)
            });
        match job {
            Ok(handle) => self.photo.job = Some(handle),
            Err(_) => self.notify("Não foi possível abrir a foto."),
        }
    }

    pub(super) fn poll_photo(&mut self, ctx: &Context) {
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
                self.photo.texture = portrait
                    .image
                    .map(|image| ctx.load_texture("Foto de perfil", image, TextureOptions::LINEAR));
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
