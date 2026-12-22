use super::{
    protocol::{Listing, Metadata, Parts, Record},
    *,
};
use crate::{access::Permit, identity::encode};
use anyhow::Result;
use iroh::SecretKey;
use std::{
    fs,
    io::Write,
    sync::atomic::{AtomicBool, AtomicU64},
};

#[test]
fn odd_trees_are_relayable_only_after_verification() -> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("fixture");
    for (i, len) in [
        0,
        1,
        PIECE - 1,
        PIECE,
        PIECE + 1,
        2 * PIECE + 13,
        5 * PIECE,
        8 * PIECE + 3,
        13 * PIECE - 1,
    ]
    .into_iter()
    .enumerate()
    {
        let data: Vec<_> = (0..len).map(|v| ((v / PIECE) * 17 + v) as u8).collect();
        fs::write(&path, &data)?;
        let tree = root.path().join(format!("out-{i}"));
        let relay = root.path().join(format!("in-{i}"));
        let mut target = disk::create(&relay)?;
        let stop = AtomicBool::new(false);
        let read = AtomicU64::new(0);
        let hash = tree::build(disk::open(&path, false)?, &tree, len, &read, &stop)?;
        assert_eq!(read.into_inner(), len);
        tree::verify(disk::open(&path, false)?, len, hash, &stop)?;
        let mut index = disk::open(&tree, false)?;
        for piece in (0..pieces(len)).rev() {
            let start = (piece * PIECE) as usize;
            let block = &data[start..start + length(len, piece)];
            let proof = tree::proof(&mut index, len, piece)?;
            let mut invalid = proof.clone();
            invalid.extend([0; 32]);
            assert!(tree::check(hash, len, piece, block, &invalid, Some(&mut target)).is_err());
            if !proof.is_empty() {
                let mut invalid = proof.clone();
                invalid[0] ^= 1;
                assert!(tree::check(hash, len, piece, block, &invalid, Some(&mut target)).is_err());
                assert!(tree::check(hash, len, piece, block, &proof[1..], None).is_err());
            }
            if !block.is_empty() {
                let mut wrong = block.to_vec();
                wrong[0] ^= 1;
                assert!(tree::check(hash, len, piece, &wrong, &proof, Some(&mut target)).is_err());
            }
            tree::check(hash, len, piece, block, &proof, Some(&mut target))?;
            assert_eq!(tree::proof(&mut target, len, piece)?, proof);
        }
    }
    Ok(())
}

#[test]
fn paths_stay_local_and_existing_files_and_links_survive_cancel() -> Result<()> {
    for name in [
        "",
        ".",
        "..",
        "../file",
        "C:\\bad",
        "/dir/evil",
        "Ads:stream",
        "file\u{202e}exe",
        "com1.txt",
        "LPT².",
        "CON",
        "aux.txt",
        "nul",
        " .hidden",
        ".manga-108.part",
        "a/../b",
        "\0bad",
        "a\nb",
        "a\tb",
        "x.",
        "zz ",
    ] {
        assert!(!disk::valid_name(name), "{name:?}");
    }
    for name in [
        "partida • 4K.mp4",
        "vídeo novo (3).mkv",
        "cópia.zip",
        "資料.tar",
        "Série 1🎵.flac",
    ] {
        assert!(disk::valid_name(name));
    }
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let original = dir.join("game.bin");
    fs::write(&original, b"untouched")?;
    let mut part = disk::Part::start(dir, "game.bin", 7)?;
    part.file(true)?.write_all(b"payload")?;
    let conflict = part.target.clone();
    fs::write(&conflict, b"untouched too")?;
    let out = part.finish()?;
    assert_eq!(fs::read(&out.path)?, b"payload");
    assert_eq!(fs::read(&original)?, b"untouched");
    assert_eq!(fs::read(&conflict)?, b"untouched too");
    assert_eq!(part.recovered(), Some(out));
    assert!(disk::Part::start(dir, "huge.bin", u64::MAX).is_err());
    #[cfg(unix)]
    {
        let part = disk::Part::start(dir, "other", 1)?;
        let stage = fs::read_dir(dir)?
            .filter_map(|p| p.ok())
            .map(|p| p.path())
            .find(|p| p.extension().is_some_and(|s| s == "part"))
            .unwrap();
        fs::remove_file(&stage)?;
        std::os::unix::fs::symlink(&original, &stage)?;
        assert!(part.file(true).is_err());
        assert!(part.discard().is_err());
        assert!(Selection::inspect(&stage).is_err());
        assert_eq!(fs::read(&original)?, b"untouched");
    }
    Ok(())
}

#[test]
fn offsets_and_coverage_are_independent_of_file_size() -> Result<()> {
    for size in [0, 1, PIECE, PIECE + 1, 1_200_000_000_000, u64::MAX] {
        let n = pieces(size);
        let full = Parts::full(size);
        assert!(full.valid(size) && full.has(n - 1, size));
        assert_eq!(full.bytes(size), size);
        assert_eq!(length(size, n - 1) as u64, size - (n - 1) * PIECE);
        let one = Parts {
            front: n - 1,
            ..Default::default()
        };
        assert_eq!(one.bytes(size) + length(size, n - 1) as u64, size);
        assert!(!one.has(n - 1, size));
        assert!(
            !Parts {
                front: u64::MAX,
                back: u64::MAX,
                seed: false
            }
            .valid(size)
        );
    }
    #[cfg(target_os = "linux")]
    {
        use std::io::{Read, Seek, SeekFrom};
        let tmp = tempfile::tempdir()?;
        let offset = 1_200_000_000_000;
        let path = tmp.path().join("sparse");
        let mut f = disk::create(&path)?;
        f.seek(SeekFrom::Start(offset))?;
        f.write_all(b"end")?;
        drop(f);
        let s = Selection::inspect(&path)?;
        assert_eq!(s.size(), offset + 3);
        let mut f = s.read()?;
        f.seek(SeekFrom::Start(offset))?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf)?;
        assert_eq!(buf, b"end");
    }
    Ok(())
}

#[test]
fn announcements_cannot_change_server_author_or_signed_name() -> Result<()> {
    let owner = SecretKey::generate();
    let member = SecretKey::generate();
    let other = SecretKey::generate();
    let permit = Permit::issue(&owner, member.public(), 0)?;
    let mut listing = Listing {
        server: owner.public(),
        id: Id {
            slot: 0,
            author: member.public(),
            revision: 1,
        },
        file: Some(Metadata {
            name: "A.pdf".into(),
            size: u64::MAX,
            root: encode([1; 32]),
            by: "Carol".into(),
            when: 1,
        }),
    };
    let record = Record::sign(&member, permit.clone(), &listing)?;
    assert!(record.read(owner.public()).is_ok());
    assert!(record.read(other.public()).is_err());
    let mut changed = record.clone();
    changed.update.data.push('A');
    assert!(changed.read(owner.public()).is_err());
    listing.file.as_mut().unwrap().name = "../private".into();
    assert!(
        Record::sign(&member, permit.clone(), &listing)?
            .read(owner.public())
            .is_err()
    );
    listing.file = None;
    assert!(
        Record::sign(&other, permit.clone(), &listing)?
            .read(owner.public())
            .is_err()
    );
    listing.id.author = other.public();
    assert!(
        Record::sign(&member, permit, &listing)?
            .read(owner.public())
            .is_err()
    );
    Ok(())
}

/// Independent Python client emits the signed listing, availability,
/// last piece, witness and withdrawal in the public draft vectors.
#[test]
fn accepts_independent_file_vectors() -> Result<()> {
    use crate::identity::decode;
    use crate::wire::Op;
    let fixtures: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/vectors.json"))?;
    let server = serde_json::from_value(fixtures["server"].clone())?;
    let mut listing: Option<Listing> = None;
    let mut offer = false;
    let mut verified = false;
    let mut removed = false;
    for value in fixtures["control"].as_array().unwrap() {
        let op: Op = serde_json::from_value(value.clone())?;
        if let Op::Ping { nonce } = op {
            offer |= nonce == crate::wire::HUB_OFFER;
        }
        let Op::Hub { frame } = op else { continue };
        assert!(offer && frame.valid());
        match frame {
            Frame::Announce { permit, update } => {
                let (_, next) = Record { permit, update }.read(server)?;
                if let Some(prev) = listing.as_ref() {
                    assert!(next.file.is_none());
                    assert_eq!(next.id.slot(), prev.id.slot());
                    assert!(verified && next.id.revision > prev.id.revision);
                    removed = true;
                } else {
                    listing = Some(next);
                }
            }
            Frame::Have { id, parts } => {
                let l = listing.as_ref().unwrap();
                assert_eq!(l.id, id);
                assert!(parts.is_none_or(|p| p.valid(l.file.as_ref().unwrap().size)));
            }
            Frame::Data {
                request,
                data,
                offset,
                proof,
            } => {
                assert_eq!((request, offset), (56, 0));
                let info = listing.as_ref().unwrap().file.as_ref().unwrap();
                tree::check(
                    crate::identity::bytes(&info.root)?,
                    info.size,
                    1,
                    &decode(&data)?,
                    &decode(&proof.unwrap())?,
                    None,
                )?;
                verified = true;
            }
            _ => {}
        }
    }
    assert!(removed);
    Ok(())
}
