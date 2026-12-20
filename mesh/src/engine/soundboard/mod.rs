//! Only the author's signed update can advance a slot. Cache helpers
//! preserve the original grant, signature, revision and digest.
use super::*;
use crate::{
    identity::{Signed, decode, encode},
    soundboard::{
        Availability, Change, Clip, Effect, EffectAction, Id, Key, Labels, Library, Record,
        Request, Track, size,
    },
};
use crossbeam_channel::Sender;
use storage::{Disk, Done, Work};
mod cache;
mod effects;
mod storage;
type Hash = [u8; 32];
#[cfg(test)]
mod tests;
mod transfer;
type Reply = Sender<Result<Option<Clip>>>;
const CHUNK: usize = 12 * 1024;
const WAIT: Duration = Duration::from_secs(12);

#[derive(Default)]
pub(super) struct Link {
    offered: bool,
    extended: bool,
    relay: bool,
    // Revision, availability and whether this offer included the grant.
    advertised: BTreeMap<(PublicKey, Key), (u64, bool, bool)>,
    // An older peer can announce a slot before we know the author. Keep
    // only the signature of an available offer until we verify that exact
    // record independently. No metadata or route is imported from a hint.
    deferred: HashSet<(PublicKey, [u8; 64])>,
    copies: HashMap<(PublicKey, u8), u64>,
    // A timeout is transient. An explicit miss lasts until a fresh offer,
    // a different revision or a new connection to that particular device.
    failed: HashMap<Id, Option<Instant>>,
    sent: BTreeMap<Key, u64>,
    last_update: Option<Instant>,
    last_get: Option<Instant>,
    last_edit: Option<Instant>,
    requested: Option<(Id, u64)>,
    queued: Option<(Id, u64)>,
    upload: Option<Upload>,
}
struct Upload {
    id: Id,
    request: u64,
    clip: Clip,
    offset: usize,
}
enum Fetch {
    Preload,
    Preview(Reply),
    Download(Reply),
}
enum Recovery {
    ReadingDisk(PublicKey),
    WaitingForOffer(PublicKey),
}
struct Download {
    id: Id,
    purpose: Fetch,
    request: u64,
    bytes: Vec<u8>,
    last: Instant,
    source: Option<PublicKey>,
    recovery: Option<Recovery>,
}
struct Editing {
    id: Id,
    labels: Labels,
    reply: Reply,
    at: Instant,
}
struct Pending {
    epoch: u64,
    key: Key,
    previous: Option<Arc<Record>>,
    reply: Option<Reply>,
}
pub(super) struct Session {
    pub(super) downloads: bool,
    pub(super) sharing: bool,
    pub(super) status: Arc<HashMap<Id, Availability>>,
    pub(super) sources: Arc<HashMap<Id, PublicKey>>,
    filtered: Option<(u64, crate::security::Trust, Arc<Library>)>,
    last_upload: Option<PublicKey>,
    cache: cache::Cache,
    disk: Disk,
    confirmed: u64,
    saving: Vec<Pending>,
    editing: Option<Editing>,
    preview: Option<Download>,
    pinning: bool,
    trim: bool,
}
impl Session {
    pub(super) fn new(vault: &dyn Vault, m: &Membership) -> Result<Self> {
        Ok(Self {
            downloads: vault.download_sounds(),
            sharing: vault.share_cached_sounds(),
            status: Arc::default(),
            sources: Arc::default(),
            filtered: None,
            last_upload: None,
            cache: cache::Cache::default(),
            disk: Disk::new(m.me.server, vault.sound_store())?,
            confirmed: m.board.epoch,
            saving: vec![],
            editing: None,
            preview: None,
            pinning: false,
            trim: true,
        })
    }

    pub(super) fn visible_library(&mut self, m: &Membership) -> Arc<Library> {
        if m.trust.blocked.is_empty() && m.trust.changes.is_empty() {
            self.filtered = None;
            return m.board.view.clone();
        }
        if let Some((epoch, trust, library)) = &self.filtered
            && *epoch == m.board.epoch
            && trust == &m.trust
        {
            return library.clone();
        }
        let library = m.board.library(|k| !m.trust.paused(k));
        self.filtered = Some((m.board.epoch, m.trust.clone(), library.clone()));
        library
    }
}

impl Engine<'_> {
    fn board_link(&self, key: PublicKey) -> bool {
        let charter = &self.m.directory.charter;
        !self.ended
            && charter.permits(&self.m.me)
            && self.peers.get(&key).is_some_and(|p| {
                p.board.offered
                    && p.permit.device == key
                    && charter.permits(&p.permit)
                    && self.m.me.overlaps(&p.permit)
            })
    }
    fn may_edit(&self, device: PublicKey) -> bool {
        device == self.info.server || self.m.board.view.permissions.edit
    }
    fn board_change(&mut self, change: Change, reply: Option<&Reply>) -> Result<()> {
        let me = self.key.public();
        let revision = self.m.board.next_revision(me)?;
        let record = Record::create(self.info.server, &self.key, revision, change)?;
        ensure!(
            self.board.saving.len() < 128,
            "Aguarde a gravação da biblioteca."
        );
        let key = record.key();
        let previous = self.m.board.records.get(&(me, key.clone())).cloned();
        self.m.board.insert(record)?;
        self.m.board.refresh();
        self.dirty = true;
        self.board.saving.push(Pending {
            epoch: self.m.board.epoch,
            key,
            previous,
            reply: reply.cloned(),
        });
        self.refresh();
        if let Err(error) = self.start_backup() {
            self.rollback_sounds();
            return Err(error);
        }
        Ok(())
    }
    pub(super) fn confirm_board(&mut self, epoch: u64) {
        if self.board.confirmed == epoch {
            return;
        }
        self.board.confirmed = epoch;
        self.board.trim = true;
        self.board.saving.retain(|change| {
            if change.epoch > epoch {
                return true;
            }
            if let Some(reply) = &change.reply {
                let _ = reply.try_send(Ok(None));
            }
            false
        });
    }
    /// Undo only local writes that have not been announced. Remote updates
    /// received during the checkpoint and older durable slots must survive.
    pub(super) fn rollback_sounds(&mut self) {
        if self.board.saving.is_empty() {
            return;
        }
        let me = self.key.public();
        let mut replies = Vec::new();
        for pending in self.board.saving.drain(..).rev() {
            let key = (me, pending.key);
            if let Some(old) = pending.previous {
                self.m.board.records.insert(key, old);
            } else {
                self.m.board.records.remove(&key);
            }
            if let Some(reply) = pending.reply {
                replies.push(reply);
            }
        }
        self.m.board.epoch += 1;
        self.m.board.refresh();
        self.dirty = true;
        self.refresh();
        for reply in replies {
            let _ = reply.try_send(Err(anyhow::anyhow!(
                "Falha ao salvar o som. Confira o espaço no disco e tente de novo."
            )));
        }
    }
    pub(super) fn board_action(&mut self, action: Request, reply: &Reply) -> Result<()> {
        let me = self.key.public();
        ensure!(
            !self.ended && self.m.directory.charter.permits(&self.m.me),
            "Servidor indisponível."
        );
        match action {
            Request::Category(name) => {
                let name = crate::soundboard::category(&name)
                    .context("Escolha um nome de categoria válido.")?;
                ensure!(
                    !self.m.board.view.has_category(&name),
                    "Esta categoria já existe."
                );
                self.board_change(Change::Category { name }, Some(reply))
            }
            Request::Permissions(permissions) => {
                ensure!(
                    me == self.info.server,
                    "Só o proprietário pode alterar as permissões."
                );
                self.board_change(Change::Rules { permissions }, Some(reply))
            }
            Request::Add(labels, clip) => {
                labels.validate()?;
                ensure!(
                    self.m.board.view.has_category(&labels.category),
                    "Categoria não encontrada."
                );
                ensure!(!self.board.pinning, "Aguarde o envio do som anterior.");
                self.m.board.vacant(me)?;
                self.board
                    .disk
                    .push(Work::Pin(labels, clip, reply.clone()))?;
                self.board.pinning = true;
                Ok(())
            }
            Request::Remove(id) => {
                ensure!(me == id.author, "Só quem enviou o som pode excluí-lo.");
                self.m
                    .board
                    .view
                    .find(id)
                    .context("O som mudou. Selecione-o de novo.")?;
                self.board_change(
                    Change::Slot {
                        slot: id.slot,
                        sound: None,
                    },
                    Some(reply),
                )
            }
            Request::Edit(id, labels) => {
                ensure!(
                    self.may_edit(me),
                    "Você não tem permissão para editar sons."
                );
                labels.validate()?;
                self.m
                    .board
                    .view
                    .find(id)
                    .context("O som mudou. Selecione-o de novo.")?;
                ensure!(
                    self.m.board.view.has_category(&labels.category),
                    "Categoria não encontrada."
                );
                if me == id.author {
                    return self.relabel(id, labels, Some(reply));
                }
                ensure!(
                    self.board_link(id.author),
                    "Quem enviou o som precisa estar online para editá-lo."
                );
                ensure!(
                    self.board.editing.is_none(),
                    "Uma edição está em andamento."
                );
                self.send(
                    id.author,
                    Op::SoundEdit {
                        slot: id.slot,
                        revision: id.revision,
                        labels: labels.clone(),
                    },
                );
                self.board.editing = Some(Editing {
                    id,
                    labels,
                    at: Instant::now(),
                    reply: reply.clone(),
                });
                Ok(())
            }
            Request::Preview(id) => self.fetch_sound(id, Fetch::Preview(reply.clone())),
            Request::Download(id) => self.fetch_sound(id, Fetch::Download(reply.clone())),
            Request::Local(id) => {
                ensure!(
                    !self.m.trust.paused(id.author),
                    "O autor deste som está bloqueado."
                );
                let sound = self.m.board.view.find(id).context("Som indisponível.")?;
                self.board
                    .disk
                    .push(Work::Local(sound.hash, sound.frames, reply.clone()))
            }
            Request::Play(id) => {
                self.broadcast_sound(id, self.presence.room, EffectAction::Play)?;
                let _ = reply.try_send(Ok(None));
                Ok(())
            }
            Request::InCall {
                room,
                sound,
                action,
            } => {
                self.broadcast_sound(sound, room, action)?;
                let _ = reply.try_send(Ok(None));
                Ok(())
            }
        }
    }
    fn relabel(&mut self, id: Id, labels: Labels, reply: Option<&Reply>) -> Result<()> {
        let old = self.m.board.view.find(id).context("Som indisponível.")?;
        ensure!(id.author == self.key.public(), "Identidade incorreta.");
        let track = Track {
            labels,
            frames: old.frames,
            hash: old.hash,
        };
        self.board_change(
            Change::Slot {
                slot: id.slot,
                sound: Some(track),
            },
            reply,
        )
    }
    pub(super) fn board_edit(
        &mut self,
        from: PublicKey,
        slot: u8,
        revision: u64,
        labels: Labels,
    ) -> Result<()> {
        ensure!(self.board_link(from), "Unexpected sound edit");
        let id = Id {
            author: self.key.public(),
            slot,
            revision,
        };
        // A stale request may cross a permission change, deletion or
        // an unrelated edit. It must never recreate or replace a sound.
        if !self.may_edit(from) || self.m.board.view.find(id).is_none() {
            return Ok(());
        }
        labels.validate()?;
        let link = &mut self.peers.get_mut(&from).unwrap().board;
        if link
            .last_edit
            .is_some_and(|t| t.elapsed() < Duration::from_millis(250))
        {
            return Ok(());
        }
        link.last_edit = Some(Instant::now());
        self.relabel(id, labels, None)
    }
    pub(super) fn board_update(&mut self, from: PublicKey, signed: Signed) -> Result<()> {
        ensure!(self.board_link(from), "Unexpected soundboard update");
        let record = Record::open(self.info.server, from, signed)?;
        if let Key::Slot(slot) = record.key() {
            let id = Id {
                author: from,
                slot,
                revision: record.revision,
            };
            self.peers.get_mut(&from).unwrap().board.failed.remove(&id);
        }
        self.accept_sound(record, None)
    }
    fn accept_sound(&mut self, record: Record, grant: Option<(Permit, Signed)>) -> Result<()> {
        let from = record.author;
        let key = record.key();
        if !self.m.board.receive(record)? {
            return Ok(());
        }
        if let Some(grant) = grant {
            self.m.board_grants.insert(from, grant);
        }
        self.m.board.refresh();
        if let Key::Slot(slot) = key {
            self.confirm_sound_hints(from, slot);
        }
        self.dirty = true;
        self.refresh();
        if let Some(edit) = &self.board.editing
            && edit.id.author == from
            && key == Key::Slot(edit.id.slot)
        {
            let edit = self.board.editing.take().unwrap();
            let matched = self.m.board.view.sounds.iter().any(|s| {
                s.id.author == from && s.id.slot == edit.id.slot && s.labels == edit.labels
            });
            let _ = edit.reply.try_send(if matched {
                Ok(None)
            } else {
                Err(anyhow::anyhow!(
                    "O som mudou em outro PC. Confira os dados."
                ))
            });
        }
        Ok(())
    }
    fn announce_sounds(&mut self, to: PublicKey) {
        let now = Instant::now();
        let me = self.key.public();
        let link = &mut self.peers.get_mut(&to).unwrap().board;
        if !self.board.saving.is_empty()
            || link
                .last_update
                .is_some_and(|t| t.elapsed() < Duration::from_millis(200))
        {
            return;
        }
        if let Some(((_, key), r)) = self
            .m
            .board
            .records
            .range((me, Key::Rules)..=(me, Key::Slot(u8::MAX)))
            .find(|((_, k), r)| link.sent.get(k) != Some(&r.revision))
        {
            link.last_update = Some(now);
            link.sent.insert(key.clone(), r.revision);
            let update = r.signed.clone();
            self.send(to, Op::SoundUpdate { update });
        }
    }
    pub(super) fn poll_sounds(&mut self) {
        while let Some(task) = self.board.disk.next() {
            match task {
                Done::Pinned(labels, clip, reply, saved) => {
                    self.board.pinning = false;
                    let result = saved.and_then(|_| {
                        let slot = self.m.board.vacant(self.key.public())?;
                        self.sound_found(clip.sha256(), true);
                        let track = Track {
                            labels,
                            hash: clip.sha256(),
                            frames: clip.frames(),
                        };
                        self.board_change(
                            Change::Slot {
                                slot,
                                sound: Some(track),
                            },
                            Some(&reply),
                        )
                    });
                    if let Err(e) = result {
                        self.board.trim = true;
                        let _ = reply.try_send(Err(e));
                    }
                }
                Done::Loaded(id, request, to, clip) => self.sound_loaded(id, request, to, clip),
                Done::Cached(id, hash, saved, inventory, reply) => {
                    self.board.cache.pending.remove(&hash);
                    self.board.cache.inventory(inventory);
                    self.finish_sound_cache(id, hash, saved, reply);
                }
                Done::Inventory(hashes) => {
                    self.board.cache.scanning = false;
                    self.board.cache.inventory(hashes);
                }
                Done::Verified(batch, ready) => {
                    self.board.cache.scanning = false;
                    for hash in batch {
                        self.sound_found(hash, ready.contains(&hash));
                    }
                }
                Done::Missing(hash) => self.sound_found(hash, false),
                Done::Error => {
                    self.board.cache.scanning = false;
                    self.app.error("Falha ao limpar os áudios deste servidor.");
                }
            }
        }
        if self.board.trim
            && !self.board.cache.scanning
            && !self.board.pinning
            && self.board.confirmed == self.m.board.epoch
            && self
                .board
                .disk
                .push(Work::Retain(self.m.board.view.clone(), self.key.public()))
                .is_ok()
        {
            self.board.trim = false;
            self.board.cache.scanning = true;
        }
        if self
            .board
            .editing
            .as_ref()
            .is_some_and(|e| e.at.elapsed() > WAIT)
        {
            let e = self.board.editing.take().unwrap();
            let _ = e.reply.try_send(Err(anyhow::anyhow!(
                "A edição não foi confirmada. Confira a conexão e as permissões."
            )));
        }
        self.check_preview();
        self.sync_sounds();
        let recipients: Vec<_> = self
            .peers
            .keys()
            .copied()
            .filter(|&to| self.board_link(to))
            .collect();
        for &to in &recipients {
            if !self.peers[&to].bulk_ready() {
                continue;
            }
            self.announce_sounds(to);
            self.announce_cache(to);
        }
        self.send_chunks(&recipients);
    }
}
