//! Keep only normalized image data. Paths, original filenames, EXIF and
//! desktop choices never belong to the server identity or chat history.
use super::*;
use image::{DynamicImage, RgbaImage, codecs::jpeg::JpegEncoder, imageops::FilterType};
use peer_rooms::wall as collective;
use std::sync::Arc;
mod gallery;
pub(super) use gallery::GalleryFiles;

pub use collective::{INTERVALS, MAX_SLIDES};
const MAX_FILE: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scene {
    // The 2.0.0 preferences stored the original valley as "valley" and
    // the newer artwork as "manga". Keep every explicit slide on its
    // original image. The default itself has no stored preference.
    #[default]
    #[serde(rename = "valley")]
    Manga,
    Aurora,
    Farol,
    #[serde(rename = "manga")]
    Sky,
    Image(String),
}

impl Scene {
    pub const PRESETS: [Self; 4] = [Self::Manga, Self::Aurora, Self::Farol, Self::Sky];
    // Wire order is fixed by peer_rooms::wall::PRESETS, independently
    // of the order in which we present the choices in the gallery.
    pub const SERVER_PRESETS: [Self; collective::PRESETS.len()] =
        [Self::Sky, Self::Aurora, Self::Farol, Self::Manga];
    pub fn built_in(&self) -> Option<&'static [u8]> {
        Some(match self {
            Self::Manga => include_bytes!("../../../../assets/vale.png"),
            Self::Sky => include_bytes!("../../../../assets/sky.png"),
            Self::Aurora => include_bytes!("../../../../assets/aurora.png"),
            Self::Farol => include_bytes!("../../../../assets/farol.png"),
            Self::Image(_) => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wallpaper {
    pub scenes: Vec<Scene>,
    pub seconds: u16,
    pub shade: u8,
}
impl Default for Wallpaper {
    fn default() -> Self {
        Self {
            scenes: vec![Scene::Manga],
            seconds: 10,
            shade: 10,
        }
    }
}

impl Wallpaper {
    pub(super) fn keys(&self) -> impl Iterator<Item = &String> {
        self.scenes.iter().filter_map(|item| match item {
            Scene::Image(key) => Some(key),
            _ => None,
        })
    }
    pub(super) fn valid(&self) -> bool {
        (1..=MAX_SLIDES).contains(&self.scenes.len())
            && self.shade <= 70
            && INTERVALS.contains(&self.seconds)
            && self.keys().all(|key| valid(key))
            && self
                .scenes
                .iter()
                .enumerate()
                .all(|(i, s)| !self.scenes[..i].contains(s))
    }
}

#[derive(Clone)]
pub struct Import {
    pub scene: Scene,
    bytes: Arc<[u8]>,
}

impl Import {
    fn normalize(path: &Path) -> Result<DynamicImage> {
        // Read only the source the user chose. A locally synced picture may
        // carry Windows cloud attributes. Never follow directory links.
        let metadata = fs::symlink_metadata(path)
            .context("Imagem indisponível. Confira o arquivo e escolha novamente.")?;
        ensure!(metadata.is_file(), "Escolha um arquivo de imagem.");
        ensure!(
            metadata.len() <= MAX_FILE,
            "Escolha uma imagem de até 16 MiB."
        );
        let mut raw = Vec::new();
        fs::File::open(path)
            .and_then(|file| file.take(MAX_FILE + 1).read_to_end(&mut raw))
            .context("Não foi possível ler a imagem. Confira o acesso ao arquivo.")?;
        let source = photo::decode_image(&raw, true)?;
        // Bound both dimensions, preserving wide and portrait crops for
        // future aspect ratios. Composite transparency over the call canvas.
        let max = collective::MAX_SIDE;
        let image = if source.width().max(source.height()) > max {
            source.resize(max, max, FilterType::Triangle)
        } else {
            source
        };
        let flat = if image.color().has_alpha() {
            let mut rgb = image::RgbImage::from_pixel(
                image.width(),
                image.height(),
                image::Rgb([18, 19, 42]),
            );
            for (dest, p) in rgb.pixels_mut().zip(image.into_rgba8().pixels()) {
                let a = u32::from(p[3]);
                for i in 0..3 {
                    dest[i] =
                        ((u32::from(p[i]) * a + u32::from(dest[i]) * (255 - a) + 127) / 255) as u8;
                }
            }
            rgb
        } else {
            image.into_rgb8()
        };
        Ok(DynamicImage::ImageRgb8(flat))
    }

    fn encode(image: &DynamicImage, max: usize) -> Result<Vec<u8>> {
        let mut bytes = vec![];
        for quality in [91, 82, 68, 55] {
            bytes.clear();
            JpegEncoder::new_with_quality(&mut bytes, quality).encode_image(image)?;
            if bytes.len() <= max {
                break;
            }
        }
        Ok(bytes)
    }

    /// Export only an explicitly selected file. Original file names, paths,
    /// local room choices and camera metadata never reach the server.
    pub fn shared(path: &Path) -> Result<collective::Picture> {
        let image = Self::normalize(path)?;
        let mut bytes = Self::encode(&image, collective::MAX_IMAGE)?;
        if bytes.len() > collective::MAX_IMAGE {
            let small = image.resize(1280, 1280, FilterType::Triangle);
            bytes = Self::encode(&small, collective::MAX_IMAGE)?;
        }
        collective::Picture::from_jpeg(bytes.into())
    }

    pub fn open(path: &Path) -> Result<(Self, RgbaImage)> {
        let image = Self::normalize(path)?;
        let bytes = Self::encode(&image, LIMIT - 4097)?;
        ensure!(
            bytes.len() < LIMIT - 4096,
            "A imagem é muito grande. Escolha outra."
        );
        let scene = Scene::Image(blake3::hash(&bytes).to_hex().to_string());
        let thumbnail = image.thumbnail(520, 300).into_rgba8();
        Ok((
            Self {
                scene,
                bytes: bytes.into(),
            },
            thumbnail,
        ))
    }
}

impl LocalVault {
    pub fn wallpaper(&self, server: PublicKey, room: u32) -> Result<Wallpaper> {
        let _dir = folder::DIRECTORY.read_recursive();
        let _cache = CACHE.lock();
        let store = Store::load(self)?;
        Ok(store
            .indexes
            .get(&scope(Some(server)))
            .and_then(|i| i.backgrounds.get(&room))
            .cloned()
            .unwrap_or_default())
    }

    pub fn scene(&self, server: PublicKey, room: u32, scene: &Scene) -> Result<RgbaImage> {
        let stored;
        let bytes = match scene {
            Scene::Image(key) => {
                let _dir = folder::DIRECTORY.read_recursive();
                let _cache = CACHE.lock();
                let store = Store::load(self)?;
                ensure!(
                    store
                        .indexes
                        .get(&scope(Some(server)))
                        .and_then(|i| i.backgrounds.get(&room))
                        .is_some_and(|w| w.scenes.contains(scene)),
                    "A imagem não pertence a este canal."
                );
                stored = store.read_object(key)?;
                &stored
            }
            _ => scene.built_in().unwrap(),
        };
        Ok(photo::decode_image(bytes, true)?.into_rgba8())
    }

    pub fn save_wallpaper(
        &self,
        server: PublicKey,
        room: u32,
        wall: &Wallpaper,
        imports: &[Import],
    ) -> Result<()> {
        ensure!(
            room != 0 && wall.valid(),
            "Confira as imagens e o intervalo."
        );
        let _dir = folder::DIRECTORY.read_recursive();
        let _cache = CACHE.lock();
        ensure!(self.exists(server), "Servidor indisponível.");
        let id = scope(Some(server));
        let mut store = Store::load(self)?;
        for key in wall.keys() {
            if let Some(file) = imports
                .iter()
                .find(|file| matches!(&file.scene, Scene::Image(k) if k == key))
            {
                ensure!(store.put(&file.bytes)? == *key, "Imagem inválida.");
            } else {
                ensure!(
                    store
                        .indexes
                        .get(&id)
                        .and_then(|i| i.backgrounds.get(&room))
                        .is_some_and(|w| w.keys().any(|old| old == key)),
                    "Imagem de outro canal."
                );
                store.read_object(key)?;
            }
        }
        let index = store.indexes.entry(id).or_default();
        if wall == &Wallpaper::default() {
            index.backgrounds.remove(&room);
        } else {
            index.backgrounds.insert(room, wall.clone());
        }
        store.commit()
    }
}
