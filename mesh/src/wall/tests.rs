use super::*;
use image::{DynamicImage, RgbImage, codecs::jpeg::JpegEncoder};

fn picture(n: u8) -> Picture {
    let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(17, 11, image::Rgb([n, 80, 212])));
    let mut encoded = Vec::new();
    JpegEncoder::new_with_quality(&mut encoded, 85)
        .encode_image(&img)
        .unwrap();
    Picture::from_jpeg(encoded.into()).unwrap()
}

fn display(slides: Vec<String>) -> Display {
    Display {
        slides,
        since: 100_000,
        seconds: 5,
        shade: 10,
    }
}

#[test]
fn revoking_the_current_slide_advances_while_other_removals_keep_the_phase() {
    let mut show = display(vec!["a".into(), "b".into(), "c".into()]);
    let t = 106_000;
    assert_eq!(show.position(t), (1, 4_000));
    show.remove("a", t);
    assert_eq!(show.slides, ["b", "c"]);
    assert_eq!(show.position(t), (0, 4_000));
    show.remove("c", t);
    assert_eq!(show.slides, ["b"]);
    assert_eq!(show.position(t), (0, 4_000));
    show.remove("b", t);
    assert_eq!(show.slides, ["manga"]);
    let mut wrap = display(vec!["a".into(), "b".into(), "c".into()]);
    wrap.remove("c", 111_000);
    assert_eq!(wrap.position(111_000), (0, 5_000));
    let mut mid = display(vec!["a".into(), "b".into(), "c".into()]);
    mid.remove("b", t);
    assert_eq!(mid.slides, ["a", "c"]);
    assert_eq!(mid.position(t), (1, 5_000));
}

#[test]
fn slide_timing_uses_the_owner_estimate_without_changing_the_document() {
    let mut expression = display(vec!["manga".into(), "aurora".into(), "farol".into()]);
    expression.since = now();
    let mut view = View {
        display: Some(expression.clone()),
        owner_offset_ms: 6_000,
        ..Default::default()
    };
    assert_eq!(view.current().unwrap().1, 1);
    view.owner_offset_ms = -6_000;
    assert_eq!(view.current().unwrap().1, 0);
    assert_eq!(view.display.as_ref(), Some(&expression));
}

#[test]
fn gallery_signature_binds_approval_to_one_server_and_known_files() -> Result<()> {
    let owner = SecretKey::generate();
    let server = owner.public();
    let member = SecretKey::generate();
    let mut gallery = Gallery::empty(server);
    let img = picture(44);
    let hash = img.description.hash.clone();
    let show = |slides| Request::Show {
        slides,
        seconds: 5,
        shade: 30,
    };
    assert!(gallery.change(&owner, show(vec![hash.clone()])).is_err());
    gallery = gallery.change(&owner, Request::Submit(vec![img]))?;
    assert!(gallery.catalog.display.is_none());
    assert!(gallery.change(&member, show(vec![hash.clone()])).is_err());
    assert!(
        gallery
            .change(&member, Request::Revoke(hash.clone()))
            .is_err()
    );
    assert!(
        gallery
            .change(&owner, show(vec![hash.clone(), hash.clone()]))
            .is_err()
    );
    gallery = gallery.change(&owner, show(vec![hash.clone(), "aurora".into()]))?;
    let signed = gallery.signed.clone().unwrap();
    let verified = Catalog::open(server, &signed)?;
    assert_eq!(verified.display, gallery.catalog.display);
    assert!(Catalog::open(member.public(), &signed).is_err());
    let forged = Signed::make(&member, "wall-gallery", &gallery.catalog)?;
    assert!(Catalog::open(server, &forged).is_err());
    let wrong_scope = Signed::make(
        &owner,
        "wall-gallery",
        &Catalog {
            server: member.public(),
            ..gallery.catalog.clone()
        },
    )?;
    assert!(Catalog::open(server, &wrong_scope).is_err());
    gallery = gallery.change(&owner, Request::Revoke(hash.clone()))?;
    assert!(!gallery.pictures.contains_key(&hash));
    assert_eq!(gallery.catalog.display.as_ref().unwrap().slides, ["aurora"]);
    assert!(gallery.catalog.revision > verified.revision);
    let snapshot = gallery.snapshot(server)?;
    assert!(snapshot.images.is_empty());
    let restored = Gallery::restore(server, server, snapshot)?;
    assert!(restored.catalog.images.is_empty());
    assert_eq!(restored.catalog.revision, gallery.catalog.revision);
    Ok(())
}

#[test]
fn pending_files_are_private_and_rejection_survives_reconnection() -> Result<()> {
    let owner = SecretKey::generate();
    let server = owner.public();
    let guest = SecretKey::generate();
    let author = guest.public();
    let a = picture(22);
    let b = picture(168);
    let sending =
        Gallery::empty(server).change(&guest, Request::Submit(vec![a.clone(), b.clone()]))?;
    let backup = sending.snapshot(author)?;
    assert!(Gallery::restore(SecretKey::generate().public(), author, backup.clone()).is_err());
    let other_device = Gallery::restore(server, SecretKey::generate().public(), backup.clone())?;
    assert!(other_device.pending.is_empty() && other_device.pictures.is_empty());
    let mut sending = Gallery::restore(server, author, backup)?;
    let mut queue = Gallery::empty(server);
    let first = sending.pending[0].clone();
    let second = sending.pending[1].clone();
    queue.receive(first.clone())?;
    queue.insert(a.clone())?;
    queue.receive(second.clone())?;
    queue.insert(b.clone())?;
    assert!(queue.signed.is_none() && queue.catalog.images.is_empty());
    let mut queue = Gallery::restore(server, server, queue.snapshot(server)?)?;
    let decide = |serial, approve| Request::Review {
        author,
        serial,
        approve,
    };
    assert!(queue.change(&guest, decide(first.serial, true)).is_err());
    queue = queue.change(&owner, decide(first.serial, false))?;
    assert!(!queue.pictures.contains_key(&a.description.hash));
    assert!(queue.signed.is_none());
    let (seen, pending) = queue.review_summary(author);
    assert!(sending.acknowledge(seen, &pending));
    assert_eq!(sending.pending, vec![second.clone()]);
    assert!(!sending.pictures.contains_key(&a.description.hash));
    queue = queue.change(&owner, decide(second.serial, true))?;
    assert_eq!(queue.catalog.images, vec![b.description.clone()]);
    assert!(queue.catalog.display.is_none());
    let mut queue = Gallery::restore(server, server, queue.snapshot(server)?)?;
    assert!(queue.receive(first).is_err());
    assert!(queue.receive(second).is_err());
    sending.adopt(queue.catalog.clone(), queue.signed.unwrap());
    assert!(sending.pending.is_empty());
    assert_eq!(sending.pictures[&b.description.hash].bytes(), b.bytes());
    Ok(())
}

#[test]
fn withdrawal_is_author_scoped_and_cannot_revoke_a_decision() -> Result<()> {
    let owner = SecretKey::generate();
    let server = owner.public();
    let sender = SecretKey::generate();
    let author = sender.public();
    let other = SecretKey::generate().public();
    let image = picture(67);
    let entry = Suggestion {
        author,
        serial: 10,
        image: image.description.clone(),
    };
    let mut inbox = Gallery::empty(server);
    inbox.receive(entry.clone())?;
    inbox.receive(Suggestion {
        author: other,
        ..entry.clone()
    })?;
    inbox.insert(image.clone())?;
    let review = |approve| Request::Review {
        author,
        serial: 10,
        approve,
    };
    assert!(!inbox.withdraw(server, 10));
    assert!(!inbox.withdraw(author, 0));
    assert!(
        inbox
            .change(&owner, Request::Withdraw { serial: 10 })
            .is_err()
    );
    let mut approved = inbox.change(&owner, review(true))?;
    assert!(!approved.withdraw(author, 10));
    assert_eq!(approved.catalog.images, vec![image.description.clone()]);
    assert_eq!(approved.catalog.revision, 1);
    let mut revoked = approved.change(&owner, Request::Revoke(image.description.hash.clone()))?;
    assert!(!revoked.withdraw(author, 10));
    assert_eq!(revoked.catalog.revision, 2);
    assert!(revoked.catalog.images.is_empty());
    let mut declined = inbox.change(&owner, review(false))?;
    assert!(!declined.withdraw(author, 10));
    assert!(declined.catalog.images.is_empty());
    assert!(inbox.withdraw(author, 10));
    assert_eq!(inbox.review_summary(author), (10, vec![]));
    assert_eq!(inbox.review_summary(other), (10, vec![10]));
    assert_eq!(inbox.pictures.len(), 1);
    assert!(inbox.change(&owner, review(true)).is_err());
    assert!(inbox.receive(entry.clone()).is_err());
    assert!(!inbox.withdraw(author, 10));
    assert!(inbox.withdraw(other, 10));
    assert!(inbox.pictures.is_empty());
    // Before the JPEG arrives, the withdrawal alone must still close the
    // serial on disk so a previously backed up outbox cannot resurrect it.
    assert!(inbox.withdraw(author, 11));
    let mut inbox = Gallery::restore(server, server, inbox.snapshot(server)?)?;
    assert!(
        inbox
            .receive(Suggestion {
                serial: 11,
                ..entry
            })
            .is_err()
    );
    assert!(inbox.pending.is_empty() && inbox.signed.is_none());
    Ok(())
}

#[test]
fn withdrawal_restores_a_legacy_outbox_and_never_keeps_unreferenced_bytes() -> Result<()> {
    let server = SecretKey::generate().public();
    let sender = SecretKey::generate();
    let author = sender.public();
    let first = picture(20);
    let second = picture(170);
    let local =
        Gallery::empty(server).change(&sender, Request::Submit(vec![first, second.clone()]))?;
    let a = local.pending[0].serial;
    let b = local.pending[1].serial;
    let request = || Request::Withdraw { serial: b };
    // No link has been offered this file. Nothing to disclose or resend.
    let removed = local.change(&sender, request())?;
    assert!(removed.withdrawing.is_empty() && removed.pictures.len() == 1);
    assert!(removed.change(&sender, request()).is_err());
    let mut old = local.snapshot(author)?;
    let mut value: serde_json::Value = serde_json::from_slice(&old.journal)?;
    value.as_object_mut().unwrap().remove("announced");
    value.as_object_mut().unwrap().remove("withdrawing");
    old.journal = serde_json::to_vec(&value)?;
    let imported = Gallery::restore(server, author, old)?;
    // A pre-2.0 file has no upload marker. Reconcile conservatively.
    let queued = imported.change(&sender, request())?;
    assert_eq!(queued.withdrawing, vec![b]);
    assert_eq!(queued.next_proposal(0).unwrap().serial, a);
    assert!(queued.next_proposal(a).is_none());
    let queued = queued.change(&sender, Request::Withdraw { serial: a })?;
    let snapshot = queued.snapshot(author)?;
    assert!(snapshot.images.is_empty());
    let foreign = Gallery::restore(server, SecretKey::generate().public(), snapshot.clone())?;
    assert!(foreign.withdrawing.is_empty() && foreign.pending.is_empty());
    let mut queued = Gallery::restore(server, author, snapshot.clone())?;
    assert_eq!(queued.withdrawing, [a, b]);
    assert!(queued.acknowledge(b, &[b]));
    assert_eq!(queued.withdrawing, [b]);
    let mut resent = queued.change(&sender, Request::Submit(vec![second]))?;
    assert!(resent.next_proposal(b).is_none());
    assert!(resent.acknowledge(b, &[]));
    assert!(resent.next_proposal(b).unwrap().serial > b);
    for ids in [vec![0], vec![a, a], vec![b, a], vec![b + 1]] {
        let mut bad = snapshot.clone();
        let mut obj: serde_json::Value = serde_json::from_slice(&bad.journal)?;
        obj["withdrawing"] = serde_json::json!(ids);
        bad.journal = serde_json::to_vec(&obj)?;
        assert!(Gallery::restore(server, author, bad).is_err());
    }
    assert!(
        serde_json::from_value::<Frame>(serde_json::json!({
            "kind":"withdraw", "serial":a, "author":author
        }))
        .is_err()
    );
    Ok(())
}

#[test]
fn invalid_sizes_images_and_bogus_slides_are_rejected() {
    assert!(Picture::from_jpeg(vec![0; MAX_IMAGE + 1].into()).is_err());
    assert!(Picture::from_jpeg(vec![0xff, 0xd8, 0xff, 0xd9].into()).is_err());
    let mut artwork = picture(18).description;
    artwork.size = 0;
    assert!(artwork.check().is_err());
    artwork.size = MAX_IMAGE as u32 + 1;
    assert!(artwork.check().is_err());
    assert!(display(vec![]).check(&[]).is_err());
    assert!(display(vec!["arbitrary-name".into()]).check(&[]).is_err());
    let mut valid = display(vec!["manga".into()]);
    assert!(valid.check(&[]).is_ok());
    valid.seconds = 0;
    assert!(valid.check(&[]).is_err());
    valid.seconds = 10;
    valid.shade = 71;
    assert!(valid.check(&[]).is_err());
}
