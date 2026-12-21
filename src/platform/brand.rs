//! One coverage mask for the UI, window, desktop launcher and tray.
use eframe::egui::IconData;
use image::{GrayAlphaImage, LumaA, imageops};
use std::sync::LazyLock;

pub const DEFAULT: [u8; 3] = [0x92, 0x66, 0xff];

// Luma is the white mark's coverage, alpha is the whole rounded silhouette.
// Resize those two coverages before applying a theme to avoid dark fringes.
static COVERAGE: LazyLock<GrayAlphaImage> = LazyLock::new(|| {
    let source = image::load_from_memory(include_bytes!("../../assets/manga.png"))
        .expect("embedded Manga logo")
        .into_rgba8();
    let green = u16::from(source.get_pixel(source.width() / 2, source.height() / 2)[1]);
    let range = (255 - green).max(1);
    GrayAlphaImage::from_fn(source.width(), source.height(), |x, y| {
        let [_, g, _, alpha] = source.get_pixel(x, y).0;
        let mark = u16::from(g).saturating_sub(green);
        LumaA([((mark * u16::from(alpha) + range / 2) / range) as u8, alpha])
    })
});

/// White linework on transparency, for painting over the UI's own background.
pub fn mark() -> IconData {
    render(&COVERAGE, None)
}

/// Straight-alpha RGBA, suitable both for a native window and a PNG.
pub fn icon(color: [u8; 3]) -> IconData {
    render(&COVERAGE, Some(color))
}

pub(super) fn small(color: [u8; 3], width: u32, height: u32) -> IconData {
    let mask = imageops::thumbnail(&*COVERAGE, width, height);
    render(&mask, Some(color))
}

/// Paint a single activity marker only on transient window and tray icons.
/// Blend coverage in straight alpha so small icons keep a smooth dark rim.
pub fn unread(mut icon: IconData, on: bool) -> IconData {
    if !on {
        return icon;
    }
    let w = icon.width as usize;
    let d = icon.width.min(icon.height) as f32;
    for (i, pixel) in icon.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i % w) as f32 + 0.5 - icon.width as f32 + 0.22 * d;
        let y = (i / w) as f32 + 0.5 - icon.height as f32 + 0.22 * d;
        let radius = x.hypot(y);
        for (limit, rgb) in [(0.222, [0x19, 0x18, 0x35]), (0.169, [0xff, 0x5f, 0x70])] {
            let cover = (d * limit + 0.5 - radius).clamp(0., 1.);
            if cover == 0. {
                continue;
            }
            let rest = f32::from(pixel[3]) / 255. * (1. - cover);
            let a = cover + rest;
            for (p, c) in pixel.iter_mut().zip(rgb) {
                *p = ((f32::from(*p) * rest + c as f32 * cover) / a).round() as u8;
            }
            pixel[3] = (a * 255.).round() as u8;
        }
    }
    icon
}

#[test]
fn unread_dot_does_not_become_part_of_the_launcher_or_saved_theme() {
    for size in [16, 22, 32, 48, 64, 256] {
        let clean = small(DEFAULT, size, size);
        let marked = unread(clean.clone(), true);
        assert_eq!(unread(clean.clone(), false).rgba, clean.rgba);
        assert_eq!(small(DEFAULT, size, size).rgba, clean.rgba);
        let corner = (size as f32 * 0.78) as usize;
        let pixel = 4 * (corner * marked.width as usize + corner);
        assert_eq!(&marked.rgba[pixel..pixel + 4], &[255, 95, 112, 255]);
        let n = (size * size * 2) as usize;
        assert_eq!(&marked.rgba[..n], &clean.rgba[..n]);
    }
}

fn render(mask: &GrayAlphaImage, color: Option<[u8; 3]>) -> IconData {
    let (width, height) = mask.dimensions();
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for &LumaA([white, alpha]) in mask.pixels() {
        if let Some(color) = color {
            if alpha == 0 {
                rgba.extend([0; 4]);
                continue;
            }
            let a = u16::from(alpha);
            let w = u16::from(white.min(alpha));
            let [r, g, b] = color.map(|c| ((u16::from(c) * (a - w) + 255 * w + a / 2) / a) as u8);
            rgba.extend([r, g, b, alpha]);
        } else {
            rgba.extend([255, 255, 255, white]);
        }
    }
    IconData {
        width,
        height,
        rgba,
    }
}

#[test]
fn theme_changes_only_the_fill_and_preserves_antialiasing() {
    let original = image::load_from_memory(include_bytes!("../../assets/manga.png"))
        .unwrap()
        .into_rgba8();
    let mask = mark();
    assert_eq!((mask.width, mask.height), (256, 256));
    assert_eq!(&original.get_pixel(128, 128).0[..3], DEFAULT);
    for color in crate::ui::test_logo_colors() {
        let full = icon(color);
        let mut white = 0;
        let mut smooth = 0;
        assert_eq!(full.rgba.len(), mask.rgba.len());
        for ((source, line), pixel) in original
            .pixels()
            .zip(mask.rgba.as_chunks::<4>().0.iter())
            .zip(full.rgba.as_chunks::<4>().0.iter())
        {
            assert_eq!(pixel[3], source[3]);
            if pixel[3] != 255 {
                continue;
            }
            match line[3] {
                0 => assert_eq!(pixel[..3], color),
                255 => {
                    assert_eq!(*pixel, [255; 4]);
                    white += 1;
                }
                4..=251 => {
                    assert!(pixel[1] > color[1] && pixel[1] < 255);
                    smooth += 1;
                }
                _ => {}
            }
        }
        assert!(white > 1000 && smooth > 100);
        for size in [16, 22, 24, 32, 48, 64] {
            let small = small(color, size, size);
            let center = (size * (size / 2) + size / 2) as usize * 4;
            assert_eq!(small.rgba[center..center + 3], color);
            assert_eq!(&small.rgba[..4], [0; 4]);
            assert!(
                small
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[3] > 0 && p[3] < 255)
            );
            assert!(
                small
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[1] > color[1] && p[3] == 255)
            );
        }
    }
}
