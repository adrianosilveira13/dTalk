use super::*;
use crate::soundboard::{Catalog, Icon, MAX_FRAMES, Permissions, category};
use iroh::SecretKey;

fn change(name: &str, frames: u32) -> Change {
    Change::Slot {
        slot: 0,
        sound: Some(Track {
            labels: Labels {
                name: name.into(),
                category: "Jogos".into(),
                icon: Icon::Emoji(0),
            },
            hash: [42; 32],
            frames,
        }),
    }
}

#[test]
fn signatures_bind_author_server_and_permission_scope() -> Result<()> {
    let owner = SecretKey::generate();
    let other = SecretKey::generate();
    let (s, a) = (owner.public(), other.public());
    let valid = Record::create(s, &other, 1, change("Meu som", MAX_FRAMES as u32))?;
    assert!(Record::open(s, s, valid.signed.clone()).is_err());
    assert!(Record::open(a, a, valid.signed.clone()).is_err());
    let mut forged = valid.signed;
    forged.data = Record::create(
        s,
        &other,
        2,
        Change::Slot {
            slot: 0,
            sound: None,
        },
    )?
    .signed
    .data;
    assert!(Record::open(s, a, forged).is_err());
    assert!(
        Record::create(
            s,
            &other,
            1,
            Change::Rules {
                permissions: Permissions::default()
            }
        )
        .is_err()
    );
    assert!(Record::create(s, &other, 0, change("Escolha", 1)).is_err());
    assert!(Record::create(s, &other, 1, change("Escolha", 0)).is_err());
    assert!(Record::create(s, &other, 1, change("Escolha", MAX_FRAMES as u32 + 1)).is_err());
    Ok(())
}

#[test]
fn tombstones_block_replay_even_after_restart_and_other_writers_use_separate_slots() -> Result<()> {
    let owner = SecretKey::generate();
    let guest = SecretKey::generate();
    let server = owner.public();
    let mut catalog = Catalog::default();
    let make = |k: &SecretKey, v: u64, c| Record::create(server, k, v, c);
    let remove = || Change::Slot {
        slot: 0,
        sound: None,
    };
    catalog.insert(make(&guest, 1, change("Som", 960))?)?;
    catalog.insert(make(&owner, 50, remove())?)?;
    catalog.refresh();
    assert_eq!(catalog.view.sounds.len(), 1);
    assert_eq!(catalog.view.sounds[0].id.author, guest.public());
    assert!(catalog.insert(make(&guest, 1, remove())?).is_err());
    catalog.insert(make(&guest, 2, remove())?)?;
    let mut back = Catalog::restore(server, catalog.snapshot(), |_| true)?;
    assert!(!back.insert(make(&guest, 1, change("Som", 960))?)?);
    assert!(back.view.sounds.is_empty());
    assert_eq!(back.vacant(guest.public())?, 0);
    back.insert(make(&guest, 3, change("Novo som", 960))?)?;
    assert!(!back.insert(make(&guest, 2, remove())?)?);
    back.refresh();
    assert_eq!(back.view.sounds[0].labels.name, "Novo som");
    let filtered = Catalog::restore(server, back.snapshot(), |k| k == server)?;
    assert!(filtered.view.sounds.is_empty());
    Ok(())
}

#[test]
fn invalid_labels_photos_and_reserved_categories_are_rejected() {
    for bad in ["Todos", "TODOS", "\u{202e}nome", "   ", &"x".repeat(37)] {
        assert!(category(bad).is_none());
    }
    let mut labels = Labels {
        name: "Música".into(),
        category: "Música".into(),
        icon: Icon::Emoji(255),
    };
    assert!(labels.validate().is_err());
    labels.icon = Icon::Photo(encode([0; 16]).into());
    assert!(labels.validate().is_err());
    labels.icon = Icon::Emoji(1);
    labels.name = "x".repeat(33);
    assert!(labels.validate().is_err());
}

#[test]
fn full_category_list_does_not_drop_the_link_or_accept_padded_deletes() -> Result<()> {
    let owner = SecretKey::generate();
    let other = SecretKey::generate();
    let server = owner.public();
    let mut catalog = Catalog::default();
    let make = |n| {
        Record::create(
            server,
            &other,
            n,
            Change::Category {
                name: format!("Som {n}"),
            },
        )
    };
    for n in 1..=128 {
        assert!(catalog.receive(make(n)?)?);
    }
    assert!(!catalog.receive(make(129)?)?);
    assert!(catalog.insert(make(129)?).is_err());
    catalog.refresh();
    assert!(catalog.view.category_limit(other.public()).is_some());
    assert!(catalog.view.category_limit(server).is_none());
    // Same displayed name, separate signed contributions. Both count
    // against their author's quota, even though the menu has one label.
    assert!(catalog.receive(Record::create(
        server,
        &owner,
        1,
        Change::Category {
            name: "Som 1".into()
        },
    )?)?);
    catalog.refresh();
    assert_eq!(catalog.view.category_counts.get(&server), Some(&1));
    assert_eq!(
        catalog.view.categories.len(),
        128 + crate::soundboard::DEFAULT_CATEGORIES.len()
    );
    let deleted = Record::create(
        server,
        &other,
        130,
        Change::Slot {
            slot: 1,
            sound: None,
        },
    )?;
    let mut padded = decode(&deleted.signed.data)?;
    padded.resize(1025, b' ');
    let signed = Signed {
        data: encode(&padded),
        sig: encode(crate::identity::sign(&other, "soundboard", &padded)),
    };
    assert!(Record::open(server, other.public(), signed).is_err());
    assert!(catalog.receive(deleted)?);
    Ok(())
}

#[test]
fn duplicate_names_do_not_merge_sounds_or_hide_the_slot_limit() -> Result<()> {
    let owner = SecretKey::generate();
    let other = SecretKey::generate();
    let server = owner.public();
    let mut catalog = Catalog::default();
    for index in 0..128 {
        let mut entry = change("Vitória", 48000);
        if let Change::Slot { slot, .. } = &mut entry {
            *slot = index;
        }
        catalog.insert(Record::create(server, &owner, u64::from(index) + 1, entry)?)?;
    }
    catalog.refresh();
    assert_eq!(catalog.view.sounds.len(), 128);
    assert!(catalog.view.sound_limit(server).is_some());
    assert!(catalog.view.sound_limit(other.public()).is_none());
    catalog.insert(Record::create(
        server,
        &owner,
        129,
        Change::Slot {
            slot: 0,
            sound: None,
        },
    )?)?;
    catalog.refresh();
    assert!(catalog.view.sound_limit(server).is_none());
    Ok(())
}

#[test]
fn forwarded_authority_requires_a_negotiated_proof_and_an_exact_signed_record() -> Result<()> {
    use crate::{
        engine::partition,
        wire::{SOUND_CACHE_OFFER, SOUND_OFFER, SOUND_RELAY_OFFER},
    };
    partition::with_owner(|mut pair, _, _, owner| {
        let [helper, reader] = &mut pair;
        let from = helper.key.public();
        let server = owner.public();
        let signer = SecretKey::generate();
        let author = signer.public();
        let proof = Permit::issue(&owner, author, 0)?;
        let record = Record::create(server, &signer, 1, change("Offline", 960))?;
        let update = record.signed.clone();
        let relay = |proof, update| Op::SoundShared {
            proof,
            update,
            available: true,
        };
        let id = Id {
            author,
            slot: 0,
            revision: 1,
        };
        reader.peers.get_mut(&from).unwrap().board = Link::default();
        reader.receive(
            from,
            Op::Ping {
                nonce: SOUND_RELAY_OFFER,
            },
        )?;
        reader.receive(
            from,
            Op::Ping {
                nonce: SOUND_CACHE_OFFER,
            },
        )?;
        assert!(!reader.peers[&from].board.extended);
        reader.receive(from, Op::Ping { nonce: SOUND_OFFER })?;
        reader.receive(
            from,
            Op::Ping {
                nonce: SOUND_CACHE_OFFER,
            },
        )?;
        reader.receive(
            from,
            Op::Pong {
                nonce: SOUND_RELAY_OFFER,
                clock: now(),
            },
        )?;
        assert!(!reader.peers[&from].board.relay);
        assert!(
            reader
                .receive(from, relay(proof.clone(), update.clone()))
                .is_err()
        );
        assert!(reader.sound_miss(from, 1).is_err());
        assert!(reader.sound_cancel(from, 1).is_err());
        assert!(reader.m.board.view.sounds.is_empty());
        // A legacy hint can race the direct author's proof. It cannot
        // create a sound, an address or an authority by itself.
        reader.sound_cached(from, author, update.clone(), true)?;
        assert_eq!(reader.peers[&from].board.deferred.len(), 1);
        assert!(reader.source(id).is_none());
        assert!(reader.m.board.view.sounds.is_empty());
        reader.sound_cached(from, author, update.clone(), false)?;
        assert!(reader.peers[&from].board.deferred.is_empty());
        reader.sound_cached(from, author, update.clone(), true)?;
        reader.accept_sound(record, Some((Permit::open(&proof, server)?, proof.clone())))?;
        assert_eq!(reader.source(id), Some(from));
        reader.sound_cached(from, author, update.clone(), false)?;
        assert!(reader.source(id).is_none());

        reader.receive(
            from,
            Op::Ping {
                nonce: SOUND_RELAY_OFFER,
            },
        )?;
        assert!(reader.peers[&from].board.relay);
        let stranger = SecretKey::generate();
        for (grant, edited) in [
            (Permit::issue(&stranger, author, 0)?, update.clone()),
            (Permit::issue(&owner, stranger.public(), 0)?, update.clone()),
            (
                proof.clone(),
                Record::create(server, &helper.key, 2, change("Forgery", 960))?.signed,
            ),
            (
                proof.clone(),
                Record::create(stranger.public(), &signer, 2, change("Wrong server", 960))?.signed,
            ),
        ] {
            assert!(reader.receive(from, relay(grant, edited)).is_err());
        }
        reader.receive(
            from,
            relay(Permit::issue(&owner, author, u32::MAX)?, update.clone()),
        )?;
        assert!(reader.source(id).is_none());
        reader.receive(from, relay(proof.clone(), update.clone()))?;
        assert_eq!(reader.source(id), Some(from));
        assert!(!reader.m.contacts.items.contains_key(&author));
        let deletion = Record::create(
            server,
            &signer,
            2,
            Change::Slot {
                slot: 0,
                sound: None,
            },
        )?;
        reader.receive(from, relay(proof.clone(), deletion.signed))?;
        reader.receive(from, relay(proof, update))?;
        reader.sync_sounds();
        assert!(reader.m.board.view.sounds.is_empty());
        assert!(reader.source(id).is_none());
        Ok(())
    })
}

#[test]
fn malformed_or_stale_chunks_never_reach_the_cache_or_playback() -> Result<()> {
    use crate::engine::partition;
    partition::with_owner(|mut pair, _, _, owner| {
        let [helper, reader] = &mut pair;
        let from = helper.key.public();
        let author = owner.public();
        reader.download_sounds(false);
        reader.offer_sound_cache(from);
        reader.negotiate_sound_cache(from);
        reader.negotiate_sound_relay(from);
        let clip = Clip::encode(&vec![[11, -20]; crate::soundboard::RATE * 2])?;
        let mut slot = change("Teste", clip.frames());
        if let Change::Slot {
            sound: Some(track), ..
        } = &mut slot
        {
            track.hash = clip.sha256();
        }
        let update = Record::create(author, &owner, 1, slot)?;
        reader.sound_shared(from, Permit::issue(&owner, author, 0)?, update.signed, true)?;
        let id = Id {
            author,
            slot: 0,
            revision: 1,
        };
        let bytes = clip.bytes();
        let first = encode(&bytes[..CHUNK]);
        let last = encode(&bytes[CHUNK..]);
        let mut wrong = bytes.to_vec();
        wrong[CHUNK + 5] ^= 1;
        let mut duration = bytes.to_vec();
        duration[..4].copy_from_slice(&(clip.frames() - 1).to_le_bytes());
        assert_eq!(size(clip.frames() - 1)?, bytes.len());

        for (prefix, offset, bad) in [
            (None, 0, "+".into()),
            (None, 0, "a".repeat((CHUNK * 4).div_ceil(3) + 1)),
            (None, 0, encode(&bytes[..CHUNK - 1])),
            (None, CHUNK as u32, last.clone()),
            (Some(first.clone()), 0, first.clone()),
            (
                Some(first.clone()),
                CHUNK as u32,
                encode(&bytes[CHUNK..bytes.len() - 1]),
            ),
            (Some(first.clone()), CHUNK as u32, encode(&wrong[CHUNK..])),
            (Some(encode(&duration[..CHUNK])), CHUNK as u32, last.clone()),
        ] {
            let (send, recv) = crossbeam_channel::bounded(1);
            reader.peers.get_mut(&from).unwrap().board.failed.clear();
            reader.board.preview = Some(Download {
                id,
                purpose: Fetch::Preview(send),
                request: 9,
                bytes: vec![],
                last: Instant::now(),
                source: Some(author),
                recovery: None,
            });
            reader.sound_chunk(from, 9, 0, &first)?;
            assert!(
                reader.board.preview.as_ref().unwrap().bytes.is_empty(),
                "wrong source"
            );
            reader.board.preview.as_mut().unwrap().source = Some(from);
            reader.sound_chunk(from, 10, 0, &first)?;
            reader.sound_miss(from, 10)?;
            assert!(
                reader.board.preview.as_ref().unwrap().bytes.is_empty(),
                "wrong request"
            );
            if let Some(chunk) = prefix {
                reader.sound_chunk(from, 9, 0, &chunk)?;
                assert_eq!(reader.board.preview.as_ref().unwrap().bytes.len(), CHUNK);
            }
            reader.sound_chunk(from, 9, offset, &bad)?;
            assert!(recv.try_recv()?.is_err(), "no invalid preview");
            assert!(reader.board.preview.is_none());
            assert!(reader.board.cache.local.is_empty());
            assert!(reader.board.cache.pending.is_empty());
            assert!(reader.source(id).is_none());
            reader.sound_chunk(from, 9, CHUNK as u32, &last)?;
            assert!(reader.board.cache.pending.is_empty());
        }
        Ok(())
    })
}

#[test]
fn full_library_yields_to_route_pressure_and_queued_transfers_recheck_access() -> Result<()> {
    crate::engine::partition::with_owner(|mut pair, _, _, owner| {
        let [sender, recipient] = &mut pair;
        let to = recipient.key.public();
        let server = owner.public();
        sender.offer_sound_cache(to);
        sender.negotiate_sound_cache(to);
        sender.negotiate_sound_relay(to);
        let clip = Clip::encode(&vec![[50, -12]; crate::soundboard::RATE * 3])?;
        // Exercise all 512 active slots with one shared content digest.
        for _ in 0..4 {
            let signer = SecretKey::generate();
            let author = signer.public();
            let proof = Permit::issue(&owner, author, 0)?;
            sender
                .m
                .board_grants
                .insert(author, (Permit::open(&proof, server)?, proof));
            for slot in 0..128 {
                let mut record = change("Efeito", clip.frames());
                if let Change::Slot {
                    slot: index,
                    sound: Some(track),
                } = &mut record
                {
                    *index = slot;
                    track.hash = clip.sha256();
                }
                sender.m.board.insert(Record::create(
                    server,
                    &signer,
                    u64::from(slot) + 1,
                    record,
                )?)?;
            }
        }
        sender.m.board.refresh();
        sender.board.confirmed = sender.m.board.epoch;
        sender.sound_found(clip.sha256(), true);
        sender.sync_sounds();
        assert_eq!(sender.board.status.len(), 512);
        assert!(
            sender
                .board
                .status
                .values()
                .all(|a| *a == Availability::Local)
        );
        assert_eq!(sender.board.cache.local.len(), 1);
        sender.peers.get_mut(&to).unwrap().board.last_update = None;
        sender.announce_cache(to);
        let (&(author, ref key), &(revision, active, proof)) =
            sender.peers[&to].board.advertised.iter().next().unwrap();
        assert!(active && proof);
        let Key::Slot(slot) = key else { unreachable!() };
        let id = Id {
            author,
            slot: *slot,
            revision,
        };
        sender.sound_cache_get(to, id, 123)?;
        assert!(sender.peers[&to].board.queued.is_some());
        sender.share_cached_sounds(false);
        assert!(sender.peers[&to].board.queued.is_none());
        sender.share_cached_sounds(true);
        sender.peers.get_mut(&to).unwrap().board.last_update = None;
        sender.announce_cache(to);
        let p = sender.peers.get_mut(&to).unwrap();
        p.board.upload = Some(Upload {
            id,
            clip,
            offset: 0,
            request: 456,
        });
        p.ping = Some((1, Instant::now() - Duration::from_secs(5)));
        sender.send_chunks(&[to]);
        assert_eq!(sender.peers[&to].board.upload.as_ref().unwrap().offset, 0);
        sender.peers.get_mut(&to).unwrap().ping = None;
        sender.send_chunks(&[to]);
        assert_eq!(
            sender.peers[&to].board.upload.as_ref().unwrap().offset,
            CHUNK
        );
        // Access can change between two contiguous chunks.
        sender.m.directory.charter.banned.push(author);
        sender.send_chunks(&[to]);
        assert!(sender.peers[&to].board.upload.is_none());
        sender.sound_cache_get(to, id, 789)?;
        assert!(sender.peers[&to].board.queued.is_none());
        Ok(())
    })
}

#[test]
fn simultaneous_redial_recovers_only_with_a_fresh_valid_offer() -> Result<()> {
    crate::engine::partition::with_owner(|mut pair, _, _, owner| {
        let [helper, reader] = &mut pair;
        let from = helper.key.public();
        let author = owner.public();
        reader.download_sounds(false);
        let clip = Clip::encode(&vec![[32, -11]; crate::soundboard::RATE * 2])?;
        let mut slot = change("Retomada", clip.frames());
        if let Change::Slot {
            sound: Some(track), ..
        } = &mut slot
        {
            track.hash = clip.sha256();
        }
        let update = Record::create(author, &owner, 1, slot)?.signed;
        let proof = Permit::issue(&owner, author, 0)?;
        let id = Id {
            author,
            slot: 0,
            revision: 1,
        };
        let negotiate = |reader: &mut Engine<'_>| {
            reader.offer_sound_cache(from);
            reader.negotiate_sound_cache(from);
            reader.negotiate_sound_relay(from);
        };
        let replace = |reader: &mut Engine<'_>| {
            reader.peers.get_mut(&from).unwrap().board = Link::default();
            reader.sound_link_replaced(from);
            reader.check_preview();
        };
        negotiate(reader);
        reader.sound_shared(from, proof.clone(), update.clone(), true)?;
        reader.sync_sounds();
        let (send, recv) = crossbeam_channel::bounded(1);
        reader.fetch_sound(id, Fetch::Preview(send))?;

        // The outgoing pipe wins the tie while local storage is still being read.
        let disk = reader.board.preview.as_ref().unwrap().request;
        replace(reader);
        reader.sound_loaded(id, disk, None, None);
        negotiate(reader);
        reader.check_preview();
        assert!(recv.is_empty());
        assert!(reader.board.preview.as_ref().unwrap().source.is_none());
        reader.sound_shared(from, proof.clone(), update.clone(), true)?;
        reader.check_preview();
        let active = reader.board.preview.as_ref().unwrap();
        assert_eq!(active.source, Some(from));
        let first = active.request;
        reader.sound_chunk(from, first, 0, &encode(&clip.bytes()[..CHUNK]))?;
        assert_eq!(reader.board.preview.as_ref().unwrap().bytes.len(), CHUNK);

        // A second replacement must not splice the partial response or penalize
        // the fresh pipe. Delayed data from the retired request is ignored.
        replace(reader);
        assert!(reader.board.preview.as_ref().unwrap().bytes.is_empty());
        assert!(!reader.peers[&from].board.failed.contains_key(&id));
        negotiate(reader);
        reader.check_preview();
        assert!(reader.board.preview.as_ref().unwrap().source.is_none());
        reader.sound_shared(from, proof, update, true)?;
        reader.check_preview();
        let current = reader.board.preview.as_ref().unwrap().request;
        assert_ne!(first, current);
        reader.sound_chunk(from, first, CHUNK as u32, &encode(&clip.bytes()[CHUNK..]))?;
        assert!(recv.is_empty());
        for (i, chunk) in clip.bytes().chunks(CHUNK).enumerate() {
            reader.sound_chunk(from, current, (i * CHUNK) as u32, &encode(chunk))?;
        }
        assert_eq!(recv.try_recv()??.unwrap().bytes(), clip.bytes());
        // On a relay the close may beat the replacement Welcome. A pending
        // second connection keeps the request alive only until it too closes.
        let (send, recv) = crossbeam_channel::bounded(1);
        reader.fetch_sound(id, Fetch::Download(send))?;
        let disk = reader.board.preview.as_ref().unwrap().request;
        reader.sound_loaded(id, disk, None, None);
        assert_eq!(reader.board.preview.as_ref().unwrap().source, Some(from));
        let old = reader.peers[&from].pipe.id;
        // Start a real replacement, then close the original socket from
        // the helper. Hold its Gone event so the reader sees the redial
        // first. While the old transport is still healthy an extra outgoing
        // dial is deliberately discarded and cannot stand in for this case.
        reader
            .network
            .dial(from, reader.m.contacts.items[&from].route.clone())?;
        let until = Instant::now() + Duration::from_secs(3);
        let replacement = loop {
            if let Event::Opened(pipe) = reader.network.rx.recv_deadline(until)?
                && pipe.peer == from
                && pipe.outgoing
            {
                break pipe;
            }
        };
        helper.gone(reader.key.public());
        loop {
            if let Event::Gone { id } = reader.network.rx.recv_deadline(until)?
                && id == old
            {
                break;
            }
        }
        // The worker posts Gone just before dropping the write receiver.
        while !reader.peers[&from].pipe.closed() {
            ensure!(Instant::now() < until, "Old transport did not close");
            std::thread::yield_now();
        }
        let new = replacement.id;
        reader.event(Event::Opened(replacement))?;
        assert!(reader.pending.contains_key(&new));
        reader.event(Event::Gone { id: old })?;
        reader.check_preview();
        assert!(reader.board.preview.is_some() && recv.is_empty());
        reader.event(Event::Gone { id: new })?;
        reader.check_preview();
        assert!(reader.board.preview.is_none() && recv.try_recv()?.is_err());
        Ok(())
    })
}
