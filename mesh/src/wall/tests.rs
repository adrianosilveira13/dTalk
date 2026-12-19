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
