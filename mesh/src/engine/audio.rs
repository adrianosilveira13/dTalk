use super::*;
use crate::sound::Codec;
use room_model::Audio;
mod order;
use order::{Arrival, Queue};

#[derive(Default)]
pub(super) struct AudioState {
    encoders: [Codec; 2],
    game: Option<u64>,
    room: Id,
    next: [u64; 2],
    flush_at: Option<Instant>,
}

#[derive(Default)]
pub(super) struct Track {
    codec: Codec,
    queue: Queue,
    last_decoded: Option<Instant>,
}

impl Track {
    fn play(
        &mut self,
        now: Instant,
        unordered: bool,
        user: Id,
        meter: &mut Meter,
        app: &App,
    ) -> Option<Instant> {
        while let Some(ready) = self.queue.pop(now, unordered) {
            let block = ready.block;
            let stream = block.arrival.stream;
            if stream == 0 {
                if let Some(jitter) = ready.jitter {
                    meter.jitter(jitter);
                }
                meter.totals.voice_gap += ready.missing;
            }
            for _ in 0..ready.missing.min(2) {
                if let Ok(fill) = self.codec.conceal(user, stream) {
                    if app.output.try_send(Packet::Audio(fill)).is_err() {
                        meter.totals.queue_dropped += 1;
                    } else if stream == 0 {
                        meter.totals.voice_concealed += 1;
                    }
                }
            }
            let Ok(pcm) = self.codec.decode(user, stream, &block.data[29..]) else {
                if stream == 0 {
                    meter.totals.voice_gap += 1;
                }
                continue;
            };
            if stream == 0 {
                meter.voice_delivery(self.last_decoded.replace(now), now);
                meter.totals.voice_in += 1;
                meter.totals.voice_reordered += u64::from(block.reordered);
            } else {
                meter.totals.game_in += 1;
            }
            if app.output.try_send(Packet::Audio(pcm)).is_err() {
                meter.totals.queue_dropped += 1;
            }
        }
        self.queue.deadline()
    }
}

impl AudioState {
    fn schedule(&mut self, deadline: Option<Instant>) {
        if let Some(at) = deadline {
            self.flush_at = Some(self.flush_at.map_or(at, |old| old.min(at)));
        }
    }
}

fn sends(state: &Presence, stream: u64) -> bool {
    if stream == 0 {
        state.mic && !state.deaf
    } else {
        state
            .live
            .as_ref()
            .is_some_and(|l| l.stream == stream && l.audio)
    }
}

impl Engine<'_> {
    /// Opus state is predictive. Never reuse a former sender or listener's
    /// stream context in a new room, after a mute or after reconnect.
    pub(super) fn sync_audio(&mut self) {
        let room = self.presence.room;
        if self.audio.room != room {
            self.audio.encoders = Default::default();
            self.audio.room = room;
        }
        if !sends(&self.presence, 0) {
            self.audio.encoders[0] = Codec::default();
        }
        let game = self
            .presence
            .live
            .as_ref()
            .filter(|s| s.audio)
            .map(|s| s.stream);
        if self.audio.game != game {
            self.audio.game = game;
            self.audio.encoders[1] = Codec::default();
        }
        let live = self.presence.screen;
        for (key, peer) in &mut self.peers {
            for track in &mut peer.audio {
                let Some(last) = track.queue.last else {
                    continue;
                };
                let permitted = last.room == room
                    && room != 0
                    && self.m.me.allows(room)
                    && peer.permit.allows(room)
                    && !self.presence.deaf
                    && peer
                        .presence
                        .as_ref()
                        .is_some_and(|s| s.room == room && sends(s, last.stream))
                    && (last.stream == 0
                        || (self.presence.watching
                            && live.as_ref().is_some_and(|l| {
                                l.stream == last.stream
                                    && l.user == short_id(self.info.server, *key)
                            })));
                if !permitted {
                    track.queue.clear();
                    track.last_decoded = None;
                    track.codec = Codec::default();
                }
            }
        }
    }

    pub(super) fn speak(&mut self, mut audio: Audio) -> Result<()> {
        let room = self.presence.room;
        let stream = audio.stream;
        if room == 0 || !self.m.me.allows(room) || !sends(&self.presence, stream) {
            return Ok(());
        }
        let recipients: Vec<_> = self
            .peers
            .iter()
            .filter_map(|(key, p)| {
                let remote = p.presence.as_ref()?;
                (remote.room == room
                    && p.permit.allows(room)
                    && !remote.deaf
                    && (stream == 0
                        || self.watches(
                            p,
                            Screen {
                                user: self.me(),
                                stream,
                            },
                        )))
                .then_some(*key)
            })
            .collect();
        if recipients.is_empty() {
            return Ok(());
        }
        audio.user = self.me();
        audio.opus = None;
        let seq = &mut self.audio.next[usize::from(stream != 0)];
        *seq = seq.checked_add(1).context("Audio sequence overflow")?;
        let mut bytes = Vec::with_capacity(224);
        bytes.push(1);
        bytes.extend(room.to_be_bytes());
        bytes.extend(stream.to_be_bytes());
        bytes.extend(seq.to_be_bytes());
        bytes.extend(now().to_be_bytes());
        self.audio.encoders[usize::from(stream != 0)].encode(audio, &mut bytes)?;
        let bytes: Arc<[u8]> = bytes.into();
        for k in recipients {
            self.offer(k, bytes.clone());
        }
        Ok(())
    }
    pub(super) fn hear(&mut self, from: PublicKey, raw: Vec<u8>) -> Result<()> {
        if self.presence.deaf || self.presence.room == 0 || raw.len() < 30 {
            return Ok(());
        }
        let room = u32::from_be_bytes(raw[1..5].try_into()?);
        let stream = u64::from_be_bytes(raw[5..13].try_into()?);
        let seq = u64::from_be_bytes(raw[13..21].try_into()?);
        let sent = u64::from_be_bytes(raw[21..29].try_into()?);
        if seq == 0
            || room != self.presence.room
            || !self.m.me.allows(room)
            || !self.peers[&from].permit.allows(room)
            || (stream != 0 && !self.presence.watching)
        {
            return Ok(());
        }
        let user = self.peer_id(from);
        if stream != 0
            && !self
                .selected()
                .is_some_and(|b| b.user == user && b.stream == stream)
        {
            return Ok(());
        }
        let peer = self.peers.get_mut(&from).unwrap();
        if !peer
            .presence
            .as_ref()
            .is_some_and(|s| s.room == room && sends(s, stream))
        {
            return Ok(());
        }
        if !peer.allow(1) {
            return Ok(());
        }
        let track = &mut peer.audio[usize::from(stream != 0)];
        Codec::validate(&raw[29..])?;
        let at = Instant::now();
        let unordered = self.info.policy != crate::Policy::Isolated;
        if track.queue.deadline().is_some_and(|d| d <= at) {
            track.play(at, unordered, user, &mut self.meter, self.app);
        }
        if !track.queue.push(
            Arrival {
                room,
                stream,
                seq,
                sent,
                at,
            },
            raw,
        ) {
            if stream == 0 {
                self.meter.totals.voice_late += 1;
            }
            return Ok(());
        }
        self.audio
            .schedule(track.play(at, unordered, user, &mut self.meter, self.app));
        Ok(())
    }

    pub(super) fn audio_timer(&mut self) -> crossbeam_channel::Receiver<Instant> {
        if self.audio.flush_at.is_some_and(|d| Instant::now() >= d) {
            self.audio.flush_at = None;
            let now = Instant::now();
            for (key, peer) in &mut self.peers {
                for track in &mut peer.audio {
                    let Some(due) = track.queue.deadline() else {
                        continue;
                    };
                    if now < due {
                        self.audio.schedule(Some(due));
                    } else {
                        let user = short_id(self.info.server, *key);
                        self.audio
                            .schedule(track.play(now, true, user, &mut self.meter, self.app));
                    }
                }
            }
        }
        self.audio
            .flush_at
            .map(crossbeam_channel::at)
            .unwrap_or_else(crossbeam_channel::never)
    }
}

#[cfg(test)]
mod tests;
