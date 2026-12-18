//! Keep native per-server preferences out of identity snapshots and wire messages.
use super::*;
use moxim::{
    core::Quality,
    media::{
        audio::{SoundSettings, VoiceProfile},
        video::Codec,
    },
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct MediaOptions {
    pub microphone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_volume: Option<f32>,
    #[serde(alias = "noise_isolation", skip_serializing_if = "Option::is_none")]
    pub voice: Option<VoiceProfile>,
    pub output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_volume: Option<f32>,
    pub voice_volume: Option<f32>,
    pub game_volume: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sounds: Option<SoundSettings>,
    pub quality: Option<Quality>,
    pub codec: Option<Codec>,
    pub cursor: Option<bool>,
    pub chat: Option<bool>,
    /// Local share of sidebar height reserved for channels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_percent: Option<u8>,
}

impl MediaOptions {
    fn validate(&self) -> Result<()> {
        ensure!(
            [self.microphone.as_ref(), self.output.as_ref()]
                .into_iter()
                .flatten()
                .all(|s| s.len() <= 4096 && !s.contains('\0'))
                && self.quality.is_none_or(|q| q.valid())
                && [self.input_volume, self.output_volume]
                    .into_iter()
                    .flatten()
                    .all(|v| (0.0..=2.0).contains(&v))
                && [
                    self.voice_volume,
                    self.game_volume,
                    self.sounds.as_ref().map(|s| s.volume)
                ]
                .into_iter()
                .flatten()
                .all(|v| (0.0..=1.0).contains(&v)),
            "Preferências locais de mídia inválidas."
        );
        Ok(())
    }
}

fn purpose(key: PublicKey) -> Vec<u8> {
    [b"Fluxo/P2P/media/1/".as_slice(), key.as_bytes()].concat()
}

impl LocalVault {
    fn media_file(&self, key: PublicKey) -> Result<PathBuf> {
        Ok(self.file(key)?.with_extension("fpc"))
    }

    pub fn media_options(&self, key: PublicKey) -> Result<MediaOptions> {
        let _dir = super::folder::DIRECTORY.read_recursive();
        let mut input = match fs::File::open(self.media_file(key)?) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(MediaOptions::default());
            }
            other => other?,
        };
        let mut bytes = Vec::new();
        input.by_ref().take(32769).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() <= 32768,
            "Preferências locais de mídia muito grandes."
        );
        let settings: MediaOptions = serde_json::from_slice(&open(&bytes, &purpose(key))?)?;
        settings.validate()?;
        Ok(settings)
    }

    pub fn save_media_options(&self, key: PublicKey, settings: &MediaOptions) -> Result<()> {
        let _dir = super::folder::DIRECTORY.read_recursive();
        ensure!(self.exists(key), "Aguarde a primeira conexão ao servidor.");
        settings.validate()?;
        if settings == &MediaOptions::default() {
            return self.remove_media_options(key);
        }
        let bytes = protect(&serde_json::to_vec(settings)?, &purpose(key))?;
        replace(&self.media_file(key)?, &bytes)
    }

    pub(super) fn remove_media_options(&self, key: PublicKey) -> Result<()> {
        let _dir = super::folder::DIRECTORY.read_recursive();
        match fs::remove_file(self.media_file(key)?) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peer_rooms::{
        Channel, Policy,
        model::{Kind, Profile},
    };

    #[test]
    fn local_input_is_bound_to_a_server_and_removed_with_it() -> Result<()> {
        let root = std::env::temp_dir().join(format!("moxim-media-{}", moxim::core::random_id()));
        let mut vault = LocalVault(root.clone());
        let device = || {
            Device::create(
                "Test".into(),
                1,
                Policy::Isolated,
                vec![Channel::new("Voice", Kind::Voice, 0)],
                Profile {
                    name: "Sam".into(),
                    avatar: 0,
                },
            )
        };
        let a = device()?;
        let b = device()?;
        let (x, y) = (a.public_key(), b.public_key());
        let mut sounds = SoundSettings::default();
        sounds.volume = 0.33;
        sounds.set_enabled(moxim::media::audio::Sound::PeerLeft, false);
        let mut prefs = MediaOptions {
            sounds: Some(sounds),
            microphone: Some("test-input".into()),
            input_volume: Some(2.),
            output_volume: Some(0.),
            voice: Some(serde_json::from_str("false")?),
            output: Some("headset".into()),
            game_volume: Some(0.5),
            channel_percent: Some(65),
            ..Default::default()
        };
        assert!(vault.save_media_options(x, &prefs).is_err());
        for d in [&a, &b] {
            vault.store(d.summary(), &d.snapshot()?)?;
        }
        vault.save_media_options(x, &prefs)?;
        assert!(vault.media_options(x)? == prefs);
        assert!(vault.media_options(y)? == MediaOptions::default());
        let path = vault.media_file(x)?;
        assert!(!fs::read(&path)?.windows(10).any(|s| s == b"test-input"));
        fs::copy(&path, vault.media_file(y)?)?;
        assert!(vault.media_options(y).is_err());
        vault.save_media_options(y, &MediaOptions::default())?;
        assert!(!vault.media_file(y)?.exists());
        for invalid in [-0.01, 2.01, f32::NAN, f32::INFINITY] {
            for input in [true, false] {
                let mut broken = prefs.clone();
                if input {
                    broken.input_volume = Some(invalid);
                } else {
                    broken.output_volume = Some(invalid);
                }
                assert!(vault.save_media_options(x, &broken).is_err());
                assert!(vault.media_options(x)? == prefs);
            }
        }
        prefs.voice_volume = Some(1.5);
        assert!(vault.save_media_options(x, &prefs).is_err());
        assert_eq!(vault.media_options(x)?.voice_volume, None);
        assert_eq!(vault.saved()?.0.len(), 2);
        vault.forget(x)?;
        assert!(!path.exists());
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
