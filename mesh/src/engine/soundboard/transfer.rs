//! One bounded transfer per direction. A local click takes priority over
//! background work. Changing source always discards the partial response.
use super::*;

impl Engine<'_> {
    pub(super) fn fetch_sound(&mut self, id: Id, purpose: Fetch) -> Result<()> {
        ensure!(
            !self.m.trust.paused(id.author),
            "O autor deste som está bloqueado."
        );
        let track = self
            .m
            .board
            .view
            .find(id)
            .context("Este som não está mais disponível.")?;
        if let Some(d) = &mut self.board.preview
            && d.id == id
        {
            if !matches!(purpose, Fetch::Preload) {
                d.purpose = purpose;
            }
            return Ok(());
        }
        let request = random_id();
        self.board
            .disk
            .push(Work::Load(id, track.hash, request, None))?;
        self.cancel_download();
        self.board.preview = Some(Download {
            id,
            request,
            purpose,
            bytes: vec![],
            last: Instant::now(),
            source: None,
            recovery: None,
        });
        Ok(())
    }
    fn cancel_source(&mut self, from: PublicKey, request: u64) {
        if self.board_link(from) && self.peers[&from].board.relay {
            self.send(from, Op::SoundCancel { request });
        }
    }
    pub(super) fn cancel_download(&mut self) {
        if let Some(download) = self.board.preview.take()
            && let Some(from) = download.source
        {
            self.cancel_source(from, download.request);
        }
    }
    /// Simultaneous dialing can replace a healthy socket under the same
    /// device key. Its new link has no offers yet. Keep the user's request
    /// within its original timeout, but discard bytes and claims from the
    /// retired pipe. A fresh offer or an alternate holder can then resume it.
    pub(in crate::engine) fn sound_link_replaced(&mut self, key: PublicKey) {
        let Some(d) = &mut self.board.preview else {
            return;
        };
        if d.source == Some(key) {
            d.source = None;
            d.bytes.clear();
            d.recovery = Some(Recovery::WaitingForOffer(key));
        } else if d.source.is_none()
            && d.recovery.is_none()
            && self.board.sources.get(&d.id) == Some(&key)
        {
            d.recovery = Some(Recovery::ReadingDisk(key));
        }
    }
    pub(in crate::engine) fn check_preview(&mut self) {
        let Some(d) = &self.board.preview else { return };
        if self.m.trust.paused(d.id.author) || self.m.board.view.find(d.id).is_none() {
            self.missing();
        } else if let Some(from) = d.source {
            if d.last.elapsed() > WAIT || !self.source_ready(d.id, from) {
                self.retry_download(false);
            }
        } else if d.last.elapsed() > WAIT {
            self.missing();
        } else if let Some(Recovery::WaitingForOffer(key)) = d.recovery {
            if self.source(d.id).is_some() {
                self.retry_download(false);
            } else if matches!(d.purpose, Fetch::Preload)
                || self.ended
                || !self.m.directory.charter.permits(&self.m.me)
                || self.m.directory.charter.banned.contains(&key)
                || (!self.peers.contains_key(&key)
                    && !self.pending.values().any(|p| p.pipe.peer == key))
            {
                // Background work can be scheduled again on the next offer.
                // A manual request waits only while the same peer reconnects.
                self.missing();
            }
        }
    }
    fn missing(&mut self) {
        if let Some(d) = self.board.preview.take() {
            if let Some(from) = d.source {
                self.cancel_source(from, d.request);
            }
            if let Fetch::Preview(reply) | Fetch::Download(reply) = d.purpose {
                let _ = reply.try_send(Err(anyhow::anyhow!(
                    "Som indisponível. Aguarde alguém com uma cópia entrar."
                )));
            }
        }
    }
    fn retry_download(&mut self, absent: bool) {
        let Some(d) = &self.board.preview else { return };
        let id = d.id;
        let request = d.request;
        let old = d.source;
        if let Some(key) = old
            && let Some(p) = self.peers.get_mut(&key)
        {
            p.board.failed.insert(id, (!absent).then(Instant::now));
        }
        if matches!(d.purpose, Fetch::Preload) && !self.board.downloads {
            self.missing();
            return;
        }
        let Some(from) = self.source(id) else {
            if let Some(Recovery::ReadingDisk(key)) = d.recovery {
                self.board.preview.as_mut().unwrap().recovery =
                    Some(Recovery::WaitingForOffer(key));
            } else {
                self.missing();
            }
            return;
        };
        if let Some(old) = old {
            self.cancel_source(old, request);
        }
        let d = self.board.preview.as_mut().unwrap();
        let request = random_id();
        d.request = request;
        d.source = Some(from);
        d.recovery = None;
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
    pub(in crate::engine) fn sound_miss(&mut self, from: PublicKey, request: u64) -> Result<()> {
        ensure!(
            request != 0 && self.board_link(from) && self.peers[&from].board.relay,
            "Unexpected sound miss"
        );
        if let Some(d) = self
            .board
            .preview
            .as_ref()
            .filter(|d| d.source == Some(from) && d.request == request)
        {
            self.peers
                .get_mut(&from)
                .unwrap()
                .board
                .copies
                .remove(&(d.id.author, d.id.slot));
            self.retry_download(true);
        }
        Ok(())
    }
    pub(in crate::engine) fn sound_cancel(&mut self, from: PublicKey, request: u64) -> Result<()> {
        ensure!(
            request != 0 && self.board_link(from) && self.peers[&from].board.relay,
            "Unexpected sound cancellation"
        );
        let link = &mut self.peers.get_mut(&from).unwrap().board;
        link.queued = link.queued.filter(|&(_, r)| r != request);
        link.requested = link.requested.filter(|&(_, r)| r != request);
        link.upload = link.upload.take().filter(|u| u.request != request);
        Ok(())
    }
    fn unavailable(&mut self, to: PublicKey, request: u64) {
        if self.board_link(to) && self.peers[&to].board.relay {
            self.send(to, Op::SoundMiss { request });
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
        if id.author != self.m.me.device && self.sound_scope(from, id.author) && self.board.sharing
        {
            self.queue_sound(from, id, request);
        } else {
            self.unavailable(from, request);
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
                    .is_some_and(|&(revision, available, _)| revision == id.revision && available)
        }
    }
    fn queue_sound(&mut self, from: PublicKey, id: Id, request: u64) {
        if self.can_upload(from, id) {
            let link = &mut self.peers.get_mut(&from).unwrap().board;
            link.upload = None;
            link.requested = None;
            link.queued = Some((id, request));
        } else {
            self.unavailable(from, request);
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
            self.unavailable(to, request);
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
        let hash = track.hash;
        self.sound_found(hash, clip.is_some());
        if let Some(to) = to {
            let Some(p) = self.peers.get_mut(&to) else {
                return;
            };
            if p.board.requested != Some((id, request)) {
                return;
            }
            p.board.requested = None;
            if let Some(clip) = clip
                && self.can_upload(to, id)
            {
                self.peers.get_mut(&to).unwrap().board.upload = Some(Upload {
                    id,
                    clip,
                    offset: 0,
                    request,
                });
            } else {
                self.unavailable(to, request);
            }
        } else if self
            .board
            .preview
            .as_ref()
            .is_some_and(|d| d.request == request && d.id == id && d.source.is_none())
        {
            if let Some(clip) = clip {
                match self.board.preview.take().unwrap().purpose {
                    Fetch::Preview(reply) => {
                        let _ = reply.try_send(Ok(Some(clip)));
                    }
                    Fetch::Download(reply) => {
                        let _ = reply.try_send(Ok(None));
                    }
                    Fetch::Preload => {}
                }
            } else {
                self.retry_download(false);
            }
        }
    }
    /// A 100 ms tick has a shared upload budget across the whole server.
    /// Rotate senders so a slow reader cannot occupy another member's turn.
    pub(super) fn send_chunks(&mut self, peers: &[PublicKey]) {
        let mut budget = if self.presence.room == 0 { 2 } else { 1 };
        let mut reads = budget;
        let start = self
            .board
            .last_upload
            .map_or(0, |last| peers.partition_point(|p| *p <= last));
        for &to in peers[start..].iter().chain(&peers[..start]) {
            if !self.peers[&to].bulk_ready() {
                continue;
            }
            if reads > 0 && self.peers[&to].board.queued.is_some() {
                self.begin_upload(to);
                reads -= 1;
            }
            if self.peers[&to].board.upload.is_some() {
                self.send_chunk(to);
                self.board.last_upload = Some(to);
                budget -= 1;
                if budget == 0 {
                    break;
                }
            }
        }
    }
    fn send_chunk(&mut self, to: PublicKey) {
        let Some(mut u) = self.peers.get_mut(&to).unwrap().board.upload.take() else {
            return;
        };
        if !self.can_upload(to, u.id) {
            self.unavailable(to, u.request);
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
        ensure!(self.board_link(from), "Unexpected sound data");
        let Some(d) = &self.board.preview else {
            return Ok(());
        };
        if d.request != request || d.source != Some(from) || !self.source_ready(d.id, from) {
            return Ok(());
        }
        let Some(track) = self.m.board.view.find(d.id) else {
            return Ok(());
        };
        let (hash, frames) = (track.hash, track.frames);
        let len = size(frames)?;
        let Some(bytes) = (data.len() <= (CHUNK * 4).div_ceil(3))
            .then(|| decode(data).ok())
            .flatten()
        else {
            self.retry_download(true);
            return Ok(());
        };
        let d = self.board.preview.as_mut().unwrap();
        if offset as usize != d.bytes.len()
            || d.bytes.len() >= len
            || bytes.len() != CHUNK.min(len - d.bytes.len())
        {
            self.retry_download(true);
            return Ok(());
        }
        d.bytes.extend_from_slice(&bytes);
        d.last = Instant::now();
        if d.bytes.len() == len {
            let clip = Clip::from_bytes(std::mem::take(&mut d.bytes));
            let Some(clip) = clip
                .ok()
                .filter(|c| c.frames() == frames && c.sha256() == hash)
            else {
                self.retry_download(true);
                return Ok(());
            };
            let current = self.board.preview.take().unwrap();
            let reply = match current.purpose {
                Fetch::Preview(reply) => {
                    let _ = reply.try_send(Ok(Some(clip.clone())));
                    None
                }
                Fetch::Download(reply) => Some(reply),
                Fetch::Preload => None,
            };
            self.board.cache.attempted.insert(hash);
            let id = current.id;
            let original = id.author == self.m.me.device;
            if self
                .board
                .disk
                .push(Work::Cache(id, clip, original, reply.clone()))
                .is_ok()
            {
                self.board.cache.pending.insert(hash);
            } else {
                self.finish_sound_cache(id, hash, false, reply);
            }
        }
        Ok(())
    }
    pub(super) fn finish_sound_cache(
        &mut self,
        id: Id,
        hash: Hash,
        saved: bool,
        reply: Option<Reply>,
    ) {
        let result = if self.m.board.view.find(id).is_none() {
            self.board.trim = true;
            Err(anyhow::anyhow!("O som mudou durante o download."))
        } else if saved {
            self.sound_found(hash, true);
            self.board.cache.unsaved.remove(&hash);
            Ok(None)
        } else {
            self.sound_found(hash, false);
            let message = "Não foi possível salvar o som. Confira o espaço e as permissões da pasta e tente novamente.";
            if reply.is_none() && self.board.cache.unsaved.is_empty() {
                self.app.error(message);
            }
            self.board.cache.unsaved.insert(hash);
            Err(anyhow::anyhow!(message))
        };
        if let Some(reply) = reply {
            let _ = reply.try_send(result);
        }
    }
}
