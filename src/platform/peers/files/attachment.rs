//! Chat imports and explicit downloads. An attachment is never opened by
//! the OS, added to recovery exports, or sent to a thumbnail service.
pub mod stickers;
use super::super::super::protection::{bounded, create_new, directory};
use anyhow::{Context, Result, ensure};
use image::{AnimationDecoder, ImageDecoder, ImageFormat, Limits, RgbaImage};
use peer_rooms::attachment::{File, MAX_NAME, MAX_SIZE, valid_name};
use std::{
    io::{Cursor, Write},
    path::{Path, PathBuf},
    time::Duration,
};

const BAD_FILE: &str = "Escolha um arquivo local de 1 byte a 10 MiB.";
const MAX_FRAMES: usize = 96;
const MAX_AREA: u64 = 12_000_000;

pub fn input(path: &Path) -> Result<File> {
    let raw = bounded(path, MAX_SIZE as u64).ok().context(BAD_FILE)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .context(BAD_FILE)?;
    from_bytes(name, raw)
}
pub fn from_bytes(name: &str, raw: Vec<u8>) -> Result<File> {
    // Only the visible basename is transmitted. Never derive a path by
    // replacing separators in untrusted input that might be an absolute path.
    ensure!(!name.contains(['/', '\\']), BAD_FILE);
    let candidate = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_().,+@[]".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect::<String>();
    let mut name = candidate.trim_matches(['.', ' ']).to_string();
    if !valid_name(&name) {
        let suffix = name.rsplit_once('.').map_or("", |(_, e)| e);
        name = if suffix.len() <= 10
            && !suffix.is_empty()
            && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            format!("Manga-{:08x}.{suffix}", moxim::core::random_id() as u32)
        } else {
            "Manga.bin".into()
        };
    }
    File::new(name, raw).ok().context(BAD_FILE)
}

pub fn pasted(pixels: RgbaImage) -> Result<File> {
    let mut data = Cursor::new(Vec::new());
    ensure!(
        (1..=25_000_000).contains(&(u64::from(pixels.width()) * u64::from(pixels.height()))),
        BAD_FILE
    );
    pixels.write_to(&mut data, ImageFormat::Png)?;
    from_bytes("Manga.png", data.into_inner())
}

pub struct Preview {
    pub frames: Vec<(RgbaImage, Duration)>,
}

pub fn preview(file: &File) -> Option<Preview> {
    // A misleading extension must never activate two different previews.
    let suffix = file.info().name.rsplit_once('.')?.1;
    let kind = image::guess_format(file.data()).ok()?;
    if !kind
        .extensions_str()
        .iter()
        .any(|ext| suffix.eq_ignore_ascii_case(ext))
    {
        return None;
    }
    let data = file.data();
    if kind == ImageFormat::Gif {
        return gif(data).ok();
    }
    let decoded = super::photo::decode_image(data, true).ok()?;
    let rgba = if decoded.width().max(decoded.height()) > 1280 {
        decoded.thumbnail(1280, 1280).into_rgba8()
    } else {
        decoded.into_rgba8()
    };
    Some(Preview {
        frames: vec![(rgba, Duration::ZERO)],
    })
}
fn gif(data: &[u8]) -> Result<Preview> {
    gif_limited(data, false)
}
fn gif_limited(data: &[u8], strict: bool) -> Result<Preview> {
    let mut decoder = image::codecs::gif::GifDecoder::new(Cursor::new(data))?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(48 * 1024 * 1024);
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    decoder.set_limits(limits)?;
    let (w, h) = decoder.dimensions();
    let area = u64::from(w) * u64::from(h);
    ensure!((1..=4_000_000).contains(&area), BAD_FILE);
    let mut frames = vec![];
    for frame in decoder.into_frames().take(MAX_FRAMES + 1) {
        let frame = frame?;
        if frames.len() == MAX_FRAMES || (frames.len() as u64 + 1) * area > MAX_AREA {
            ensure!(!strict, BAD_FILE);
            // Preserve a still frame instead of looping a truncated sequence.
            frames.truncate(1);
            break;
        }
        let delay =
            Duration::from(frame.delay()).clamp(Duration::from_millis(40), Duration::from_secs(10));
        frames.push((frame.into_buffer(), delay));
    }
    ensure!(!frames.is_empty(), BAD_FILE);
    Ok(Preview { frames })
}

fn download_name(name: &str) -> String {
    // Unrecognized or active content is saved as inert data. Do not strip
    // its original suffix, so the decision stays visible to the recipient.
    let suffix = name
        .rsplit_once('.')
        .map_or("", |(_, s)| s)
        .to_ascii_lowercase();
    match suffix.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "mp3" | "m4a" | "opus" | "wav"
        | "ogg" | "flac" | "mp4" | "m4v" | "mkv" | "webm" | "mov" | "avi" | "txt" | "md"
        | "csv" | "log" | "json" | "pdf" | "zip" | "7z" | "rar" | "tar" | "gz" | "docx"
        | "xlsx" | "pptx" | "odt" | "ods" | "bin" => name.to_owned(),
        _ => format!("{name}.download"),
    }
}

pub fn save(parent: &Path, file: &File) -> Result<PathBuf> {
    directory(parent, false)?;
    let info = file.info();
    ensure!(
        valid_name(&info.name) && info.name.len() <= MAX_NAME && info.verify(file.data()),
        BAD_FILE
    );
    let name = download_name(&info.name);
    save_new(parent, &name, |out| Ok(out.write_all(file.data())?))
}

/// A clipboard transfer has no existing path to reopen for seeding.
/// Always write a new explicitly approved file, even on a name collision.
pub fn save_clipboard(
    parent: &Path,
    image: bool,
    write: impl FnOnce(&mut std::fs::File) -> Result<()>,
) -> Result<PathBuf> {
    directory(parent, false)?;
    save_new(parent, if image { "Manga.png" } else { "Manga.txt" }, write)
}

fn save_new(
    parent: &Path,
    name: &str,
    write: impl FnOnce(&mut std::fs::File) -> Result<()>,
) -> Result<PathBuf> {
    let (stem, ext) = name.rsplit_once('.').context(BAD_FILE)?;
    for n in 0..1000 {
        let to = if n == 0 {
            parent.join(name)
        } else {
            parent.join(format!("{stem} ({n}).{ext}"))
        };
        let mut out = match create_new(&to) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        };
        let result = write(&mut out).and_then(|()| Ok(out.sync_all()?));
        drop(out);
        if let Err(err) = result {
            let _ = std::fs::remove_file(&to);
            return Err(err);
        }
        return Ok(to);
    }
    anyhow::bail!("Não foi possível salvar o arquivo nesta pasta.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_images_and_explicit_non_overwriting_downloads() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("manga-files-{:x}", moxim::core::random_id()));
        std::fs::create_dir(&dir)?;
        let image = pasted(RgbaImage::from_pixel(24, 20, image::Rgba([65, 3, 7, 255])))?;
        let first = save(&dir, &image)?;
        assert_eq!(first, dir.join("Manga.png"));
        assert_eq!(save(&dir, &image)?, dir.join("Manga (1).png"));
        assert_eq!(input(&first)?.data(), image.data());
        assert_eq!(preview(&image).unwrap().frames[0].0.dimensions(), (24, 20));
        for name in ["note.MP3", "cover.gif", "log.txt", "picture.exe"] {
            let mislabeled = from_bytes(name, image.data().to_vec())?;
            assert!(preview(&mislabeled).is_none());
        }
        assert!(input(&dir).is_err());
        assert!(from_bytes("/private/file", vec![2]).is_err());
        let file = from_bytes("hello.exe", vec![3, 5])?;
        assert_eq!(save(&dir, &file)?, dir.join("hello.exe.download"));
        assert!(preview(&file).is_none());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&first, dir.join("jump"))?;
            assert!(input(&dir.join("jump")).is_err());
        }
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn gif_frames_keep_their_own_delay_and_data() -> Result<()> {
        let mut data = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut data);
            for i in [25, 87] {
                let frame = image::Frame::from_parts(
                    RgbaImage::from_pixel(4, 4, image::Rgba([i, 0, 0, 255])),
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(120, 1),
                );
                encoder.encode_frame(frame)?;
            }
        }
        let animation = gif(&data)?;
        assert_eq!(animation.frames.len(), 2);
        assert_ne!(animation.frames[0].0, animation.frames[1].0);
        assert_eq!(animation.frames[0].1, Duration::from_millis(120));
        Ok(())
    }
}
