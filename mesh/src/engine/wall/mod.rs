//! Optional, authenticated per-server wallpaper exchange. Approved metadata
//! travels independently of compressed images. No member can forward a private
//! submission, even if a third party knows its hash and sequence number.
use super::*;
use crate::{
    identity::{Signed, bytes, decode, encode},
    wall::{
        Artwork, CHUNK, Catalog, Frame, Gallery, MAX_APPROVED, MAX_PENDING, Picture, Request,
        Suggestion, View,
    },
    wire::WALL_OFFER,
};
use crossbeam_channel::{Sender, TryRecvError};

mod storage;
mod transfer;

type Reply = Sender<Result<()>>;
const RETRY: Duration = Duration::from_secs(12);

#[derive(Default)]
pub(super) struct Link {
    ping_sent: bool,
    pub offered: bool,
    sent: (u64, u32),
    inventory: (u64, u32),
    review_sent: Option<(u64, Vec<u64>)>,
    review: Option<(u64, Vec<u64>)>,
    proposed: Option<u64>,
    // At most one cancellation in flight per authenticated owner link.
    // On the owner this is the request waiting for the next checkpoint.
    withdrawal: Option<u64>,
    suggestion: Option<Suggestion>,
    upload: Option<Upload>,
    last_chunk: Option<Instant>,
    failed: Option<Instant>,
}

struct Upload {
    request: u64,
    hash: String,
    serial: u64,
    offset: usize,
}

struct Download {
    request: u64,
    source: PublicKey,
    last: Instant,
    serial: u64,
    image: Artwork,
    data: Vec<u8>,
}

pub(super) struct Session {
    pub view: Arc<View>,
    current: Gallery,
    disk: storage::Disk,
    writing: bool,
    reply: Option<Reply>,
    incoming: Option<(Catalog, Signed)>,
    download: Option<Download>,
    checking: Option<PublicKey>,
    failure: Option<Instant>,
    last_upload: Option<Instant>,
}

impl Session {
    // A verified revocation must stop rendering immediately even when
    // saving our replica fails. Local edits still wait for a durable commit.
    fn update_view(&mut self) {
        let mut view = if let Some((catalog, signed)) = &self.incoming
            && catalog.revision > self.current.catalog.revision
        {
            let mut visible = self.current.clone();
            visible.adopt(catalog.clone(), signed.clone());
            visible.view()
        } else {
            self.current.view()
        };
        view.owner_offset_ms = self.view.owner_offset_ms;
        self.view = Arc::new(view);
    }

    pub(super) fn new(vault: &dyn Vault, m: &Membership) -> Result<Self> {
        let server = m.me.server;
        Ok(Self {
            view: Arc::default(),
            current: Gallery::empty(server),
            disk: storage::Disk::new(server, m.me.device, vault.wall_store())?,
            writing: true,
            reply: None,
            incoming: None,
            download: None,
            checking: None,
            failure: None,
            last_upload: None,
        })
    }

    fn save(&mut self, next: Gallery, received: Option<(Artwork, Vec<u8>)>) -> Result<()> {
        ensure!(!self.writing, "Aguarde a gravação dos fundos.");
        self.disk.save(storage::Work { next, received })?;
        self.writing = true;
        Ok(())
    }
}

impl Engine<'_> {
    fn wall_link(&self, from: PublicKey) -> bool {
        let charter = &self.m.directory.charter;
        !self.ended
            && !self.m.trust.paused(from)
            && self.wall.view.ready
            && charter.permits(&self.m.me)
            && self.peers.get(&from).is_some_and(|p| {
                p.wall.offered
                    && p.wall.ping_sent
                    && p.permit.device == from
                    && charter.permits(&p.permit)
                    && self.m.me.overlaps(&p.permit)
            })
    }

    fn wall_sender(&self, from: PublicKey) -> bool {
        !self.m.trust.paused(from)
            && self
                .m
                .contacts
                .items
                .get(&from)
                .is_some_and(|c| self.m.directory.charter.permits(&c.permit))
    }

    pub(super) fn wall_action(&mut self, action: Request, reply: &Reply) -> Result<()> {
        ensure!(
            !self.ended && self.wall.view.ready && self.m.directory.charter.permits(&self.m.me),
            "Aguarde a galeria do servidor."
        );
        ensure!(!self.wall.writing, "Aguarde a gravação dos fundos.");
        ensure!(
            self.wall.view.revision == self.wall.current.catalog.revision,
            "Aguarde a sincronização da galeria."
        );
        if let Request::Review {
            author,
            serial,
            approve,
        } = &action
        {
            ensure!(
                !*approve || self.wall_sender(*author),
                "Quem enviou a foto já saiu do servidor."
            );
            ensure!(
                self.peers
                    .get(author)
                    .is_none_or(|p| p.wall.withdrawal != Some(*serial)),
                "Aguarde a gravação dos fundos."
            );
        }
        let next = self.wall.current.change(&self.key, action)?;
        self.wall.save(next, None)?;
        self.wall.reply = Some(reply.clone());
        Ok(())
    }

    fn wall_frame(&mut self, to: PublicKey, frame: Frame) {
        self.send(to, Op::Wall { frame });
    }

    pub(super) fn receive_wall(&mut self, from: PublicKey, frame: Frame) -> Result<()> {
        ensure!(self.wall_link(from), "Unexpected gallery frame");
        let owner = self.info.server;
        match frame {
            Frame::Catalog { update } => {
                if self.wall.current.signed.as_ref() != Some(&update) {
                    let catalog = Catalog::open(owner, &update)?;
                    if catalog.revision > self.wall.current.catalog.revision
                        && self
                            .wall
                            .incoming
                            .as_ref()
                            .is_none_or(|(c, _)| c.revision < catalog.revision)
                    {
                        self.wall.incoming = Some((catalog, update));
                        self.wall.update_view();
                        self.refresh();
                    }
                }
            }
            Frame::Have {
                revision,
                available,
            } => {
                ensure!(
                    revision != 0 && available < (1 << MAX_APPROVED),
                    "Invalid gallery inventory"
                );
                let link = &mut self.peers.get_mut(&from).unwrap().wall;
                if revision >= link.inventory.0 {
                    link.inventory = (revision, available);
                }
            }
            Frame::Propose { serial, image } => {
                ensure!(
                    self.info.owned_by(self.m.me.device) && serial > 0,
                    "Only the owner reviews suggestions"
                );
                image.check()?;
                let seen = self
                    .wall
                    .current
                    .seen
                    .get(&from)
                    .copied()
                    .unwrap_or_default();
                let link = &mut self.peers.get_mut(&from).unwrap().wall;
                if serial > seen && link.suggestion.as_ref().is_none_or(|s| s.serial <= seen) {
                    link.suggestion = Some(Suggestion {
                        author: from,
                        serial,
                        image,
                    });
                }
            }
            Frame::Withdraw { serial } => {
                ensure!(
                    self.info.owned_by(self.m.me.device)
                        && from != owner
                        && self.wall_sender(from)
                        && serial > 0,
                    "Invalid gallery withdrawal"
                );
                let link = &mut self.peers.get_mut(&from).unwrap().wall;
                ensure!(
                    link.withdrawal.is_none_or(|id| id == serial),
                    "Overlapping gallery withdrawals"
                );
                link.withdrawal = Some(serial);
                if link.suggestion.as_ref().is_some_and(|s| s.serial == serial) {
                    link.suggestion = None;
                }
                if self
                    .wall
                    .download
                    .as_ref()
                    .is_some_and(|d| d.source == from && d.serial == serial)
                {
                    self.wall.download = None;
                }
            }
            Frame::Review { seen, pending } => {
                ensure!(
                    from == owner
                        && pending.len() <= MAX_PENDING
                        && pending.iter().all(|&id| id > 0 && id <= seen)
                        && pending.windows(2).all(|w| w[0] < w[1]),
                    "Invalid private gallery review"
                );
                let link = &mut self.peers.get_mut(&from).unwrap().wall;
                if link.review.as_ref().is_none_or(|(last, _)| *last <= seen) {
                    if link
                        .withdrawal
                        .is_some_and(|id| id <= seen && !pending.contains(&id))
                    {
                        link.withdrawal = None;
                    }
                    link.review = Some((seen, pending));
                }
            }
            Frame::Get {
                request,
                hash,
                serial,
            } => {
                ensure!(
                    request != 0 && hash.len() == 43 && bytes::<32>(&hash).is_ok(),
                    "Invalid gallery request"
                );
                if self.wall_file(from, serial, &hash).is_some() {
                    self.peers.get_mut(&from).unwrap().wall.upload = Some(Upload {
                        request,
                        hash,
                        serial,
                        offset: 0,
                    });
                }
            }
            Frame::Chunk {
                request,
                offset,
                data,
            } => {
                self.wall_chunk(from, request, offset, &data)?;
            }
        }
        Ok(())
    }

    fn wall_storage(&mut self) {
        if !self.wall.writing {
            return;
        }
        let result = match self.wall.disk.result.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!("Gravação dos fundos interrompida."))
            }
            Ok(result) => result,
        };
        self.wall.writing = false;
        let source = self.wall.checking.take();
        match result {
            Ok(Some(next)) => {
                self.wall.failure = None;
                self.wall.current = next;
                self.wall.update_view();
                self.refresh();
                if let Some(sender) = self.wall.reply.take() {
                    let _ = sender.try_send(Ok(()));
                }
            }
            Ok(None) => {
                if let Some(peer) = source.and_then(|k| self.peers.get_mut(&k)) {
                    // Try a different holder right away. A corrupt file must
                    // not block every other transfer for this server.
                    peer.wall.failed = Some(Instant::now());
                }
            }
            Err(e) => {
                if let Some(sender) = self.wall.reply.take() {
                    let _ = sender.try_send(Err(e.context("Não foi possível salvar os fundos.")));
                } else {
                    if self.wall.failure.is_none() {
                        self.app
                            .error("Não foi possível carregar ou gravar os fundos do servidor.");
                    }
                    self.wall.failure = Some(Instant::now());
                }
            }
        }
    }

    fn update_wall(&mut self) -> Result<()> {
        if let Some((catalog, signed)) = &self.wall.incoming {
            if catalog.revision > self.wall.current.catalog.revision {
                let mut next = self.wall.current.clone();
                next.adopt(catalog.clone(), signed.clone());
                return self.wall.save(next, None);
            }
            self.wall.incoming = None;
        }
        let owner = self.info.server;
        if self.info.owned_by(self.m.me.device) {
            if self.wall.current.seen.keys().any(|&k| !self.wall_sender(k)) {
                let mut next = self.wall.current.clone();
                next.seen.retain(|&k, _| self.wall_sender(k));
                next.pending.retain(|s| self.wall_sender(s.author));
                next.collect();
                return self.wall.save(next, None);
            }
            let mut next = None;
            let mut changed = false;
            for (&from, peer) in &self.peers {
                if let Some(serial) = peer.wall.withdrawal
                    && self.wall_link(from)
                    && self.wall_sender(from)
                {
                    changed |= next
                        .get_or_insert_with(|| self.wall.current.clone())
                        .withdraw(from, serial);
                }
            }
            if let Some(next) = next
                && changed
            {
                return self.wall.save(next, None);
            }
        } else if let Some((seen, pending)) =
            self.peers.get(&owner).and_then(|p| p.wall.review.as_ref())
        {
            let current = &self.wall.current;
            if current.delivered != *seen
                || current
                    .pending
                    .iter()
                    .any(|s| s.serial <= *seen && !pending.contains(&s.serial))
                || current
                    .withdrawing
                    .iter()
                    .any(|id| *id <= *seen && !pending.contains(id))
            {
                let mut next = current.clone();
                next.acknowledge(*seen, pending);
                return self.wall.save(next, None);
            }
            // Record that this serial may leave the device before sending
            // it. A crash between sending and the owner's private receipt
            // must not turn a pending withdrawal into a local-only delete.
            if let Some(item) = current.next_proposal(*seen)
                && item.serial > current.announced
            {
                let mut next = current.clone();
                next.announced = item.serial;
                return self.wall.save(next, None);
            }
        }
        self.fetch_wall()
    }

    pub(super) fn poll_walls(&mut self) {
        self.wall_storage();
        if self.ended || !self.m.directory.charter.permits(&self.m.me) {
            return;
        }
        if !self.wall.view.ready {
            // A locked vault or a temporary read error must never turn into
            // an empty catalog that could overwrite the last signed state.
            if !self.wall.writing && self.wall.failure.is_some_and(|t| t.elapsed() >= RETRY) {
                self.wall.failure = Some(Instant::now());
                self.wall.writing = self.wall.disk.reopen();
            }
            return;
        }
        if let Some(owner) = self.peers.get(&self.info.server)
            && owner.rtt.is_some()
            && self.wall_link(self.info.server)
            && self.wall.view.owner_offset_ms.abs_diff(owner.offset) >= 50
        {
            Arc::make_mut(&mut self.wall.view).owner_offset_ms = owner.offset;
            self.refresh();
        }
        if !self.wall.writing
            && self.wall.failure.is_none_or(|t| t.elapsed() >= RETRY)
            && let Err(e) = self.update_wall()
        {
            self.wall.failure = Some(Instant::now());
            self.app.error(e.to_string());
        }
        // Skip announcements while adopting a newer catalog. In particular,
        // a helper must not continue distributing a newly revoked picture.
        if self
            .wall
            .incoming
            .as_ref()
            .is_some_and(|(c, _)| c.revision > self.wall.current.catalog.revision)
        {
            return;
        }
        let inventory =
            self.wall
                .current
                .catalog
                .images
                .iter()
                .enumerate()
                .fold(0, |bits, (i, img)| {
                    if self.wall.current.pictures.contains_key(&img.hash) {
                        bits | (1 << i)
                    } else {
                        bits
                    }
                });
        let peers: Vec<_> = self.peers.keys().copied().collect();
        for key in peers {
            if !self.peers[&key].wall.ping_sent {
                self.peers.get_mut(&key).unwrap().wall.ping_sent = true;
                self.send(key, Op::Ping { nonce: WALL_OFFER });
            }
            if self.wall_link(key) {
                self.wall_announce(key, inventory);
            }
        }
        self.send_wall_files();
    }

    fn wall_announce(&mut self, key: PublicKey, inventory: u32) {
        let sent = self.peers[&key].wall.sent;
        let revision = self.wall.current.catalog.revision;
        if revision != sent.0
            && let Some(update) = self.wall.current.signed.clone()
        {
            self.wall_frame(key, Frame::Catalog { update });
        }
        if revision > 0 && (revision, inventory) != sent {
            self.wall_frame(
                key,
                Frame::Have {
                    revision,
                    available: inventory,
                },
            );
            self.peers.get_mut(&key).unwrap().wall.sent = (revision, inventory);
        }
        if self.info.owned_by(self.m.me.device) {
            let review = self.wall.current.review_summary(key);
            let link = &mut self.peers.get_mut(&key).unwrap().wall;
            if link
                .withdrawal
                .is_some_and(|id| id <= review.0 && !review.1.contains(&id))
            {
                link.withdrawal = None;
                // Send an explicit receipt even when approval or rejection
                // beat the cancellation and this summary is a duplicate.
                link.review_sent = None;
            }
            if link
                .suggestion
                .as_ref()
                .is_some_and(|s| s.serial <= review.0)
            {
                link.suggestion = None;
            }
            if link.review_sent.as_ref() != Some(&review) {
                link.review_sent = Some(review.clone());
                self.wall_frame(
                    key,
                    Frame::Review {
                        seen: review.0,
                        pending: review.1,
                    },
                );
            }
        } else if key == self.info.server && !self.wall.writing {
            let link = &mut self.peers.get_mut(&key).unwrap().wall;
            let Some((seen, pending)) = &link.review else {
                return;
            };
            if link.withdrawal.is_some() {
                return;
            }
            if let Some(item) = self.wall.current.next_proposal(*seen) {
                if link.proposed == Some(item.serial) || item.serial > self.wall.current.announced {
                    return;
                }
                link.proposed = Some(item.serial);
                let frame = Frame::Propose {
                    serial: item.serial,
                    image: item.image.clone(),
                };
                self.wall_frame(key, frame);
            } else if let Some(&serial) = self.wall.current.withdrawing.first()
                && (serial > *seen || pending.contains(&serial))
            {
                link.withdrawal = Some(serial);
                self.wall_frame(key, Frame::Withdraw { serial });
            }
        }
    }
}
