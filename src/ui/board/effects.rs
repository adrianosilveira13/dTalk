//! Incoming effects use a cache-only read. Closing the library cancels
//! private previews but does not interrupt an explicitly played call sound.
use super::*;
use board_api::Effect;
use std::thread::{self, JoinHandle};

enum Stage {
    Read(Reply),
    Decode(JoinHandle<Result<audio::Audition>>),
    Playing(Box<audio::Audition>),
}
pub(in crate::ui) struct CallEffect {
    event: Effect,
    stage: Stage,
}

impl App {
    pub(in crate::ui) fn set_effect_mute(&mut self, key: peer_rooms::PublicKey, muted: bool) {
        if muted {
            self.overrides.board.muted.insert(key);
            if self.effect.as_ref().is_some_and(|e| e.event.sender == key) {
                self.effect = None;
            }
        } else {
            self.overrides.board.muted.remove(&key);
        }
        self.save_prefs();
    }
    fn allows_effect(&self, event: Effect, view: &View) -> bool {
        let sender = peer_rooms::short_id(view.info.server, event.sender);
        self.voice != 0
            && self.voice == event.room
            && !self.deaf()
            && !self.overrides.board.muted.contains(&event.sender)
            && (event.sender == view.info.server || view.soundboard.permissions.broadcast)
            && self.person(sender).is_some_and(|p| p.room == self.voice)
            && view.soundboard.find(event.sound).is_some()
    }

    pub(in crate::ui) fn poll_effects(&mut self, ctx: &Context) {
        let Some(mesh) = self.mesh.as_ref() else {
            self.effect = None;
            return;
        };
        if self.voice == 0 {
            self.effect = None;
            mesh.effects.try_iter().for_each(drop);
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(90));
        if self.effect.is_none() && mesh.effects.is_empty() {
            return;
        }
        let view = mesh.view();
        #[cfg(debug_assertions)]
        {
            self.checks.triggers += mesh.effects.len();
        }
        // Filter before replacing the current effect. A muted member cannot
        // interrupt a different member, even with the same library button.
        // Only an audible, admitted effect can start the receiver cooldown.
        // A muted user must not spend the next speaker's turn.
        let busy = self.effect.as_ref().is_some_and(|c| {
            self.allows_effect(c.event, &view)
                && c.event.received.elapsed() < Duration::from_millis(250)
        });
        if let Some(event) = mesh
            .effects
            .try_iter()
            .filter(|&e| {
                e.received.elapsed() < Duration::from_secs(2)
                    && (!busy || e.sender == view.device)
                    && self.allows_effect(e, &view)
                    && self.overrides.board.gain(view.soundboard.find(e.sound)) > 0.
            })
            .last()
            && let Ok(reply) = mesh.soundboard(Request::Local(event.sound))
        {
            self.effect = Some(CallEffect {
                event,
                stage: Stage::Read(reply),
            });
        }
        let Some(mut current) = self.effect.take() else {
            return;
        };
        let event = current.event;
        if !self.allows_effect(event, &view) {
            return;
        }
        let gain = self.overrides.board.gain(view.soundboard.find(event.sound));
        if let Stage::Playing(audio) = &current.stage {
            if audio.playing() {
                audio.set_gain(gain);
                self.effect = Some(current);
            }
            return;
        }
        if event.received.elapsed() > Duration::from_secs(2) {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(16));
        match current.stage {
            Stage::Read(ref reply) => match received(reply) {
                Some(Ok(Some(clip))) => {
                    let Ok(job) = thread::Builder::new()
                        .name("manga-call-effect".into())
                        .spawn(move || audio::Audition::decode(&clip))
                    else {
                        return;
                    };
                    current.stage = Stage::Decode(job);
                }
                Some(_) => {
                    let _ = mesh.request(peer_rooms::Command::RescanSounds);
                    return;
                }
                None => {}
            },
            Stage::Decode(job) if job.is_finished() => {
                let Ok(Ok(audio)) = job.join() else { return };
                audio.set_gain(gain);
                self.act(Action::Audition(audio.effect()));
                current.stage = Stage::Playing(Box::new(audio));
            }
            _ => {}
        }
        self.effect = Some(current);
    }
}

#[cfg(debug_assertions)]
impl CallEffect {
    pub(in crate::ui) fn playing(&self) -> bool {
        matches!(&self.stage, Stage::Playing(audio) if audio.playing() && audio.position() > 0)
    }
}
