//! Local playback only. The mixer owns read cursors into immutable, bundled
//! recordings. It has no packet encoder, microphone or network sender.
use super::RATE;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, sync::LazyLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sound {
    Join,
    PeerJoined,
    PeerLeft,
    MicOn,
    MicOff,
    StreamStarted,
    StreamEnded,
    Message,
}

impl Sound {
    pub const ALL: [Self; 8] = [
        Self::Join,
        Self::PeerJoined,
        Self::PeerLeft,
        Self::MicOn,
        Self::MicOff,
        Self::StreamStarted,
        Self::StreamEnded,
        Self::Message,
    ];

    fn recording(self) -> &'static [u8] {
        match self {
            Self::Join => include_bytes!("../../../assets/sounds/channeljoin.mp3"),
            Self::PeerJoined => include_bytes!("../../../assets/sounds/conected.mp3"),
            Self::PeerLeft => include_bytes!("../../../assets/sounds/disconnect.mp3"),
            Self::MicOn => include_bytes!("../../../assets/sounds/microphone_on.mp3"),
            Self::MicOff => include_bytes!("../../../assets/sounds/microphone_off.mp3"),
            Self::StreamStarted => include_bytes!("../../../assets/sounds/streamopenning.mp3"),
            Self::StreamEnded => include_bytes!("../../../assets/sounds/streamclossing.mp3"),
            Self::Message => include_bytes!("../../../assets/sounds/private_message.mp3"),
        }
    }

    fn decode(self) -> Box<[[f32; 2]]> {
        let clip = nanomp3::decode_all::<f32>(self.recording());
        if clip.channels != Some(nanomp3::Channels::Stereo)
            || clip.sample_rate != RATE as u32
            || clip.format_changed
        {
            return Box::default();
        }
        clip.samples.as_chunks::<2>().0.into()
    }
}

// Decode once per process, before starting WASAPI, never from a render callback.
type Clip = Box<[[f32; 2]]>;
static CLIPS: LazyLock<[Clip; Sound::ALL.len()]> = LazyLock::new(|| Sound::ALL.map(Sound::decode));

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundSettings {
    pub volume: f32,
    disabled: BTreeSet<Sound>,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            volume: 0.5,
            disabled: BTreeSet::new(),
        }
    }
}

impl SoundSettings {
    pub fn enabled(&self, cue: Sound) -> bool {
        !self.disabled.contains(&cue)
    }

    pub fn set_enabled(&mut self, cue: Sound, enabled: bool) {
        if enabled {
            self.disabled.remove(&cue);
        } else {
            self.disabled.insert(cue);
        }
    }
}

#[derive(Default)]
pub(super) struct Mixer {
    volume: f32,
    positions: [Option<usize>; Sound::ALL.len()],
    preview: Option<super::Playback>,
    effects: Vec<super::Playback>,
    reduction: f32,
}

impl Mixer {
    pub fn prepare() {
        LazyLock::force(&CLIPS);
    }

    pub fn configure(&mut self, prefs: &SoundSettings) {
        self.volume = prefs.volume.clamp(0., 1.);
        for cue in Sound::ALL {
            if self.volume == 0. || !prefs.enabled(cue) {
                self.positions[cue as usize] = None;
            }
        }
    }

    pub fn start(&mut self, cue: Sound, volume: f32) {
        // Rapid key presses must not build up a queue or leave the opposite
        // state playing. Each sound can occupy at most one slot.
        use Sound::*;
        match cue {
            MicOn => self.positions[MicOff as usize] = None,
            MicOff => self.positions[MicOn as usize] = None,
            StreamStarted => self.positions[StreamEnded as usize] = None,
            StreamEnded => self.positions[StreamStarted as usize] = None,
            _ => {}
        }
        self.volume = volume.clamp(0., 1.);
        self.positions[cue as usize] = Some(0);
    }

    pub fn audition(&mut self, playback: super::Playback) {
        if playback.active() {
            if playback.shared {
                self.effects.push(playback);
            } else {
                self.preview = Some(playback);
            }
        }
    }

    pub fn playing(&self) -> bool {
        self.preview.as_ref().is_some_and(super::Playback::active)
            || self.effects.iter().any(super::Playback::active)
            || self.positions.iter().any(Option::is_some)
    }

    pub fn mix(&mut self, mix: &mut [[f32; 2]], preview_gain: f32) {
        if self
            .preview
            .as_ref()
            .is_some_and(|p| !p.mix(mix, preview_gain))
        {
            self.preview = None;
        }
        for (index, position) in self.positions.iter_mut().enumerate() {
            let Some(offset) = *position else { continue };
            let remaining = &CLIPS[index][offset..];
            for (out, sample) in mix.iter_mut().zip(remaining) {
                out[0] += sample[0] * self.volume;
                out[1] += sample[1] * self.volume;
            }
            *position = (remaining.len() > mix.len()).then_some(offset + mix.len());
        }
        // Sum all simultaneous playbacks on a separate bus. Keep the voice,
        // alerts and the private preview intact when the sum needs headroom.
        for output in mix.chunks_mut(super::FRAMES) {
            if self.effects.is_empty() {
                self.reduction = 0.;
                break;
            }
            let mut scratch = [[0.; 2]; super::FRAMES];
            let bus = &mut scratch[..output.len()];
            self.effects.retain(|p| p.mix(bus, preview_gain));
            // Only the effects' peak controls the release envelope. A single
            // loud speech sample must not mute a whole block of effects.
            let peak = bus.iter().flatten().fold(0.94_f32, |p, v| p.max(v.abs()));
            let gain = (1. - self.reduction * 0.90).min(0.94 / peak);
            let start = (1. - self.reduction).min(gain);
            let step = (gain - start) / output.len() as f32;
            self.reduction = if self.effects.is_empty() {
                0.
            } else {
                1. - gain
            };
            for (i, (base, add)) in output.iter_mut().zip(bus.iter()).enumerate() {
                // Keep the stereo image and leave all speech samples intact.
                let mut scale = start + step * (i + 1) as f32;
                for (&sample, &effect) in base.iter().zip(add) {
                    if effect != 0. {
                        let margin = (0.99 - sample * effect.signum()).max(0.);
                        scale = scale.min(margin / effect.abs());
                    }
                }
                for (sample, &effect) in base.iter_mut().zip(add) {
                    *sample += effect * scale;
                }
            }
        }
    }
}

/// The home page has no session or live microphone. Keep its preview local
/// and drop the playback endpoint as soon as the sample or the dialog ends.
pub struct SoundPreview {
    output: super::Output,
    events: super::Receiver<super::Event>,
}

impl SoundPreview {
    pub fn start(device: String, cue: Sound, volume: f32) -> Self {
        let (tx, events) = super::bounded(2);
        let output = super::Output::start(device, Default::default(), tx, Default::default());
        output.alert(cue, volume);
        Self { output, events }
    }

    pub fn playing(&self, prefs: &SoundSettings) -> anyhow::Result<bool> {
        for event in self.events.try_iter() {
            if matches!(event, super::Event::OutputError { .. }) {
                anyhow::bail!(
                    "Saída indisponível. Reconecte o dispositivo ou escolha outra saída."
                );
            }
        }
        self.output.configure_alerts(prefs);
        Ok(self.output.playing_alert())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eight_embedded_recordings_decode_in_order_and_play_once() {
        Mixer::prepare();
        // Stereo frame counts after trimming encoder delay and padding.
        let lengths = [71040, 71040, 96000, 23352, 23352, 96000, 23352, 48000];
        for (index, sound) in Sound::ALL.into_iter().enumerate() {
            assert_eq!(sound as usize, index);
            let clip = &CLIPS[index];
            assert_eq!(clip.len(), lengths[index], "{sound:?}");
            assert!(clip.iter().flatten().all(|x| x.is_finite()));
            assert!(clip.iter().flatten().any(|x| x.abs() > 0.1));
            // Both sides of a join use the same chime, with independent controls.
            if sound == Sound::PeerJoined {
                assert_eq!(clip, &CLIPS[Sound::Join as usize]);
            } else {
                assert!(!CLIPS[..index].contains(clip), "{sound:?}");
            }
            let mut mixer = Mixer::default();
            mixer.start(sound, 0.25);
            let mut output = vec![[0.; 2]; clip.len() + 777];
            for chunk in output.chunks_mut(511) {
                mixer.mix(chunk, 1.);
            }
            assert!(!mixer.playing());
            for (frame, expected) in output.iter().zip(clip.iter()) {
                assert_eq!(*frame, expected.map(|x| x * 0.25));
            }
            assert!(output[clip.len()..].iter().flatten().all(|&x| x == 0.));
        }
    }

    #[test]
    #[ignore = "Needs audio output. The test silences every frame before writing it."]
    fn wasapi_alerts_reach_the_echo_reference_with_the_call_at_zero() {
        use super::super::{Mutex, Volume, bounded, play};
        Mixer::prepare();
        let volume = Mutex::new(Volume::default().with_output(0.));
        let alerts = Mutex::new(Mixer::default());
        for sound in Sound::ALL {
            let (tx, rx) = bounded(1);
            let mut sender = Some(tx);
            let mut remaining = CLIPS[sound as usize].as_ref();
            let mut peak = 0.0_f32;
            alerts.lock().start(sound, 0.5);
            play(
                "",
                &volume,
                &alerts,
                &std::sync::atomic::AtomicU64::new(0),
                rx,
                |mix| {
                    for frame in mix {
                        let expected = if let Some((first, rest)) = remaining.split_first() {
                            remaining = rest;
                            first.map(|v| v * 0.5)
                        } else {
                            [0.; 2]
                        };
                        assert_eq!(*frame, expected);
                        peak = peak.max(frame[0].abs()).max(frame[1].abs());
                        *frame = [0.; 2];
                    }
                    if remaining.is_empty() {
                        sender.take();
                    }
                },
                || {},
            )
            .unwrap();
            assert!(!alerts.lock().playing());
            assert!(peak > 0.05);
            eprintln!("{sound:?} played, peak {peak:.3}");
        }
    }

    #[test]
    fn controls_stop_current_alerts_without_muting_the_other_tracks() {
        let mut prefs = SoundSettings::default();
        let mut mix = Mixer::default();
        mix.start(Sound::MicOn, 0.5);
        mix.start(Sound::MicOff, 0.5);
        assert_eq!(mix.positions[Sound::MicOn as usize], None);
        prefs.set_enabled(Sound::MicOff, false);
        mix.configure(&prefs);
        assert!(!mix.playing());
        for cue in Sound::ALL {
            assert_eq!(prefs.enabled(cue), cue != Sound::MicOff);
        }
        mix.start(Sound::Join, 0.5);
        prefs.volume = 0.;
        mix.configure(&prefs);
        let mut speech = [[0.1, -0.25]; 480];
        mix.mix(&mut speech, 1.);
        assert!(speech.iter().all(|&v| v == [0.1, -0.25]));
        assert!(!mix.playing());
    }
}
