//! DWM draws above the egui surface. Its rectangles must follow the same
//! crop, corner radius and scroll clip as a texture painted by egui.
use super::*;
use eframe::egui::{Pos2, pos2, vec2};

pub const RADIUS: u8 = 8;

/// A centered crop for the local thumbnail only. Capture keeps the whole source.
pub fn cover(tile: Rect, source: Vec2) -> Rect {
    let relative = tile.aspect_ratio() * source.y / source.x;
    let extent = vec2(relative.min(1.), relative.recip().min(1.));
    Rect::from_center_size(pos2(0.5, 0.5), extent)
}

#[derive(Clone, Copy, PartialEq)]
struct Frame {
    tile: Rect,
    clip: Rect,
    source: Vec2,
    radius: i32,
    opacity: u8,
}

impl Frame {
    fn sections(self) -> Vec<(RECT, RECT)> {
        let Self {
            tile,
            clip,
            source,
            radius,
            ..
        } = self;
        let mut sections = Vec::new();
        if !tile.intersect(clip).is_positive() || source.min_elem() <= 0. {
            return sections;
        }
        let crop = cover(tile, source);
        let sample = |p: Pos2| {
            let uv = crop.lerp_inside((p - tile.min) / tile.size());
            (uv.to_vec2() * source).round().clamp(Vec2::ZERO, source)
        };
        let mut add = |top: f32, bottom: f32, inset: f32| {
            let part = Rect::from_min_max(
                pos2(tile.left() + inset, top),
                pos2(tile.right() - inset, bottom),
            )
            .intersect(clip);
            if !part.is_positive() {
                return;
            }
            let from = sample(part.min).min(source - Vec2::splat(1.));
            let to = sample(part.max).max(from + Vec2::splat(1.));
            let bounds = |min: Vec2, max: Vec2| RECT {
                left: min.x as i32,
                top: min.y as i32,
                right: max.x as i32,
                bottom: max.y as i32,
            };
            sections.push((
                bounds(part.min.to_vec2(), part.max.to_vec2()),
                bounds(from, to),
            ));
        };
        // DWM only accepts rectangular clips. Group adjacent pixel rows with
        // equal corner insets, leaving the entire middle as one live surface.
        let r = (radius as f32).min((tile.size().min_elem() * 0.5).floor());
        let mut edge = 0.;
        let mut inset = r;
        for y in 0..=r as i32 {
            let y = y as f32;
            let dy = (r - y - 0.5).max(0.);
            let next = (r - (r * r - dy * dy).sqrt()).round();
            if next == inset {
                continue;
            }
            if y > edge {
                add(tile.top() + edge, tile.top() + y, inset);
                add(tile.bottom() - y, tile.bottom() - edge, inset);
            }
            edge = y;
            inset = next;
            if next == 0. {
                break;
            }
        }
        add(tile.top() + edge, tile.bottom() - edge, 0.);
        sections
    }
}

struct Surface(isize);

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: every registered thumbnail has exactly one owner.
        unsafe { DwmUnregisterThumbnail(self.0) };
    }
}

// DWM reports the visible frame size, but rcSource starts at the outer
// window origin. On a resizable window the invisible resize border is
// typically several physical pixels wide, even at 100% scaling.
fn source_origin(window: HWND, size: SIZE) -> (i32, i32) {
    let mut outer = RECT::default();
    let mut visible = RECT::default();
    // SAFETY: the output buffers are full RECTs and neither API retains them.
    unsafe {
        if GetWindowRect(window, &mut outer) == 0
            || DwmGetWindowAttribute(
                window,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&mut visible as *mut RECT).cast(),
                size_of::<RECT>() as u32,
            ) != 0
        {
            return (0, 0);
        }
    }
    if visible.left >= outer.left
        && visible.top >= outer.top
        && visible.right <= outer.right
        && visible.bottom <= outer.bottom
        && visible.right - visible.left == size.cx
        && visible.bottom - visible.top == size.cy
    {
        (visible.left - outer.left, visible.top - outer.top)
    } else {
        (0, 0)
    }
}

pub struct Thumbnail {
    host: Host,
    source: u64,
    surfaces: Vec<Surface>,
    last: Option<Frame>,
}

impl Thumbnail {
    pub fn new(host: Host, target: Target) -> Option<Self> {
        let Target::Window { handle, .. } = target else {
            return None;
        };
        if !target.selectable() {
            return None;
        }
        let mut thumbnail = Self {
            host,
            source: handle,
            surfaces: vec![],
            last: None,
        };
        thumbnail.register()?;
        Some(thumbnail)
    }

    fn register(&mut self) -> Option<()> {
        let mut id = 0;
        // SAFETY: the destination belongs to this process. DWM checks both HWNDs.
        if unsafe { DwmRegisterThumbnail(self.host.0 as HWND, self.source as HWND, &mut id) } != 0 {
            return None;
        }
        self.surfaces.push(Surface(id));
        Some(())
    }

    pub fn show(&mut self, tile: Rect, clip: Rect, scale: f32, opacity: f32) -> bool {
        let mut size = SIZE::default();
        // SAFETY: the initial surface stays registered while the tile is visible.
        if unsafe { DwmQueryThumbnailSourceSize(self.surfaces[0].0, &mut size) } != 0 {
            return false;
        }
        let frame = Frame {
            tile: (tile * scale).round(),
            clip: (clip * scale).round(),
            source: vec2(size.cx as f32, size.cy as f32),
            radius: (f32::from(RADIUS) * scale).round() as i32,
            opacity: (opacity.clamp(0., 1.) * 255.).round() as u8,
        };
        // The compositor keeps frames live on its own, even if egui is idle.
        if self.last == Some(frame) {
            return true;
        }
        let sections = frame.sections();
        if sections.is_empty() {
            return false;
        }
        self.surfaces.truncate(sections.len());
        while self.surfaces.len() < sections.len() {
            if self.register().is_none() {
                return false;
            }
        }
        let (x, y) = source_origin(self.source as HWND, size);
        for (id, (dest, mut src)) in self.surfaces.iter().zip(sections) {
            src.left += x;
            src.right += x;
            src.top += y;
            src.bottom += y;
            let props = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION
                    | DWM_TNP_RECTSOURCE
                    | DWM_TNP_VISIBLE
                    | DWM_TNP_OPACITY,
                rcDestination: dest,
                rcSource: src,
                fVisible: 1,
                opacity: frame.opacity,
                ..Default::default()
            };
            // SAFETY: DWM copies the properties synchronously.
            if unsafe { DwmUpdateThumbnailProperties(id.0, &props) } != 0 {
                return false;
            }
        }
        self.last = Some(frame);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portrait_square_wide_and_small_images_cover_without_stretching() {
        let tile = Rect::from_min_size(pos2(13., 10.), vec2(315., 169.));
        for source in [
            vec2(440., 820.),
            vec2(720., 720.),
            vec2(1512., 400.),
            vec2(240., 128.),
            vec2(2560., 1440.),
            tile.size(),
        ] {
            let uv = cover(tile, source);
            assert!(uv.min.x >= 0. && uv.min.y >= 0. && uv.max.x <= 1. && uv.max.y <= 1.);
            assert_eq!(uv.center(), pos2(0.5, 0.5));
            assert!(uv.width() == 1. || uv.height() == 1.);
            let pixels = source * uv.size();
            assert!((pixels.x / pixels.y - tile.aspect_ratio()).abs() < 0.0001);
        }
    }

    #[test]
    fn no_gaps_or_overflow_in_rounded_cards_at_any_scroll_position() {
        for scale in [1., 1.25, 1.5, 2.] {
            let tile = (Rect::from_min_size(pos2(20., 10.), vec2(315., 169.)) * scale).round();
            let radius = (f32::from(RADIUS) * scale).round();
            let source = vec2(1920., 1080.);
            for offset in [-171., -77., -3., 0., 5., 95., 168., 171.] {
                let clip = tile.translate(vec2(0., (offset * scale).round()));
                let frame = Frame {
                    tile,
                    clip,
                    source,
                    radius: radius as i32,
                    opacity: 255,
                };
                let sections = frame.sections();
                let mut lines = vec![None; tile.height() as usize];
                for (dest, src) in sections {
                    assert!(
                        src.left >= 0 && src.top >= 0 && src.right <= 1920 && src.bottom <= 1080
                    );
                    assert!(src.right > src.left && src.bottom > src.top);
                    assert!(dest.top >= tile.top() as i32 && dest.bottom <= tile.bottom() as i32);
                    for y in dest.top..dest.bottom {
                        let line = &mut lines[(y - tile.top() as i32) as usize];
                        assert!(line.replace((dest.left, dest.right)).is_none());
                    }
                }
                for (i, actual) in lines.into_iter().enumerate() {
                    let y = tile.top() + i as f32 + 0.5;
                    let dy = (radius - (y - tile.top()).min(tile.bottom() - y)).max(0.);
                    let inset = (radius - (radius * radius - dy * dy).sqrt()).round();
                    let expected = (y >= clip.top() && y < clip.bottom())
                        .then_some(((tile.left() + inset) as i32, (tile.right() - inset) as i32));
                    assert_eq!(actual, expected);
                }
            }
        }
    }

    #[test]
    fn clipping_the_viewport_preserves_the_source_crop() {
        let tile = Rect::from_min_size(pos2(15., 15.), vec2(360., 225.));
        let frame = Frame {
            tile,
            clip: Rect::from_min_max(pos2(30., 90.), pos2(345., 210.)),
            source: vec2(800., 600.),
            radius: 12,
            opacity: 255,
        };
        let parts = frame.sections();
        assert_eq!(parts.len(), 1);
        let (dest, src) = parts[0];
        assert_eq!(
            (dest.left, dest.top, dest.right, dest.bottom),
            (30, 90, 345, 210)
        );
        assert_eq!(
            (src.left, src.top, src.right, src.bottom),
            (33, 217, 733, 483)
        );
        assert!(
            Frame {
                source: Vec2::ZERO,
                ..frame
            }
            .sections()
            .is_empty()
        );
    }
}
