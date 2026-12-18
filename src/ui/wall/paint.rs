//! The room and the frosted card sample exactly the same crop. Build the
//! softened copy once per image, never from a frame containing a live screen.
use super::*;
use ::image::{RgbaImage, imageops};

#[derive(Clone)]
pub(in crate::ui) struct Picture {
    pub(super) full: TextureHandle,
    soft: TextureHandle,
    focus: Pos2,
}
impl std::ops::Deref for Picture {
    type Target = TextureHandle;
    fn deref(&self) -> &Self::Target {
        &self.full
    }
}

pub(super) fn upload(ctx: &Context, pixels: &RgbaImage) -> TextureHandle {
    ctx.load_texture(
        "Fundo do canal",
        ColorImage::from_rgba_unmultiplied(
            [pixels.width() as usize, pixels.height() as usize],
            pixels.as_raw(),
        ),
        TextureOptions::LINEAR,
    )
}
fn focus(scene: &Scene) -> Pos2 {
    match scene {
        Scene::Manga => pos2(0.66, 0.42),
        Scene::Aurora => pos2(0.70, 0.40),
        Scene::Farol => pos2(0.59, 0.40),
        Scene::Image(_) => pos2(0.5, 0.5),
    }
}

fn crop(aspect: f32, target: Rect, point: Pos2) -> Rect {
    let scale = target.aspect_ratio() / aspect;
    let shown = vec2(scale.min(1.), scale.recip().min(1.));
    Rect::from_min_size(
        pos2((1. - shown.x) * point.x, (1. - shown.y) * point.y),
        shown,
    )
}
fn portion(crop: Rect, target: Rect, card: Rect) -> Rect {
    let sample = |p: Pos2| crop.min + (p - target.min) / target.size() * crop.size();
    Rect::from_min_max(sample(card.min), sample(card.max))
}
impl Picture {
    pub(in crate::ui) fn manga(ctx: &Context) -> Self {
        let image = ::image::load_from_memory(Scene::Manga.built_in().unwrap())
            .expect("Manga")
            .into_rgba8();
        Self::new(ctx, &Scene::Manga, &image)
    }
    pub(super) fn new(ctx: &Context, scene: &Scene, image: &RgbaImage) -> Self {
        let zoom = (220. / image.width().max(image.height()) as f32).min(1.);
        let target = |d: u32| (d as f32 * zoom).round().max(1.) as u32;
        let small = imageops::thumbnail(image, target(image.width()), target(image.height()));
        let soft = imageops::blur(&small, 3.6);
        Self {
            full: upload(ctx, image),
            soft: upload(ctx, &soft),
            focus: focus(scene),
        }
    }
    fn paint(&self, ui: &Ui, stage: Rect, card: Option<Rect>, opacity: f32) {
        let uv = crop(self.full.aspect_ratio(), stage, self.focus);
        let (image, target, uv, round) = if let Some(r) = card {
            (&self.soft, r, portion(uv, stage, r), 20)
        } else {
            (&self.full, stage, uv, 0)
        };
        egui::Image::new((image.id(), image.resolution_vec2()))
            .uv(uv)
            .tint(Color32::from_white_alpha((opacity * 255.).round() as u8))
            .corner_radius(round)
            .paint_at(ui, target);
    }
}

pub(super) fn preview(ui: &Ui, r: Rect, scene: &Scene, image: &TextureHandle, shade: u8) {
    art(
        ui,
        image,
        r,
        11,
        crop(image.aspect_ratio(), r, focus(scene)),
    );
    bg(ui, r, 11, dim(shade));
    border(ui, r, 11, Color32::from_white_alpha(36));
}
fn dim(shade: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(4, 4, 14, (shade as f32 * 2.55).round() as u8)
}

impl Deck {
    pub(super) fn draw(&mut self, ui: &Ui, stage: Rect, card: Rect, fallback: &Picture) {
        let ctx = ui.ctx();
        let shown = self.displayed.as_ref().unwrap_or(fallback);
        let elapsed = self.started.elapsed().as_secs_f32();
        let progress = if ctx.global_style().animation_time > 0. {
            (elapsed / 0.7).min(1.)
        } else {
            1.
        };
        let blend = progress * progress * (3. - 2. * progress);
        if progress >= 1. && self.previous.take().is_some() {
            ctx.request_repaint();
        }
        let draw = |part| {
            if let Some(last) = &self.previous {
                last.paint(ui, stage, part, 1.);
                shown.paint(ui, stage, part, blend);
                ctx.request_repaint_after(Duration::from_millis(16));
            } else {
                shown.paint(ui, stage, part, 1.);
            }
        };
        draw(None);
        bg(ui, stage, 0, dim(self.wall.shade));
        let bottom = Rect::from_min_max(
            pos2(stage.left(), stage.top() + stage.height() * 0.42),
            stage.max,
        );
        gradient(
            ui,
            bottom,
            CLEAR,
            Color32::from_rgba_unmultiplied(4, 4, 22, 86),
            true,
        );
        let shadow = epaint::Shadow {
            offset: [0, 10],
            blur: 36,
            spread: 0,
            color: Color32::from_black_alpha(115),
        };
        ui.painter().add(shadow.as_shape(card, 20));
        draw(Some(card));
        bg(ui, card, 20, dim(self.wall.shade));
        bg(
            ui,
            card,
            20,
            Color32::from_rgba_unmultiplied(21, 20, 37, 185),
        );
        border(ui, card, 20, Color32::from_white_alpha(44));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backdrop_fills_without_stretching_and_card_uses_the_same_coordinates() {
        for ratio in [0.25, 0.7, 1., 1.78, 4.] {
            for scene in &Scene::PRESETS {
                for width in [380., 760., 1900.] {
                    let stage = rect(310., 92., width, 720.);
                    let uv = crop(ratio, stage, focus(scene));
                    assert!(full_uv().contains_rect(uv));
                    assert!((uv.aspect_ratio() * ratio - stage.aspect_ratio()).abs() < 0.0001);
                    let card = Rect::from_center_size(
                        stage.center_bottom() - vec2(0., 144.),
                        vec2(width.min(462.) - 24., 246.),
                    );
                    let sample = portion(uv, stage, card);
                    assert!(uv.contains_rect(sample));
                    assert!((sample.center().x - uv.center().x).abs() < 0.0001);
                    assert!((sample.aspect_ratio() * ratio - card.aspect_ratio()).abs() < 0.001);
                    assert!(
                        (sample.bottom()
                            - uv.top()
                            - uv.height() * (card.bottom() - stage.top()) / stage.height())
                        .abs()
                            < 0.0001
                    );
                }
            }
        }
    }
}
