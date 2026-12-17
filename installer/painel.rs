// Draw the app symbol and waveforms for the native installer.
// Write a 24-bit BMP without external graphics tools.
use std::{env, fs, io};
const W: usize = 328;
const H: usize = 628;

fn inside(x: f64, y: f64, polygon: &[(i32, i32)]) -> bool {
    let mut last = polygon[polygon.len() - 1];
    let mut yes = false;
    for &next in polygon {
        let (x1, y1) = (last.0 as f64, last.1 as f64);
        let (x2, y2) = (next.0 as f64, next.1 as f64);
        if (y1 > y) != (y2 > y) && x < (x2 - x1) * (y - y1) / (y2 - y1) + x1 {
            yes = !yes;
        }
        last = next;
    }
    yes
}
fn color(x: f64, y: f64) -> [f64; 3] {
    let halo = (-((x - 82.).powi(2) / 5400. + (y - 99.).powi(2) / 6800.)).exp();
    let fade = (1.0 - y / 314.).powi(2);
    let mut rgb = [
        21. + 68. * halo + 12. * fade,
        16. + 40. * halo + 4. * fade,
        46. + 121. * halo + 43. * fade,
    ];
    let (u, v) = ((x - 82.) * 2.15 + 128., (y - 117.) * 2.15 + 128.);
    if inside(
        u,
        v,
        &[
            (52, 96),
            (79, 59),
            (85, 54),
            (92, 52),
            (211, 52),
            (215, 54),
            (214, 58),
            (187, 95),
            (181, 100),
            (175, 102),
            (55, 102),
            (51, 100),
        ],
    ) || inside(
        u,
        v,
        &[
            (34, 154),
            (56, 122),
            (63, 116),
            (70, 115),
            (166, 115),
            (170, 117),
            (169, 122),
            (147, 153),
            (141, 158),
            (134, 160),
            (109, 160),
            (75, 206),
            (69, 210),
            (63, 208),
            (39, 192),
            (35, 187),
            (37, 181),
            (52, 160),
            (37, 160),
            (33, 158),
        ],
    ) {
        return [255. - v * 0.12, 255. - v * 0.14, 255.];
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
