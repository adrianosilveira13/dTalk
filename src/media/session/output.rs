//! Output is lazy. Losing a pinned headset must never select another endpoint.
//! Reopen only when the user is listening and a new packet needs playback.
use super::*;

#[derive(Default)]
pub(super) struct Speakers {
    id: String,
    reference: audio::Reference,
    alerts: Option<audio::SoundSettings>,
    alerts_only: bool,
    #[cfg(test)]
    pub(super) test_sounds: Option<Sender<audio::Sound>>,
    active: Option<Output>,
    failed: Option<Instant>,
}

impl Speakers {
    pub fn new(reference: audio::Reference) -> Self {
        Self {
            reference,
            ..Default::default()
        }
    }

    pub fn select(&mut self, id: String) {
        if id != self.id {
            self.stop();
            self.id = id;
        }
        self.failed = None;
    }

    pub fn stop(&mut self) {
        self.active = None;
        self.failed = None;
    }

    pub fn clear_game(&self) {
        if let Some(output) = &self.active {
            output.clear_game();
        }
    }

    pub fn volume(&self, vol: Volume) {
        if let Some(out) = &self.active {
            out.volume(vol);
        }
    }

    pub fn configure_alerts(&mut self, prefs: audio::SoundSettings) {
        if let Some(out) = &self.active {
            out.configure_alerts(&prefs);
        }
        self.alerts = Some(prefs);
    }

    pub fn audition(&mut self, playback: audio::Playback, vol: Volume, tx: &Sender<audio::Event>) {
        if self.active.is_none() {
            self.alerts_only = true;
        }
        if let Some(out) = self.output(vol, tx) {
            out.audition(playback);
        }
    }

    pub fn alert(&mut self, cue: audio::Sound, vol: Volume, tx: &Sender<audio::Event>) {
        let Some(prefs) = &self.alerts else { return };
        if prefs.enabled(cue) && prefs.volume > 0. {
            #[cfg(test)]
            if let Some(tap) = &self.test_sounds {
                let _ = tap.send(cue);
                return;
            }
            if self.active.is_none() {
                self.alerts_only = true;
            }
            let volume = prefs.volume;
            if let Some(out) = self.output(vol, tx) {
                out.alert(cue, volume);
            }
        }
    }

    // A notification alone must not keep an endpoint open indefinitely.
    pub fn release_if_idle(&mut self) {
        if self.alerts_only && self.active.as_ref().is_some_and(|out| !out.playing_alert()) {
            self.active = None;
        }
    }

    pub fn play(&mut self, packet: Audio, gain: f32, vol: Volume, tx: &Sender<audio::Event>) {
        self.alerts_only = false;
        if let Some(out) = self.output(vol, tx) {
            out.push(packet, gain);
        }
    }

    fn output(&mut self, vol: Volume, tx: &Sender<audio::Event>) -> Option<&Output> {
        if self
            .failed
            .is_some_and(|t| t.elapsed() < Duration::from_secs(3))
        {
            return None;
        }
        Some(self.active.get_or_insert_with(|| {
            Output::start(self.id.clone(), vol, tx.clone(), self.reference.clone())
        }))
    }

    pub fn ready(&mut self, generation: u64) -> bool {
        self.active
            .as_ref()
            .is_some_and(|out| out.generation == generation)
            && self.failed.take().is_some()
    }

    pub fn failure(&mut self, generation: u64) -> bool {
        if !self
            .active
            .as_ref()
            .is_some_and(|out| out.generation == generation)
        {
            return false;
        }
        self.active = None;
        self.failed.replace(Instant::now()).is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_events_and_failed_endpoints_never_change_the_selected_output() {
        let mut speakers = Speakers::default();
        speakers.select("first".into());
        let (tx, rx) = bounded(4);
        let packet = || Audio::pcm(5, 0, vec![0; 960].into());
        let muted = Volume {
            preview: 0.,
            voice: 0.,
            game: 0.,
        };
        speakers.play(packet(), 0., muted, &tx);
        let previous = speakers.active.as_ref().unwrap().generation;
        speakers.select("second".into());
        speakers.play(packet(), 0., muted, &tx);
        let current = speakers.active.as_ref().unwrap().generation;
        assert!(!speakers.failure(previous));
        assert!(speakers.active.is_some());
        let mut errors = vec![];
        for _ in 0..2 {
            if let Ok(audio::Event::OutputError { generation }) =
                rx.recv_timeout(Duration::from_secs(4))
            {
                errors.push(generation);
            }
        }
        assert!(errors.contains(&previous) && errors.contains(&current));
        assert!(speakers.failure(current));
        speakers.play(packet(), 0., muted, &tx);
        assert!(speakers.active.is_none());
        speakers.failed = Some(Instant::now() - Duration::from_secs(4));
        speakers.play(packet(), 0., muted, &tx);
        assert_eq!(speakers.id, "second");
        let retry = speakers.active.as_ref().unwrap().generation;
        assert!(!speakers.ready(previous));
        assert!(speakers.failed.is_some());
        assert!(!speakers.failure(retry));
        speakers.stop();
        assert_eq!(speakers.id, "second");
    }
}
