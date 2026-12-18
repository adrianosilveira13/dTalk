use super::*;
use crate::{engine::partition, wire::PHOTO_CACHE_OFFER};

fn image() -> Result<Photo> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 128, 128);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&[191; 65536])?;
    Photo::from_png(png)
}

#[test]
fn cached_copies_need_a_negotiated_source_a_grant_and_the_original_signature() -> Result<()> {
    partition::with_owner(|mut pair, nodes, _, owner| {
        let [helper, reader] = &mut pair;
        let from = helper.key.public();
        let author = owner.public();
        let photo = image()?;
        let update = Record::create(author, &owner, 7, Some(&photo))?.signed;
        let offer = |update| Op::PhotoCached {
            author,
            update,
            available: true,
        };
        reader.peers.get_mut(&from).unwrap().photo = Link::default();
        reader.negotiate_photo_cache(from);
        reader.negotiate_photos(from);
        reader.receive(
            from,
            Op::Pong {
                nonce: PHOTO_CACHE_OFFER,
                clock: now(),
            },
        )?;
        reader.receive(from, offer(update.clone()))?;
        assert!(!reader.m.photos.contains_key(&author));
        reader.receive(
            from,
            Op::Ping {
                nonce: PHOTO_CACHE_OFFER,
            },
        )?;
        let contact = reader.m.contacts.items.remove(&author).unwrap();
        reader.receive(from, offer(update.clone()))?;
        assert!(!reader.m.photos.contains_key(&author));
        reader.m.contacts.items.insert(author, contact);
        for forged in [
            Record::create(author, &helper.key, 7, Some(&photo))?.signed,
            Record::create(from, &owner, 7, Some(&photo))?.signed,
            Record::create(author, &owner, 8, None)?.signed,
        ] {
            assert!(reader.receive(from, offer(forged)).is_err());
        }
        assert!(!reader.m.photos.contains_key(&author));
        reader.receive(from, offer(update.clone()))?;
        let png = encode(photo.png());
        reader.receive_cached_photo(from, author, 7, &png)?;
        assert!(reader.member_photo(author).is_none(), "unsolicited");
        reader.poll_photos();
        assert!(reader.peers[&from].photo.requested.is_some());
        reader.receive_cached_photo(from, author, 6, &png)?;
        reader.receive_cached_photo(from, from, 7, &png)?;
        reader.receive_photo(from, 7, &png)?;
        assert!(
            reader.member_photo(author).is_none(),
            "wrong author or version"
        );
        assert!(reader.receive_cached_photo(from, author, 7, "AA").is_err());
        reader.receive_cached_photo(from, author, 7, &png)?;
        assert!(reader.member_photo(author).as_ref() == Some(&photo));

        // A newer signed deletion wins even without automatic downloads.
        reader.download_photos(false);
        reader.receive_cached_update(
            from,
            author,
            Record::create(author, &owner, 8, None)?.signed,
            false,
        )?;
        reader.receive(from, offer(update))?;
        reader.receive_cached_photo(from, author, 7, &png)?;
        reader.download_photos(true);
        assert_eq!(reader.m.photos[&author].version, 8);
        assert!(reader.member_photo(author).is_none());
        partition::exchange(&mut pair, &nodes)
    })
}

#[test]
fn cached_responses_stop_on_opt_out_revocation_and_timeout() -> Result<()> {
    partition::with_owner(|mut pair, _, _, owner| {
        let [other, peer] = &mut pair;
        let from = other.key.public();
        let author = owner.public();
        let photo = image()?;
        let update = Record::create(author, &owner, 1, Some(&photo))?.signed;
        peer.negotiate_photos(from);
        peer.negotiate_photo_cache(from);
        peer.receive_cached_update(from, author, update.clone(), true)?;
        peer.poll_photos();
        assert!(peer.peers[&from].photo.requested.is_some());
        peer.peers.get_mut(&from).unwrap().photo.last_request =
            Some(Instant::now() - Duration::from_secs(6));
        peer.poll_photos();
        assert!(
            peer.peers[&from].photo.requested.is_none(),
            "source must back off"
        );
        peer.receive_cached_photo(from, author, 1, &encode(photo.png()))?;
        assert!(
            peer.member_photo(author).is_none(),
            "response after timeout"
        );
        peer.receive_cached_update(from, author, update, true)?;
        peer.poll_photos();
        assert!(
            peer.peers[&from].photo.requested.is_none(),
            "duplicate offer bypassed backoff"
        );
        peer.photos.received.insert(photo.sha256(), photo);
        peer.poll_photos();
        peer.serve_cached_photo(from, author, 1)?;
        assert!(peer.peers[&from].photo.queued.is_some());
        peer.share_cached_photos(false);
        peer.poll_photos();
        peer.serve_cached_photo(from, author, 1)?;
        assert!(peer.peers[&from].photo.queued.is_none());
        assert!(peer.peers[&from].photo.sent.is_empty());
        peer.share_cached_photos(true);
        peer.poll_photos();
        peer.serve_cached_photo(from, author, 1)?;
        assert!(peer.peers[&from].photo.queued.is_some());
        peer.m.directory.charter.banned.push(author);
        peer.poll_photos();
        assert!(peer.peers[&from].photo.queued.is_none());
        assert!(peer.peers[&from].photo.last_response.is_none());
        Ok(())
    })
}
