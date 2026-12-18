//! Crop in the oriented source's pixel space. Preview and export share
//! the same integer crop bounds and rotation, regardless of DPI.
use super::*;
use image::imageops::{self, FilterType};

pub(super) struct Source {
    pub title: String,
    pub raw: RgbaImage,
    pub preview: RgbaImage,
}

impl Source {
    pub fn new(title: String, raw: RgbaImage) -> Self {
        let (w, h) = raw.dimensions();
        let preview = if w.max(h) > 1400 {
            let factor = 1400. / w.max(h) as f32;
            imageops::resize(
                &raw,
                (factor * w as f32).round().max(1.) as u32,
                (factor * h as f32).round().max(1.) as u32,
                FilterType::Triangle,
            )
        } else {
            raw.clone()
        };
        Self {
            title,
            raw,
            preview,
        }
    }
    pub fn size(&self) -> Vec2 {
        vec2(self.raw.width() as f32, self.raw.height() as f32)
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Tone {
    pub brightness: i32,
    pub contrast: i32,
}
impl Tone {
    fn map(self) -> [u8; 256] {
        let scale = (100. + self.contrast as f32) / (100. - self.contrast as f32);
        std::array::from_fn(|x| {
            ((x as f32 - 127.5) * scale + 127.5 + self.brightness as f32 * 2.55).round() as u8
        })
    }
    fn apply(self, data: &mut RgbaImage) {
        if self != Self::default() {
            let table = self.map();
            for p in data.pixels_mut() {
                for c in &mut p.0[..3] {
                    *c = table[*c as usize];
                }
            }
        }
    }
    pub fn preview(self, image: &RgbaImage) -> ColorImage {
        let mut data = image.clone();
        self.apply(&mut data);
        ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], &data)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Transform {
    pub zoom: i32,
    pub tone: Tone,
    pub turns: u8,
    pub flip: bool,
    pub center: Vec2,
}
impl Default for Transform {
    fn default() -> Self {
        Self {
            zoom: 100,
            tone: Tone::default(),
            turns: 0,
            flip: false,
            center: Vec2::splat(0.5),
        }
    }
}
impl Transform {
    pub fn rotate(&mut self, clockwise: bool) {
        self.turns = (self.turns + if clockwise != self.flip { 1 } else { 3 }) % 4;
    }
    fn orient(self, v: Vec2) -> Vec2 {
        let mut out = match self.turns {
            1 => vec2(-v.y, v.x),
            2 => -v,
            3 => vec2(v.y, -v.x),
            _ => v,
        };
        if self.flip {
            out.x = -out.x;
        }
        out
    }
    fn inverse(self, v: Vec2) -> Vec2 {
        let (x, y) = (if self.flip { -v.x } else { v.x }, v.y);
        match self.turns {
            1 => vec2(y, -x),
            2 => vec2(-x, -y),
            3 => vec2(-y, x),
            _ => vec2(x, y),
        }
    }
    fn side(self, size: Vec2) -> f32 {
        (size.x.min(size.y) * 100. / self.zoom as f32)
            .round()
            .max(1.)
    }
    pub fn bound(&mut self, size: Vec2) {
        self.zoom = self.zoom.clamp(100, 400);
        let margin = Vec2::splat(self.side(size) * 0.5) / size;
        self.center = self.center.clamp(margin, Vec2::splat(1.) - margin);
    }
    pub fn pan(&mut self, size: Vec2, delta: Vec2) {
        self.center -= self.inverse(delta) * self.side(size) / size;
        self.bound(size);
    }
    pub fn scale(&mut self, size: Vec2, at: Vec2, step: i32) {
        let old = self.side(size);
        self.zoom = (self.zoom + step).clamp(100, 400);
        self.center += self.inverse(at) * (old - self.side(size)) / size;
        self.bound(size);
    }
    // Avoid fractional edge pixels outside a very small source.
    fn bounds(self, size: Vec2) -> (Vec2, f32) {
        let side = self.side(size);
        let top = (self.center * size - Vec2::splat(side / 2.))
            .round()
            .clamp(Vec2::ZERO, size - Vec2::splat(side));
        (top, side)
    }
    pub fn project(self, size: Vec2, uv: Vec2) -> Vec2 {
        let (top, side) = self.bounds(size);
        self.orient((uv * size - top) / side - Vec2::splat(0.5))
    }
    pub fn uv(self, size: Vec2, local: Vec2) -> Pos2 {
        let (top, side) = self.bounds(size);
        ((top + (self.inverse(local) + Vec2::splat(0.5)) * side) / size).to_pos2()
    }
    pub fn export(self, source: &Source, edge: u32) -> RgbaImage {
        let (top, side) = self.bounds(source.size());
        let input = imageops::crop_imm(
            &source.raw,
            top.x as u32,
            top.y as u32,
            side as u32,
            side as u32,
        );
        let mut out = imageops::resize(&*input, edge, edge, FilterType::Lanczos3);
        out = match self.turns {
            1 => imageops::rotate90(&out),
            2 => imageops::rotate180(&out),
            3 => imageops::rotate270(&out),
            _ => out,
        };
        if self.flip {
            imageops::flip_horizontal_in_place(&mut out);
        }
        self.tone.apply(&mut out);
        // A transparent pixel must never carry hidden source color.
        for p in out.pixels_mut() {
            if p[3] == 0 {
                p.0 = [0; 4];
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotated_and_mirrored_crop_matches_preview_after_pan_and_zoom() {
        let source = Source::new(
            "Árvore".into(),
            RgbaImage::from_fn(12, 8, |x, y| image::Rgba([x as u8, y as u8, 99, 255])),
        );
        let size = source.size();
        for flip in [false, true] {
            let mut t = Transform {
                flip,
                ..Default::default()
            };
            for _ in 0..4 {
                t.rotate(true);
                t.scale(size, vec2(0.3, 0.4), 100);
                t.zoom = 200;
                t.pan(size, vec2(-1., 1.));
                let pixels = t.export(&source, 4);
                for (x, y, p) in pixels.enumerate_pixels() {
                    let local = vec2((x as f32 + 0.5) / 4. - 0.5, (y as f32 + 0.5) / 4. - 0.5);
                    let uv = t.uv(size, local).to_vec2();
                    let original = uv * size;
                    assert_eq!(
                        p,
                        source.raw.get_pixel(original.x as u32, original.y as u32)
                    );
                    assert!((t.project(size, uv) - local).length() < 0.0001);
                }
            }
            assert_eq!(t.turns, 0);
        }
    }
    #[test]
    fn shareable_pixels_preserve_alpha_and_cannot_recover_hidden_rgb() {
        let s = Source::new(
            "".into(),
            RgbaImage::from_fn(2, 2, |x, _| image::Rgba([100, 50, 90, (255 * x) as u8])),
        );
        let mut t = Transform::default();
        t.tone.brightness = 25;
        let result = t.export(&s, 2);
        assert_eq!(result.get_pixel(0, 0).0, [0; 4]);
        assert_eq!(result.get_pixel(1, 0).0, [164, 114, 154, 255]);
        assert_eq!(s.raw.get_pixel(1, 0).0, [100, 50, 90, 255]);
    }
}
