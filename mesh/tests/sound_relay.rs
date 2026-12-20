//! Recovery through authenticated peers. Each Node has a real independent
//! identity, isolated transport and disk worker. No production credentials.
mod common;
#[path = "sound_relay/internet.rs"]
mod internet;
use anyhow::{Context, Result};
use common::*;
use peer_rooms::{
    Channel, Command, Device, Ephemeral, Node, Policy, PublicKey, Summary, Vault,
    model::{Client, Kind},
    short_id,
    soundboard::*,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

fn ask(n: &Node, action: Request) -> Result<Option<Clip>> {
    n.control
        .soundboard(action)?
        .recv_timeout(Duration::from_secs(12))?
}

fn status(n: &Node, id: Id) -> Option<Availability> {
    n.control.view().sound_status.get(&id).copied()
}

fn stop(n: &Node) -> Result<()> {
    n.control.shutdown();
    wait(8, || n.control.is_stopped())
}

fn audio(seconds: usize) -> Result<Clip> {
    Clip::encode(&vec![[100, -47]; RATE * seconds])
}

fn labels(name: &str) -> Labels {
    Labels {
        name: name.into(),
        category: "Jogos".into(),
        icon: Icon::Emoji(6),
    }
}

fn publish(n: &Node, labels: Labels, clip: &Clip) -> Result<Id> {
    ask(n, Request::Add(labels, clip.clone()))?;
    let v = n.control.view();
    Ok(v.soundboard
        .sounds
        .iter()
        .find(|s| s.id.author == v.device && s.hash == clip.sha256())
        .context("Published slot")?
        .id)
}

fn ready_copy(n: &Node, id: Id, labels: &Labels, clip: &Clip) -> Result<()> {
    wait(10, || status(n, id) == Some(Availability::Local)).context("Local copy")?;
    let view = n.control.view();
    let sound = view
        .soundboard
        .find(id)
        .context("Original author and revision")?;
    assert!(sound.labels == *labels);
    assert_eq!(sound.frames, clip.frames());
    assert_eq!(sound.hash, clip.sha256());
    let copy = ask(n, Request::Local(id))?.context("Verified local clip")?;
    assert_eq!(copy.bytes(), clip.bytes());
    Ok(())
}

#[derive(Default)]
struct Files {
    copies: HashMap<(PublicKey, [u8; 32]), Clip>,
    writes: usize,
    reads: usize,
    originals: usize,
    error: Option<std::io::ErrorKind>,
}
#[derive(Clone, Default)]
struct Disk {
    backup: Memory,
    files: Arc<Mutex<Files>>,
    manual: bool,
    private: bool,
}
impl Disk {
    fn reopen(&self) -> Result<Node> {
        Device::restore(&self.backup.0.lock().unwrap())?.start(self.clone())
    }
}
impl Vault for Disk {
    fn store(&mut self, info: &Summary, bytes: &[u8]) -> Result<()> {
        self.backup.store(info, bytes)
    }
    fn download_sounds(&self) -> bool {
        !self.manual
    }
    fn share_cached_sounds(&self) -> bool {
        !self.private
    }
    fn sound_store(&self) -> Option<Box<dyn Store>> {
        Some(Box::new(self.clone()))
    }
}
impl Store for Disk {
    fn load(&mut self, server: PublicKey, hash: [u8; 32]) -> Result<Option<Clip>> {
        let mut files = self.files.lock().unwrap();
        files.reads += 1;
        Ok(files.copies.get(&(server, hash)).cloned())
    }
    fn store(&mut self, server: PublicKey, clip: &Clip, original: bool) -> Result<()> {
        let mut files = self.files.lock().unwrap();
        if let Some(kind) = files.error {
            return Err(std::io::Error::from(kind).into());
        }
        files.copies.insert((server, clip.sha256()), clip.clone());
        files.writes += 1;
        files.originals += usize::from(original);
        Ok(())
    }
    fn inventory(&mut self, server: PublicKey) -> Result<Option<Vec<[u8; 32]>>> {
        Ok(Some(
            self.files
                .lock()
                .unwrap()
                .copies
                .keys()
                .filter_map(|(s, h)| (*s == server).then_some(*h))
                .collect(),
        ))
    }
    fn retain(
        &mut self,
        server: PublicKey,
        originals: &[[u8; 32]],
        active: &[[u8; 32]],
    ) -> Result<()> {
        self.files
            .lock()
            .unwrap()
            .copies
            .retain(|(s, h), _| *s != server || originals.contains(h) || active.contains(h));
        Ok(())
    }
}

#[test]
fn veto_on_an_offline_author_also_stops_cached_redistribution_across_restart() -> Result<()> {
    let voice = Channel::new("Call", Kind::Voice, 0);
    let owner = create(Policy::Isolated, vec![voice])?.start(Ephemeral)?;
    let ticket = invite(&owner, 0, false)?;
    let author = Device::join(ticket.clone(), profile(1))?.start(Ephemeral)?;
    ready(&author)?;
    let clip = audio(1)?;
    let label = labels("Synthetic");
    let id = publish(&author, label.clone(), &clip)?;
    ready_copy(&owner, id, &label, &clip)?;
    stop(&author)?;
    wait(4, || owner.control.view().online == 1)?;
    let disk = Disk::default();
    let helper = Device::join(ticket.clone(), profile(2))?.start(disk.clone())?;
    ready(&helper)?;
    ready_copy(&helper, id, &label, &clip)?;
    assert_eq!(helper.control.view().contacts, 1);
    owner.control.request(Command::ShareCachedSounds(false))?;
    helper
        .control
        .request(Command::BlockDevice { device: id.author })?;
    wait(4, || {
        !owner.control.view().share_cached_sounds
            && helper.control.view().security.paused(id.author)
            && helper.control.view().soundboard.find(id).is_none()
            && status(&helper, id).is_none()
    })?;
    for request in [
        Request::Preview(id),
        Request::Download(id),
        Request::Local(id),
    ] {
        assert!(ask(&helper, request).is_err());
    }
    stop(&helper)?;
    let helper = disk.reopen()?;
    ready(&helper)?;
    assert!(helper.control.view().security.paused(id.author));
    let reader = Device::join(ticket, profile(3))?.start(Ephemeral)?;
    ready(&reader)?;
    wait(6, || {
        reader.control.view().online == 3 && helper.control.view().online == 3
    })?;
    std::thread::sleep(Duration::from_millis(1200));
    assert!(reader.control.view().soundboard.find(id).is_none());
    assert!(reader.control.effects.is_empty());
    helper
        .control
        .request(Command::UnblockDevice { device: id.author })?;
    ready_copy(&helper, id, &label, &clip)?;
    ready_copy(&reader, id, &label, &clip)?;
    assert_eq!(disk.files.lock().unwrap().writes, 1);
    for n in [&owner, &reader, &helper] {
        stop(n)?;
    }
    Ok(())
}

#[test]
fn first_join_offline_author_no_route_and_new_helpers_survive_restart() -> Result<()> {
    let voice = Channel::new("Arcade", Kind::Voice, 0);
    let room = voice.id;
    let owner = create(Policy::Isolated, vec![voice])?.start(Ephemeral)?;
    let invite = invite(&owner, 0, false)?;
    let author = Device::join(invite.clone(), profile(1))?.start(Ephemeral)?;
    let helper = Device::join(invite.clone(), profile(2))?.start(Ephemeral)?;
    wait(8, || {
        author.control.view().online == 3 && helper.control.view().online == 3
    })?;
    let clip = audio(3)?;
    ask(&author, Request::Category("Trilha".into()))?;
    let labels = Labels {
        name: "Abertura".into(),
        category: "Trilha".into(),
        icon: Icon::photo(&vec![71; ICON_SIDE * ICON_SIDE * 4])?,
    };
    let id = publish(&author, labels.clone(), &clip)?;
    ready_copy(&owner, id, &labels, &clip)?;
    ready_copy(&helper, id, &labels, &clip)?;
    stop(&author)?;
    wait(6, || {
        owner.control.view().online == 2 && helper.control.view().online == 2
    })?;

    let newcomer = Disk::default();
    let first = Device::join(invite.clone(), profile(3))?.start(newcomer.clone())?;
    ready(&first)?;
    wait(8, || first.control.view().online == 3)?;
    ready_copy(&first, id, &labels, &clip)
        .context("First-time guest with two eligible helpers and no contact for the author")?;
    assert_eq!(
        first.control.view().contacts,
        2,
        "No contact route for the offline author"
    );
    assert!(first.control.view().soundboard.has_category("Trilha"));
    let contacts = first.control.view().security;
    assert_eq!(contacts.confirmable.len(), 2);
    assert!(!contacts.confirmable.contains(&id.author));
    for n in [&first, &helper] {
        command(n, Client::Join { room })?;
    }
    wait(6, || {
        [&first, &helper]
            .iter()
            .all(|n| n.control.view().links.iter().any(|l| l.in_voice))
    })?;
    ask(&first, Request::Play(id))?;
    let event = helper
        .control
        .effects
        .recv_timeout(Duration::from_secs(3))?;
    assert_eq!(event.sound, id);
    assert_eq!(event.sender, first.control.view().device);
    assert_eq!(event.room, room);

    let manual = || Disk {
        manual: true,
        ..Default::default()
    };
    let second = Device::join(invite.clone(), profile(4))?.start(manual())?;
    let third = Device::join(invite, profile(5))?.start(manual())?;
    wait(10, || {
        [&first, &second, &third]
            .iter()
            .all(|n| n.control.view().online == 5 && n.control.view().soundboard.find(id).is_some())
    })?;
    stop(&owner)?;
    stop(&helper)?;
    stop(&first)?;
    wait(8, || {
        second.control.view().online == 2 && status(&second, id) == Some(Availability::Unavailable)
    })?;
    let first = newcomer.reopen()?;
    ready(&first)?;
    ready_copy(&first, id, &labels, &clip)
        .context("Preserve the off-route proof across restarts")?;
    assert_eq!(newcomer.files.lock().unwrap().writes, 1);
    wait(10, || status(&second, id) == Some(Availability::Remote))?;
    second.control.request(Command::DownloadSounds(true))?;
    ready_copy(&second, id, &labels, &clip)?;
    stop(&first)?;
    wait(8, || {
        third.control.view().online == 2 && status(&third, id) == Some(Availability::Remote)
    })?;
    assert_eq!(
        ask(&third, Request::Preview(id))?.unwrap().bytes(),
        clip.bytes()
    );
    ready_copy(&third, id, &labels, &clip)?;
    assert!(third.control.effects.is_empty());
    stop(&second)?;
    stop(&third)
}

#[test]
fn first_join_scoped_to_one_room_never_receives_another_rooms_sound() -> Result<()> {
    let left = Channel::new("A", Kind::Voice, 0);
    let right = Channel::new("B", Kind::Voice, 1);
    let (l, r) = (left.id, right.id);
    let owner = create(Policy::Isolated, vec![left, right])?.start(Ephemeral)?;
    let author = Device::join(invite(&owner, l, true)?, profile(1))?;
    let member = short_id(author.summary().server, author.public_key());
    let author = author.start(Ephemeral)?;
    ready(&author)?;
    let clip = audio(1)?;
    ask(&author, Request::Category("Privado".into()))?;
    let labels = Labels {
        name: "Segredo".into(),
        category: "Privado".into(),
        icon: Icon::photo(&vec![17; ICON_SIDE * ICON_SIDE * 4])?,
    };
    let id = publish(&author, labels.clone(), &clip)?;
    ready_copy(&owner, id, &labels, &clip)?;
    stop(&author)?;
    wait(6, || owner.control.view().online == 1)?;
    let excluded = Device::join(invite(&owner, r, true)?, profile(2))?.start(Ephemeral)?;
    let disk = Disk::default();
    let allowed = Device::join(invite(&owner, l, true)?, profile(3))?.start(disk.clone())?;
    ready(&excluded)?;
    ready_copy(&allowed, id, &labels, &clip)?;
    assert!(!excluded.control.view().soundboard.has_category("Privado"));
    assert!(excluded.control.view().soundboard.sounds.is_empty());
    assert!(ask(&excluded, Request::Preview(id)).is_err());
    command(&owner, Client::Kick { id: member })?;
    wait(7, || {
        allowed.control.view().soundboard.find(id).is_none()
            && !allowed.control.view().soundboard.has_category("Privado")
    })?;
    wait(7, || disk.files.lock().unwrap().copies.is_empty())?;
    assert!(ask(&allowed, Request::Local(id)).is_err());
    stop(&allowed)?;
    let allowed = disk.reopen()?;
    ready(&allowed)?;
    assert!(allowed.control.view().soundboard.find(id).is_none());
    assert!(ask(&allowed, Request::Preview(id)).is_err());
    stop(&allowed)?;
    stop(&excluded)?;
    stop(&owner)
}

fn source(n: &Node, id: Id) -> Option<PublicKey> {
    n.control.view().sound_sources.get(&id).copied()
}

#[test]
fn returning_author_without_audio_falls_back_then_recovers_pinned_original() -> Result<()> {
    let owner =
        create(Policy::Isolated, vec![Channel::new("A", Kind::Voice, 0)])?.start(Ephemeral)?;
    let invite = invite(&owner, 0, false)?;
    let original = Disk {
        manual: true,
        ..Default::default()
    };
    let author = Device::join(invite.clone(), profile(1))?.start(original.clone())?;
    ready(&author)?;
    let clip = audio(2)?;
    let label = labels("Sino");
    let id = publish(&author, label.clone(), &clip)?;
    ready_copy(&owner, id, &label, &clip)?;
    stop(&author)?;
    wait(6, || owner.control.view().online == 1)?;
    original.files.lock().unwrap().copies.clear();

    // Initially this member knows only the helper. Keep its own copy private
    // so it cannot inadvertently restore the author's original.
    let disk = Disk {
        private: true,
        manual: true,
        ..Default::default()
    };
    let reader = Device::join(invite, profile(2))?.start(disk.clone())?;
    let helper = owner.control.view().device;
    wait(8, || source(&reader, id) == Some(helper))?;
    let author = original.reopen()?;
    ready(&author)?;
    wait(8, || {
        source(&reader, id) == Some(id.author) && source(&author, id) == Some(helper)
    })?;
    let before = original.files.lock().unwrap().reads;
    let downloaded = reader.control.soundboard(Request::Download(id))?;
    // A dTsnd003 miss switches to the helper before the legacy 12s timeout.
    assert!(downloaded.recv_timeout(Duration::from_secs(5))??.is_none());
    ready_copy(&reader, id, &label, &clip)?;
    assert_eq!(original.files.lock().unwrap().reads, before + 1);
    assert_eq!(disk.files.lock().unwrap().writes, 1);
    assert!(reader.control.effects.is_empty());

    disk.files.lock().unwrap().copies.clear();
    owner.control.request(Command::ShareCachedSounds(false))?;
    reader.control.request(Command::RescanSounds)?;
    wait(6, || {
        [&reader, &author]
            .iter()
            .all(|n| status(n, id) == Some(Availability::Unavailable))
    })?;
    reader.control.request(Command::DownloadSounds(true))?;
    wait(5, || reader.control.view().download_sounds)?;
    assert_eq!(original.files.lock().unwrap().reads, before + 1);
    assert!(reader.control.effects.is_empty());

    owner.control.request(Command::ShareCachedSounds(true))?;
    ready_copy(&reader, id, &label, &clip)?;
    assert_eq!(disk.files.lock().unwrap().writes, 2);
    assert_eq!(original.files.lock().unwrap().reads, before + 1);
    wait(6, || source(&author, id) == Some(helper))?;
    assert!(ask(&author, Request::Download(id))?.is_none());
    ready_copy(&author, id, &label, &clip)?;
    assert_eq!(original.files.lock().unwrap().originals, 2);
    owner.control.request(Command::ShareCachedSounds(false))?;
    stop(&reader)?;
    disk.files.lock().unwrap().copies.clear();
    let reader = disk.reopen()?;
    wait(8, || source(&reader, id) == Some(id.author))?;
    assert!(ask(&reader, Request::Download(id))?.is_none());
    ready_copy(&reader, id, &label, &clip)?;
    assert!(reader.control.effects.is_empty());
    stop(&reader)?;
    stop(&author)?;
    stop(&owner)
}

#[test]
fn disk_full_retries_after_freeing_space_and_does_not_refill_explicit_eviction() -> Result<()> {
    let owner =
        create(Policy::Isolated, vec![Channel::new("A", Kind::Voice, 0)])?.start(Ephemeral)?;
    let invite = invite(&owner, 0, false)?;
    let clip = audio(2)?;
    let label = labels("Festa");
    let id = publish(&owner, label.clone(), &clip)?;
    let mut disk = Disk {
        manual: true,
        ..Default::default()
    };
    let reader = Device::join(invite, profile(1))?.start(disk.clone())?;
    wait(6, || status(&reader, id) == Some(Availability::Remote))?;
    for kind in [
        std::io::ErrorKind::StorageFull,
        std::io::ErrorKind::PermissionDenied,
    ] {
        disk.files.lock().unwrap().error = Some(kind);
        let message = ask(&reader, Request::Download(id))
            .err()
            .context("Expected storage failure")?
            .to_string();
        assert!(message.contains("espaço") && message.contains("permissões"));
        assert!(ask(&reader, Request::Local(id))?.is_none());
        assert_eq!(disk.files.lock().unwrap().writes, 0);
        wait(6, || status(&reader, id) == Some(Availability::Remote))?;
    }
    disk.files.lock().unwrap().error = None;
    reader.control.request(Command::DownloadSounds(true))?;
    reader.control.request(Command::RescanSounds)?;
    ready_copy(&reader, id, &label, &clip)?;
    // A different signed slot with the same object reuses the local bytes.
    ask(&owner, Request::Add(labels("Outra festa"), clip.clone()))?;
    wait(6, || {
        reader
            .control
            .view()
            .sound_status
            .values()
            .filter(|v| **v == Availability::Local)
            .count()
            == 2
    })?;
    assert_eq!(disk.files.lock().unwrap().writes, 1);
    disk.files.lock().unwrap().copies.clear();
    reader.control.request(Command::RescanSounds)?;
    wait(6, || status(&reader, id) == Some(Availability::Remote))?;
    assert!(ask(&reader, Request::Local(id))?.is_none());
    assert_eq!(disk.files.lock().unwrap().writes, 1);
    stop(&reader)?;

    disk.manual = false;
    disk.private = true;
    let reader = disk.reopen()?;
    ready_copy(&reader, id, &label, &clip)?;
    assert!(reader.control.view().download_sounds && !reader.control.view().share_cached_sounds);
    assert_eq!(disk.files.lock().unwrap().writes, 2);
    assert!(reader.control.effects.is_empty());
    stop(&reader)?;
    stop(&owner)
}

#[test]
fn interrupted_helper_switches_source_and_never_saves_a_partial_clip() -> Result<()> {
    let owner =
        create(Policy::Isolated, vec![Channel::new("A", Kind::Voice, 0)])?.start(Ephemeral)?;
    let invite = invite(&owner, 0, false)?;
    let author = Device::join(invite.clone(), profile(1))?.start(Ephemeral)?;
    let helper = Device::join(invite.clone(), profile(2))?.start(Ephemeral)?;
    wait(8, || author.control.view().online == 3)?;
    let clip = audio(22)?;
    let label = labels("Partida");
    let id = publish(&author, label.clone(), &clip)?;
    ready_copy(&owner, id, &label, &clip)?;
    ready_copy(&helper, id, &label, &clip)?;
    stop(&author)?;
    wait(6, || owner.control.view().online == 2)?;
    let disk = Disk {
        manual: true,
        ..Default::default()
    };
    let reader = Device::join(invite, profile(3))?.start(disk.clone())?;
    wait(10, || {
        reader.control.view().online == 3 && status(&reader, id) == Some(Availability::Remote)
    })?;
    let reply = reader.control.soundboard(Request::Preview(id))?;
    wait(5, || {
        status(&reader, id) == Some(Availability::Downloading) && source(&reader, id).is_some()
    })?;
    let initial = source(&reader, id).unwrap();
    let (first, other) = if initial == owner.control.view().device {
        (&owner, &helper)
    } else {
        (&helper, &owner)
    };
    // Leave time for a few 12 KiB chunks, far less than a complete transfer.
    std::thread::sleep(Duration::from_millis(650));
    assert_eq!(disk.files.lock().unwrap().writes, 0);
    stop(first)?;
    wait(6, || {
        status(&reader, id) == Some(Availability::Downloading)
            && source(&reader, id) == Some(other.control.view().device)
    })?;
    assert_eq!(
        reply
            .recv_timeout(Duration::from_secs(7))??
            .unwrap()
            .bytes(),
        clip.bytes()
    );
    ready_copy(&reader, id, &label, &clip)?;
    assert_eq!(disk.files.lock().unwrap().writes, 1);
    assert!(reader.control.effects.is_empty());
    stop(other)?;
    stop(&reader)
}

#[test]
fn relabel_offline_delete_restart_and_reuse_the_same_signed_slot() -> Result<()> {
    let owner = create(Policy::Isolated, vec![Channel::new("A", Kind::Voice, 0)])?.start(Disk {
        manual: true,
        private: true,
        ..Default::default()
    })?;
    let invite = invite(&owner, 0, false)?;
    ask(
        &owner,
        Request::Permissions(Permissions {
            edit: true,
            broadcast: true,
        }),
    )?;
    let original = Disk::default();
    let replica = Disk::default();
    let stale = Disk::default();
    let author = Device::join(invite.clone(), profile(1))?.start(original.clone())?;
    let helper = Device::join(invite.clone(), profile(2))?.start(replica.clone())?;
    let reader = Device::join(invite, profile(3))?.start(stale.clone())?;
    wait(8, || {
        author.control.view().online == 4 && author.control.view().soundboard.permissions.edit
    })?;
    let clip = audio(2)?;
    let old = labels("Antigo");
    let first = publish(&author, old.clone(), &clip)?;
    ready_copy(&helper, first, &old, &clip)?;
    ready_copy(&reader, first, &old, &clip)?;
    stop(&reader)?;
    let mut fresh = labels("Edição");
    fresh.category = "Reações".into();
    fresh.icon = Icon::photo(&vec![33; ICON_SIDE * ICON_SIDE * 4])?;
    ask(&author, Request::Edit(first, fresh.clone()))?;
    let edited = author.control.view().soundboard.sounds[0].id;
    assert!(
        edited.revision > first.revision
            && edited.author == first.author
            && edited.slot == first.slot
    );
    ready_copy(&helper, edited, &fresh, &clip)?;
    assert_eq!(replica.files.lock().unwrap().writes, 1);
    assert!(ask(&owner, Request::Remove(edited)).is_err());
    ask(&author, Request::Remove(edited))?;
    wait(7, || {
        helper.control.view().soundboard.sounds.is_empty()
            && replica.files.lock().unwrap().copies.is_empty()
    })?;
    stop(&author)?;
    stop(&helper)?;
    wait(6, || owner.control.view().online == 1)?;
    let helper = replica.reopen()?;
    ready(&helper)?;
    let reader = stale.reopen()?;
    wait(10, || {
        reader.control.view().online == 3
            && reader.control.view().soundboard.sounds.is_empty()
            && stale.files.lock().unwrap().copies.is_empty()
    })?;
    assert!(ask(&reader, Request::Preview(first)).is_err());
    assert!(
        helper.control.view().soundboard.sounds.is_empty(),
        "obsolete record must not win"
    );
    let author = original.reopen()?;
    ready(&author)?;
    let second = audio(1)?;
    let new = labels("Novo");
    let reused = publish(&author, new.clone(), &second)?;
    assert_eq!((reused.slot, reused.author), (first.slot, first.author));
    assert!(reused.revision > edited.revision + 1);
    for n in [&reader, &helper, &author] {
        ready_copy(n, reused, &new, &second)?;
        assert_eq!(n.control.view().soundboard.sounds.len(), 1);
        stop(n)?;
    }
    stop(&owner)
}

#[test]
fn opt_out_stops_active_transfers_without_hiding_own_sounds_then_revocation_ends_access()
-> Result<()> {
    let owner =
        create(Policy::Isolated, vec![Channel::new("A", Kind::Voice, 0)])?.start(Ephemeral)?;
    let invite = invite(&owner, 0, false)?;
    let author = Device::join(invite.clone(), profile(1))?;
    let member = short_id(author.summary().server, author.public_key());
    let author = author.start(Ephemeral)?;
    ready(&author)?;
    let clip = audio(15)?;
    let label = labels("Convidado");
    let id = publish(&author, label.clone(), &clip)?;
    ready_copy(&owner, id, &label, &clip)?;
    stop(&author)?;
    wait(6, || owner.control.view().online == 1)?;
    let own = audio(1)?;
    let own_label = labels("Autor local");
    let local = publish(&owner, own_label.clone(), &own)?;
    let disk = Disk {
        manual: true,
        ..Default::default()
    };
    let reader = Device::join(invite, profile(2))?.start(disk.clone())?;
    wait(8, || {
        [id, local]
            .iter()
            .all(|&key| status(&reader, key) == Some(Availability::Remote))
    })?;
    let initial = reader.control.soundboard(Request::Download(id))?;
    wait(4, || {
        status(&reader, id) == Some(Availability::Downloading) && source(&reader, id).is_some()
    })?;
    std::thread::sleep(Duration::from_millis(400));
    owner.control.request(Command::ShareCachedSounds(false))?;
    wait(5, || status(&reader, id) == Some(Availability::Unavailable))?;
    assert!(initial.recv_timeout(Duration::from_secs(2))?.is_err());
    assert!(disk.files.lock().unwrap().copies.is_empty());
    assert!(ask(&reader, Request::Download(local))?.is_none());
    ready_copy(&reader, local, &own_label, &own)?;
    reader.control.request(Command::DownloadSounds(true))?;
    owner.control.request(Command::ShareCachedSounds(true))?;
    wait(5, || {
        status(&reader, id) == Some(Availability::Downloading) && source(&reader, id).is_some()
    })?;
    reader.control.request(Command::DownloadSounds(false))?;
    wait(5, || status(&reader, id) == Some(Availability::Remote))?;
    assert_eq!(disk.files.lock().unwrap().writes, 1);
    let attempt = reader.control.soundboard(Request::Preview(id))?;
    wait(5, || {
        status(&reader, id) == Some(Availability::Downloading) && source(&reader, id).is_some()
    })?;
    std::thread::sleep(Duration::from_millis(400));
    command(&owner, Client::Kick { id: member })?;
    wait(7, || {
        reader.control.view().soundboard.find(id).is_none() && source(&reader, id).is_none()
    })?;
    assert!(attempt.recv_timeout(Duration::from_secs(2))?.is_err());
    assert_eq!(disk.files.lock().unwrap().writes, 1);
    assert!(reader.control.effects.is_empty());
    ready_copy(&reader, local, &own_label, &own)?;
    stop(&reader)?;
    stop(&owner)
}

#[test]
fn known_member_misses_publication_rejects_a_bad_holder_and_recovers_the_next_copy() -> Result<()> {
    let owner =
        create(Policy::Isolated, vec![Channel::new("A", Kind::Voice, 0)])?.start(Ephemeral)?;
    let invite = invite(&owner, 0, false)?;
    let author = Device::join(invite.clone(), profile(1))?.start(Ephemeral)?;
    let (one, two) = (Disk::default(), Disk::default());
    let a = Device::join(invite.clone(), profile(2))?.start(one.clone())?;
    let b = Device::join(invite.clone(), profile(3))?.start(two.clone())?;
    let disk = Disk {
        manual: true,
        ..Default::default()
    };
    let reader = Device::join(invite, profile(4))?.start(disk.clone())?;
    wait(10, || {
        [&owner, &author, &a, &b, &reader]
            .iter()
            .all(|n| n.control.view().online == 5)
    })?;
    stop(&reader)?;
    let clip = audio(2)?;
    let label = labels("Novidade");
    let id = publish(&author, label.clone(), &clip)?;
    ready_copy(&a, id, &label, &clip)?;
    ready_copy(&b, id, &label, &clip)?;
    stop(&author)?;
    stop(&owner)?;
    wait(8, || {
        a.control.view().online == 2 && b.control.view().online == 2
    })?;
    let reader = disk.reopen()?;
    wait(10, || {
        reader.control.view().online == 3 && status(&reader, id) == Some(Availability::Remote)
    })?;
    // Let both copies be announced, then damage just the selected holder
    // after it verified the file, simulating a read failure during use.
    std::thread::sleep(Duration::from_millis(500));
    let (bad, store, good) = if source(&reader, id) == Some(a.control.view().device) {
        (&a, &one, &b)
    } else {
        (&b, &two, &a)
    };
    let reads = store.files.lock().unwrap().reads;
    let wrong = Clip::encode(&vec![[45, 76]; RATE * 2])?;
    *store
        .files
        .lock()
        .unwrap()
        .copies
        .values_mut()
        .next()
        .unwrap() = wrong;
    assert!(
        reader
            .control
            .soundboard(Request::Download(id))?
            .recv_timeout(Duration::from_secs(5))??
            .is_none()
    );
    assert_eq!(store.files.lock().unwrap().reads, reads + 1);
    assert_ne!(status(bad, id), Some(Availability::Local));
    ready_copy(&reader, id, &label, &clip)?;
    assert_eq!(disk.files.lock().unwrap().writes, 1);
    assert!(reader.control.effects.is_empty());
    stop(good)?;
    stop(bad)?;
    wait(6, || reader.control.view().online == 1)?;
    // The index still lists the damaged bytes. Startup must verify, ignore
    // that copy and refill from the former reader, now the only good holder.
    let recovered = store.reopen()?;
    ready_copy(&recovered, id, &label, &clip)?;
    assert_eq!(store.files.lock().unwrap().writes, 2);
    stop(&reader)?;
    stop(&recovered)
}

#[test]
fn explicit_click_preempts_a_preload_and_repeated_hashes_are_written_once() -> Result<()> {
    let owner =
        create(Policy::Isolated, vec![Channel::new("A", Kind::Voice, 0)])?.start(Ephemeral)?;
    let disk = Disk::default();
    let reader = Device::join(invite(&owner, 0, false)?, profile(1))?.start(disk.clone())?;
    ready(&reader)?;
    let large = audio(24)?;
    let small = audio(1)?;
    let background = publish(&owner, labels("Fundo"), &large)?;
    wait(6, || {
        status(&reader, background) == Some(Availability::Downloading)
            && source(&reader, background).is_some()
    })?;
    let click = publish(&owner, labels("Prévia"), &small)?;
    wait(5, || status(&reader, click) == Some(Availability::Remote))?;
    let preview = ask(&reader, Request::Preview(click))?.unwrap();
    assert_eq!(preview.bytes(), small.bytes());
    assert_ne!(status(&reader, background), Some(Availability::Local));
    for i in 0..8 {
        ask(
            &owner,
            Request::Add(labels(&format!("Atalho {i}")), small.clone()),
        )?;
    }
    ready_copy(&reader, background, &labels("Fundo"), &large)?;
    wait(7, || {
        reader
            .control
            .view()
            .sound_status
            .values()
            .filter(|v| **v == Availability::Local)
            .count()
            == 10
    })?;
    assert_eq!(disk.files.lock().unwrap().writes, 2);
    assert!(reader.control.effects.is_empty());
    stop(&reader)?;
    stop(&owner)
}

#[test]
fn receiver_shutdown_then_signed_deletion_aborts_both_incomplete_downloads() -> Result<()> {
    let owner =
        create(Policy::Isolated, vec![Channel::new("A", Kind::Voice, 0)])?.start(Ephemeral)?;
    let disk = Disk {
        manual: true,
        ..Default::default()
    };
    let reader = Device::join(invite(&owner, 0, false)?, profile(1))?.start(disk.clone())?;
    ready(&reader)?;
    let id = publish(&owner, labels("Fase"), &audio(19)?)?;
    let begin = |n: &Node| -> Result<_> {
        wait(8, || status(n, id) == Some(Availability::Remote))?;
        let pending = n.control.soundboard(Request::Download(id))?;
        wait(6, || {
            status(n, id) == Some(Availability::Downloading) && source(n, id).is_some()
        })?;
        std::thread::sleep(Duration::from_millis(400));
        Ok(pending)
    };
    let _cancelled = begin(&reader)?;
    stop(&reader)?;
    wait(6, || owner.control.view().online == 1)?;
    assert_eq!(disk.files.lock().unwrap().writes, 0);
    let reader = disk.reopen()?;
    let pending = begin(&reader)?;
    ask(&owner, Request::Remove(id))?;
    wait(5, || reader.control.view().soundboard.find(id).is_none())?;
    assert!(pending.recv_timeout(Duration::from_secs(2))?.is_err());
    assert_eq!(disk.files.lock().unwrap().writes, 0);
    assert!(reader.control.effects.is_empty());
    stop(&reader)?;
    stop(&owner)
}
