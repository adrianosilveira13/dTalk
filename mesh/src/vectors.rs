//! The independent Python implementation produces the public test vectors.
use crate::{
    Invitation, LocalAddress, Policy,
    access::{Directory, Permit},
    history::Feed,
    identity::{bytes, decode, short_id},
    sound::Codec,
    video::Frame,
    wire::Op,
};
use anyhow::Result;
use iroh::{PublicKey, SecretKey};
use serde::Deserialize;
use serde_json::Value;
use snow::Builder;

#[derive(Deserialize)]
struct Vectors {
    server: PublicKey,
    device: PublicKey,
    short_id: u32,
    message_id: u64,
    fingerprint: u64,
    invitation: String,
    noise: Value,
    noise_quic: Value,
    control: Vec<Value>,
    voice: String,
    video: String,
    flv_init: String,
    flv_frame: String,
}

fn fixture() -> Vectors {
    serde_json::from_str(include_str!("../tests/vectors.json")).unwrap()
}

#[test]
fn known_noise_session() -> Result<()> {
    let f = fixture();
    for (v, label, offset) in [(&f.noise, "tcp", 5u8), (&f.noise_quic, "quic", 11u8)] {
        let prefix = format!("p2p-room/2/{label}\0");
        let prologue = [prefix.as_bytes(), f.server.as_bytes()].concat();
        let make = || -> Result<_> {
            Ok(Builder::new("Noise_XX_25519_ChaChaPoly_BLAKE2s".parse()?).prologue(&prologue)?)
        };
        let mut a = make()?
            .local_private_key(&[offset + 2; 32])?
            .fixed_ephemeral_key_for_testing_only(&[offset; 32])
            .build_initiator()?;
        let mut b = make()?
            .local_private_key(&[offset + 3; 32])?
            .fixed_ephemeral_key_for_testing_only(&[offset + 1; 32])
            .build_responder()?;
        let bytes = |name: &str| decode(v[name].as_str().unwrap());
        let record = |name: &str| -> Result<Vec<u8>> {
            let data = bytes(name)?;
            assert_eq!(
                usize::from(u16::from_be_bytes(data[..2].try_into()?)),
                data.len() - 2
            );
            Ok(data[2..].to_vec())
        };
        let proof = |seed: u8, name: &str| -> Result<Vec<u8>> {
            let key = SecretKey::from_bytes(&[seed; 32]);
            let signature = crate::identity::sign(&key, "noise-xx", &bytes(name)?);
            Ok([key.public().as_bytes().as_slice(), &signature].concat())
        };
        let mut buf = [0; 2048];
        let n = a.write_message(&[], &mut buf)?;
        assert_eq!(&buf[..n], record("initiator_hello")?);
        b.read_message(&buf[..n], &mut [])?;
        let answer = proof(1, "responder_static")?;
        let n = b.write_message(&answer, &mut buf)?;
        assert_eq!(&buf[..n], record("responder_identity")?);
        let mut incoming = [0; 96];
        a.read_message(&buf[..n], &mut incoming)?;
        assert_eq!(incoming.as_slice(), answer);
        assert_eq!(a.get_remote_static().unwrap(), bytes("responder_static")?);
        let finish = proof(2, "initiator_static")?;
        let n = a.write_message(&finish, &mut buf)?;
        assert_eq!(&buf[..n], record("initiator_identity")?);
        b.read_message(&buf[..n], &mut incoming)?;
        assert_eq!(incoming.as_slice(), finish);
        assert_eq!(b.get_remote_static().unwrap(), bytes("initiator_static")?);
        let hash = bytes("handshake_hash")?;
        assert_eq!(a.get_handshake_hash(), hash);
        assert_eq!(b.get_handshake_hash(), hash);
        let b = b.into_stateless_transport_mode()?;
        let n = b.read_message(0, &record("enroll")?, &mut buf)?;
        assert_eq!(u32::from_be_bytes(buf[..4].try_into()?) as usize, n - 4);
        let op = Op::unpack(&buf[4..n])?;
        assert_eq!(op.pack()?.as_ref(), &buf[4..n]);
        assert_eq!(serde_json::to_value(op)?, f.control[0]);
        if label == "quic" {
            let packet = bytes("voice")?;
            let sequence = u64::from_be_bytes(packet[..8].try_into()?);
            let n = b.read_message((1 << 62) + sequence, &packet[8..], &mut buf)?;
            assert_eq!(&buf[..n], decode(&f.voice)?);
            let n = b.read_message(2 << 62, &record("video")?, &mut buf)?;
            assert_eq!(u32::from_be_bytes(buf[..4].try_into()?) as usize, n - 4);
            assert_eq!(&buf[4..n], decode(&f.video)?);
        }
    }
    Ok(())
}

#[test]
fn cross_language_control_and_history() -> Result<()> {
    let f = fixture();
    assert_eq!(SecretKey::from_bytes(&[1; 32]).public(), f.server);
    assert_eq!(SecretKey::from_bytes(&[2; 32]).public(), f.device);
    assert_eq!(short_id(f.server, f.device), f.short_id);
    let invite = Invitation::parse(&f.invitation)?;
    let policy = Policy::Isolated;
    assert!(invite.policy() == policy && invite.single() && invite.server() == f.server);
    let mut directory = None;
    let mut feed = Feed::default();
    let mut group_id = None;
    let mut group_log = None;
    for item in f.control {
        let op: Op = serde_json::from_value(item.clone())?;
        assert_eq!(serde_json::to_value(Op::unpack(&op.pack()?)?)?, item);
        match op {
            Op::Enroll { token } => assert_eq!(token, invite.token()),
            Op::Grant {
                owner,
                proof,
                catalog,
            } => {
                let origin = owner.verify(
                    f.server,
                    policy,
                    LocalAddress::default(),
                    None,
                    &Default::default(),
                )?;
                assert!(origin.permit.device == f.server && origin.route == invite.route());
                let me = Permit::open(&proof, f.server)?;
                assert_eq!(me.device, f.device);
                assert_eq!(me.scope, invite.scope());
                directory = Some(Directory::import(catalog, &me, policy, None)?);
            }
            Op::Hello { card } => {
                let guest = card.verify(
                    f.server,
                    policy,
                    LocalAddress::default(),
                    None,
                    &Default::default(),
                )?;
                assert_eq!(guest.permit.device, f.device);
            }
            Op::ServerImage { proof } => {
                let picture = directory.as_ref().unwrap().read_image(&proof)?;
                assert_eq!(picture.rgba(), [146, 102, 255, 255].repeat(48 * 48));
            }
            Op::Feedback {
                room,
                frame: crate::wire::FeedbackFrame::Update { events },
            } => {
                let d = directory.as_ref().unwrap();
                for event in events {
                    assert!(feed.merge_visible(
                        event,
                        d.channel(room).unwrap(),
                        &d.charter,
                        true,
                        |_| true
                    )?);
                }
            }
            Op::Group { members, note } => {
                let group = crate::PrivateGroup::new(f.server, members.clone())?;
                assert_eq!(group.members(), members);
                assert!(group.contains(f.server) && group.contains(f.device));
                assert!(group.contains(SecretKey::from_bytes(&[3; 32]).public()));
                assert!(
                    matches!(note, crate::wire::Whisper::Say{id:82,text} if text=="Olá, grupo!")
                );
                group_id = Some(group.id());
            }
            Op::GroupSync { members, frame } => {
                let group = crate::PrivateGroup::new(f.server, members.clone())?;
                let book = group_log.get_or_insert_with(|| crate::GroupLog::new(group));
                assert_eq!(members, book.group().members());
                let first = matches!(frame, crate::group::mail::Frame::Deliver { .. });
                let from = if first {
                    f.device
                } else {
                    SecretKey::from_bytes(&[3; 32]).public()
                };
                let applied = book.receive(&SecretKey::from_bytes(&[4; 32]), from, frame)?;
                assert_eq!(applied.update.is_some(), first);
                assert_eq!(book.delivery(83), Some((if first { 1 } else { 2 }, 2)));
                assert_eq!(book.messages().next().unwrap().text, "Até amanhã!");
            }
            Op::Attachment {
                frame:
                    crate::attachment::Frame::Get {
                        group: Some(group),
                        room,
                        message,
                        request,
                    },
            } => {
                assert_eq!((room, message, request), (0, 82, 55));
                assert_eq!(decode(&group)?, group_id.unwrap());
                let mut invalid = item;
                invalid["frame"]["group"] = Value::Null;
                assert!(serde_json::from_value::<Op>(invalid).is_err());
            }
            Op::Attachment {
                frame:
                    crate::attachment::Frame::Data {
                        data,
                        offset,
                        request,
                    },
            } => {
                assert_eq!((request, offset), (53, 0));
                assert_eq!(decode(&data)?, b"fixture");
            }
            Op::History { events, room, .. } => {
                let d = directory.as_ref().unwrap();
                for event in events {
                    assert!(feed.merge(event, d.channel(room).unwrap(), &d.charter)?);
                }
            }
            _ => {}
        }
    }
    assert!(group_id.is_some());
    assert_eq!(group_log.unwrap().delivery(83), Some((2, 2)));
    assert_eq!(feed.fingerprints(), [f.fingerprint]);
    let rows = feed.messages();
    assert_eq!(rows[0].text, "Olá 🌙");
    assert_eq!(rows[0].id, f.message_id);
    assert!(rows[0].pinned);
    assert_eq!(
        rows[0]
            .reactions
            .iter()
            .map(|r| (r.icon, r.users.len()))
            .collect::<Vec<_>>(),
        [(6, 1), (95, 2)]
    );
    Ok(())
}

#[test]
fn cross_language_opus_and_avc() -> Result<()> {
    let f = fixture();
    let audio = decode(&f.voice)?;
    assert_eq!(audio[0], 1);
    assert_eq!(
        Codec::default()
            .decode(f.short_id, 0, &audio[29..])?
            .data
            .len(),
        960
    );
    let packet = decode(&f.video)?;
    let frame = Frame::parse(&packet)?;
    frame.authenticate(f.server, f.device)?;
    let plan = f.control.iter().find(|op| op["t"] == "plan").unwrap();
    let info = &plan["assignment"];
    assert_eq!(frame.room, info["room"]);
    assert_eq!(frame.stream, info["stream"]);
    assert_eq!(frame.epoch, info["epoch"]);
    assert_eq!(frame.seq, info["first_seq"]);
    let pic = frame.open(&bytes(info["secret"].as_str().unwrap())?)?;
    assert!(pic.key);
    assert_eq!(pic.init.as_ref(), decode(&f.flv_init)?);
    assert_eq!(pic.frame.as_ref(), decode(&f.flv_frame)?);
    Ok(())
}

#[test]
fn cross_language_profile_photo_and_removal() -> Result<()> {
    use crate::{
        Photo,
        photo::Record,
        wire::{PHOTO_CACHE_OFFER, PHOTO_OFFER},
    };
    let f = fixture();
    let mut ops = f
        .control
        .into_iter()
        .skip(20)
        .take(10)
        .map(serde_json::from_value::<Op>);
    assert!(matches!(ops.next().unwrap()?, Op::Ping {nonce} if nonce == PHOTO_OFFER));
    let Op::PhotoUpdate { update } = ops.next().unwrap()? else {
        unreachable!()
    };
    let first = Record::open(f.server, f.device, update)?;
    assert!(matches!(ops.next().unwrap()?, Op::PhotoGet {version} if version == first.version));
    let Op::PhotoData { version, png } = ops.next().unwrap()? else {
        unreachable!()
    };
    let photo = Photo::from_png(decode(&png)?)?;
    assert_eq!(version, first.version);
    assert_eq!(first.hash, Some(photo.sha256()));
    assert!(
        photo
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [76, 45, 164, 255])
    );
    let Op::PhotoUpdate { update } = ops.next().unwrap()? else {
        unreachable!()
    };
    let removed = Record::open(f.server, f.device, update)?;
    assert!(removed.version > first.version && removed.hash.is_none());
    assert!(matches!(ops.next().unwrap()?, Op::Ping {nonce} if nonce == PHOTO_CACHE_OFFER));
    let Op::PhotoCached {
        author,
        update,
        available: true,
    } = ops.next().unwrap()?
    else {
        unreachable!()
    };
    assert_eq!(author, f.device);
    assert!(update == first.signed);
    assert!(
        matches!(ops.next().unwrap()?, Op::PhotoCacheGet {author, version}
        if author == f.device && version == first.version)
    );
    assert!(
        matches!(ops.next().unwrap()?, Op::PhotoCacheData {author, version, png: cached}
        if author == f.device && version == first.version && cached == png)
    );
    assert!(
        matches!(ops.next().unwrap()?, Op::PhotoCached {author, update, available: false}
        if author == f.device && update == removed.signed)
    );
    Ok(())
}

#[test]
fn cross_language_wall_gallery() -> Result<()> {
    use crate::{
        wall::{Catalog, Frame, Picture},
        wire::WALL_OFFER,
    };
    let f = fixture();
    let frames = f
        .control
        .into_iter()
        .skip_while(|v| v.get("nonce").and_then(Value::as_u64) != Some(WALL_OFFER))
        .skip(1)
        .map(serde_json::from_value::<Op>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let [
        Op::Wall {
            frame:
                Frame::Propose {
                    serial: 8,
                    image: cancelled,
                },
        },
        Op::Wall {
            frame: Frame::Withdraw { serial: 8 },
        },
        Op::Wall {
            frame:
                Frame::Review {
                    seen: 8,
                    pending: cleared,
                },
        },
        Op::Wall {
            frame: Frame::Propose { serial: 9, image },
        },
        Op::Wall {
            frame:
                Frame::Get {
                    request: 47,
                    hash,
                    serial: 9,
                },
        },
        Op::Wall {
            frame:
                Frame::Chunk {
                    request: 47,
                    offset: 0,
                    data,
                },
        },
        Op::Wall {
            frame: Frame::Review { seen: 9, pending },
        },
        Op::Wall {
            frame: Frame::Catalog { update },
        },
        Op::Wall {
            frame:
                Frame::Have {
                    revision: 1,
                    available: 1,
                },
        },
        Op::Wall {
            frame:
                Frame::Review {
                    seen: 9,
                    pending: closed,
                },
        },
        ..,
    ] = frames.as_slice()
    else {
        panic!("Missing gallery exchange")
    };
    assert_eq!(image, cancelled);
    assert!(cleared.is_empty());
    assert_eq!(hash, &image.hash);
    assert_eq!(
        Picture::from_jpeg(decode(data)?.into())?.description(),
        image
    );
    assert_eq!(pending, &[9]);
    assert!(closed.is_empty());
    let catalog = Catalog::open(f.server, update)?;
    assert_eq!(catalog.images, std::slice::from_ref(image));
    assert_eq!(
        catalog.display.unwrap().slides,
        [hash.clone(), "aurora".into()]
    );
    assert!(Catalog::open(f.device, update).is_err());
    Ok(())
}

#[test]
fn cross_language_soundboard() -> Result<()> {
    use crate::{
        soundboard::{Catalog, Clip, Record},
        wire::{SOUND_CACHE_OFFER, SOUND_OFFER, SOUND_RELAY_OFFER},
    };
    let f = fixture();
    let mut ops = f
        .control
        .into_iter()
        .skip(30)
        .map(serde_json::from_value::<Op>);
    let mut catalog = Catalog::default();
    assert!(matches!(ops.next().unwrap()?,Op::Ping{nonce} if nonce==SOUND_OFFER));
    for author in [f.server, f.device, f.device] {
        let Op::SoundUpdate { update } = ops.next().unwrap()? else {
            unreachable!()
        };
        catalog.insert(Record::open(f.server, author, update)?)?;
    }
    catalog.refresh();
    assert!(catalog.view.has_category("Trilha"));
    let sound = &catalog.view.sounds[0];
    let original = sound.id;
    assert_eq!(sound.labels.name, "Rufar");
    assert!(
        matches!(ops.next().unwrap()?,Op::SoundGet{slot:0,revision,request:44} if revision==sound.id.revision)
    );
    let Op::SoundChunk {
        request: 44,
        offset: 0,
        data,
    } = ops.next().unwrap()?
    else {
        unreachable!()
    };
    let clip = Clip::from_bytes(decode(&data)?)?;
    assert_eq!(clip.sha256(), sound.hash);
    assert_eq!(clip.decode()?.len(), 480);
    assert!(
        matches!(ops.next().unwrap()?,Op::SoundEdit{slot:0,revision,labels}
        if revision==sound.id.revision && labels.name=="Tambor")
    );
    assert!(matches!(ops.next().unwrap()?, Op::Ping{nonce} if nonce==SOUND_CACHE_OFFER));
    let Op::SoundCached {
        author,
        update,
        available: true,
    } = ops.next().unwrap()?
    else {
        unreachable!()
    };
    let record = Record::open(f.server, author, update)?;
    assert!(catalog.slot(f.device, 0).unwrap().signed == record.signed);
    assert!(
        matches!(ops.next().unwrap()?, Op::SoundCacheGet{author,slot:0,revision,request:45}
        if author == f.device && revision==sound.id.revision)
    );
    assert!(
        matches!(ops.next().unwrap()?, Op::SoundChunk{request:45,offset:0,data}
        if decode(&data)?==clip.bytes())
    );
    assert!(
        matches!(ops.next().unwrap()?, Op::SoundPlay{room,author,slot:0,revision}
        if room != 0 && author == f.device && revision==sound.id.revision)
    );
    let Op::SoundUpdate { update } = ops.next().unwrap()? else {
        unreachable!()
    };
    catalog.insert(Record::open(f.server, f.device, update)?)?;
    let Op::SoundCached {
        author,
        update,
        available: false,
    } = ops.next().unwrap()?
    else {
        unreachable!()
    };
    assert!(!catalog.receive(Record::open(f.server, author, update)?)?);
    assert!(matches!(ops.next().unwrap()?, Op::Ping{nonce} if nonce==SOUND_RELAY_OFFER));
    let mut from_helper = Catalog::default();
    for available in [true, false] {
        let Op::SoundShared {
            proof,
            update,
            available: offered,
        } = ops.next().unwrap()?
        else {
            unreachable!()
        };
        let permit = Permit::open(&proof, f.server)?;
        assert_eq!(permit.device, f.device);
        assert_eq!(offered, available);
        let relayed = Record::open(f.server, permit.device, update)?;
        if available {
            assert!(relayed.signed == record.signed);
            assert!(matches!(
                ops.next().unwrap()?,
                Op::SoundMiss { request: 46 }
            ));
            assert!(matches!(
                ops.next().unwrap()?,
                Op::SoundCancel { request: 48 }
            ));
            for state in [true, false] {
                assert!(matches!(ops.next().unwrap()?,
                    Op::SoundPause{room,author,slot:0,revision,paused}
                    if room!=0 && author==f.device && revision==original.revision && paused==state));
            }
        }
        from_helper.insert(relayed)?;
        from_helper.refresh();
        assert_eq!(from_helper.view.find(original).is_some(), available);
    }
    assert!(
        from_helper.slot(f.device, 0).unwrap().signed == catalog.slot(f.device, 0).unwrap().signed
    );
    assert!(matches!(ops.next().unwrap()?, Op::Ping { nonce } if nonce == crate::wire::WALL_OFFER));
    catalog.refresh();
    assert!(catalog.view.sounds.is_empty());
    Ok(())
}
