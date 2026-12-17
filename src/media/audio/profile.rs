//! Local voice preferences, never sent to other participants.
use super::Processing;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoiceMode {
    Focused,
    Direct,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "SavedVoice")]
pub struct VoiceProfile {
    pub mode: VoiceMode,
    custom: Processing,
}

// Both the application preferences and the per-server overrides used a
// single boolean through 1.6. Keep opted-out microphones unprocessed.
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum SavedVoice {
    Legacy(bool),
    Current { mode: VoiceMode, custom: Processing },
}

impl From<SavedVoice> for VoiceProfile {
    fn from(value: SavedVoice) -> Self {
        match value {
            SavedVoice::Legacy(true) => Self::default(),
            SavedVoice::Legacy(false) => Self {
                mode: VoiceMode::Direct,
                ..Self::default()
            },
            SavedVoice::Current { mode, custom } => Self { mode, custom },
        }
    }
}

impl Default for VoiceProfile {
    fn default() -> Self {
        Self {
            mode: VoiceMode::Focused,
            custom: Processing::FOCUSED,
        }
    }
}

impl VoiceProfile {
    pub fn processing(self) -> Processing {
        match self.mode {
            VoiceMode::Focused => Processing::FOCUSED,
            VoiceMode::Direct => Processing::DIRECT,
            VoiceMode::Custom => self.custom,
        }
    }

    pub fn edit(&mut self, settings: Processing) {
        if self.processing() != settings {
            self.mode = VoiceMode::Custom;
            self.custom = settings;
        }
    }

    pub fn set_isolation(&mut self, isolation: bool) {
        self.edit(Processing {
            isolation,
            ..self.processing()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_keep_the_last_custom_choice_and_quick_controls_change_only_one_effect() {
        let mut profile = VoiceProfile::default();
        assert_eq!(profile.processing(), Processing::FOCUSED);
        profile.set_isolation(true);
        assert_eq!(profile.mode, VoiceMode::Focused);
        profile.set_isolation(false);
        let custom = Processing {
            isolation: false,
            ..Processing::FOCUSED
        };
        assert_eq!(profile.mode, VoiceMode::Custom);
        assert_eq!(profile.processing(), custom);
        profile.mode = VoiceMode::Direct;
        assert_eq!(profile.processing(), Processing::DIRECT);
        let json = serde_json::to_string(&profile).unwrap();
        let mut profile: VoiceProfile = serde_json::from_str(&json).unwrap();
        profile.mode = VoiceMode::Custom;
        assert_eq!(profile.processing(), custom);
        profile.mode = VoiceMode::Direct;
        profile.set_isolation(true);
        assert_eq!(
            profile.processing(),
            Processing {
                isolation: true,
                ..Processing::DIRECT
            }
        );
    }
}
