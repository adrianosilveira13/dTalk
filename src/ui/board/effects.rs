//! One playhead per participant in each room. Simultaneous plays of one revision
//! share a single cache read and one decoded sample buffer.
use super::*;
use board_api::Effect;
use std::{collections::hash_map::Entry, thread};

const MAX_AGE: Duration = Duration::from_secs(2);
// Limit concurrent work on different recordings, never the number of
// participants playing a loaded clip.
const DECODERS: usize = 4;

#[derive(Default)]
pub(in crate::ui) struct CallEffects {
    tracks: HashMap<SoundId, Track>,
}
struct Track {
    source: Source,
    voices: Vec<Voice>,
}
struct Voice {
    event: Effect,
    paused: bool,
    audio: Option<audio::Audition>,
}
enum Source {
    Read(Reply),
    Decode(crossbeam_channel::Receiver<Result<audio::Audition>>),
    Loaded(Box<audio::Audition>),
}

impl Track {
    fn new(reply: Reply) -> Self {
        Self {
            source: Source::Read(reply),
            voices: vec![],
        }
    }

    fn prepare(&mut self, decoders: &mut usize, mesh: &peer_rooms::Controller) -> bool {
        match &self.source {
            Source::Read(reply) if *decoders < DECODERS => match received(reply) {
                Some(Ok(Some(clip))) => {
                    let (send, recv) = crossbeam_channel::bounded(1);
                    if thread::Builder::new()
                        .name("manga-call-effect".into())
                        .spawn(move || {
                            let _ = send.send(audio::Audition::decode(&clip));
                        })
                        .is_err()
                    {
                        return false;
                    }
                    *decoders += 1;
                    self.source = Source::Decode(recv);
                }
                Some(_) => {
                    // Do not turn a call action into a download or a delayed play.
                    let _ = mesh.request(peer_rooms::Command::RescanSounds);
                    return false;
                }
                None => {}
            },
            Source::Decode(rx) => match rx.try_recv() {
                Ok(Ok(audio)) => {
                    *decoders = decoders.saturating_sub(1);
                    self.source = Source::Loaded(Box::new(audio));
                }
                Err(crossbeam_channel::TryRecvError::Empty) => {}
                _ => return false,
            },
            _ => {}
        }
        true
    }
    fn control(&mut self, event: Effect, mut resume: impl FnMut(audio::Playback)) {
        let paused = event.action == EffectAction::Pause;
        for voice in &mut self.voices {
            if voice.event.sender != event.sender
                || voice.event.room != event.room
                || voice.event.sound != event.sound
                || event.received < voice.event.received
                || voice.paused == paused
            {
                continue;
            }
            if let Some(audio) = &voice.audio {
                if audio.finished() {
                    continue;
                }
                if paused {
                    audio.pause();
                } else {
                    resume(audio.effect());
                }
            }
            voice.paused = paused;
        }
    }
}

#[derive(Default)]
pub(super) struct Activity {
    pub playing: usize,
    pub mine: usize,
    pub held: usize,
}

impl Activity {
    pub fn paused(&self) -> Option<bool> {
        (self.mine > 0).then_some(self.mine == self.held)
    }
}

impl CallEffects {
    // The reliable channel is ordered per sender. Cancel even a paused or
    // decoding voice before looking up the new clip. Dropping Audition stops
    // its mixer handle, leaving other senders and private previews alone.
    fn replace_sender(&mut self, event: &Effect) {
        for track in self.tracks.values_mut() {
            track
                .voices
                .retain(|v| v.event.sender != event.sender || v.event.room != event.room);
        }
    }

    /// Count the live mixer rather than the history of trigger messages.
    /// A peer's play is audible but never belongs to my transport buttons.
    pub(super) fn activity(
        &self,
        id: SoundId,
        sender: peer_rooms::PublicKey,
        room: Uid,
    ) -> Activity {
        let mut state = Activity::default();
        if let Some(track) = self.tracks.get(&id) {
            for v in &track.voices {
                if v.event.room != room {
                    continue;
                }
                if v.event.sender == sender {
                    state.mine += 1;
                    state.held += usize::from(v.paused);
                }
                if !v.paused && v.audio.as_ref().is_some_and(audio::Audition::playing) {
                    state.playing += 1;
                }
            }
        }
        state
    }
}

impl App {
    pub(in crate::ui) fn set_effect_mute(&mut self, key: peer_rooms::PublicKey, muted: bool) {
        if muted {
            self.overrides.board.muted.insert(key);
            self.effects.tracks.retain(|_, track| {
                track.voices.retain(|v| v.event.sender != key);
                !track.voices.is_empty()
            });
        } else {
            self.overrides.board.muted.remove(&key);
        }
        self.save_prefs();
    }

    fn allows_effect(&self, event: &Effect, view: &View) -> bool {
        let sender = peer_rooms::short_id(view.info.server, event.sender);
        self.voice == event.room
            && !self.overrides.board.muted.contains(&event.sender)
            && (event.sender == view.info.server || view.soundboard.permissions.broadcast)
            && self.person(sender).is_some_and(|p| p.room == self.voice)
    }

    pub(in crate::ui) fn poll_effects(&mut self, ctx: &Context) {
        let Some(mesh) = self.mesh.as_ref() else {
            self.effects.tracks.clear();
            return;
        };
        if self.voice == 0 || self.deaf() {
            self.effects.tracks.clear();
            mesh.effects.try_iter().for_each(drop);
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(30));
        if self.effects.tracks.is_empty() && mesh.effects.is_empty() {
            return;
        }
        let view = mesh.view();
        let mut effects = std::mem::take(&mut self.effects);
        // Snapshot the count so a steady stream of triggers cannot starve egui.
        for event in mesh.effects.try_iter().take(mesh.effects.len()) {
            #[cfg(debug_assertions)]
            if event.action == EffectAction::Play {
                self.checks.triggers += 1;
            }
            let sound = view.soundboard.find(event.sound);
            if event.received.elapsed() > MAX_AGE
                || !self.allows_effect(&event, &view)
                || sound.is_none()
            {
                continue;
            }
            if event.action != EffectAction::Play {
                // Transport controls are idempotent and never create a new
                // playback, including for late arrivals or missing copies.
                if let Some(track) = effects.tracks.get_mut(&event.sound) {
                    track.control(event, |playback| self.act(Action::Audition(playback)));
                }
                continue;
            }
            effects.replace_sender(&event);
            if event.sender != view.device && self.overrides.board.gain(sound) <= 0. {
                continue;
            }
            let track = match effects.tracks.entry(event.sound) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    let Ok(reply) = mesh.soundboard(Request::Local(event.sound)) else {
                        continue;
                    };
                    entry.insert(Track::new(reply))
                }
            };
            track.voices.push(Voice {
                event,
                paused: false,
                audio: None,
            });
        }
        let mut decoders = effects
            .tracks
            .values()
            .filter(|track| matches!(track.source, Source::Decode(_)))
            .count();
        effects.tracks.retain(|id, track| {
            let Some(sound) = view.soundboard.find(*id) else {
                return false;
            };
            let gain = self.overrides.board.gain(Some(sound));
            track.voices.retain(|voice| {
                if voice.event.sound != sound.id || !self.allows_effect(&voice.event, &view) {
                    return false;
                }
                if let Some(audio) = &voice.audio {
                    audio.set_gain(gain);
                    (audio.playing() || voice.paused) && !audio.finished()
                } else {
                    voice.event.received.elapsed() <= MAX_AGE
                        && (voice.event.sender == view.device || gain > 0.)
                }
            });
            if track.voices.is_empty() || !track.prepare(&mut decoders, mesh) {
                return false;
            }
            if let Source::Loaded(source) = &track.source {
                for voice in track.voices.iter_mut().filter(|v| v.audio.is_none()) {
                    let audio = source.independent();
                    audio.set_gain(gain);
                    if !voice.paused {
                        self.act(Action::Audition(audio.effect()));
                    }
                    voice.audio = Some(audio);
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(4));
            }
            true
        });
        self.effects = effects;
    }
}

#[cfg(debug_assertions)]
impl CallEffects {
    pub(in crate::ui) fn playing(&self) -> usize {
        self.tracks
            .values()
            .flat_map(|track| &track.voices)
            .filter_map(|voice| voice.audio.as_ref())
            .filter(|audio| audio.playing() && audio.position() > 0)
            .count()
    }
    pub(in crate::ui) fn paused_count(&self) -> usize {
        self.tracks
            .values()
            .flat_map(|t| &t.voices)
            .filter(|v| v.paused)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn play(mix: &mut CallEffects, event: Effect) {
        mix.replace_sender(&event);
        mix.tracks
            .entry(event.sound)
            .or_insert_with(|| Track {
                source: Source::Decode(crossbeam_channel::bounded(1).1),
                voices: vec![],
            })
            .voices
            .push(Voice {
                event,
                paused: false,
                audio: None,
            });
    }
    #[test]
    fn newest_sound_replaces_only_its_sender_even_while_paused() {
        let key = |n| {
            peer_rooms::PublicKey::from_bytes(
                &ed25519_dalek::SigningKey::from_bytes(&[n; 32])
                    .verifying_key()
                    .to_bytes(),
            )
            .unwrap()
        };
        let a = key(1);
        let b = key(2);
        let id = SoundId {
            author: b,
            slot: 0,
            revision: 1,
        };
        let other = SoundId { slot: 1, ..id };
        let event = Effect {
            sender: a,
            room: 1,
            sound: id,
            action: EffectAction::Play,
            received: Instant::now(),
        };
        let pause = Effect {
            action: EffectAction::Pause,
            ..event
        };
        let mut mix = CallEffects::default();
        play(&mut mix, Effect { sender: b, ..event });
        for _ in 0..20 {
            play(&mut mix, event);
        }
        assert_eq!(mix.tracks[&id].voices.len(), 2);
        mix.tracks
            .get_mut(&id)
            .unwrap()
            .control(pause, |_| unreachable!());
        assert_eq!(mix.activity(id, a, 1).paused(), Some(true));
        assert_eq!(mix.activity(id, b, 1).paused(), Some(false));
        play(
            &mut mix,
            Effect {
                sound: other,
                ..event
            },
        );
        assert_eq!(mix.activity(id, a, 1).mine, 0);
        assert_eq!(mix.activity(other, a, 1).mine, 1);
        let latest = Effect {
            received: event.received + Duration::from_millis(30),
            ..event
        };
        play(&mut mix, latest);
        assert_eq!(mix.activity(other, a, 1).mine, 0);
        mix.tracks
            .get_mut(&id)
            .unwrap()
            .control(pause, |_| unreachable!());
        assert_eq!(mix.activity(id, a, 1).paused(), Some(false));
        let track = mix.tracks.get_mut(&id).unwrap();
        track.control(
            Effect {
                action: EffectAction::Pause,
                ..latest
            },
            |_| unreachable!(),
        );
        track.control(
            Effect {
                action: EffectAction::Resume,
                ..latest
            },
            |_| unreachable!(),
        );
        assert_eq!(mix.activity(id, a, 1).paused(), Some(false));
        assert_eq!(mix.activity(id, b, 1).mine, 1);
    }
}
