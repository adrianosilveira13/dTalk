//! An inherited choice follows the application. A server override stays pinned,
//! even if a new default temporarily matches it.
use super::{Settings, platform::peers::MediaOptions};

fn choice<T: Clone + PartialEq>(value: &T, default: &T, saved: &Option<T>) -> Option<T> {
    (value != default || saved.as_ref() == Some(value)).then(|| value.clone())
}

impl Settings {
    pub(super) fn local_media(&self, base: &Self, old: &MediaOptions) -> MediaOptions {
        MediaOptions {
            microphone: choice(&self.microphone, &base.microphone, &old.microphone),
            input_volume: choice(&self.input_volume, &base.input_volume, &old.input_volume),
            voice: choice(&self.voice, &base.voice, &old.voice),
            output: choice(&self.output, &base.output, &old.output),
            output_volume: choice(&self.output_volume, &base.output_volume, &old.output_volume),
            voice_volume: choice(&self.voice_volume, &base.voice_volume, &old.voice_volume),
            game_volume: choice(&self.game_volume, &base.game_volume, &old.game_volume),
            sounds: choice(&self.sounds, &base.sounds, &old.sounds),
            quality: choice(&self.quality, &base.quality, &old.quality),
            codec: choice(&self.codec, &base.codec, &old.codec),
            cursor: choice(&self.cursor, &base.cursor, &old.cursor),
            chat: choice(&self.chat, &base.chat, &old.chat),
            channel_percent: old.channel_percent,
            board: old.board.clone(),
        }
    }

    pub(super) fn inherit_media(&mut self, next: &Self, overrides: &MediaOptions) {
        let profile = self.profile.clone();
        *self = next.clone();
        self.profile = profile;
        self.apply_media(overrides.clone());
    }

    pub(super) fn apply_media(&mut self, saved: MediaOptions) {
        if let Some(input) = saved.microphone {
            self.microphone = input;
        }
        if let Some(output) = saved.output {
            self.output = output;
        }
        self.voice = saved.voice.unwrap_or(self.voice);
        self.input_volume = saved.input_volume.unwrap_or(self.input_volume);
        self.output_volume = saved.output_volume.unwrap_or(self.output_volume);
        self.voice_volume = saved.voice_volume.unwrap_or(self.voice_volume);
        self.game_volume = saved.game_volume.unwrap_or(self.game_volume);
        if let Some(sounds) = saved.sounds {
            self.sounds = sounds;
        }
        self.quality = saved.quality.unwrap_or(self.quality);
        self.codec = saved.codec.unwrap_or(self.codec);
        self.cursor = saved.cursor.unwrap_or(self.cursor);
        self.chat = saved.chat.unwrap_or(self.chat);
    }
}

impl super::App {
    /// Begin with the exact settings passed to the vault. Retry a full
    /// command queue without undoing a more recent choice on another page.
    pub(super) fn poll_files(&mut self, ctx: &eframe::egui::Context) {
        use peer_rooms::Command;
        let Some(mesh) = self.mesh.as_ref() else {
            return;
        };
        let applied = &mut self.files_applied;
        let desired = self.prefs.files;
        let mut retry = false;
        for (previous, value, command) in [
            (
                &mut applied.download_photos,
                desired.download_photos,
                Command::DownloadPhotos(desired.download_photos),
            ),
            (
                &mut applied.share_cached_photos,
                desired.share_cached_photos,
                Command::ShareCachedPhotos(desired.share_cached_photos),
            ),
            (
                &mut applied.download_sounds,
                desired.download_sounds,
                Command::DownloadSounds(desired.download_sounds),
            ),
            (
                &mut applied.share_cached_sounds,
                desired.share_cached_sounds,
                Command::ShareCachedSounds(desired.share_cached_sounds),
            ),
        ] {
            if *previous != value {
                if mesh.request(command).is_ok() {
                    *previous = value;
                } else {
                    retry = true;
                }
            }
        }
        let generation = super::platform::peers::files::sound_generation();
        if generation != self.cache_generation {
            if mesh.request(Command::RescanSounds).is_ok() {
                self.cache_generation = generation;
            } else {
                retry = true;
            }
        }
        if retry {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{
        Quality,
        audio::{Processing, VoiceMode, VoiceProfile},
    };

    #[test]
    fn file_options_preserve_old_profiles_and_propagate_without_server_overrides() {
        let mut home: Settings =
            serde_json::from_str(r#"{"download_photos":false,"share_cached_photos":false}"#)
                .unwrap();
        assert!(!home.files.download_photos && !home.files.share_cached_photos);
        assert!(home.files.download_sounds && home.files.share_cached_sounds);
        let mut server = home.clone();
        home.files.download_sounds = false;
        let raw = serde_json::to_value(&home).unwrap();
        assert_eq!(raw["download_sounds"], false);
        assert_eq!(raw["download_photos"], false);
        let saved: Settings = serde_json::from_value(raw).unwrap();
        server.inherit_media(&saved, &MediaOptions::default());
        assert!(!server.files.download_sounds && server.files.share_cached_sounds);
        assert!(server.local_media(&saved, &MediaOptions::default()) == MediaOptions::default());
    }

    #[test]
    fn sound_transfer_choices_follow_both_servers_without_changing_their_mix() {
        let mut home = Settings::default();
        home.files.download_photos = false;
        let mut servers = [home.clone(), home.clone()];
        for (download, share) in [(false, true), (false, false), (true, false), (true, true)] {
            home.files.download_sounds = download;
            home.files.share_cached_sounds = share;
            let saved: Settings =
                serde_json::from_slice(&serde_json::to_vec(&home).unwrap()).unwrap();
            for (server, level) in servers.iter_mut().zip([20, 85]) {
                let mut local = MediaOptions::default();
                local.board.master = level;
                server.inherit_media(&saved, &local);
                assert_eq!(server.files.download_sounds, download);
                assert_eq!(server.files.share_cached_sounds, share);
                assert!(!server.files.download_photos && server.files.share_cached_photos);
                assert!(server.local_media(&saved, &local) == local);
            }
        }
    }

    #[test]
    fn photo_preferences_are_independent_and_follow_the_desktop_across_servers() {
        let mut home: Settings = serde_json::from_str("{}").unwrap();
        assert!(home.files.download_photos && home.files.share_cached_photos);
        let mut room = home.clone();
        home.files.download_photos = false;
        let saved: Settings = serde_json::from_slice(&serde_json::to_vec(&home).unwrap()).unwrap();
        room.inherit_media(&saved, &MediaOptions::default());
        assert!(!room.files.download_photos && room.files.share_cached_photos);
        home.files.share_cached_photos = false;
        home.files.download_photos = true;
        let saved: Settings = serde_json::from_slice(&serde_json::to_vec(&home).unwrap()).unwrap();
        room.inherit_media(&saved, &MediaOptions::default());
        assert!(room.files.download_photos && !room.files.share_cached_photos);
        assert!(
            room.local_media(&saved, &MediaOptions::default())
                .voice
                .is_none()
        );
    }

    #[test]
    fn legacy_and_local_alerts_are_independent_of_call_levels() {
        use crate::ui::audio::Sound;
        let mut home: Settings =
            serde_json::from_str(r#"{"output_volume":0.0,"voice_volume":0.7}"#).unwrap();
        assert_eq!(home.sounds.volume, 0.5);
        assert!(Sound::ALL.iter().all(|&cue| home.sounds.enabled(cue)));
        let mut room = home.clone();
        room.sounds.volume = 0.3;
        room.sounds.set_enabled(Sound::Join, false);
        let overrides = room.media_overrides(&home);
        assert_eq!(overrides.output_volume, None);
        assert_eq!(overrides.voice_volume, None);
        home.sounds.volume = 1.;
        home.sounds.set_enabled(Sound::Message, false);
        home.output_volume = 2.;
        let restored = serde_json::from_value(serde_json::to_value(overrides).unwrap()).unwrap();
        room.inherit_media(&home, &restored);
        assert_eq!(room.sounds.volume, 0.3);
        assert!(!room.sounds.enabled(Sound::Join));
        assert!(room.sounds.enabled(Sound::Message));
        assert_eq!(room.volume().voice, 1.4);
        room.inherit_media(&home, &MediaOptions::default());
        assert!(room.sounds == home.sounds);
    }

    impl Settings {
        fn media_overrides(&self, base: &Self) -> MediaOptions {
            self.local_media(base, &MediaOptions::default())
        }
    }

    #[test]
    fn master_volumes_migrate_independently_and_never_replace_the_mix() {
        let mut base: Settings =
            serde_json::from_str(r#"{"voice_volume":0.6,"game_volume":0.3}"#).unwrap();
        assert_eq!((base.input_volume, base.output_volume), (1., 1.));
        let mut local = base.clone();
        local.input_volume = 0.;
        assert_eq!(local.volume(), base.volume());
        let saved = local.media_overrides(&base);
        assert_eq!(saved.input_volume, Some(0.));
        assert_eq!(saved.output_volume, None);
        base.input_volume = 1.5;
        base.output_volume = 2.;
        local.inherit_media(&base, &saved);
        assert_eq!((local.input_volume, local.output_volume), (0., 2.));
        assert_eq!((local.volume().voice, local.volume().game), (1.2, 0.6));
        local.input_volume = 2.;
        local.output_volume = 0.;
        let saved = serde_json::to_vec(&local.media_overrides(&base)).unwrap();
        let mut reopened = base.clone();
        reopened.apply_media(serde_json::from_slice(&saved).unwrap());
        assert_eq!((reopened.input_volume, reopened.output_volume), (2., 0.));
        assert_eq!((reopened.volume().voice, reopened.volume().game), (0., 0.));
        assert_eq!((reopened.voice_volume, reopened.game_volume), (0.6, 0.3));
    }

    #[test]
    fn explicit_choices_survive_a_matching_default_and_other_edits() {
        let mut defaults = Settings::default();
        let mut room = defaults.clone();
        room.microphone = "headset".into();
        room.voice.mode = VoiceMode::Direct;
        let saved = room.media_overrides(&defaults);
        defaults.microphone = "headset".into();
        defaults.voice.mode = VoiceMode::Direct;
        room.inherit_media(&defaults, &saved);
        room.game_volume = 0.25;
        let saved = room.local_media(&defaults, &saved);
        defaults.microphone.clear();
        defaults.voice.mode = VoiceMode::Focused;
        defaults.voice_volume = 0.3;
        room.inherit_media(&defaults, &saved);
        assert_eq!(room.microphone, "headset");
        assert_eq!(room.voice.processing(), Processing::DIRECT);
        assert_eq!(room.game_volume, 0.25);
        assert_eq!(room.voice_volume, 0.3);
    }

    #[test]
    fn isolation_defaults_on_and_survives_upgrading_and_room_changes() {
        let old: Settings = serde_json::from_str(r#"{"microphone":"USB"}"#).unwrap();
        assert_eq!(old.voice.processing(), Processing::FOCUSED);
        let saved: MediaOptions = serde_json::from_str(r#"{"game_volume":0.5}"#).unwrap();
        assert_eq!(saved.voice, None);
        let mut room = old.clone();
        room.apply_media(saved);
        room.voice.mode = VoiceMode::Direct;
        let diff = room.media_overrides(&old);
        assert_eq!(diff.voice, Some(room.voice));
        let mut reopened = old.clone();
        reopened.apply_media(serde_json::from_str(&serde_json::to_string(&diff).unwrap()).unwrap());
        assert_eq!(reopened.voice.processing(), Processing::DIRECT);
        assert_eq!(reopened.microphone, "USB");
        assert_eq!(reopened.game_volume, 0.5);
        reopened.voice.mode = VoiceMode::Focused;
        assert_eq!(reopened.media_overrides(&old).voice, None);
        let mut new_defaults = old.clone();
        new_defaults.voice.mode = VoiceMode::Direct;
        reopened.inherit_media(&new_defaults, &reopened.media_overrides(&old));
        assert_eq!(reopened.voice.processing(), Processing::DIRECT);
    }

    #[test]
    fn both_legacy_profile_files_migrate_without_enabling_unwanted_filters() {
        for (value, expected) in [(true, Processing::FOCUSED), (false, Processing::DIRECT)] {
            let json = serde_json::json!({"noise_isolation":value});
            let home: Settings = serde_json::from_value(json.clone()).unwrap();
            let media: MediaOptions = serde_json::from_value(json).unwrap();
            assert_eq!(home.voice.processing(), expected);
            assert_eq!(media.voice, Some(home.voice));
            let saved = serde_json::to_value(media).unwrap();
            assert!(saved.get("noise_isolation").is_none());
            assert_eq!(
                serde_json::from_value::<VoiceProfile>(saved["voice"].clone()).unwrap(),
                home.voice
            );
        }
    }

    #[test]
    fn home_edits_reach_rooms_without_changing_their_identity() {
        let base = Settings::default();
        let mut room = base.clone();
        room.profile.name = "Alias".into();
        room.output = "headphones".into();
        let updated = Settings {
            microphone: "headset".into(),
            output: "speakers".into(),
            ..base.clone()
        };
        room.inherit_media(&updated, &room.media_overrides(&base));
        assert_eq!(room.profile.name, "Alias");
        assert_eq!(room.microphone, "headset");
        assert_eq!(room.output, "headphones");
        assert_eq!(room.media_overrides(&updated).microphone, None);
    }

    #[test]
    fn windows_default_is_distinct_from_inheriting_the_main_input() {
        let base = Settings {
            microphone: "wireless".into(),
            ..Default::default()
        };
        let mut custom = base.clone();
        custom.profile.name = "Other".into();
        custom.game_keys = true;
        assert!(custom.media_overrides(&base) == MediaOptions::default());
        custom.microphone.clear();
        custom.output = "pinned headphones".into();
        custom.voice_volume = 0.;
        custom.quality = Quality {
            height: 720,
            fps: 30,
        };
        let saved = custom.media_overrides(&base);
        assert_eq!(saved.microphone.as_deref(), Some(""));
        let mut reopened = Settings {
            microphone: "new headset".into(),
            game_volume: 0.4,
            ..Default::default()
        };
        reopened.apply_media(saved);
        assert_eq!(reopened.microphone, "");
        assert_eq!(reopened.output, "pinned headphones");
        assert_eq!(reopened.voice_volume, 0.);
        assert_eq!(reopened.quality.height, 720);
        assert_eq!(reopened.game_volume, 0.4);
        assert_eq!(reopened.profile.name, base.profile.name);
        assert!(!reopened.game_keys);
        custom.microphone.clone_from(&base.microphone);
        let mut inherited = base.clone();
        inherited.microphone = "upgraded".into();
        inherited.apply_media(custom.media_overrides(&base));
        assert_eq!(inherited.microphone, "upgraded");
    }
}
