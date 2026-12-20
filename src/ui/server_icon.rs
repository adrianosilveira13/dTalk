//! One renderer for the server picker, the rail, saved servers and the editor.
//! Original user files remain local. Only the final square thumbnail lives here.
use super::*;
use moxim::core::ServerImage;
use peer_rooms::{PublicKey, Summary};

pub(super) struct Thumbnail {
    pub(super) image: ServerImage,
    texture: Option<TextureHandle>,
}

impl Thumbnail {
    pub(super) fn new(image: ServerImage) -> Self {
        Self {
            image,
            texture: None,
        }
    }

    fn texture(&mut self, ctx: &Context) -> &TextureHandle {
        self.texture.get_or_insert_with(|| {
            ctx.load_texture(
                tr("Ícone do servidor"),
                ColorImage::from_rgba_unmultiplied([ServerImage::SIDE; 2], self.image.rgba()),
                TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear)),
            )
        })
    }
}

pub(super) fn preset_name(symbol: u8) -> &'static str {
    match symbol {
        1 => tr("Troféu"),
        2 => tr("Fones de ouvido"),
        3 => tr("Café"),
        4 => tr("Foguete"),
        5 => tr("Quebra-cabeça"),
        6 => tr("Música"),
        7 => tr("Fantasma"),
        _ => "Manga",
    }
}

pub(super) fn draw(
    ui: &Ui,
    artwork: &TextureHandle,
    tile: Rect,
    symbol: u8,
    photo: Option<&mut Thumbnail>,
) {
    if !ui.is_rect_visible(tile) {
        return;
    }
    let radius = (tile.width() * 0.26).round() as u8;
    if let Some(photo) = photo {
        bg(ui, tile, radius, tones().base);
        art(ui, photo.texture(ui.ctx()), tile, radius, full_uv());
    } else if (1..=7).contains(&symbol) {
        let (ink, fill) = avatar_colors(symbol);
        bg(ui, tile, radius, fill);
        solid(
            ui,
            tile.center(),
            room_symbol(symbol),
            tile.width() * 0.59,
            ink,
        );
    } else {
        // Preset zero always shows the fruit, regardless of the room wallpaper.
        let uv = Rect::from_min_size(pos2(0.525, 0.025), vec2(0.328, 0.582));
        art(ui, artwork, tile, radius, uv);
    }
    border(ui, tile, radius, rim());
}

// A live None is authoritative when the owner switched back to a symbol.
// A stale saved photo must never cover that new choice.
fn current<'a>(
    live: Option<&'a Guild>,
    saved_symbol: u8,
    saved_photo: Option<&'a ServerImage>,
) -> (u8, Option<&'a ServerImage>) {
    match live {
        Some(guild) => (guild.icon, guild.photo.as_ref()),
        None => (saved_symbol, saved_photo),
    }
}

#[derive(Default)]
pub(super) struct Visible(HashMap<PublicKey, (bool, Thumbnail)>);

impl Visible {
    // The rail and a scrolled list can display the same icon in one frame.
    // Drop hidden, forgotten and replaced photos without scanning the vault.
    pub(super) fn begin_frame(&mut self) {
        self.0.retain(|_, (seen, _)| std::mem::take(seen));
    }

    pub(super) fn draw(
        &mut self,
        ui: &Ui,
        artwork: &TextureHandle,
        tile: Rect,
        info: &Summary,
        live: Option<&Guild>,
    ) {
        let (symbol, photo) = current(live, info.icon, info.photo.as_ref());
        let thumbnail = photo.map(|image| self.thumbnail(info.server, image));
        draw(ui, artwork, tile, symbol, thumbnail);
    }

    fn thumbnail(&mut self, server: PublicKey, image: &ServerImage) -> &mut Thumbnail {
        let (seen, old) = self
            .0
            .entry(server)
            .or_insert_with(|| (true, Thumbnail::new(image.clone())));
        *seen = true;
        if &old.image != image {
            *old = Thumbnail::new(image.clone());
        }
        old
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(channel: u8) -> ServerImage {
        ServerImage::from_rgba(&vec![channel; ServerImage::SIDE.pow(2) * 4]).unwrap()
    }

    #[test]
    fn live_changes_override_a_stale_saved_thumbnail_even_after_removal() {
        let old = image(10);
        let new = image(40);
        let mut guild = Guild {
            id: 1,
            icon: 2,
            name: "QA".into(),
            photo: Some(new.clone()),
        };
        assert_eq!(current(None, 3, Some(&old)), (3, Some(&old)));
        assert_eq!(current(Some(&guild), 3, Some(&old)), (2, Some(&new)));
        guild.photo = None;
        assert_eq!(current(Some(&guild), 3, Some(&old)), (2, None));
    }

    #[test]
    fn rail_and_picker_reuse_unchanged_textures_and_evict_hidden_ones() {
        let server = iroh::SecretKey::generate().public();
        let ctx = Context::default();
        let mut visible = Visible::default();
        let first = visible.thumbnail(server, &image(20)).texture(&ctx).id();
        visible.begin_frame();
        assert_eq!(
            first,
            visible.thumbnail(server, &image(20)).texture(&ctx).id()
        );
        assert_ne!(
            first,
            visible.thumbnail(server, &image(80)).texture(&ctx).id()
        );
        visible.begin_frame();
        assert_eq!(visible.0.len(), 1);
        visible.begin_frame();
        assert!(visible.0.is_empty());
    }
}
