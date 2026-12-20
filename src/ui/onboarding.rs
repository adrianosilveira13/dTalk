//! Native first run and help replay. Only explicit choices leave this module.
//! The examples never create a membership, open audio, or change a network route.
use super::theme::{PALETTES, PRIMARY};
use super::*;
use labels::{LABELS, Labels};

mod art;
mod controls;
mod labels;
mod view;

const STEPS: usize = 6;
pub(super) const AVATARS: u8 = moxim::core::AVATARS;
const _: () = assert!(AVATARS == 8);

/// The eight original illustrations share one texture per egui context.
/// Membership avatars use the same indices as the profile picker.
pub(super) fn demo_avatar(ui: &Ui, center: Pos2, size: f32, index: u8) {
    let dest = square(center, size);
    if !ui.is_rect_visible(dest) {
        return;
    }
    let key = Id::unique("manga.illustrated-avatars");
    let cached = ui.ctx().data(|data| data.get_temp::<TextureHandle>(key));
    let sheet = cached.unwrap_or_else(|| {
        let image = ::image::load_from_memory(include_bytes!("onboarding/avatars.png"))
            .expect("embedded Manga avatars")
            .into_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        let texture = ui.ctx().load_texture(
            "Manga avatars",
            ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
            TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear)),
        );
        ui.ctx()
            .data_mut(|data| data.insert_temp(key, texture.clone()));
        texture
    });
    let index = index % AVATARS;
    let x = f32::from(index % 4) / 4.;
    let y = f32::from(index / 4) / 2.;
    let uv = Rect::from_min_size(pos2(x, y), vec2(0.25, 0.5));
    ui.painter().image(sheet.id(), dest, uv, Color32::WHITE);
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) enum Event {
    Language(u8),
    Palette(u8),
    Reduced(bool),
    Profile,
    Microphone,
    Output,
    Create,
    Join,
    Explore,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Press {
    Replay,
    Back,
    Next,
    Page(usize),
    Route(bool),
    Choose(Event),
}

#[derive(Default)]
struct Portrait {
    name: String,
    avatar: u8,
    photo: Option<TextureId>,
}

pub(super) struct Tour {
    language: u8,
    palette: u8,
    reduced: bool,
    // None displays the opening. A numbered step is always interactive.
    page: Option<usize>,
    relay: bool,
    started: Option<f64>,
    portrait: Portrait,
}

impl Tour {
    #[cfg(debug_assertions)]
    pub(super) fn step(&self) -> usize {
        self.page.map_or(0, |n| n + 1)
    }

    pub(super) fn new(language: u8, palette: u8, reduced: bool) -> Self {
        let mut tour = Self {
            language: 0,
            palette: 0,
            reduced,
            page: Some(0),
            relay: false,
            started: None,
            portrait: Portrait::default(),
        };
        tour.sync_options(language, palette, reduced);
        tour
    }

    /// A preference dialog may change these values above the current step.
    /// Never reset progress or emit an event in response to the host.
    pub(super) fn sync_options(&mut self, language: u8, palette: u8, reduced: bool) {
        self.language = if usize::from(language) < LABELS.len() {
            language
        } else {
            0
        };
        self.palette = if usize::from(palette) < PALETTES.len() {
            palette
        } else {
            0
        };
        self.reduced = reduced;
    }

    pub(super) fn opening(language: u8, palette: u8, reduced: bool) -> Self {
        Self {
            page: None,
            ..Self::new(language, palette, reduced)
        }
    }

    /// The host can leave the splash as soon as startup is complete.
    pub(super) fn start(&mut self) {
        if self.page.is_none() {
            self.page = Some(0);
            self.started = None;
        }
    }

    pub(super) fn set_profile(&mut self, name: &str, avatar: u8, photo: Option<TextureId>) {
        if self.portrait.name != name {
            name.clone_into(&mut self.portrait.name);
        }
        self.portrait.avatar = avatar % AVATARS;
        self.portrait.photo = photo;
    }

    fn labels(&self) -> &'static Labels {
        &LABELS[usize::from(self.language)]
    }

    fn apply(&mut self, press: Press) -> Option<Event> {
        match press {
            Press::Next => match self.page {
                None => self.start(),
                Some(i) if i + 1 < STEPS => self.page = Some(i + 1),
                Some(_) => return None,
            },
            Press::Back => self.page = self.page.and_then(|i| i.checked_sub(1)),
            Press::Page(i) if i < STEPS => self.page = Some(i),
            Press::Page(_) => return None,
            Press::Replay => {}
            Press::Route(relay) => {
                if self.relay == relay {
                    return None;
                }
                self.relay = relay;
            }
            Press::Choose(event) => {
                match event {
                    Event::Language(id) => {
                        if self.language == id || usize::from(id) >= LABELS.len() {
                            return None;
                        }
                        self.language = id;
                    }
                    Event::Palette(id) => {
                        if self.palette == id || usize::from(id) >= PALETTES.len() {
                            return None;
                        }
                        self.palette = id;
                    }
                    Event::Reduced(quiet) => self.reduced = quiet,
                    _ => {}
                }
                return Some(event);
            }
        }
        self.started = None;
        None
    }

    fn shortcut(&self, ui: &Ui) -> Option<Press> {
        let free = ui.memory(|m| m.focused().is_none());
        ui.input_mut(|i| {
            let mut hit = |key| i.consume_key(Modifiers::NONE, key);
            if hit(Key::Escape) {
                Some(Press::Choose(Event::Explore))
            } else if hit(Key::PageDown) || (free && (hit(Key::Enter) || hit(Key::ArrowRight))) {
                Some(Press::Next)
            } else if hit(Key::PageUp) || (free && hit(Key::ArrowLeft)) {
                Some(Press::Back)
            } else if hit(Key::Home) {
                Some(Press::Page(0))
            } else if hit(Key::End) {
                Some(Press::Page(STEPS - 1))
            } else {
                None
            }
        })
    }

    pub(super) fn show(&mut self, ui: &mut Ui, root: Rect, sky: TextureId) -> Option<Event> {
        if !ui.is_rect_visible(root)
            || ui.input(|i| {
                i.viewport().minimized == Some(true) || i.viewport().occluded == Some(true)
            })
        {
            return None;
        }
        let mut child = ui.new_child(UiBuilder::new().id_salt("manga-tour").max_rect(root));
        child.shrink_clip_rect(root);
        let ui = &mut child;
        let now = ui.input(|i| i.time);
        let animate = !self.reduced && ui.ctx().global_style().animation_time > 0.;
        // Every page has the same leaf in the header, even the short scenes.
        let duration = if self.page.is_none() { 1.18 } else { 0.92 };
        let started = self.started.get_or_insert(now);
        if !animate {
            // Re-enabling motion should not replay an already visible scene.
            *started = now - duration;
        }
        let elapsed = (now - *started).max(0.);
        if ui.is_enabled() && animate && elapsed < duration {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
        let keyboard = if ui.is_enabled() && !Popup::is_any_open(ui.ctx()) {
            self.shortcut(ui)
        } else {
            None
        };
        let click = view::paint(self, ui, root, sky, elapsed as f32, animate);
        if ui.is_enabled()
            && let Some(press) = click.or(keyboard)
        {
            ui.ctx().request_repaint();
            return self.apply(press);
        }
        None
    }
}

#[cfg(test)]
mod tests;
