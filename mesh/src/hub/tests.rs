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
        audience: None,
        server: owner.public(),
        id: Id {
            file: 0,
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

#[test]
fn packages_reject_unsafe_paths_aliases_and_shortcuts() -> Result<()> {
    for bad in [
        "",
        "/etc/passwd",
        "../file",
        "a/..",
        "a/./b",
        "a//b",
        "a/",
        ".hidden/c",
        "C:/invalid",
        "d/CON.txt",
        "d\\e",
        "a/b:stream",
        "a/\u{202e}exe",
        "a/wrong.",
        "a/shortcut.LnK",
        "x.Url",
        "launch.desktop",
        "a/.empty",
    ] {
        assert!(!disk::Paths::default().insert(bad), "{bad}");
    }
    assert!(!disk::Paths::default().insert(&format!("{}x", "d/".repeat(32))));
    assert!(
        !disk::Paths::default().insert(
            &[
                "a".repeat(205),
                "b".repeat(205),
                "c".repeat(205),
                "d".repeat(205),
                "e".repeat(205)
            ]
            .join("/")
        )
    );
    for (a, b) in [
        ("Cafe\u{301}/x", "Café/x"),
        ("A/one", "a/two"),
        ("x/y", "x"),
        ("x", "X/y"),
        ("a.pdf", "A.PDF"),
        ("same", "same"),
    ] {
        let mut paths = disk::Paths::default();
        assert!(paths.insert(a));
        assert!(!paths.insert(b), "{a} {b}");
    }
    let root = tempfile::tempdir()?;
    let folder = root.path().join("Lote");
    fs::create_dir_all(folder.join("Sub"))?;
    for name in [
        "voz.ogg",
        "Sub/voz.ogg",
        ".ignore",
        "link.url",
        "Link.LNK",
        "shortcut.desktop",
    ] {
        fs::write(folder.join(name), b"x")?;
    }
    let mut batch = Batch::inspect(std::slice::from_ref(&folder))?;
    assert_eq!(batch.entries.len(), 2);
    assert_eq!(batch.skipped, 4);
    batch.merge(Batch::inspect(&[folder.join("voz.ogg"), folder.clone()])?)?;
    assert_eq!((batch.entries.len(), batch.duplicates), (2, 3));
    fs::write(&batch.entries[0].source.path, b"new contents")?;
    assert!(batch.entries[0].source.read().is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let other = tempfile::tempdir()?;
        fs::write(other.path().join("outside"), b"outside")?;
        symlink(other.path(), folder.join("Link"))?;
        symlink(other.path().join("outside"), folder.join("file"))?;
        let selection = Batch::inspect(std::slice::from_ref(&folder))?;
        assert_eq!((selection.entries.len(), selection.skipped), (2, 6));
        assert!(disk::Part::start_relative(&folder, "Link/new/file", 1).is_err());
        assert!(disk::Part::start_relative(&folder, "file/new", 1).is_err());
        assert!(!other.path().join("new").exists());
        assert_eq!(fs::read(other.path().join("outside"))?, b"outside");
    }
    Ok(())
}

#[test]
fn package_authority_pages_and_member_numbers_are_bound_to_one_index() -> Result<()> {
    use super::package::{DOMAIN, Header, Manifest, Member};
    use crate::identity::{Signed, digest};
    let owner = SecretKey::generate();
    let author = SecretKey::generate();
    let server = owner.public();
    let permit = Permit::issue(&owner, author.public(), 0)?;
    let id = Id {
        author: author.public(),
        slot: 4,
        revision: 8,
        file: 0,
    };
    let previous = Listing {
        audience: None,
        server,
        id: Id { revision: 7, ..id },
        file: None,
    };
    let entry = |name: &str, size| Member {
        path: name.into(),
        size,
        root: encode([7; 32]),
    };
    let raw = serde_json::to_vec(&[entry("Folder/test.txt", 4)])?;
    let header = Header {
        audience: None,
        id,
        server,
        edit: 1,
        details: Details {
            title: "Demo".into(),
            ..Default::default()
        },
        by: "Leila".into(),
        when: 1,
        count: 1,
        digest: encode(digest(&raw)),
        length: raw.len() as u32,
        retired: Some(Record::sign(&author, permit.clone(), &previous)?.update),
    };
    let sign = |h: &Header| -> Result<Record> {
        Ok(Record {
            permit: permit.clone(),
            update: Signed::make(&author, DOMAIN, h)?,
        })
    };
    let record = sign(&header)?;
    let (_, real) = Header::read(&record, server)?;
    assert!(Header::read(&record, SecretKey::generate().public()).is_err());
    Manifest::read(real.clone(), raw.clone().into())?;
    let mut edit = header.clone();
    edit.edit += 1;
    edit.details.title = "Outro título".into();
    assert!(real.same_content(&edit));
    edit.digest = encode([1; 32]);
    assert!(!real.same_content(&edit));
    assert!(Manifest::read(edit, raw.into()).is_err());
    for members in [
        vec![entry("a", 1), entry("A", 2)],
        vec![entry("a", u64::MAX), entry("b", 1)],
        vec![entry("../file", 0)],
        vec![entry("safe/file.url", 1)],
    ] {
        let data = serde_json::to_vec(&members)?;
        let h = Header {
            count: members.len() as u16,
            length: data.len() as u32,
            digest: encode(digest(&data)),
            ..header.clone()
        };
        assert!(Manifest::read(h, data.into()).is_err());
    }
    let mut bad = header.clone();
    bad.retired = Some(Record::sign(&author, permit.clone(), &Listing { id, ..previous })?.update);
    assert!(Header::read(&sign(&bad)?, server).is_err());
    let mut bad = header.clone();
    bad.count = MAX_FILES as u16 + 1;
    assert!(Header::read(&sign(&bad)?, server).is_err());
    for text in ["", " ", "a\nb", "a\u{202e}b", &"x".repeat(81)] {
        bad = header.clone();
        bad.details.title = text.into();
        assert!(Header::read(&sign(&bad)?, server).is_err());
    }
    let mut json = serde_json::to_value(id)?;
    assert!(json.get("file").is_none());
    for n in [0, MAX_FILES + 1, 65536] {
        json["file"] = n.into();
        assert!(serde_json::from_value::<Id>(json.clone()).is_err());
    }
    json["file"] = MAX_FILES.into();
    let last: Id = serde_json::from_value(json)?;
    assert!(
        Frame::Coverage {
            id: last,
            parts: vec![None]
        }
        .valid()
    );
    assert!(
        !Frame::Coverage {
            id: last,
            parts: vec![None, None]
        }
        .valid()
    );
    assert!(
        !Frame::Index {
            id,
            page: 22,
            data: "QQ".into()
        }
        .valid()
    );
    assert!(
        !Frame::Have {
            id: last,
            parts: None
        }
        .valid()
    );
    Ok(())
}
