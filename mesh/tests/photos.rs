mod common;
#[path = "common/photo.rs"]
mod picture;
use anyhow::Result;
use common::*;
use peer_rooms::{model::*, *};
use picture::photo;
use std::{thread::sleep, time::Duration};

fn sees(n: &Node, name: &str, portrait: Option<&Photo>) -> bool {
    n.control
        .view()
        .roster
        .iter()
        .any(|r| r.profile.name == name && r.photo.as_ref() == portrait)
}

#[test]
fn photos_direct_changes_disable_reenable_remove_and_restart() -> Result<()> {
    let storage = Memory::default();
    let listener = Memory::default();
    let owner =
        create(Policy::Isolated, vec![Channel::new("A", Kind::Text, 0)])?.start(storage.clone())?;
    let ticket = invite(&owner, 0, false)?;
    let a = Device::join(ticket.clone(), profile(1))?.start(listener.clone())?;
    let b = Device::join(ticket, profile(2))?.start(Ephemeral)?;
    wait(8, || {
        a.control.view().online == 3 && b.control.view().online == 3
    })?;
    assert!(a.control.view().download_photos && b.control.view().download_photos);
    let photos = [photo(1)?, photo(2)?, photo(3)?];
    owner
        .control
        .request(Command::SetPhoto(Some(photos[0].clone())))?;
    wait(5, || {
        sees(&a, "Peer 0", Some(&photos[0])) && sees(&b, "Peer 0", Some(&photos[0]))
    })?;
    a.control.request(Command::DownloadPhotos(false))?;
    wait(3, || !a.control.view().download_photos)?;
    owner
        .control
        .request(Command::SetPhoto(Some(photos[1].clone())))?;
    wait(5, || {
        sees(&b, "Peer 0", Some(&photos[1])) && sees(&a, "Peer 0", None)
    })?;
    sleep(Duration::from_millis(900));
    assert!(sees(&a, "Peer 0", None));
    a.control.request(Command::DownloadPhotos(true))?;
    wait(5, || sees(&a, "Peer 0", Some(&photos[1])))?;
    a.control
        .request(Command::SetPhoto(Some(photos[2].clone())))?;
    wait(5, || {
        sees(&b, "Peer 1", Some(&photos[2])) && sees(&owner, "Peer 1", Some(&photos[2]))
    })?;
    owner
        .control
        .request(Command::SetPhoto(Some(photos[2].clone())))?;
    owner.control.request(Command::SetPhoto(None))?;
    wait(5, || sees(&a, "Peer 0", None) && sees(&b, "Peer 0", None))?;
    assert!(sees(&b, "Peer 1", Some(&photos[2])));
    b.control.shutdown();
    a.control.shutdown();
    owner.control.shutdown();
    let owner = storage.resume()?;
    let a = listener.resume()?;
    wait(10, || a.control.view().online == 2)?;
    owner.control.request(Command::SetPhoto(None))?;
    a.control
        .request(Command::SetPhoto(Some(photos[2].clone())))?;
    wait(6, || sees(&owner, "Peer 1", Some(&photos[2])))?;
    assert!(sees(&a, "Peer 0", None));
    owner
        .control
        .request(Command::SetPhoto(Some(photos[0].clone())))?;
    wait(6, || sees(&a, "Peer 0", Some(&photos[0])))?;
    a.control.shutdown();
    owner.control.shutdown();
    // Only signed records belong in a backup, never any of the three PNGs.
    assert!(listener.0.lock().unwrap().len() < photos[0].png().len());
    Ok(())
}

#[test]
fn photos_follow_channel_scope_and_revocation_and_never_use_bystanders() -> Result<()> {
    let left = Channel::new("A", Kind::Text, 0);
    let right = Channel::new("B", Kind::Text, 1);
    let (l, r) = (left.id, right.id);
    let host = create(Policy::Isolated, vec![left, right])?.start(Ephemeral)?;
    let device = Device::join(invite(&host, l, true)?, profile(1))?;
    let id = short_id(device.summary().server, device.public_key());
    let store = Memory::default();
    let a = device.start(store.clone())?;
    let b = Device::join(invite(&host, r, true)?, profile(2))?.start(Ephemeral)?;
    let p = photo(1)?;
    ready(&a)?;
    a.control.request(Command::SetPhoto(Some(p.clone())))?;
    wait(6, || {
        sees(&host, "Peer 1", Some(&p)) && sees(&host, "Peer 2", None)
    })?;
    a.control.shutdown();
    wait(5, || host.control.view().online == 2)?;
    let c = Device::join(invite(&host, 0, true)?, profile(3))?.start(Ephemeral)?;
    wait(6, || {
        sees(&c, "Peer 1", None) && c.control.view().online == 3
    })?;
    assert!(sees(&host, "Peer 1", Some(&p)));
    assert!(!b.control.view().roster.iter().any(|m| m.id == id));
    let a = store.resume()?;
    ready(&a)?;
    a.control.request(Command::SetPhoto(Some(p.clone())))?;
    wait(7, || sees(&c, "Peer 1", Some(&p)))?;
    assert!(!b.control.view().roster.iter().any(|m| m.id == id));
    command(&host, Client::Kick { id })?;
    wait(6, || {
        [&host, &c]
            .iter()
            .all(|n| !n.control.view().roster.iter().any(|m| m.id == id))
    })?;
    for n in [a, b, c, host] {
        n.control.shutdown();
    }
    Ok(())
}

#[test]
fn authorized_member_recovers_an_offline_photo_and_its_signed_removal() -> Result<()> {
    let server =
        create(Policy::Isolated, vec![Channel::new("Room", Kind::Text, 0)])?.start(Ephemeral)?;
    let ticket = invite(&server, 0, false)?;
    let author_store = Memory::default();
    let reader_store = Memory::default();
    let author = Device::join(ticket.clone(), profile(1))?.start(author_store.clone())?;
    let reader = Device::join(ticket, profile(2))?.start(reader_store.clone())?;
    wait(8, || {
        [&author, &reader, &server]
            .iter()
            .all(|n| n.control.view().online == 3)
    })?;
    assert!(server.control.view().share_cached_photos);
    reader.control.shutdown();

    let p = photo(4)?;
    author.control.request(Command::SetPhoto(Some(p.clone())))?;
    wait(5, || sees(&server, "Peer 1", Some(&p)))?;
    author.control.shutdown();
    server.control.request(Command::ShareCachedPhotos(false))?;
    wait(5, || {
        server.control.view().online == 1 && !server.control.view().share_cached_photos
    })?;

    // The reader has a verified contact for the author but has never even
    // seen this revision. A helper with sharing off sends it no copy.
    let reader = reader_store.resume()?;
    wait(8, || {
        reader.control.view().online == 2 && sees(&reader, "Peer 1", None)
    })?;
    sleep(Duration::from_millis(1100));
    assert!(sees(&reader, "Peer 1", None));
    reader.control.request(Command::DownloadPhotos(false))?;
    wait(3, || !reader.control.view().download_photos)?;
    server.control.request(Command::ShareCachedPhotos(true))?;
    wait(3, || server.control.view().share_cached_photos)?;
    sleep(Duration::from_millis(900));
    assert!(sees(&reader, "Peer 1", None));
    reader.control.request(Command::DownloadPhotos(true))?;
    wait(6, || sees(&reader, "Peer 1", Some(&p)))?;
    assert_eq!(reader.control.view().online, 2);
    reader.control.shutdown();

    // Memory persists records only. Reconnecting with no bytes must retry
    // the equal signed revision, even without a new publication.
    let reader = reader_store.resume()?;
    wait(8, || sees(&reader, "Peer 1", Some(&p)))?;
    let stale = reader_store.0.lock().unwrap().clone();
    reader.control.shutdown();
    let author = author_store.resume()?;
    ready(&author)?;
    author.control.request(Command::SetPhoto(None))?;
    wait(6, || sees(&server, "Peer 1", None))?;
    author.control.shutdown();
    wait(5, || server.control.view().online == 1)?;
    let reader = reader_store.resume()?;
    wait(8, || reader.control.view().online == 2)?;
    // Check the revision itself, not just the fallback avatar.
    let removed = |snapshot: &[u8]| -> Result<bool> {
        let snapshot: serde_json::Value = serde_json::from_slice(snapshot)?;
        let before: serde_json::Value = serde_json::from_slice(&stale)?;
        Ok(snapshot["photos"].is_object() && snapshot["photos"] != before["photos"])
    };
    wait(8, || {
        removed(&reader_store.0.lock().unwrap()).unwrap_or(false)
    })?;
    assert!(sees(&reader, "Peer 1", None));
    reader.control.shutdown();
    server.control.shutdown();
    Ok(())
}
