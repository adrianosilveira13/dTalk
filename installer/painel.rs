// Draw the app symbol and waveforms for the native installer.
// Write a 24-bit BMP without external graphics tools.
use std::{env, fs, io};
const W: usize = 328;
const H: usize = 628;

// Use the same 256px BGRA icon as the desktop. See scripts/render_icon.mjs.
fn icon() -> &'static [u8] {
    let data = include_bytes!("../assets/manga.ico");
    let entries = u16::from_le_bytes([data[4], data[5]]) as usize;
    let frame = data[6..6 + 16 * entries]
        .chunks_exact(16)
        .find(|frame| frame[..2] == [0, 0] && frame[6..8] == [32, 0])
        .expect("Missing full-size Manga icon");
    let start = u32::from_le_bytes(frame[12..16].try_into().unwrap()) as usize;
    assert_eq!(&data[start..start + 4], &40u32.to_le_bytes());
    &data[start + 40..start + 40 + 256 * 256 * 4]
}
fn color(x: f64, y: f64, logo: &[u8]) -> [f64; 3] {
    let halo = (-((x - 82.).powi(2) / 5400. + (y - 99.).powi(2) / 6800.)).exp();
    let fade = (1.0 - y / 314.).powi(2);
    let mut rgb = [
        21. + 68. * halo + 12. * fade,
        16. + 40. * halo + 4. * fade,
        46. + 121. * halo + 43. * fade,
    ];
    let u = ((x - 82.) * 2.4 + 128.).floor() as i32;
    let v = ((y - 111.) * 2.4 + 128.).floor() as i32;
    if (0..256).contains(&u) && (0..256).contains(&v) {
        let index = (((255 - v) * 256 + u) * 4) as usize;
        let pixel = &logo[index..index + 4];
        let alpha = pixel[3] as f64 / 255.;
        for (i, value) in rgb.iter_mut().enumerate() {
            *value += alpha * (pixel[2 - i] as f64 - *value);
        }
    }
    if y > 163. {
        for i in 0..22 {
            let t = i as f64 / 21.;
            let curve = 232.
                + 21. * t
                + (0.041 * x + 4.5 * t).sin() * (17. + 11. * t)
                + (0.015 * x + 3.0 * t).sin() * 16.;
            let a = (1. - (y - curve).abs() * 1.6).max(0.);
            let line = [144. + 66. * t, 95. + 69. * t, 255.];
            for k in 0..3 {
                rgb[k] += a * (0.22 + 0.63 * t) * (line[k] - rgb[k]);
            }
        }
    }
    rgb
}
fn main() -> io::Result<()> {
    let logo = icon();
    let size = (54 + W * H * 3) as u32;
    let mut data = Vec::with_capacity(size as usize);
    data.extend(b"BM");
    for v in [
        size,
        0,
        54,
        40,
        W as u32,
        H as u32,
        0x00180001,
        0,
        size - 54,
        3780,
        3780,
        0,
        0,
    ] {
        data.extend(v.to_le_bytes());
    }
    for row in (0..H).rev() {
        for col in 0..W {
            let mut pixel = [0.; 3];
            for i in 0..4 {
                let c = color(
                    (col as f64 + 0.25 + 0.5 * (i % 2) as f64) * 0.5,
                    (row as f64 + 0.25 + 0.5 * (i / 2) as f64) * 0.5,
                    logo,
                );
                for k in 0..3 {
                    pixel[k] += c[k] * 0.25;
                }
            }
            data.extend(pixel.into_iter().rev().map(|v| v.round() as u8));
        }
    }
    fs::write(env::args_os().nth(1).unwrap(), data)
}
