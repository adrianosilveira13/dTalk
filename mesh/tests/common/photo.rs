use anyhow::Result;
use peer_rooms::Photo;

pub fn photo(tint: u8) -> Result<Photo> {
    let mut bytes = vec![];
    let mut encoder = png::Encoder::new(&mut bytes, 128, 128);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut seed = u32::from(tint);
    let pixels: Vec<_> = (0..65536)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as u8
        })
        .collect();
    encoder.write_header()?.write_image_data(&pixels)?;
    let p = Photo::from_png(bytes)?;
    assert_eq!(p.rgba(), pixels);
    Ok(p)
}
