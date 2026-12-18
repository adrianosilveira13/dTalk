//! One small, metadata-free PNG per author. Only its digest and signed
//! revision enter the membership snapshot. Bytes belong in a scoped cache.
use crate::identity::{Signed, bytes, digest, encode};
use anyhow::{Result, ensure};
use iroh::{PublicKey, SecretKey};
use serde::{Deserialize, Serialize};
use std::{fmt, io::Cursor, sync::Arc};

const DOMAIN: &str = "profile-photo";
pub(crate) const MAX_PNG: usize = 72 * 1024;
const HEADER: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x80\0\0\0\x80\x08\x06\0\0\0";

#[derive(Clone)]
pub struct Photo {
    hash: [u8; 32],
    png: Arc<[u8]>,
    rgba: Arc<[u8]>,
}

impl fmt::Debug for Photo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Photo").finish_non_exhaustive()
    }
}

impl PartialEq for Photo {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash
    }
}
impl Eq for Photo {}

impl Photo {
    /// Accept only non-interlaced, 128 by 128 RGBA8. No profiles, animation,
    /// text, EXIF, unknown chunks or trailing files. Limit before decoding.
    pub fn from_png(png: Vec<u8>) -> Result<Self> {
        ensure!(
            png.len() <= MAX_PNG && png.starts_with(HEADER) && png.len() >= 45,
            "Invalid photo"
        );
        let mut rest = &png[33..];
        while rest.len() >= 12 && &rest[4..8] == b"IDAT" {
            let n = u32::from_be_bytes(rest[..4].try_into()?) as usize;
            ensure!(n <= rest.len() - 12, "Invalid image data length");
            rest = &rest[n + 12..];
        }
        ensure!(rest == b"\0\0\0\0IEND\xaeB\x60\x82", "Invalid photo chunks");
        let mut decoder = png::Decoder::new(Cursor::new(&png));
        decoder.set_limits(png::Limits { bytes: 512 * 1024 });
        let mut reader = decoder.read_info()?;
        let mut rgba = vec![0; 128 * 128 * 4];
        ensure!(
            reader.next_frame(&mut rgba)?.buffer_size() == rgba.len(),
            "Bad pixels"
        );
        reader.finish()?;
        Ok(Self {
            hash: digest(&png),
            png: png.into(),
            rgba: rgba.into(),
        })
    }

    pub fn sha256(&self) -> [u8; 32] {
        self.hash
    }
    pub fn png(&self) -> &[u8] {
        &self.png
    }
    /// Straight alpha, eight bits per component, row major.
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
}

/// Optional private store for received thumbnails. Lookups must be scoped
/// to the requested server, even if the encrypted bytes are deduplicated.
pub trait PhotoCache: Send + 'static {
    fn load(&mut self, server: PublicKey, hash: [u8; 32]) -> Result<Option<Photo>>;
    fn store(&mut self, server: PublicKey, image: &Photo) -> Result<()>;
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
enum Choice {
    Png(String),
    Removed,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    server: PublicKey,
    device: PublicKey,
    version: u64,
    photo: Choice,
}

#[derive(Clone)]
pub(crate) struct Record {
    pub version: u64,
    pub hash: Option<[u8; 32]>,
    pub signed: Signed,
}

impl Record {
    pub fn create(
        server: PublicKey,
        author: &SecretKey,
        version: u64,
        image: Option<&Photo>,
    ) -> Result<Self> {
        let hash = image.map(Photo::sha256);
        let body = Update {
            server,
            device: author.public(),
            version,
            photo: hash.map_or(Choice::Removed, |h| Choice::Png(encode(h))),
        };
        Ok(Self {
            version,
            hash,
            signed: Signed::make(author, DOMAIN, &body)?,
        })
    }

    pub fn open(server: PublicKey, device: PublicKey, signed: Signed) -> Result<Self> {
        let body: Update = signed.read(device, DOMAIN, 384)?;
        ensure!(
            body.server == server && body.device == device && body.version > 0,
            "Invalid photo author or version"
        );
        let hash = match body.photo {
            Choice::Png(hash) => Some(bytes(&hash)?),
            Choice::Removed => None,
        };
        Ok(Self {
            version: body.version,
            hash,
            signed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuse_non_images_huge_dimensions_bad_crc_and_hidden_data() -> Result<()> {
        let mut png = vec![];
        let mut encoder = png::Encoder::new(&mut png, 128, 128);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&[0x2a; 65536])?;
        assert_eq!(Photo::from_png(png.clone())?.rgba(), &[0x2a; 65536]);
        for offset in [
            0,
            16,
            20,
            24,
            25,
            28,
            29,
            33,
            37,
            50,
            png.len() - 13,
            png.len() - 1,
        ] {
            let mut bad = png.clone();
            bad[offset] ^= 0xff;
            assert!(Photo::from_png(bad).is_err(), "corruption at {offset}");
        }
        for n in [0, 1, 8, 29, 33, 44, 49, png.len() - 1] {
            assert!(Photo::from_png(png[..n].to_vec()).is_err());
        }
        png.push(0);
        assert!(Photo::from_png(png.clone()).is_err());
        png.resize(MAX_PNG + 1, 0);
        assert!(Photo::from_png(png).is_err());
        Ok(())
    }
}
