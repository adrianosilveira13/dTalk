//! Keep native per-server preferences out of identity snapshots and wire messages.
use super::*;
use peer_rooms::soundboard::{Library, Sound};
use std::collections::{BTreeMap, BTreeSet};

const MAX_BYTES: u64 = 128 * 1024;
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
    #[serde(skip_serializing_if = "SoundLevels::is_default")]
    pub board: SoundLevels,
}

/// Never shared with another member or included in an identity export.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct SoundLevels {
    pub master: u8,
    clips: BTreeMap<String, u8>,
    pub muted: BTreeSet<PublicKey>,
}

impl Default for SoundLevels {
    fn default() -> Self {
        Self {
            master: 100,
            clips: BTreeMap::new(),
            muted: BTreeSet::new(),
        }
    }
}

impl SoundLevels {
    fn is_default(&self) -> bool {
        self.master == 100 && self.clips.is_empty() && self.muted.is_empty()
    }

    fn valid(&self) -> bool {
        self.master <= 200
            && self.clips.len() <= 512
            && self.muted.len() <= 512
            && self.clips.iter().all(|(k, v)| {
                k.len() == 64 && k.bytes().all(|b| b.is_ascii_hexdigit()) && *v <= 200
            })
    }

    // Distinguish two buttons for identical audio. A label change keeps the
    // volume, while different audio in a recycled slot starts at 100%.
    fn key(sound: &Sound) -> String {
        blake3::Hasher::new()
            .update(sound.id.author.as_bytes())
            .update(&[sound.id.slot])
            .update(&sound.hash)
            .finalize()
            .to_hex()
            .to_string()
    }
    pub fn level(&self, sound: &Sound) -> u8 {
        self.clips.get(&Self::key(sound)).copied().unwrap_or(100)
    }
    pub fn adjust(&mut self, library: &Library, sound: &Sound, value: u8) {
        let key = Self::key(sound);
        if value == 100 {
            self.clips.remove(&key);
        } else {
            if !self.clips.contains_key(&key) && !self.clips.is_empty() {
                let active: BTreeSet<_> = library.sounds.iter().map(Self::key).collect();
                self.clips.retain(|k, _| active.contains(k));
            }
            self.clips.insert(key, value.min(200));
        }
    }
    pub fn gain(&self, sound: Option<&Sound>) -> f32 {
        let level = sound.map_or(100, |s| self.level(s));
        f32::from(self.master) * f32::from(level) / 10_000.
    }
}

impl MediaOptions {
    fn validate(&self) -> Result<()> {
        ensure!(
            [self.microphone.as_ref(), self.output.as_ref()]
                .into_iter()
                .flatten()
                .all(|s| s.len() <= 4096 && !s.contains('\0'))
                && self.board.valid()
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
        input.by_ref().take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= MAX_BYTES,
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
        ensure!(
            bytes.len() as u64 <= MAX_BYTES,
            "Preferências locais de mídia muito grandes."
        );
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
        use peer_rooms::soundboard::{Icon, Id, Labels};
        let mut first = Sound {
            id: Id {
                author: y,
                slot: 0,
                revision: 11,
            },
            hash: [7; 32],
            frames: 960,
            labels: Labels {
                name: "Clap".into(),
                category: "Jogos".into(),
                icon: Icon::Emoji(0),
            },
        };
        let mut second = first.clone();
        second.id.slot = 1;
        let library = Library {
            sounds: vec![first.clone(), second.clone()],
            ..Default::default()
        };
        prefs.board.muted.insert(y);
        prefs.board.master = 75;
        prefs.board.adjust(&library, &first, 150);
        assert_eq!(prefs.board.gain(Some(&first)), 1.125);
        assert_eq!(prefs.board.gain(Some(&second)), 0.75);
        first.id.revision += 1;
        first.labels.name = "Applause".into();
        assert_eq!(prefs.board.level(&first), 150);
        first.hash = [8; 32];
        assert_eq!(prefs.board.level(&first), 100);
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
        let mut invalid = prefs.clone();
        invalid.board.master = 201;
        assert!(vault.save_media_options(x, &invalid).is_err());
        invalid.board.master = 100;
        invalid.board.clips.insert("a".repeat(64), 255);
        assert!(vault.save_media_options(x, &invalid).is_err());
        assert!(vault.media_options(x)? == prefs);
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
