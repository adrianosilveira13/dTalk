//! Local rendering for previews and call effects. Exactly one render generation may advance a
//! cursor, even if the output is being reopened during a rapid pause/resume.
use super::*;
use peer_rooms::soundboard::Clip;

struct Cursor {
    gain: f32,
    at: usize,
    generation: u64,
    playing: bool,
}
impl Default for Cursor {
    fn default() -> Self {
        Self {
            at: 0,
            generation: 0,
            playing: false,
            gain: 1.,
        }
    }
}

struct Recording {
    samples: Arc<[[i16; 2]]>,
    cursor: Mutex<Cursor>,
}

/// UI-owned. Dropping a selection cancels all pending render requests.
pub struct Audition {
    recording: Arc<Recording>,
    pub envelope: [f32; 96],
}

/// Exclusive ticket passed to the output mixer. Dropping it on failure
/// leaves the selection paused at its last audible position.
pub struct Playback {
    recording: Arc<Recording>,
    generation: u64,
    pub(super) shared: bool,
}

impl Audition {
    pub fn decode(clip: &Clip) -> Result<Self> {
        Self::from_pcm(clip.decode()?)
    }
    pub fn from_pcm(samples: Vec<[i16; 2]>) -> Result<Self> {
        ensure!(
            (1..=60 * RATE).contains(&samples.len()),
            "Áudio incompleto."
        );
        let mut envelope = [0f32; 96];
        for (i, p) in samples.iter().enumerate() {
            let bin = i * envelope.len() / samples.len();
            let amp = p[0].unsigned_abs().max(p[1].unsigned_abs());
            envelope[bin] = envelope[bin].max(f32::from(amp));
        }
        let peak = envelope.iter().copied().fold(1f32, f32::max);
        Ok(Self {
            recording: Arc::new(Recording {
                samples: samples.into(),
                cursor: Mutex::default(),
            }),
            envelope: envelope.map(|x| (x / peak).sqrt()),
        })
    }
    /// Reuse decoded PCM, with a fresh cursor for every overlapping trigger.
    pub fn independent(&self) -> Self {
        Self {
            recording: Arc::new(Recording {
                samples: self.recording.samples.clone(),
                cursor: Mutex::default(),
            }),
            envelope: self.envelope,
        }
    }
    pub fn finished(&self) -> bool {
        self.position() == self.recording.samples.len()
    }
    pub fn position(&self) -> usize {
        self.recording.cursor.lock().at
    }
    pub fn playing(&self) -> bool {
        self.recording.cursor.lock().playing
    }
    pub fn seek(&self, fraction: f32) {
        let n = self.recording.samples.len();
        self.recording.cursor.lock().at =
            ((fraction.clamp(0., 1.) * n as f32).round() as usize).min(n - 1);
    }
    pub fn pause(&self) {
        self.recording.cursor.lock().playing = false;
    }
    pub fn set_gain(&self, gain: f32) {
        self.recording.cursor.lock().gain = if gain.is_finite() {
            gain.clamp(0., 4.)
        } else {
            0.
        };
    }
    pub fn play(&self) -> Playback {
        self.start(false)
    }
    pub fn effect(&self) -> Playback {
        self.start(true)
    }
    fn start(&self, shared: bool) -> Playback {
        let mut cursor = self.recording.cursor.lock();
        if cursor.at == self.recording.samples.len() {
            cursor.at = 0;
        }
        cursor.generation = cursor.generation.wrapping_add(1);
        cursor.playing = true;
        Playback {
            shared,
            generation: cursor.generation,
            recording: self.recording.clone(),
        }
    }
}

impl Drop for Audition {
    fn drop(&mut self) {
        self.pause();
    }
}

impl Playback {
    pub(super) fn active(&self) -> bool {
        let pos = self.recording.cursor.lock();
        pos.generation == self.generation && pos.playing
    }
    pub(super) fn mix(&self, output: &mut [[f32; 2]], gain: f32) -> bool {
        let mut pos = self.recording.cursor.lock();
        if !pos.playing || pos.generation != self.generation {
            return false;
        }
        let gain = gain * pos.gain;
        let remaining = &self.recording.samples[pos.at..];
        for (out, input) in output.iter_mut().zip(remaining) {
            out[0] += input[0] as f32 * (gain / 32768.);
            out[1] += input[1] as f32 * (gain / 32768.);
        }
        pos.at += remaining.len().min(output.len());
        pos.playing = pos.at < self.recording.samples.len();
        pos.playing
    }
}
impl Drop for Playback {
    fn drop(&mut self) {
        let mut pos = self.recording.cursor.lock();
        if pos.generation == self.generation {
            pos.playing = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Needs Windows audio output. Every sample is silenced before writing."]
    fn wasapi_soundboard_tracks_output_and_reaches_the_echo_reference() -> Result<()> {
        let clip = Clip::encode(&[[8600, -5800]; RATE / 4])?;
        for level in [0., 0.5, 1.] {
            let audio = Audition::decode(&clip)?;
            let (tx, rx) = bounded(1);
            let mut stop = Some(tx);
            let mixer = Mutex::new(alerts::Mixer::default());
            let vol = Mutex::new(Volume::default().with_output(level));
            mixer.lock().audition(audio.play());
            let mut n = 0;
            play(
                "",
                &vol,
                &mixer,
                &AtomicU64::new(0),
                rx,
                |mix| {
                    for output in mix {
                        let expected = audio
                            .recording
                            .samples
                            .get(n)
                            .copied()
                            .unwrap_or_default()
                            .map(|v| v as f32 * (level / 32768.));
                        assert_eq!(*output, expected);
                        *output = [0.; 2];
                        n += 1;
                    }
                    if n >= audio.recording.samples.len() {
                        stop.take();
                    }
                },
                || {},
            )?;
            assert!(audio.finished());
            assert!(!mixer.lock().playing());
        }
        Ok(())
    }

    #[test]
    fn live_effect_levels_leave_private_previews_and_speech_independent() -> Result<()> {
        let clip = Clip::encode(&[[8100, -4200]; RATE / 3])?;
        let effect = Audition::decode(&clip)?;
        let preview = Audition::decode(&clip)?;
        let mut mixer = alerts::Mixer::default();
        effect.set_gain(0.25);
        preview.set_gain(0.5);
        mixer.audition(preview.play());
        mixer.audition(effect.effect());
        let speech = [0.1, -0.15];
        let mut output = [[0.; 2]; FRAMES];
        for (i, (level, expected)) in [(0.25, 0.75), (0., 0.5), (1.5, 2.), (f32::NAN, 0.5)]
            .into_iter()
            .enumerate()
        {
            effect.set_gain(level);
            output.fill(speech);
            mixer.mix(&mut output, 0.5);
            for (sample, pair) in output.iter().zip(&effect.recording.samples[i * FRAMES..]) {
                for ch in 0..2 {
                    let target = speech[ch] + f32::from(pair[ch]) * (0.5 * expected / 32768.);
                    assert!((sample[ch] - target).abs() < 0.00001);
                }
            }
        }
        effect.pause();
        assert!(mixer.playing());
        preview.pause();
        assert!(!mixer.playing());
        Ok(())
    }

    #[test]
    fn rapid_repeats_share_pcm_and_keep_independent_positions() -> Result<()> {
        let clip_a = Clip::encode(&[[5100, -3200]; RATE / 3])?;
        let clip_b = Clip::encode(&[[-900, 2800]; RATE / 3])?;
        let a = Audition::decode(&clip_a)?;
        let b = Audition::decode(&clip_b)?;
        let mut mixer = alerts::Mixer::default();
        let mut live = Vec::new();
        for source in [&a, &a, &b, &a] {
            let next = source.independent();
            assert!(Arc::ptr_eq(
                &source.recording.samples,
                &next.recording.samples
            ));
            assert!(!Arc::ptr_eq(&source.recording, &next.recording));
            assert_eq!(next.position(), 0);
            mixer.audition(next.effect());
            live.push(next);
            let mut output = [[0.; 2]; FRAMES];
            mixer.mix(&mut output, 0.5);
            for (i, sound) in live.iter().enumerate() {
                assert_eq!(sound.position(), (live.len() - i) * FRAMES);
            }
            for (i, frame) in output.iter().enumerate() {
                for (ch, sample) in frame.iter().enumerate() {
                    let sum: f32 = live
                        .iter()
                        .map(|s| {
                            f32::from(s.recording.samples[s.position() - FRAMES + i][ch]) * 0.5
                                / 32768.
                        })
                        .sum();
                    assert!((sample - sum).abs() < 1e-5);
                }
            }
        }
        live[2].pause();
        let mut tail = vec![[0.; 2]; RATE / 3 + 101];
        mixer.mix(&mut tail, 1.);
        assert_eq!(live[2].position(), 2 * FRAMES);
        assert!(live[0].finished() && live[1].finished() && live[3].finished());
        assert!(!mixer.playing());
        Ok(())
    }

    #[test]
    fn one_speech_peak_does_not_suppress_the_rest_of_the_effect() -> Result<()> {
        let effect = Audition::decode(&Clip::encode(&[[8100, -4200]; RATE / 3])?)?;
        let mut mixer = alerts::Mixer::default();
        mixer.audition(effect.effect());
        let mut output = [[0.; 2]; FRAMES];
        for offset in [0, FRAMES] {
            output.fill([0.; 2]);
            let peak = FRAMES / 2;
            let value = f32::from(effect.recording.samples[offset + peak][0]);
            assert_ne!(value, 0.);
            output[peak][0] = value.signum();
            mixer.mix(&mut output, 1.);
            assert_eq!(output[peak][0], value.signum());
            for (i, sample) in output.iter().enumerate() {
                if i != peak {
                    let original =
                        effect.recording.samples[offset + i].map(|v| f32::from(v) / 32768.);
                    assert_eq!(*sample, original);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn repeated_loud_effects_do_not_overflow_the_output_or_cut_the_voice() -> Result<()> {
        let sound = Audition::decode(&Clip::encode(&[[24000, -22300]; RATE / 3])?)?;
        let mut mixer = alerts::Mixer::default();
        let speech = [0.31, -0.22];
        for _ in 0..3 {
            let active: Vec<_> = (0..64).map(|_| sound.independent()).collect();
            for audio in &active {
                audio.set_gain(4.);
                mixer.audition(audio.effect());
            }
            let mut block = vec![speech; RATE / 3 + 23];
            mixer.mix(&mut block, 1.);
            assert!(
                block
                    .iter()
                    .flatten()
                    .all(|s| s.is_finite() && s.abs() <= 1.)
            );
            assert!(block.iter().any(|s| *s != speech));
            assert_eq!(block.last(), Some(&speech));
            assert!(active.iter().all(|a| a.finished()));
            assert!(!mixer.playing());
        }
        Ok(())
    }

    #[test]
    fn pausing_resuming_seeking_and_switching_have_one_local_cursor() -> Result<()> {
        let clip = Clip::encode(&[[2000, -4000]; RATE])?;
        let mut mixer = alerts::Mixer::default();
        let first = Audition::decode(&clip)?;
        let second = Audition::decode(&clip)?;
        let mut output = [[0.; 2]; FRAMES];
        mixer.audition(first.play());
        mixer.mix(&mut output, 1.);
        assert!(output.iter().any(|p| p[0] != 0.));
        first.pause();
        let offset = first.position();
        assert_eq!(offset, FRAMES);
        output.fill([0.; 2]);
        mixer.mix(&mut output, 1.);
        assert!(output.iter().all(|a| *a == [0.; 2]));
        assert_eq!(first.position(), offset);
        let late = first.play();
        first.pause();
        mixer.audition(first.play());
        drop(late);
        mixer.mix(&mut output, 1.);
        assert_eq!(first.position(), offset + FRAMES);
        mixer.audition(second.play());
        assert!(!first.playing());
        assert_eq!(second.position(), 0);
        output.fill([0.; 2]);
        mixer.mix(&mut output, 0.);
        assert!(output.iter().all(|a| *a == [0.; 2]));
        assert_eq!(second.position(), FRAMES);
        second.pause();
        assert!(!mixer.playing());
        drop(first);
        let first = Audition::decode(&clip)?;
        mixer.audition(first.play());
        assert_eq!(first.position(), 0);
        first.seek(0.5);
        assert_eq!(first.position(), RATE / 2);
        first.seek(1.);
        mixer.mix(&mut output, 1.);
        assert!(!first.playing());
        assert_eq!(first.position(), RATE);
        mixer.audition(first.play());
        assert_eq!(first.position(), 0);
        drop(first);
        assert!(!mixer.playing());
        Ok(())
    }
}
