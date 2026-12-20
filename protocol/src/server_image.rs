//! A public server thumbnail. Neither original files nor their metadata cross
//! the UI boundary. The fixed size also bounds the cost of a received icon.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use std::{fmt, sync::Arc};

#[derive(Clone, Hash, PartialEq, Eq)]
pub struct ServerImage(Arc<[u8]>);

impl ServerImage {
    pub const SIDE: usize = 48;
    const SIZE: usize = Self::SIDE * Self::SIDE * 4;

    /// 48 × 48, row-major straight-alpha RGBA8.
    pub fn from_rgba(pixels: &[u8]) -> Option<Self> {
        (pixels.len() == Self::SIZE).then(|| Self(Arc::from(pixels)))
    }

    pub fn rgba(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for ServerImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerImage").finish_non_exhaustive()
    }
}

impl Serialize for ServerImage {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&URL_SAFE_NO_PAD.encode(self.rgba()))
    }
}

impl<'de> Deserialize<'de> for ServerImage {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let data = std::borrow::Cow::<'de, str>::deserialize(deserializer)?;
        if data.len() == (Self::SIZE * 4).div_ceil(3)
            && let Ok(bytes) = URL_SAFE_NO_PAD.decode(data.as_bytes())
            && bytes.len() == Self::SIZE
        {
            return Ok(Self(bytes.into()));
        }
        Err(D::Error::custom("Invalid server image"))
    }
}
