//! A preview fetches the exact revision from its author on a cache miss.
//! Only a response matching the current local request may reach the caller.
use super::*;

impl Engine<'_> {
    pub(super) fn fetch_sound(&mut self, id: Id, reply: &Reply) -> Result<()> {
        let track = self
            .m
            .board
            .view
            .find(id)
            .context("Este som não está mais disponível.")?;
        let request = random_id();
        self.board
            .disk
            .push(Work::Load(id, track.hash, request, None))?;
        self.board.preview = Some(Download {
            id,
            request,
            reply: reply.clone(),
            bytes: vec![],
            last: Instant::now(),
            requested: false,
        });
        Ok(())
    }
    pub(super) fn check_preview(&mut self) {
        if let Some(d) = &self.board.preview
            && (d.last.elapsed() > WAIT || self.m.board.view.find(d.id).is_none())
        {
            self.missing();
        }
    }
    fn missing(&mut self) {
        if let Some(d) = self.board.preview.take() {
            let _ = d.reply.try_send(Err(anyhow::anyhow!(
                "Som indisponível. Tente de novo quando quem enviou estiver online."
            )));
        }
    }
    pub(in crate::engine) fn sound_get(
        &mut self,
        from: PublicKey,
        slot: u8,
        revision: u64,
        request: u64,
    ) -> Result<()> {
        ensure!(
            request != 0 && self.board_link(from),
            "Unexpected sound request"
        );
        let id = Id {
            author: self.key.public(),
            slot,
            revision,
        };
        if self.m.board.view.find(id).is_some() {
            // Keep only the newest selection while throttling disk reads.
            let link = &mut self.peers.get_mut(&from).unwrap().board;
            link.upload = None;
            link.requested = None;
            link.queued = Some((id, request));
        }
        Ok(())
    }
    fn begin_upload(&mut self, to: PublicKey) {
        let link = &mut self.peers.get_mut(&to).unwrap().board;
        let Some((id, request)) = link.queued else {
            return;
        };
        if link
            .last_get
            .is_some_and(|t| t.elapsed() < Duration::from_millis(90))
        {
            return;
        }
        let Some(sound) = self.m.board.view.find(id) else {
            link.queued = None;
            return;
        };
        if self
            .board
            .disk
            .push(Work::Load(id, sound.hash, request, Some(to)))
            .is_ok()
        {
            link.last_get = Some(Instant::now());
            link.queued = None;
            link.requested = Some(request);
        }
    }
    pub(super) fn sound_loaded(
        &mut self,
        id: Id,
        request: u64,
        to: Option<PublicKey>,
        clip: Option<Clip>,
    ) {
        let Some(track) = self.m.board.view.find(id) else {
            return;
        };
        let clip = clip.filter(|c| c.frames() == track.frames && c.sha256() == track.hash);
        if let Some(to) = to {
            if self.board_link(to) && id.author == self.key.public() {
                let link = &mut self.peers.get_mut(&to).unwrap().board;
                if link.requested == Some(request) {
                    link.requested = None;
                    link.upload = clip.map(|clip| Upload {
                        id,
                        clip,
                        offset: 0,
                        request,
                    });
                }
            }
        } else if self
            .board
            .preview
            .as_ref()
            .is_some_and(|d| d.request == request && d.id == id)
        {
            if let Some(clip) = clip {
                let _ = self
                    .board
                    .preview
                    .take()
                    .unwrap()
                    .reply
                    .try_send(Ok(Some(clip)));
            } else if self.board_link(id.author) {
                self.board.preview.as_mut().unwrap().requested = true;
                self.send(
                    id.author,
                    Op::SoundGet {
                        slot: id.slot,
                        revision: id.revision,
                        request,
                    },
                );
            } else {
                self.missing()
            }
        }
    }
    pub(super) fn send_chunk(&mut self, to: PublicKey) {
        self.begin_upload(to);
        let link = &mut self.peers.get_mut(&to).unwrap().board;
        let Some(mut u) = link.upload.take() else {
            return;
        };
        if self.m.board.view.find(u.id).is_none() {
            return;
        }
        let bytes = u.clip.bytes();
        let offset = u.offset;
        let end = (offset + CHUNK).min(bytes.len());
        let request = u.request;
        let data = encode(&bytes[offset..end]);
        if end < bytes.len() {
            u.offset = end;
            link.upload = Some(u);
        }
        self.send(
            to,
            Op::SoundChunk {
                request,
                offset: offset as u32,
                data,
            },
        );
    }
    pub(in crate::engine) fn sound_chunk(
        &mut self,
        from: PublicKey,
        request: u64,
        offset: u32,
        data: &str,
    ) -> Result<()> {
        ensure!(
            self.board_link(from) && data.len() <= (CHUNK * 4).div_ceil(3),
            "Invalid sound data"
        );
        let Some(d) = &mut self.board.preview else {
            return Ok(());
        };
        if d.request != request || !d.requested || d.id.author != from {
            return Ok(());
        }
        let Some(track) = self.m.board.view.find(d.id) else {
            return Ok(());
        };
        let len = size(track.frames)?;
        let bytes = decode(data)?;
        ensure!(
            offset as usize == d.bytes.len() && bytes.len() == CHUNK.min(len - d.bytes.len()),
            "Invalid sound chunk"
        );
        d.bytes.extend_from_slice(&bytes);
        d.last = Instant::now();
        if d.bytes.len() == len {
            let current = self.board.preview.take().unwrap();
            let clip = Clip::from_bytes(current.bytes)?;
            ensure!(
                clip.frames() == track.frames && clip.sha256() == track.hash,
                "Sound integrity check failed"
            );
            let _ = self.board.disk.push(Work::Cache(clip.clone()));
            let _ = current.reply.try_send(Ok(Some(clip)));
        }
        Ok(())
    }
}
