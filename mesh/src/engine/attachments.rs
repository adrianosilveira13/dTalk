//! Session-only, original-author transfers. Never serialize a file in a
//! membership, mirror a private request or grant access using a display id.
use super::*;
use crate::attachment::{CHUNK, Destination, File, Frame, Info, Progress, Request, Response};
use crate::identity::{decode, encode};
use room_model::DirectAction;
use std::collections::VecDeque;

type Reply = crossbeam_channel::Sender<Result<Response>>;
const UNAVAILABLE: &str = "Arquivo indisponível. O autor precisa estar conectado com o arquivo.";
const UPGRADE: &str = "Este contato ainda não oferece transferência de arquivos.";
const KEEP: usize = 64 * 1024 * 1024;
const POST_LIMIT: usize = 128;

#[derive(Default)]
pub(super) struct Link {
    pub(super) offered: bool,
    upload: Option<Upload>,
    last: Option<Instant>,
    allowance: usize,
}

struct Upload {
    group: Option<crate::GroupId>,
    room: Id,
    message: u64,
    request: u64,
    offset: usize,
}

struct Publication {
    to: Destination,
    message: u64,
    file: File,
}

struct Download {
    group: Option<crate::GroupId>,
    from: PublicKey,
    room: Id,
    message: u64,
    request: u64,
    info: Info,
    data: Vec<u8>,
    last: Instant,
    progress: Progress,
    reply: Reply,
}

#[derive(Default)]
pub(super) struct Session {
    sent: VecDeque<Publication>,
    download: Option<Download>,
}

impl Session {
    fn publish(&mut self, publication: Publication) {
        let mut size = self.sent.iter().map(|p| p.file.info().size).sum::<usize>()
            + publication.file.info().size;
        while self.sent.len() >= POST_LIMIT || size > KEEP {
            if let Some(old) = self.sent.pop_front() {
                size -= old.file.info().size
            } else {
                break;
            }
        }
        self.sent.push_back(publication)
    }

    pub(super) fn receiving(&self, peer: PublicKey, op: &Op) -> bool {
        matches!(op,Op::Attachment{frame:Frame::Data{request,offset,..}}
            if self.download.as_ref().is_some_and(|d|d.from==peer && d.request==*request && d.data.len()==*offset as usize))
    }

    fn forget(&mut self, peer: PublicKey, message: Option<u64>) {
        self.sent.retain(|p| {
            p.to != Destination::Direct(peer) || message.is_some_and(|m| p.message != m)
        });
        if self.download.as_ref().is_some_and(|d| {
            d.from == peer
                && d.room == 0
                && d.group.is_none()
                && message.is_none_or(|m| d.message == m)
        }) {
            self.download.take();
        }
    }
}

impl Link {
    /// Data for a single explicitly requested, in-order stream has its own
    /// byte budget. It cannot exhaust voice and presence tokens.
    pub(super) fn accept(&mut self, n: usize) -> bool {
        if n > self.allowance {
            return false;
        }
        self.allowance -= n;
        true
    }
    pub(super) fn refill(&mut self) {
        self.allowance = 1024 * 1024;
    }
}

impl Engine<'_> {
    fn file_descriptor(
        &self,
        other: PublicKey,
        group: Option<crate::GroupId>,
        room: Id,
        message: u64,
        sending: bool,
    ) -> Option<Info> {
        let peer = self.peers.get(&other)?;
        let charter = &self.m.directory.charter;
        if !peer.attachments.offered
            || self.m.trust.paused(other)
            || self.ended
            || !charter.permits(&self.m.me)
            || !charter.permits(&peer.permit)
            || !self.m.me.overlaps(&peer.permit)
        {
            return None;
        }
        let author = if sending { self.key.public() } else { other };
        let text = if let Some(key) = group {
            let thread = self.groups.get(&key)?;
            if room != 0 || !thread.group.contains(other) || !self.valid_group(&thread.group) {
                return None;
            }
            let id = self.peer_id(author);
            thread
                .rows
                .iter()
                .find(|m| m.id == message && m.author == id)?
                .text
                .as_str()
        } else if room == 0 {
            let id = self.peer_id(author);
            peer.thread
                .iter()
                .find(|m| m.id == message && m.author == id)?
                .text
                .as_str()
        } else {
            if !self.m.me.allows(room) || !peer.permit.allows(room) {
                return None;
            }
            let generation = self.m.directory.channel(room)?.generation;
            self.m
                .feeds
                .get(&room)?
                .post_text(author, message, generation)?
        };
        Info::parse(text).map(|(_, info)| info)
    }
    fn file_for(
        &self,
        other: PublicKey,
        group: Option<crate::GroupId>,
        room: Id,
        message: u64,
    ) -> Option<&File> {
        let info = self.file_descriptor(other, group, room, message, true)?;
        let scope = if let Some(key) = group {
            Destination::Group(self.groups.get(&key)?.group.clone())
        } else if room == 0 {
            Destination::Direct(other)
        } else {
            Destination::Channel(room)
        };
        self.attachments
            .sent
            .iter()
            .find(|p| p.message == message && p.to == scope && p.file.info() == &info)
            .map(|p| &p.file)
    }

    pub(super) fn publish_group_file(
        &mut self,
        group: crate::PrivateGroup,
        message: u64,
        file: File,
    ) {
        self.attachments.publish(Publication {
            to: Destination::Group(group),
            message,
            file,
        });
    }

    pub(super) fn forget_group_media(
        &mut self,
        group: Option<crate::GroupId>,
        message: Option<u64>,
    ) {
        let erased = |id, row| group.is_none_or(|g| g == id) && message.is_none_or(|m| m == row);
        self.attachments
            .sent
            .retain(|p| !matches!(&p.to,Destination::Group(g) if erased(g.id(),p.message)));
        if self
            .attachments
            .download
            .as_ref()
            .is_some_and(|d| d.group.is_some_and(|id| erased(id, d.message)))
        {
            self.fail_download(UNAVAILABLE, true);
        }
    }
    pub(super) fn attachment_action(
        &mut self,
        action: Request,
        progress: Progress,
        reply: &Reply,
    ) -> Result<()> {
        match action {
            Request::ForgetGroup { group, message } => {
                self.forget_group(Some(group), message, reply.clone())?;
            }
            Request::ForgetAllGroups => self.forget_group(None, None, reply.clone())?,
            Request::Forget { peer, message } => {
                // Forget is a local operation. Remove the session copy too,
                // otherwise a late edit or reaction could surface erased text.
                if let Some(p) = self.peers.get_mut(&peer) {
                    p.thread.retain(|m| message.is_some_and(|id| m.id != id));
                }
                if self.attachments.download.as_ref().is_some_and(|d| {
                    d.from == peer
                        && d.room == 0
                        && d.group.is_none()
                        && message.is_none_or(|id| id == d.message)
                }) {
                    self.fail_download(UNAVAILABLE, true);
                }
                self.attachments.forget(peer, message);
                let _ = reply.try_send(Ok(Response::Forgotten));
            }
            Request::Publish { to, file, caption } => {
                let text = file.info().message(&caption);
                crate::history::clean_text(&text)?;
                let action = DirectAction::Say { text: text.clone() };
                let message = match to {
                    Destination::Channel(room) => {
                        self.write_in(room, action)?;
                        self.m
                            .feeds
                            .get(&room)
                            .and_then(|feed| feed.authored_message(self.key.public(), &text))
                            .context(UNAVAILABLE)?
                    }
                    Destination::Group(ref g) => {
                        let id = random_id();
                        let note = crate::wire::Whisper::Say {
                            id,
                            text: text.clone(),
                        };
                        if self.use_delivery(g, &note) {
                            return self.enqueue_group(
                                g.clone(),
                                note,
                                groups::Reply::File(id, Box::new(file), reply.clone()),
                            );
                        }
                        ensure!(
                            g.members()
                                .iter()
                                .filter(|&&k| k != self.key.public())
                                .all(|k| self.peers.get(k).is_some_and(|p| p.attachments.offered)),
                            UPGRADE
                        );
                        self.group_action(g.clone(), action)?;
                        self.groups[&g.id()].rows.back().context(UNAVAILABLE)?.id
                    }
                    Destination::Direct(key) => {
                        let peer = self.peers.get(&key).context(UNAVAILABLE)?;
                        ensure!(peer.attachments.offered, UPGRADE);
                        ensure!(
                            peer.presence.is_some()
                                && self.key_for(self.peer_id(key)) == Some(key)
                                && !self.m.trust.paused(key)
                                && self.m.me.overlaps(&peer.permit),
                            UNAVAILABLE
                        );
                        self.whisper(self.peer_id(key), action)?;
                        self.peers[&key].thread.back().context(UNAVAILABLE)?.id
                    }
                };
                self.attachments.publish(Publication { to, message, file });
                let _ = reply.try_send(Ok(Response::Published(message)));
            }
            Request::Download {
                group,
                room,
                author,
                message,
            } => {
                ensure!(
                    self.attachments.download.is_none(),
                    "Já existe um download nesta conexão."
                );
                let peer = self.peers.get(&author).context(UNAVAILABLE)?;
                ensure!(peer.attachments.offered, UPGRADE);
                let info = self
                    .file_descriptor(author, group, room, message, false)
                    .context(UNAVAILABLE)?;
                let request = random_id();
                self.attachments.download = Some(Download {
                    from: author,
                    group,
                    room,
                    message,
                    request,
                    info,
                    data: Vec::new(),
                    last: Instant::now(),
                    progress,
                    reply: reply.clone(),
                });
                self.file_frame(
                    author,
                    Frame::Get {
                        group: group.map(encode),
                        room,
                        message,
                        request,
                    },
                );
            }
        }
        Ok(())
    }

    fn file_frame(&mut self, to: PublicKey, frame: Frame) {
        self.send(to, Op::Attachment { frame });
    }

    pub(super) fn receive_attachment(&mut self, from: PublicKey, frame: Frame) -> Result<()> {
        ensure!(
            self.peers.get(&from).is_some_and(|p| p.attachments.offered),
            "Missing file offer"
        );
        match frame {
            Frame::Get {
                group,
                request,
                room,
                message,
            } => {
                ensure!(
                    request != 0 && message != 0 && (room == 0 || group.is_none()),
                    "Invalid file request"
                );
                let group = group
                    .as_deref()
                    .map(crate::identity::bytes::<32>)
                    .transpose()?;
                if self.file_for(from, group, room, message).is_none() {
                    self.file_frame(from, Frame::Missing { request });
                } else {
                    self.peers.get_mut(&from).unwrap().attachments.upload = Some(Upload {
                        group,
                        request,
                        room,
                        message,
                        offset: 0,
                    });
                }
            }
            Frame::Missing { request } => {
                if self
                    .attachments
                    .download
                    .as_ref()
                    .is_some_and(|d| d.from == from && d.request == request)
                {
                    self.fail_download(UNAVAILABLE, false)
                }
            }
            Frame::Cancel { request } => {
                let link = &mut self.peers.get_mut(&from).unwrap().attachments;
                if link.upload.as_ref().is_some_and(|u| u.request == request) {
                    link.upload = None;
                }
            }
            Frame::Data {
                request,
                offset,
                data,
            } => {
                let Some(d) = self.attachments.download.as_ref() else {
                    return Ok(());
                };
                if d.from != from || d.request != request {
                    return Ok(());
                }
                if d.progress.stopped()
                    || self
                        .file_descriptor(from, d.group, d.room, d.message, false)
                        .as_ref()
                        != Some(&d.info)
                {
                    self.fail_download(UNAVAILABLE, true);
                    return Ok(());
                }
                let d = self.attachments.download.as_mut().unwrap();
                let block = (data.len() <= CHUNK * 4 / 3)
                    .then(|| decode(&data).ok())
                    .flatten();
                let Some(block) = block.filter(|b| {
                    !b.is_empty()
                        && b.len() <= CHUNK
                        && offset as usize == d.data.len()
                        && d.data.len() + b.len() <= d.info.size
                        && (b.len() >= 4096 || d.data.len() + b.len() == d.info.size)
                }) else {
                    self.fail_download("O arquivo recebido não corresponde à mensagem.", true);
                    return Ok(());
                };
                d.data.extend_from_slice(&block);
                d.progress.advance(d.data.len());
                d.last = Instant::now();
                if d.data.len() == d.info.size {
                    let d = self.attachments.download.take().unwrap();
                    let file = File::received(d.info, d.data).map(Response::Downloaded);
                    let _ = d.reply.try_send(file);
                }
            }
        }
        Ok(())
    }

    fn fail_download(&mut self, reason: &'static str, cancel: bool) {
        if let Some(d) = self.attachments.download.take() {
            if cancel
                && self
                    .peers
                    .get(&d.from)
                    .is_some_and(|p| p.attachments.offered)
            {
                self.file_frame(d.from, Frame::Cancel { request: d.request });
            }
            let _ = d.reply.try_send(Err(anyhow::anyhow!(reason)));
        }
    }
    pub(super) fn file_disconnected(&mut self, key: PublicKey) {
        self.attachments.forget(key, None);
        if self
            .attachments
            .download
            .as_ref()
            .is_some_and(|d| d.from == key)
        {
            self.fail_download(UNAVAILABLE, false);
        }
    }
    pub(super) fn poll_attachments(&mut self) {
        if let Some(d) = self.attachments.download.as_ref()
            && (d.progress.stopped()
                || d.last.elapsed() > Duration::from_secs(20)
                || self
                    .file_descriptor(d.from, d.group, d.room, d.message, false)
                    .as_ref()
                    != Some(&d.info))
        {
            self.fail_download(UNAVAILABLE, true);
        }
        // Keep only authorized publications and discard removed messages.
        // A channel file can remain available when no other member is online.
        let me = self.key.public();
        let id = self.me();
        self.attachments.sent.retain(|p| {
            let text = match p.to {
                Destination::Channel(room) => self.m.directory.channel(room).and_then(|c| {
                    self.m
                        .feeds
                        .get(&room)?
                        .post_text(me, p.message, c.generation)
                }),
                Destination::Group(ref group) => self.groups.get(&group.id()).and_then(|thread| {
                    thread
                        .rows
                        .iter()
                        .find(|m| m.author == id && m.id == p.message)
                        .map(|m| m.text.as_str())
                }),
                Destination::Direct(other) => self.peers.get(&other).and_then(|user| {
                    user.thread
                        .iter()
                        .find(|m| m.author == id && m.id == p.message)
                        .map(|m| m.text.as_str())
                }),
            };
            text.and_then(Info::parse)
                .is_some_and(|(_, info)| &info == p.file.info())
        });
        let mut ready = self
            .peers
            .iter()
            .filter(|(_, p)| p.attachments.upload.is_some() && p.bulk_ready())
            .map(|(&k, p)| (p.attachments.last, k))
            .collect::<Vec<_>>();
        ready.sort_unstable();
        let call = self.presence.room != 0;
        for (_, peer) in ready.into_iter().take(if call { 1 } else { 2 }) {
            let mut u = self
                .peers
                .get_mut(&peer)
                .unwrap()
                .attachments
                .upload
                .take()
                .unwrap();
            let Some(file) = self.file_for(peer, u.group, u.room, u.message) else {
                self.file_frame(peer, Frame::Missing { request: u.request });
                continue;
            };
            let size = file.info().size;
            let end = (u.offset + if call { CHUNK / 3 } else { CHUNK }).min(size);
            let frame = Frame::Data {
                request: u.request,
                offset: u.offset as u32,
                data: encode(&file.data()[u.offset..end]),
            };
            let link = &mut self.peers.get_mut(&peer).unwrap().attachments;
            link.last = Some(Instant::now());
            if end < size {
                u.offset = end;
                link.upload = Some(u);
            }
            self.file_frame(peer, frame);
        }
    }
}
