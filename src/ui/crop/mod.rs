//! Shared, transactional editor for a profile, a server or a sound draft.
use super::*;
use crate::platform::peers::{
    self, LocalVault,
    files::{self, PhotoChange},
};
use image::RgbaImage;
use moxim::core::ServerImage;
use peer_rooms::soundboard::ICON_SIDE;
use std::thread::{self, JoinHandle};

mod canvas;
mod panel;
mod transform;
use transform::{Source, Tone, Transform};

#[derive(Clone)]
pub(super) struct Draft {
    source: Arc<Source>,
    transform: Transform,
}

#[derive(Clone, Copy)]
enum Destination {
    Profile { share: bool },
    Sound,
    Server,
}
impl Destination {
    fn side(self) -> u32 {
        match self {
            Self::Profile { .. } => files::PHOTO_SIDE,
            Self::Sound => ICON_SIDE as u32,
            Self::Server => ServerImage::SIDE as u32,
        }
    }
    fn round(self) -> bool {
        matches!(self, Self::Profile { .. })
    }
}

enum Input {
    Pick,
    Current(Option<peer_rooms::PublicKey>),
    Icon(Vec<u8>),
}
enum Job {
    Open(JoinHandle<Result<Option<Source>>>),
    Save(JoinHandle<RgbaImage>),
}
pub(super) struct Editor {
    destination: Destination,
    name: String,
    draft: Option<Draft>,
    texture: Option<(Tone, TextureHandle)>,
    job: Option<Job>,
    error: String,
}
impl Editor {
    #[cfg(debug_assertions)]
    pub(super) fn ready(&self) -> bool {
        self.job.is_none() && self.draft.is_some()
    }
    #[cfg(debug_assertions)]
    pub(super) fn failed(&self) -> bool {
        self.job.is_none() && !self.error.is_empty()
    }

    fn new(name: String, destination: Destination, draft: Option<Draft>) -> Self {
        Self {
            destination,
            name,
            draft,
            texture: None,
            job: None,
            error: String::new(),
        }
    }
    fn open(&mut self, app: &App, what: Input) {
        if self.job.is_some() {
            return;
        }
        self.error.clear();
        let vault = LocalVault(app.dir.clone());
        let side = self.destination.side();
        #[cfg(debug_assertions)]
        let qa = app.qa;
        let job = thread::Builder::new()
            .name("manga-open-image".into())
            .spawn(move || {
                let (title, pixels) = match what {
                    Input::Pick => {
                        #[cfg(debug_assertions)]
                        let path = if qa {
                            Some(vault.0.join("qa-photo.png"))
                        } else {
                            peers::choose_photo()?
                        };
                        #[cfg(not(debug_assertions))]
                        let path = peers::choose_photo()?;
                        let Some(file) = path else { return Ok(None) };
                        let title = file
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        (title, files::load_photo(&file)?)
                    }
                    Input::Current(server) => {
                        (tr("Foto atual").into(), vault.current_photo(server)?)
                    }
                    Input::Icon(bytes) => (
                        tr("Ícone atual").into(),
                        RgbaImage::from_raw(side, side, bytes)
                            .ok_or_else(|| anyhow::anyhow!(tr("Ícone inválido.")))?,
                    ),
                };
                Ok(Some(Source::new(title, pixels)))
            });
        match job {
            Ok(job) => self.job = Some(Job::Open(job)),
            Err(_) => self.error = tr("Não foi possível abrir a foto.").into(),
        }
    }
    fn save(&mut self) {
        if self.job.is_some() {
            return;
        }
        let Some(d) = self.draft.clone() else { return };
        let side = self.destination.side();
        match thread::Builder::new()
            .name("manga-crop".into())
            .spawn(move || d.transform.export(&d.source, side))
        {
            Ok(job) => self.job = Some(Job::Save(job)),
            Err(_) => self.error = tr("Não foi possível aplicar o recorte.").into(),
        }
    }
    fn poll(&mut self, app: &mut App, dialog: &mut Dialog, ctx: &Context) -> bool {
        let Some(job) = self.job.take() else {
            return false;
        };
        ctx.request_repaint_after(Duration::from_millis(40));
        match job {
            Job::Open(task) if task.is_finished() => match task.join() {
                Ok(Ok(Some(source))) => {
                    self.draft = Some(Draft {
                        source: Arc::new(source),
                        transform: Transform::default(),
                    });
                    self.texture = None;
                }
                Ok(Ok(None)) => return self.draft.is_none(),
                Ok(Err(e)) => self.error = tr(&e.to_string()).to_owned(),
                Err(_) => self.error = tr("Não foi possível ler a imagem.").into(),
            },
            Job::Save(task) if task.is_finished() => {
                if let Ok(pixels) = task.join() {
                    match (self.destination, dialog) {
                        (Destination::Profile { share }, Dialog::Preferences(_)) => {
                            app.start_photo(PhotoChange::Cropped(pixels, share))
                        }
                        (Destination::Sound, Dialog::Soundboard(board)) => {
                            board.apply_photo(pixels, self.draft.take().unwrap())
                        }
                        (Destination::Server, Dialog::Create(form)) => {
                            let Some(photo) = ServerImage::from_rgba(pixels.as_raw()) else {
                                self.error = tr("Ícone inválido.").into();
                                return false;
                            };
                            form.apply_server_photo(photo, self.draft.take().unwrap());
                        }
                        _ => (),
                    }
                    return true;
                }
                self.error = tr("Não foi possível aplicar o recorte.").into();
            }
            pending => self.job = Some(pending),
        }
        false
    }
}

impl App {
    pub(super) fn edit_profile_photo(&mut self, adjust: bool, share: bool) {
        let mut editor = Editor::new(
            self.prefs.profile.name.clone(),
            Destination::Profile { share },
            None,
        );
        editor.open(
            self,
            if adjust {
                Input::Current(self.mesh.as_ref().map(|m| m.view().info.server))
            } else {
                Input::Pick
            },
        );
        self.crop = Some(Box::new(editor));
    }

    pub(super) fn edit_sound_photo(
        &mut self,
        name: String,
        draft: Option<Draft>,
        pixels: Option<Vec<u8>>,
    ) {
        let mut editor = Editor::new(name, Destination::Sound, draft);
        if editor.draft.is_none() {
            editor.open(self, pixels.map_or(Input::Pick, Input::Icon));
        }
        self.crop = Some(Box::new(editor));
    }

    pub(super) fn edit_server_photo(
        &mut self,
        name: String,
        draft: Option<Draft>,
        current: Option<&ServerImage>,
    ) {
        let mut editor = Editor::new(name, Destination::Server, draft);
        if editor.draft.is_none() {
            editor.open(
                self,
                current.map_or(Input::Pick, |photo| Input::Icon(photo.rgba().to_vec())),
            );
        }
        self.crop = Some(Box::new(editor));
    }

    pub(super) fn show_crop(&mut self, ctx: &Context, dialog: &mut Dialog) {
        let mut editor = self.crop.take().unwrap();
        if !editor.poll(self, dialog, ctx) && !editor.show(self, ctx) {
            self.crop = Some(editor);
        } else {
            ctx.request_repaint();
        }
    }
}
