//! Re-encode explicit imports without paths, metadata or original file names.
use super::*;
use crate::platform::peers::chat::album::Item;
use image::{
    Delay, Frame,
    codecs::gif::{GifEncoder, Repeat},
};

fn sized(image: RgbaImage, side: u32) -> RgbaImage {
    if image.width().max(image.height()) <= side {
        image
    } else {
        image::DynamicImage::ImageRgba8(image)
            .thumbnail(side, side)
            .into_rgba8()
    }
}

pub fn import(file: File) -> Result<Item> {
    let name = file
        .info()
        .name
        .rsplit_once('.')
        .map_or(file.info().name.as_str(), |(n, _)| n);
    let mut name = name.trim().chars().take(42).collect::<String>();
    if name.is_empty() {
        name = "Manga".to_owned();
    }
    let mut output = Cursor::new(Vec::new());
    if image::guess_format(file.data())? == ImageFormat::Gif {
        let mut encoder = GifEncoder::new_with_speed(&mut output, 10);
        encoder.set_repeat(Repeat::Infinite)?;
        for (pixels, delay) in gif_limited(file.data(), true)?.frames {
            encoder.encode_frame(Frame::from_parts(
                sized(pixels, 320),
                0,
                0,
                Delay::from_numer_denom_ms(delay.as_millis() as u32, 1),
            ))?;
        }
    } else {
        let pixels = super::super::photo::decode_image(file.data(), true)?.into_rgba8();
        sized(pixels, 320).write_to(&mut output, ImageFormat::Png)?;
    }
    Item::new(name, output.into_inner())
}

pub fn thumbnail(item: &Item) -> Result<Preview> {
    let mut view = preview(&item.attachment()?).context(BAD_FILE)?;
    // Keep at most twelve frames per tile. Combine frame delays rather
    // than speeding up longer animations when skipping frames.
    let mut frames = Vec::new();
    let step = view.frames.len().div_ceil(12);
    for batch in view.frames.chunks_mut(step) {
        let time = batch.iter().map(|(_, delay)| *delay).sum();
        frames.push((sized(std::mem::take(&mut batch[0].0), 88), time));
    }
    Ok(Preview { frames })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn import_strips_local_names_and_preserves_aspect_ratio_and_gif_timing() -> Result<()> {
        let file = pasted(RgbaImage::from_pixel(
            800,
            400,
            image::Rgba([11, 30, 66, 255]),
        ))?;
        let custom = import(file)?;
        assert_eq!(
            preview(&custom.attachment()?).unwrap().frames[0]
                .0
                .dimensions(),
            (320, 160)
        );
        assert_eq!(thumbnail(&custom)?.frames[0].0.dimensions(), (88, 44));
        let mut bytes = vec![];
        {
            let mut encoder = GifEncoder::new(&mut bytes);
            for n in 0..36 {
                encoder.encode_frame(Frame::from_parts(
                    RgbaImage::from_pixel(10, 10, image::Rgba([n, 1, 2, 255])),
                    0,
                    0,
                    Delay::from_numer_denom_ms(140, 1),
                ))?;
            }
        }
        let gif = import(File::new("Local label.gif".into(), bytes)?)?;
        assert!(gif.animated);
        assert_eq!(gif.name, "Local label");
        let posted = gif.attachment()?;
        assert_eq!(posted.info().name, "Manga.gif");
        assert_eq!(preview(&posted).unwrap().frames.len(), 36);
        let sample = thumbnail(&gif)?;
        assert_eq!(sample.frames.len(), 12);
        assert_eq!(sample.frames[0].1, Duration::from_millis(420));
        assert!(import(File::new("Image.png".into(), vec![255])?).is_err());
        Ok(())
    }
}
