//! Normalize untrusted images before storage, with bounded decoder memory,
//! baked-in EXIF orientation and no paths or metadata in the output.
use super::*;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, imageops::FilterType};
use std::io::Cursor;

const MAX_INPUT: u64 = 16 * 1024 * 1024;
pub const SIDE: u32 = 384;
const PREVIEW: u32 = 128;

fn decode(input: &[u8]) -> Result<DynamicImage> {
    decode_image(input, false)
}

pub(super) fn decode_image(input: &[u8], wallpaper: bool) -> Result<DynamicImage> {
    ensure!(
        input.len() as u64 <= MAX_INPUT,
        "Escolha uma foto de até 16 MiB."
    );
    let mut reader = ImageReader::new(Cursor::new(input)).with_guessed_format()?;
    ensure!(
        matches!(reader.format(), Some(ImageFormat::Jpeg | ImageFormat::Png))
            || (wallpaper && reader.format() == Some(ImageFormat::WebP)),
        if wallpaper {
            "Escolha uma imagem PNG, JPEG ou WebP."
        } else {
            "Escolha uma imagem PNG ou JPEG."
        }
    );
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(160 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader
        .into_decoder()
        .context("Não foi possível abrir esta imagem.")?;
    let (w, h) = decoder.dimensions();
    ensure!(
        w != 0 && h != 0 && u64::from(w) * u64::from(h) <= 25_000_000,
        "Escolha uma foto de até 25 megapixels."
    );
    let orientation = decoder.orientation()?;
    let mut photo = DynamicImage::from_decoder(decoder)
        .context("Esta imagem está incompleta ou danificada.")?;
    photo.apply_orientation(orientation);
    Ok(photo)
}

fn encode(image: &DynamicImage, edge: u32) -> Result<Vec<u8>> {
    let size = image.width().min(image.height());
    let crop = image.crop_imm(
        (image.width() - size) / 2,
        (image.height() - size) / 2,
        size,
        size,
    );
    let scaled = crop.resize_exact(edge, edge, FilterType::Triangle);
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(scaled.into_rgba8()).write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

pub fn load_photo(path: &Path) -> Result<image::RgbaImage> {
    folder::ordinary(path, false)?;
    let mut raw = Vec::new();
    fs::File::open(path)?
        .take(MAX_INPUT + 1)
        .read_to_end(&mut raw)?;
    Ok(decode(&raw)?.into_rgba8())
}

#[cfg(test)]
pub(super) fn import(path: &Path) -> Result<Vec<u8>> {
    encode(&DynamicImage::ImageRgba8(load_photo(path)?), SIDE)
}

pub(super) fn cropped(pixels: &image::RgbaImage) -> Result<Vec<u8>> {
    ensure!(pixels.dimensions() == (SIDE, SIDE), "Recorte inválido.");
    let mut out = Cursor::new(Vec::new());
    pixels.write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

impl LocalVault {
    pub fn current_photo(&self, server: Option<PublicKey>) -> Result<image::RgbaImage> {
        let data = {
            let _dir = folder::DIRECTORY.read_recursive();
            let _cache = CACHE.lock();
            let store = Store::load(self)?;
            let key = store
                .selected(&scope(server))
                .context("Escolha uma foto primeiro.")?;
            store.read_object(&key)?
        };
        let photo = decode(&data)?;
        ensure!(
            photo.width() == SIDE && photo.height() == SIDE,
            "Foto local inválida."
        );
        Ok(photo.into_rgba8())
    }
}

pub(super) fn preview(input: &[u8]) -> Result<Vec<u8>> {
    let source = decode(input)?;
    ensure!(
        source.width() == SIDE && source.height() == SIDE,
        "Foto local inválida."
    );
    encode(&source, PREVIEW)
}

pub fn pixels(photo: &peer_rooms::Photo) -> eframe::egui::ColorImage {
    let mut rgba = photo.rgba().to_vec();
    let r = PREVIEW as f32 / 2.;
    for (i, p) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = i % PREVIEW as usize;
        let y = i / PREVIEW as usize;
        let dist = (x as f32 + 0.5 - r).hypot(y as f32 + 0.5 - r);
        p[3] = (p[3] as f32 * (r + 0.5 - dist).clamp(0., 1.)) as u8;
    }
    eframe::egui::ColorImage::from_rgba_unmultiplied([PREVIEW as usize; 2], &rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn center_crop_circular_preview_jpeg_and_invalid_input() -> Result<()> {
        let photo = DynamicImage::ImageRgb8(image::RgbImage::from_fn(66, 22, |x, _| {
            if (22..44).contains(&x) {
                image::Rgb([20, 80, 220])
            } else {
                image::Rgb([180, 0, 0])
            }
        }));
        for format in [ImageFormat::Png, ImageFormat::Jpeg] {
            let mut bytes = Cursor::new(Vec::new());
            photo.write_to(&mut bytes, format)?;
            let normalized = encode(&decode(&bytes.into_inner())?, SIDE)?;
            let thumbnail = pixels(&peer_rooms::Photo::from_png(preview(&normalized)?)?);
            assert_eq!(thumbnail.resolution(), [128; 2]);
            assert_eq!(thumbnail.pixels()[0].a(), 0);
            assert!(thumbnail.pixels()[64 * 128 + 64].b() > 200);
        }
        assert!(decode(b"not an image").is_err());
        assert!(decode(b"\x89PNG\r\n\x1a\nincomplete").is_err());
        assert!(decode(&vec![0; MAX_INPUT as usize + 1]).is_err());
        Ok(())
    }
}
