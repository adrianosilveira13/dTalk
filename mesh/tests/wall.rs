//! Exercise the real isolated transport with disposable identities. A gallery
//! must be useful even when the owner, the submitter or both are offline.
mod common;
use anyhow::{Result, ensure};
use common::*;
use image::{DynamicImage, Rgb, RgbImage, codecs::jpeg::JpegEncoder};
use peer_rooms::{
    Channel, Device, Ephemeral, Node, Policy, PublicKey, Summary, Vault,
    model::Kind,
    wall::{Picture, Request, Snapshot, Store, View},
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[derive(Clone, Default)]
struct Local {
    profile: Memory,
    files: Arc<Mutex<Snapshot>>,
    fail: Arc<AtomicBool>,
}

impl Vault for Local {
    fn store(&mut self, info: &Summary, data: &[u8]) -> Result<()> {
        self.profile.store(info, data)
    }
    fn wall_store(&self) -> Option<Box<dyn Store>> {
        Some(Box::new(self.clone()))
    }
}
impl Store for Local {
    fn load(&mut self, _: PublicKey) -> Result<Snapshot> {
        Ok(self.files.lock().unwrap().clone())
    }
    fn save(&mut self, _: PublicKey, snapshot: &Snapshot) -> Result<()> {
        ensure!(!self.fail.load(Ordering::Relaxed), "Test write failure");
        *self.files.lock().unwrap() = snapshot.clone();
        Ok(())
    }
}
impl Local {
    fn resume(&self) -> Result<Node> {
        let d = Device::restore(&self.profile.0.lock().unwrap())?;
        d.start(self.clone())
    }
}

fn picture(seed: u8) -> Result<Picture> {
    let image = RgbImage::from_fn(320, 180, |x, y| {
        Rgb([
            seed.wrapping_add((x * y) as u8),
            (x * 13 + y) as u8,
            (y * 9) as u8,
        ])
    });
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, 86).encode_image(&DynamicImage::ImageRgb8(image))?;
    assert!(bytes.len() > 12 * 1024);
    Picture::from_jpeg(bytes.into())
}
fn gallery(n: &Node) -> Arc<View> {
    n.control.view().gallery
}
fn submit(n: &Node, request: Request) -> Result<()> {
    n.control
        .wall(request)?
        .recv_timeout(Duration::from_secs(4))?
}
fn show(slides: Vec<String>) -> Request {
    Request::Show {
        slides,
        seconds: 10,
        shade: 20,
    }
}
fn stop(n: &Node) -> Result<()> {
    n.control.shutdown();
    wait(6, || n.control.is_stopped())
}

#[test]
fn owner_reviews_then_helpers_restore_the_gallery_without_the_author() -> Result<()> {
    let admin = Local::default();
    let uploader = Local::default();
    let receiver = Local::default();
    let owner = create(
        Policy::Isolated,
        vec![Channel::new("Lounge", Kind::Voice, 0)],
    )?
    .start(admin.clone())?;
    let invitation = invite(&owner, 0, false)?;
    let guest = Device::join(invitation.clone(), profile(1))?.start(uploader.clone())?;
    let helper = Device::join(invitation.clone(), profile(2))?.start(Ephemeral)?;
    wait(8, || {
        [&guest, &owner, &helper]
            .iter()
            .all(|n| n.control.view().online == 3 && gallery(n).ready)
    })?;
    let a = picture(13)?;
    let b = picture(89)?;
    let id = a.description().hash.clone();
    let other = b.description().hash.clone();
    let author = guest.control.view().device;
    submit(&guest, Request::Submit(vec![a.clone(), b.clone()]))?;
    wait(12, || gallery(&owner).pending.len() == 2)?;
    let pending = gallery(&owner);
    let first = pending.pending[0].serial;
    let second = pending.pending[1].serial;
    wait(5, || gallery(&guest).delivered == second)?;
    for key in [&id, &other] {
        assert!(gallery(&guest).picture(key).is_some());
        assert!(pending.picture(key).is_some());
        assert!(gallery(&helper).picture(key).is_none());
    }
    assert!(pending.images.is_empty() && gallery(&helper).pending.is_empty());
    let review = |serial, approve| Request::Review {
        author,
        serial,
        approve,
    };
    assert!(submit(&guest, review(first, true)).is_err());
    assert!(submit(&guest, show(vec!["farol".into()])).is_err());
    assert!(submit(&helper, show(vec!["aurora".into()])).is_err());
    assert!(submit(&owner, show(vec![id.clone()])).is_err());
    stop(&guest)?;
    submit(&owner, review(second, false))?;
    assert!(gallery(&owner).picture(&other).is_none());
    submit(&owner, review(first, true))?;
    wait(7, || gallery(&helper).picture(&id).is_some())?;
    assert!(gallery(&helper).display.is_none());
    assert_eq!(gallery(&helper).picture(&id).unwrap().bytes(), a.bytes());
    assert!(gallery(&helper).picture(&other).is_none());
    submit(&owner, show(vec![id.clone()]))?;
    wait(4, || gallery(&helper).display == gallery(&owner).display)?;
    assert!(submit(&helper, Request::Revoke(id.clone())).is_err());
    submit(
        &owner,
        show(vec![id.clone(), "aurora".into(), "farol".into()]),
    )?;
    let newcomer = Device::join(invitation, profile(3))?.start(receiver.clone())?;
    wait(10, || {
        gallery(&newcomer).picture(&id).is_some()
            && gallery(&newcomer).display == gallery(&owner).display
    })?;
    let selected = gallery(&owner).display.clone().unwrap();
    assert_eq!(
        selected.slides,
        [id.clone(), "aurora".into(), "farol".into()]
    );
    assert_eq!(selected.seconds, 10);
    assert_eq!(selected.shade, 20);
    wait(5, || {
        newcomer.control.view().online == 3 && gallery(&helper).display.as_ref() == Some(&selected)
    })?;
    stop(&newcomer)?;
    stop(&owner)?;
    // Keep the enrollment and helper's address, discard all gallery data.
    *receiver.files.lock().unwrap() = Snapshot::default();
    let newcomer = receiver.resume()?;
    wait(14, || {
        gallery(&newcomer).display.as_ref() == Some(&selected)
            && gallery(&newcomer).picture(&id).is_some()
    })?;
    assert_eq!(gallery(&newcomer).picture(&id).unwrap().bytes(), a.bytes());
    assert!(gallery(&newcomer).picture(&other).is_none());
    stop(&newcomer)?;
    let owner = admin.resume()?;
    wait(12, || {
        owner.control.view().online == 2 && gallery(&owner).display.as_ref() == Some(&selected)
    })?;
    submit(&owner, show(vec![id.clone()]))?;
    submit(&owner, Request::Revoke(id.clone()))?;
    let reverted = |n: &Node| {
        let g = gallery(n);
        g.images.is_empty()
            && g.picture(&id).is_none()
            && g.display.as_ref().is_some_and(|d| d.slides == ["manga"])
    };
    wait(5, || reverted(&helper))?;
    let newcomer = receiver.resume()?;
    let guest = uploader.resume()?;
    wait(14, || {
        [&newcomer, &guest, &helper]
            .iter()
            .all(|n| reverted(n) && gallery(n).pending.is_empty())
    })?;
    assert!(gallery(&guest).picture(&other).is_none());
    assert!(gallery(&owner).pending.is_empty());
    assert!(receiver.files.lock().unwrap().images.is_empty());
    assert!(uploader.files.lock().unwrap().images.is_empty());
    submit(&owner, show(vec![]))?;
    wait(5, || {
        [&newcomer, &guest, &helper]
            .iter()
            .all(|n| gallery(n).display.is_none())
    })?;
    for n in [&newcomer, &helper, &guest, &owner] {
        stop(n)?;
    }
    Ok(())
}

#[test]
fn owner_failure_never_announces_and_an_offline_submission_remains_private() -> Result<()> {
    let admin = Local::default();
    let author = Local::default();
    let owner = create(
        Policy::Isolated,
        vec![Channel::new("Voice", Kind::Voice, 0)],
    )?
    .start(admin.clone())?;
    let code = invite(&owner, 0, false)?;
    let guest = Device::join(code.clone(), profile(1))?.start(author.clone())?;
    let helper = Device::join(code, profile(2))?.start(Ephemeral)?;
    let unrelated = create(
        Policy::Isolated,
        vec![Channel::new("Voice", Kind::Voice, 0)],
    )?
    .start(Ephemeral)?;
    wait(10, || {
        [&guest, &helper, &owner]
            .iter()
            .all(|n| n.control.view().online == 3 && gallery(n).ready)
    })?;
    let a = picture(43)?;
    let hash = a.description().hash.clone();
    stop(&owner)?;
    wait(5, || guest.control.view().online == 2)?;
    submit(&guest, Request::Submit(vec![a.clone()]))?;
    stop(&guest)?;
    let guest = author.resume()?;
    wait(9, || {
        guest.control.view().online == 2 && gallery(&guest).pending.len() == 1
    })?;
    assert!(gallery(&helper).pending.is_empty() && gallery(&helper).picture(&hash).is_none());
    let owner = admin.resume()?;
    wait(15, || gallery(&owner).pending.len() == 1)?;
    let s = gallery(&owner).pending[0].clone();
    let review = || Request::Review {
        author: s.author,
        serial: s.serial,
        approve: true,
    };
    admin.fail.store(true, Ordering::Relaxed);
    assert!(submit(&owner, review()).is_err());
    assert!(gallery(&owner).images.is_empty());
    assert_eq!(gallery(&owner).pending.len(), 1);
    assert!(gallery(&helper).picture(&hash).is_none());
    admin.fail.store(false, Ordering::Relaxed);
    submit(&owner, review())?;
    wait(8, || gallery(&helper).picture(&hash).is_some())?;
    assert!(gallery(&unrelated).images.is_empty() && gallery(&unrelated).picture(&hash).is_none());
    submit(&owner, show(vec![hash.clone()]))?;
    wait(5, || {
        gallery(&guest).display == gallery(&owner).display
            && gallery(&guest).picture(&hash).is_some()
            && gallery(&helper).display == gallery(&owner).display
    })?;
    // A full disk on a member must not leave the revoked photo visible or
    // advertised while the new signed state waits for a durable checkpoint.
    author.fail.store(true, Ordering::Relaxed);
    submit(&owner, Request::Revoke(hash.clone()))?;
    wait(5, || {
        [&guest, &helper].iter().all(|node| {
            let view = gallery(node);
            view.images.is_empty()
                && view.picture(&hash).is_none()
                && view.display.as_ref().is_some_and(|d| d.slides == ["manga"])
        })
    })?;
    for n in [&guest, &helper, &owner, &unrelated] {
        stop(n)?;
    }
    Ok(())
}

#[test]
fn withdrawals_survive_restarts_and_never_override_completed_reviews() -> Result<()> {
    let admin = Local::default();
    let member = Local::default();
    let owner = create(
        Policy::Isolated,
        vec![Channel::new("Voice", Kind::Voice, 0)],
    )?
    .start(admin.clone())?;
    let code = invite(&owner, 0, false)?;
    let guest = Device::join(code.clone(), profile(1))?.start(member.clone())?;
    let helper = Device::join(code, profile(2))?.start(Ephemeral)?;
    wait(10, || {
        [&guest, &helper, &owner]
            .iter()
            .all(|n| n.control.view().online == 3 && gallery(n).ready)
    })?;
    let pictures = vec![picture(11)?, picture(64)?, picture(132)?, picture(212)?];
    let hash = |i: usize| pictures[i].description().hash.clone();
    let author = guest.control.view().device;
    submit(&guest, Request::Submit(pictures.clone()))?;
    wait(12, || gallery(&owner).pending.len() == 4)?;
    let ids: Vec<_> = gallery(&owner).pending.iter().map(|p| p.serial).collect();
    wait(5, || gallery(&guest).delivered == ids[3])?;
    let cancel = |index: usize| Request::Withdraw { serial: ids[index] };
    let review = |index: usize, approve| Request::Review {
        author,
        serial: ids[index],
        approve,
    };
    assert!(submit(&helper, cancel(0)).is_err());
    assert!(submit(&owner, cancel(0)).is_err());
    assert_eq!(gallery(&owner).pending.len(), 4);
    assert!(gallery(&helper).pending.is_empty());
    stop(&owner)?;
    wait(7, || guest.control.view().online == 2)?;
    member.fail.store(true, Ordering::Relaxed);
    assert!(submit(&guest, cancel(0)).is_err());
    assert_eq!(gallery(&guest).pending.len(), 4);
    assert!(gallery(&guest).withdrawing.is_empty());
    member.fail.store(false, Ordering::Relaxed);
    for index in [3, 1, 2, 0] {
        submit(&guest, cancel(index))?;
    }
    assert_eq!(gallery(&guest).withdrawing, ids);
    assert!(gallery(&guest).pending.is_empty());
    assert!(member.files.lock().unwrap().images.is_empty());
    assert!(submit(&guest, cancel(0)).is_err());
    // No earlier offer exists for this photo, so cancelling locally needs
    // no tombstone and does not reveal the submission to the owner.
    submit(&guest, Request::Submit(vec![picture(222)?]))?;
    let hidden = gallery(&guest).pending[0].serial;
    submit(&guest, Request::Withdraw { serial: hidden })?;
    assert_eq!(gallery(&guest).withdrawing, ids);
    submit(&guest, Request::Submit(vec![pictures[0].clone()]))?;
    let new = gallery(&guest).pending[0].serial;
    assert!(new > hidden && hidden > ids[3]);
    stop(&guest)?;
    let owner = admin.resume()?;
    wait(12, || {
        owner.control.view().online == 2 && gallery(&owner).pending.len() == 4
    })?;
    // The owner completed three decisions before receiving the queued
    // withdrawals. Only the first submission can still be withdrawn.
    submit(&owner, review(1, true))?;
    submit(&owner, review(2, false))?;
    submit(&owner, review(3, true))?;
    submit(&owner, Request::Revoke(hash(3)))?;
    let revision = gallery(&owner).revision;
    let guest = member.resume()?;
    wait(18, || {
        let g = gallery(&guest);
        let inbox = gallery(&owner);
        g.withdrawing.is_empty()
            && g.delivered == new
            && g.pending.len() == 1
            && inbox.pending.len() == 1
            && inbox.pending[0].serial == new
            && g.picture(&hash(1)).is_some()
            && gallery(&helper).picture(&hash(1)).is_some()
    })?;
    assert!(submit(&owner, review(0, true)).is_err());
    for node in [&guest, &helper, &owner] {
        let g = gallery(node);
        assert_eq!(g.revision, revision);
        assert_eq!(g.images, [pictures[1].description().clone()]);
        assert!(g.picture(&hash(2)).is_none() && g.picture(&hash(3)).is_none());
    }
    assert!(gallery(&helper).picture(&hash(0)).is_none());
    assert!(gallery(&helper).withdrawing.is_empty());
    submit(&guest, Request::Withdraw { serial: new })?;
    wait(7, || {
        gallery(&guest).withdrawing.is_empty() && gallery(&owner).pending.is_empty()
    })?;
    assert!(gallery(&owner).picture(&hash(0)).is_none());
    assert!(gallery(&guest).picture(&hash(0)).is_none());
    assert_eq!(admin.files.lock().unwrap().images.len(), 1);
    stop(&owner)?;
    let owner = admin.resume()?;
    wait(12, || {
        owner.control.view().online == 3 && gallery(&owner).ready
    })?;
    assert!(gallery(&owner).pending.is_empty());
    assert!(
        submit(
            &owner,
            Request::Review {
                author,
                serial: new,
                approve: true
            }
        )
        .is_err()
    );
    for n in [&guest, &helper, &owner] {
        stop(n)?;
    }
    Ok(())
}

#[test]
fn withdrawing_during_transfer_closes_the_serial_and_retries_a_failed_checkpoint() -> Result<()> {
    let admin = Local::default();
    let member = Local::default();
    let owner = create(
        Policy::Isolated,
        vec![Channel::new("Voice", Kind::Voice, 0)],
    )?
    .start(admin.clone())?;
    let guest = Device::join(invite(&owner, 0, false)?, profile(1))?.start(member.clone())?;
    wait(9, || {
        [&guest, &owner]
            .iter()
            .all(|n| n.control.view().online == 2 && gallery(n).ready)
    })?;
    let pixels = RgbImage::from_fn(960, 720, |x, y| {
        Rgb([(x * y) as u8, (x * 13 + y) as u8, (y * 9) as u8])
    });
    let mut data = Vec::new();
    JpegEncoder::new_with_quality(&mut data, 83).encode_image(&DynamicImage::ImageRgb8(pixels))?;
    assert!(data.len() > 250 * 1024);
    let image = Picture::from_jpeg(data.into())?;
    let hash = image.description().hash.clone();
    submit(&guest, Request::Submit(vec![image]))?;
    let serial = gallery(&guest).pending[0].serial;
    wait(5, || {
        let files = member.files.lock().unwrap();
        let journal: serde_json::Value = serde_json::from_slice(&files.journal).unwrap();
        journal["announced"].as_u64() == Some(serial)
    })?;
    std::thread::sleep(Duration::from_millis(380));
    assert!(gallery(&owner).pending.is_empty());
    assert!(gallery(&guest).delivered < serial);
    admin.fail.store(true, Ordering::Relaxed);
    submit(&guest, Request::Withdraw { serial })?;
    assert_eq!(gallery(&guest).withdrawing, [serial]);
    assert!(gallery(&guest).picture(&hash).is_none());
    wait(5, || {
        owner
            .control
            .notices
            .try_iter()
            .any(|notice| matches!(notice, peer_rooms::Notice::Error(_)))
    })?;
    assert_eq!(gallery(&guest).withdrawing, [serial]);
    assert!(gallery(&owner).pending.is_empty() && gallery(&owner).picture(&hash).is_none());
    admin.fail.store(false, Ordering::Relaxed);
    wait(17, || {
        gallery(&guest).withdrawing.is_empty() && gallery(&guest).delivered == serial
    })?;
    let saved = admin.files.lock().unwrap().clone();
    assert!(saved.images.is_empty());
    assert!(gallery(&owner).pending.is_empty() && gallery(&owner).picture(&hash).is_none());
    assert_eq!(gallery(&owner).revision, 0);
    stop(&owner)?;
    stop(&guest)?;
    Ok(())
}

#[test]
fn scoped_members_share_only_approved_photos_and_removal_cancels_pending_review() -> Result<()> {
    use peer_rooms::{model::Client, short_id};
    let gameplay = Channel::new("Gameplay", Kind::Voice, 0);
    let lounge = Channel::new("Lounge", Kind::Voice, 1);
    let (left, right) = (gameplay.id, lounge.id);
    let owner = create(Policy::Isolated, vec![gameplay, lounge])?.start(Ephemeral)?;
    let author = Device::join(invite(&owner, left, true)?, profile(1))?.start(Ephemeral)?;
    let receiver = Device::join(invite(&owner, right, true)?, profile(2))?.start(Ephemeral)?;
    wait(9, || {
        owner.control.view().online == 3 && gallery(&author).ready && gallery(&receiver).ready
    })?;
    let first = picture(19)?;
    let second = picture(83)?;
    let approved = first.description().hash.clone();
    let declined = second.description().hash.clone();
    submit(&author, Request::Submit(vec![first, second]))?;
    wait(8, || gallery(&owner).pending.len() == 2)?;
    let queue = gallery(&owner);
    let review = |index: usize| Request::Review {
        author: queue.pending[index].author,
        serial: queue.pending[index].serial,
        approve: true,
    };
    submit(&owner, review(0))?;
    wait(7, || gallery(&receiver).picture(&approved).is_some())?;
    assert!(gallery(&receiver).pending.is_empty());
    assert!(gallery(&receiver).picture(&declined).is_none());
    let view = author.control.view();
    let id = short_id(view.info.server, view.device);
    command(&owner, Client::Kick { id })?;
    wait(7, || gallery(&owner).pending.is_empty())?;
    assert!(submit(&owner, review(1)).is_err());
    assert!(gallery(&owner).picture(&declined).is_none());
    assert!(gallery(&receiver).picture(&declined).is_none());
    assert!(gallery(&receiver).picture(&approved).is_some());
    for n in [&receiver, &author, &owner] {
        stop(n)?;
    }
    Ok(())
}
