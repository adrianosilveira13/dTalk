//! One bounded transfer per direction. A local click takes priority over
//! background work. Changing source always discards the partial response.
use super::*;

impl Engine<'_> {
    pub(super) fn fetch_sound(&mut self, id: Id, reply: Option<&Reply>) -> Result<()> {
        let track = self
            .m
            .board
            .view
            .find(id)
            .context("Este som não está mais disponível.")?;
        if let Some(d) = &mut self.board.preview
            && d.id == id
        {
            if let Some(reply) = reply {
                d.reply = Some(reply.clone());
            }
            return Ok(());
        }
        let request = random_id();
        self.board
            .disk
            .push(Work::Load(id, track.hash, request, None))?;
        self.board.preview = Some(Download {
            id,
            request,
            reply: reply.cloned(),
            bytes: vec![],
            last: Instant::now(),
            source: None,
        });
        Ok(())
    }
    pub(super) fn check_preview(&mut self) {
        let Some(d) = &self.board.preview else { return };
        if self.m.board.view.find(d.id).is_none() {
            self.missing();
        } else if let Some(from) = d.source {
            if d.last.elapsed() > WAIT || !self.source_ready(d.id, from) {
                self.retry_download();
            }
        } else if d.last.elapsed() > WAIT {
            self.missing();
        }
    }
    fn missing(&mut self) {
        if let Some(d) = self.board.preview.take()
            && let Some(reply) = d.reply
        {
            let _ = reply.try_send(Err(anyhow::anyhow!(
                "Som indisponível. Aguarde alguém com uma cópia entrar."
            )));
        }
    }
    fn retry_download(&mut self) {
        let Some(d) = &self.board.preview else { return };
        let id = d.id;
        if let Some(key) = d.source
            && let Some(p) = self.peers.get_mut(&key)
        {
            p.board.failed.insert(id, Instant::now());
        }
        if d.reply.is_none() && !self.board.downloads {
            self.missing();
            return;
        }
        let Some(from) = self.source(id) else {
            self.missing();
            return;
        };
        let d = self.board.preview.as_mut().unwrap();
        let request = random_id();
        d.request = request;
        d.source = Some(from);
        d.last = Instant::now();
        d.bytes.clear();
        let op = if from == id.author {
            Op::SoundGet {
                slot: id.slot,
                revision: id.revision,
                request,
            }
        } else {
            Op::SoundCacheGet {
                author: id.author,
                slot: id.slot,
                revision: id.revision,
                request,
            }
        };
        self.send(from, op);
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
        self.queue_sound(from, id, request);
        Ok(())
    }
    pub(in crate::engine) fn sound_cache_get(
        &mut self,
        from: PublicKey,
        id: Id,
        request: u64,
    ) -> Result<()> {
        ensure!(
            request != 0 && self.board_link(from) && self.peers[&from].board.extended,
            "Unexpected sound cache request"
        );
        if self.sound_scope(from, id.author) && self.board.sharing {
            self.queue_sound(from, id, request);
        }
        Ok(())
    }
    fn can_upload(&self, to: PublicKey, id: Id) -> bool {
        let Some(sound) = self.m.board.view.find(id) else {
            return false;
        };
        if id.author == self.key.public() {
            self.board_link(to)
                && !self
                    .board
                    .saving
                    .iter()
                    .any(|pending| pending.key == Key::Slot(id.slot))
        } else {
            self.board.sharing
                && self.sound_scope(to, id.author)
                && self.board.cache.local.contains(&sound.hash)
                && self.peers[&to]
                    .board
                    .advertised
                    .get(&(id.author, Key::Slot(id.slot)))
                    == Some(&(id.revision, true))
        }
    }
    fn queue_sound(&mut self, from: PublicKey, id: Id, request: u64) {
        if self.can_upload(from, id) {
            let link = &mut self.peers.get_mut(&from).unwrap().board;
            link.upload = None;
            link.requested = None;
            link.queued = Some((id, request));
        }
    }
    fn begin_upload(&mut self, to: PublicKey) {
        let link = &self.peers[&to].board;
        let Some((id, request)) = link.queued else {
            return;
        };
        if link
            .last_get
            .is_some_and(|t| t.elapsed() < Duration::from_millis(90))
        {
            return;
        }
        if !self.can_upload(to, id) {
            self.peers.get_mut(&to).unwrap().board.queued = None;
            return;
        }
        let sound = self.m.board.view.find(id).unwrap();
        if self
            .board
            .disk
            .push(Work::Load(id, sound.hash, request, Some(to)))
            .is_ok()
        {
            let link = &mut self.peers.get_mut(&to).unwrap().board;
            link.last_get = Some(Instant::now());
            link.queued = None;
            link.requested = Some((id, request));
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
        self.board.cache.found(track.hash, clip.is_some());
        if let Some(to) = to {
            if self.can_upload(to, id) {
                let link = &mut self.peers.get_mut(&to).unwrap().board;
                if link.requested == Some((id, request)) {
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
            .is_some_and(|d| d.request == request && d.id == id && d.source.is_none())
        {
            if let Some(clip) = clip {
                if let Some(reply) = self.board.preview.take().unwrap().reply {
                    let _ = reply.try_send(Ok(Some(clip)));
                }
            } else {
                self.retry_download();
            }
        }
    }
    pub(super) fn send_chunk(&mut self, to: PublicKey) {
        self.begin_upload(to);
        let Some(mut u) = self.peers.get_mut(&to).unwrap().board.upload.take() else {
            return;
        };
        if !self.can_upload(to, u.id) {
            return;
        }
        let bytes = u.clip.bytes();
        let offset = u.offset;
        let end = (offset + CHUNK).min(bytes.len());
        let request = u.request;
        let data = encode(&bytes[offset..end]);
        if end < bytes.len() {
            u.offset = end;
            self.peers.get_mut(&to).unwrap().board.upload = Some(u);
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
        let Some(d) = &self.board.preview else {
            return Ok(());
        };
        if d.request != request || d.source != Some(from) || !self.source_ready(d.id, from) {
            return Ok(());
        }
        let Some(track) = self.m.board.view.find(d.id) else {
            return Ok(());
        };
        let len = size(track.frames)?;
        let bytes = decode(data)?;
        let d = self.board.preview.as_mut().unwrap();
        ensure!(
            offset as usize == d.bytes.len() && bytes.len() == CHUNK.min(len - d.bytes.len()),
            "Invalid sound chunk"
        );
        d.bytes.extend_from_slice(&bytes);
        d.last = Instant::now();
        if d.bytes.len() == len {
            let clip = Clip::from_bytes(std::mem::take(&mut d.bytes));
            let Some(clip) = clip
                .ok()
                .filter(|c| c.frames() == track.frames && c.sha256() == track.hash)
            else {
                self.retry_download();
                bail!("Sound integrity check failed");
            };
            let current = self.board.preview.take().unwrap();
            let hash = track.hash;
            self.board.cache.attempted.insert(hash);
            if self.board.disk.push(Work::Cache(clip.clone())).is_ok() {
                self.board.cache.pending.insert(hash);
            }
            if let Some(reply) = current.reply {
                let _ = reply.try_send(Ok(Some(clip)));
            }
        }
        Ok(())
    }
}
