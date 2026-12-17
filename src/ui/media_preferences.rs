//! Save only local media choices that differ from the app defaults when opening the server.
use super::{Settings, platform::peers::MediaOptions};

impl Settings {
    pub(super) fn media_overrides(&self, base: &Self) -> MediaOptions {
        MediaOptions {
            microphone: (self.microphone != base.microphone).then(|| self.microphone.clone()),
            noise_isolation: (self.noise_isolation != base.noise_isolation)
                .then_some(self.noise_isolation),
            output: (self.output != base.output).then(|| self.output.clone()),
            voice_volume: (self.voice_volume != base.voice_volume).then_some(self.voice_volume),
            game_volume: (self.game_volume != base.game_volume).then_some(self.game_volume),
            quality: (self.quality != base.quality).then_some(self.quality),
            codec: (self.codec != base.codec).then_some(self.codec),
            cursor: (self.cursor != base.cursor).then_some(self.cursor),
            chat: (self.chat != base.chat).then_some(self.chat),
        }
    }

    /// Refresh inherited settings without replacing this room's alias or
    /// explicit overrides. Callers defer device changes during an active call.
    pub(super) fn inherit_media(&mut self, previous: &Self, next: &Self) {
        let overrides = self.media_overrides(previous);
        let profile = self.profile.clone();
        *self = next.clone();
        self.profile = profile;
        self.apply_media(overrides);
    }

    pub(super) fn apply_media(&mut self, saved: MediaOptions) {
        if let Some(input) = saved.microphone {
            self.microphone = input;
        }
        if let Some(output) = saved.output {
            self.output = output;
        }
        self.noise_isolation = saved.noise_isolation.unwrap_or(self.noise_isolation);
        self.voice_volume = saved.voice_volume.unwrap_or(self.voice_volume);
        self.game_volume = saved.game_volume.unwrap_or(self.game_volume);
        self.quality = saved.quality.unwrap_or(self.quality);
        self.codec = saved.codec.unwrap_or(self.codec);
        self.cursor = saved.cursor.unwrap_or(self.cursor);
        self.chat = saved.chat.unwrap_or(self.chat);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Quality;

    #[test]
    fn isolation_defaults_on_and_survives_upgrading_and_room_changes() {
        let old: Settings = serde_json::from_str(r#"{"microphone":"USB"}"#).unwrap();
        assert!(old.noise_isolation);
        let saved: MediaOptions = serde_json::from_str(r#"{"game_volume":0.5}"#).unwrap();
        assert_eq!(saved.noise_isolation, None);
        let mut room = old.clone();
        room.apply_media(saved);
        room.noise_isolation = false;
        let diff = room.media_overrides(&old);
        assert_eq!(diff.noise_isolation, Some(false));
        let mut reopened = old.clone();
        reopened.apply_media(serde_json::from_str(&serde_json::to_string(&diff).unwrap()).unwrap());
        assert!(!reopened.noise_isolation);
        assert_eq!(reopened.microphone, "USB");
        assert_eq!(reopened.game_volume, 0.5);
        reopened.noise_isolation = true;
        assert_eq!(reopened.media_overrides(&old).noise_isolation, None);
        let mut new_defaults = old.clone();
        new_defaults.noise_isolation = false;
        reopened.inherit_media(&old, &new_defaults);
        assert!(!reopened.noise_isolation);
    }

    #[test]
    fn home_edits_reach_idle_rooms_without_changing_their_identity() {
        let base = Settings::default();
        let mut room = base.clone();
        room.profile.name = "Alias".into();
        room.output = "headphones".into();
        let updated = Settings {
            microphone: "headset".into(),
            output: "speakers".into(),
            ..base.clone()
        };
        room.inherit_media(&base, &updated);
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
