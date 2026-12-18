//! Private soundboard playback. Exactly one render generation may advance a
//! cursor, even if the output is being reopened during a rapid pause/resume.
use super::*;
use peer_rooms::soundboard::Clip;

#[derive(Default)]
struct Cursor {
    at: usize,
    generation: u64,
    playing: bool,
}
struct Recording {
    samples: Box<[[i16; 2]]>,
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
}

impl Audition {
    pub fn decode(clip: &Clip) -> Result<Self> {
        let samples = clip.decode()?.into_boxed_slice();
        let mut envelope = [0f32; 96];
        for (i, p) in samples.iter().enumerate() {
            let bin = i * envelope.len() / samples.len();
            let amp = p[0].unsigned_abs().max(p[1].unsigned_abs());
            envelope[bin] = envelope[bin].max(f32::from(amp));
        }
        let peak = envelope.iter().copied().fold(1f32, f32::max);
        Ok(Self {
            recording: Arc::new(Recording {
                samples,
                cursor: Mutex::default(),
            }),
            envelope: envelope.map(|x| (x / peak).sqrt()),
        })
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
    pub fn play(&self) -> Playback {
        let mut cursor = self.recording.cursor.lock();
        if cursor.at == self.recording.samples.len() {
            cursor.at = 0;
        }
        cursor.generation = cursor.generation.wrapping_add(1);
        cursor.playing = true;
        Playback {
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
