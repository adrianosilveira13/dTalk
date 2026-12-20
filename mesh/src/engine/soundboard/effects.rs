//! Negotiated, reference-only playback. Sender identity comes from the
//! authenticated pipe, never from the author of the referenced sound.
use super::*;

impl Engine<'_> {
    fn sound_call(&self, peer: PublicKey, room: room_model::Id, author: PublicKey) -> bool {
        room != 0
            && !self.m.trust.paused(author)
            && self.presence.room == room
            && self.m.me.allows(room)
            && self.board_link(peer)
            && self.peers[&peer].board.extended
            && self.peers[&peer].permit.allows(room)
            && self.peers[&peer]
                .presence
                .as_ref()
                .is_some_and(|p| p.room == room)
            && (author == peer || author == self.m.me.device || self.sound_scope(peer, author))
    }
    fn may_play(&self, actor: PublicKey) -> bool {
        actor == self.info.server || self.m.board.view.permissions.broadcast
    }
    fn emit_effect(
        &mut self,
        sender: PublicKey,
        room: room_model::Id,
        sound: Id,
        action: EffectAction,
    ) {
        if !self.presence.deaf {
            let _ = self.app.effects.try_send(Effect {
                action,
                sender,
                room,
                sound,
                received: Instant::now(),
            });
        }
    }
    pub(super) fn broadcast_sound(
        &mut self,
        sound: Id,
        room: room_model::Id,
        action: EffectAction,
    ) -> Result<()> {
        let me = self.m.me.device;
        ensure!(
            room == self.presence.room,
            "A chamada mudou. Tente novamente no canal atual."
        );
        ensure!(
            room != 0 && self.m.me.allows(room),
            "Entre em uma chamada para tocar o som."
        );
        ensure!(
            self.may_play(me),
            "Você não tem permissão para tocar sons na chamada."
        );
        ensure!(
            !self.m.trust.paused(sound.author),
            "O autor deste som está bloqueado."
        );
        let track = self.m.board.view.find(sound).context("Som indisponível.")?;
        ensure!(
            action != EffectAction::Play || self.board.cache.local.contains(&track.hash),
            "Baixe o som antes de tocar na chamada."
        );
        let peers: Vec<_> = self
            .peers
            .keys()
            .copied()
            .filter(|&key| self.sound_call(key, room, sound.author))
            .collect();
        ensure!(
            action != EffectAction::Play || !peers.is_empty(),
            "Nenhum outro participante compatível nesta chamada."
        );
        // Only dTsnd003 peers handle pause/resume. Older peers can still
        // receive ordinary play actions without learning an unknown message.
        for to in peers {
            let op = match action {
                EffectAction::Play => Op::SoundPlay {
                    room,
                    author: sound.author,
                    slot: sound.slot,
                    revision: sound.revision,
                },
                _ if self.peers[&to].board.relay => Op::SoundPause {
                    room,
                    author: sound.author,
                    slot: sound.slot,
                    revision: sound.revision,
                    paused: action == EffectAction::Pause,
                },
                _ => continue,
            };
            self.send(to, op);
        }
        self.emit_effect(me, room, sound, action);
        Ok(())
    }
    pub(in crate::engine) fn sound_action(
        &mut self,
        from: PublicKey,
        room: room_model::Id,
        sound: Id,
        action: EffectAction,
    ) -> Result<()> {
        ensure!(
            self.board_link(from)
                && self.peers[&from].board.extended
                && (action == EffectAction::Play || self.peers[&from].board.relay),
            "Unexpected sound playback"
        );
        // Crossing a room change, deletion, new permission or deafening is
        // normal. Never fetch missing bytes or queue them for delayed play.
        if self.presence.deaf || !self.sound_call(from, room, sound.author) || !self.may_play(from)
        {
            return Ok(());
        }
        let Some(track) = self.m.board.view.find(sound) else {
            return Ok(());
        };
        if action == EffectAction::Play && !self.board.cache.local.contains(&track.hash) {
            return Ok(());
        }
        self.emit_effect(from, room, sound, action);
        Ok(())
    }
}
