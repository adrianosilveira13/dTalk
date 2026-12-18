//! Negotiated, reference-only playback. Sender identity comes from the
//! authenticated pipe, never from the author of the referenced sound.
use super::*;

const INTERVAL: Duration = Duration::from_millis(900);

impl Engine<'_> {
    fn sound_call(&self, peer: PublicKey, room: room_model::Id, author: PublicKey) -> bool {
        room != 0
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
    fn emit_effect(&mut self, sender: PublicKey, room: room_model::Id, sound: Id) {
        if !self.presence.deaf {
            let _ = self.app.effects.try_send(Effect {
                sender,
                room,
                sound,
                received: Instant::now(),
            });
        }
    }
    pub(super) fn broadcast_sound(&mut self, sound: Id) -> Result<()> {
        let me = self.m.me.device;
        let room = self.presence.room;
        ensure!(
            room != 0 && self.m.me.allows(room),
            "Entre em uma chamada para tocar o som."
        );
        ensure!(
            self.may_play(me),
            "Você não tem permissão para tocar sons na chamada."
        );
        let track = self.m.board.view.find(sound).context("Som indisponível.")?;
        ensure!(
            self.board.cache.local.contains(&track.hash),
            "Baixe o som antes de tocar na chamada."
        );
        ensure!(
            self.board
                .sent_effect
                .is_none_or(|t| t.elapsed() >= INTERVAL),
            "Aguarde um instante antes de tocar outro som."
        );
        let peers: Vec<_> = self
            .peers
            .keys()
            .copied()
            .filter(|&key| self.sound_call(key, room, sound.author))
            .collect();
        ensure!(
            !peers.is_empty(),
            "Nenhum outro participante compatível nesta chamada."
        );
        self.board.sent_effect = Some(Instant::now());
        for to in peers {
            self.send(
                to,
                Op::SoundPlay {
                    room,
                    author: sound.author,
                    slot: sound.slot,
                    revision: sound.revision,
                },
            );
        }
        self.emit_effect(me, room, sound);
        Ok(())
    }
    pub(in crate::engine) fn sound_play(
        &mut self,
        from: PublicKey,
        room: room_model::Id,
        sound: Id,
    ) -> Result<()> {
        ensure!(
            self.board_link(from) && self.peers[&from].board.extended,
            "Unexpected sound playback"
        );
        // Crossing a room change, deletion, new permission or deafening is
        // normal. Never fetch missing bytes or queue them for delayed play.
        if self.presence.deaf
            || !self.sound_call(from, room, sound.author)
            || !self.may_play(from)
            || self.peers[&from]
                .board
                .last_effect
                .is_some_and(|t| t.elapsed() < INTERVAL)
        {
            return Ok(());
        }
        let Some(track) = self.m.board.view.find(sound) else {
            return Ok(());
        };
        if !self.board.cache.local.contains(&track.hash) {
            return Ok(());
        }
        let now = Instant::now();
        self.peers.get_mut(&from).unwrap().board.last_effect = Some(now);
        self.emit_effect(from, room, sound);
        Ok(())
    }
}
