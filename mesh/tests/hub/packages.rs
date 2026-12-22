use super::*;
use peer_rooms::hub::{Batch, Category, Details, GroupAction};

fn details(title: &str) -> Details {
    Details {
        title: title.into(),
        description: "Som, vídeo e bastidores.\nEscolha o que quiser.".into(),
        tags: "música, 4K".into(),
        category: Category::Video,
    }
}

fn announce(node: &Node, paths: &[PathBuf]) -> Result<Id> {
    let batch = Batch::inspect(paths)?;
    let count = batch.entries.len();
    let author = node.control.view().device;
    act(
        node,
        Request::PublishBatch {
            details: details("Noite na serra"),
            entries: batch.entries,
        },
    )?;
    wait_for(node, "one complete package", |v| {
        v.catalog.iter().any(|p| {
            p.id.author == author
                && p.count() == count
                && p.seeds() == 1
                && p.complete()
                && p.details.is_some()
        })
    })?;
    Ok(hub(node)
        .catalog
        .iter()
        .find(|p| p.id.author == author && p.details.is_some())
        .unwrap()
        .id)
}

fn choose(node: &Node, id: Id, files: &[Id], dir: PathBuf) -> Result<()> {
    act(
        node,
        Request::Choose {
            id,
            files: files.to_vec(),
            directory: dir,
        },
    )
}

fn group(node: &Node, id: Id, action: GroupAction) -> Result<()> {
    act(node, Request::Group { id, action })
}

fn seeds(node: &Node, id: Id, full: usize, partial: usize) -> Result<()> {
    wait_for(node, "package seeds and peers", |v| {
        v.publication(id)
            .is_some_and(|p| p.seeds() == full && p.peers() == partial)
    })
}

#[test]
fn selective_auto_seed_stop_per_file_survives_restart_and_keeps_completed_files() -> Result<()> {
    let [a, b, c] = [Disk::new()?, Disk::new()?, Disk::new()?];
    let alice = owner(&a)?;
    let code = invite(&alice, 0, false)?;
    let bob = Device::join(code.clone(), profile(1))?.start(b.clone())?;
    let carol = Device::join(code, profile(2))?.start(c.clone())?;
    connections(&[&alice, &bob, &carol])?;
    let folder = a.root.path().join("Edição");
    fs::create_dir_all(folder.join("Áudio"))?;
    fs::create_dir_all(folder.join("Extras"))?;
    let content = payload(2_000_060);
    fs::write(folder.join("Áudio/faixa.flac"), &content)?;
    fs::write(folder.join("Extras/faixa.flac"), b"unselected")?;
    fs::write(folder.join(".private"), b"hidden")?;
    let readme = a.source("leia-me.txt", b"texto")?;
    let id = announce(&alice, &[folder, readme])?;
    seeds(&bob, id, 1, 0)?;
    seeds(&carol, id, 1, 0)?;
    let v = hub(&bob);
    assert_eq!(v.catalog.len(), 1);
    assert_eq!(v.catalog[0].details, Some(details("Noite na serra")));
    assert_eq!(v.catalog[0].count(), 3);
    assert_eq!(v.package_connections, 2);
    let find = |name: &str| v.files.iter().find(|f| f.name == name).unwrap().id;
    let audio = find("Edição/Áudio/faixa.flac");
    let skipped = find("Edição/Extras/faixa.flac");
    let text = find("leia-me.txt");
    assert!(
        act(
            &bob,
            Request::Edit {
                id,
                details: details("Outra")
            }
        )
        .is_err()
    );
    assert!(act(&bob, Request::Withdraw(id)).is_err());
    assert!(choose(&bob, id, &[], b.dir()).is_err());
    assert!(choose(&bob, id, &[audio, audio], b.dir()).is_err());
    assert!(
        choose(
            &bob,
            id,
            &[Id {
                revision: id.revision + 1,
                ..audio
            }],
            b.dir()
        )
        .is_err()
    );
    act(&bob, Request::Favorite { id, enabled: true })?;
    choose(&bob, id, &[text, audio], b.dir())?;
    let saved = complete(&bob, audio, &content)?;
    let notes = complete(&bob, text, b"texto")?;
    assert!(saved.ends_with("Edição/Áudio/faixa.flac"));
    assert!(!b.dir().join("Edição/Extras").exists());
    assert_eq!(file(&alice, skipped).sent, 0);
    assert!(file(&bob, skipped).download.is_none());
    assert!(file(&bob, audio).seeding && file(&bob, text).seeding);
    seeds(&carol, id, 1, 1)?;
    copies(&carol, audio, 2)?;
    act(
        &bob,
        Request::Seed {
            id: audio,
            enabled: false,
        },
    )?;
    copies(&carol, audio, 1)?;
    copies(&carol, text, 2)?;
    close(&bob)?;
    let bob = b.resume()?;
    connections(&[&alice, &bob, &carol])?;
    seeds(&carol, id, 1, 1)?;
    copies(&carol, text, 2)?;
    assert!(!file(&bob, audio).seeding && file(&bob, text).seeding);
    assert!(
        hub(&bob).publication(id).unwrap().favorite
            && !hub(&alice).publication(id).unwrap().favorite
    );
    // With the original offline, only the automatically offered file is downloadable.
    close(&alice)?;
    seeds(&carol, id, 0, 1)?;
    wait_for(&carol, "only text available", |v| {
        v.publication(id).unwrap().available == 1
    })?;
    choose(&carol, id, &[text, audio], c.dir())?;
    complete(&carol, text, b"texto")?;
    wait_for(&carol, "waiting for stopped file", |v| {
        status(v, audio, Status::Waiting)
    })?;
    act(
        &bob,
        Request::Seed {
            id: audio,
            enabled: true,
        },
    )?;
    complete(&carol, audio, &content)?;
    assert!(file(&carol, audio).seeding);
    let alice = a.resume()?;
    connections(&[&alice, &bob, &carol])?;
    // Choosing more files must preserve a previous Stop independently.
    act(
        &bob,
        Request::Seed {
            id: audio,
            enabled: false,
        },
    )?;
    copies(&carol, audio, 2)?;
    let external = tempfile::tempdir()?;
    choose(&bob, id, &[skipped], external.path().into())?;
    let extra = complete(&bob, skipped, b"unselected")?;
    // Temp directories can use an alias on macOS or a non-verbatim path on Windows.
    assert_eq!(
        extra,
        external
            .path()
            .join("Edição/Extras/faixa.flac")
            .canonicalize()?
    );
    assert!(!file(&bob, audio).seeding && file(&bob, skipped).seeding);
    group(&alice, id, GroupAction::Seed(false))?;
    seeds(&alice, id, 0, 2)?;
    let union = hub(&alice);
    assert!(union.publication(id).unwrap().complete());
    assert!(
        union
            .files
            .iter()
            .all(|f| f.available && f.available_bytes == f.size)
    );
    group(&alice, id, GroupAction::Seed(true))?;
    seeds(&carol, id, 1, 2)?;
    act(
        &bob,
        Request::Seed {
            id: audio,
            enabled: true,
        },
    )?;
    seeds(&carol, id, 2, 1)?;
    group(&bob, id, GroupAction::Seed(false))?;
    seeds(&carol, id, 1, 1)?;
    group(&bob, id, GroupAction::Seed(true))?;
    seeds(&carol, id, 2, 1)?;
    act(&alice, Request::Withdraw(id))?;
    for n in [&bob, &carol, &alice] {
        wait_for(n, "withdrawal", |v| {
            v.publication(id).is_none() && v.files.is_empty()
        })?;
        close(n)?;
    }
    assert_eq!(fs::read(notes)?, b"texto");
    assert_eq!(fs::read(saved)?, content);
    assert_eq!(fs::read(extra)?, b"unselected");
    Ok(())
}

#[test]
fn metadata_edit_resume_priority_and_cancel_preserve_the_approved_selection() -> Result<()> {
    let [a, b] = [Disk::new()?, Disk::new()?];
    let alice = owner(&a)?;
    let bob = Device::join(invite(&alice, 0, false)?, profile(1))?.start(b.clone())?;
    connections(&[&alice, &bob])?;
    let bytes = payload(20_000_009);
    let id = announce(
        &alice,
        &[
            a.source("a.bin", &bytes)?,
            a.source("b", b"")?,
            a.source("c", b"last")?,
        ],
    )?;
    seeds(&bob, id, 1, 0)?;
    let [first, empty, missing] = [1, 2, 3].map(|file| Id { file, ..id });
    act(
        &alice,
        Request::Seed {
            id: missing,
            enabled: false,
        },
    )?;
    copies(&bob, missing, 0)?;
    choose(&bob, id, &[first, empty, missing], b.dir())?;
    let copy = complete(&bob, empty, b"")?;
    wait_for(&bob, "partial file", |v| {
        v.file(first).unwrap().download.as_ref().unwrap().received > 0
    })?;
    group(&bob, id, GroupAction::Pause)?;
    let partial = file(&bob, first).download.unwrap().received;
    assert!(partial > 0 && partial < bytes.len() as u64);
    act(
        &bob,
        Request::Priority {
            id: first,
            enabled: true,
        },
    )?;
    act(
        &alice,
        Request::Edit {
            id,
            details: details("Novo título"),
        },
    )?;
    wait_for(&bob, "in-place edit", |v| {
        v.publication(id).unwrap().title == "Novo título"
    })?;
    assert_eq!(file(&bob, first).download.unwrap().received, partial);
    assert!(file(&bob, first).download.unwrap().priority);
    choose(&bob, id, &[first], b.dir())?;
    assert!(file(&bob, missing).download.is_none());
    group(&bob, id, GroupAction::Resume)?;
    let original = complete(&bob, first, &bytes)?;
    choose(&bob, id, &[missing], b.dir())?;
    wait_for(&bob, "pending other file", |v| {
        status(v, missing, Status::Waiting)
    })?;
    group(&bob, id, GroupAction::Cancel)?;
    assert_eq!(fs::read_dir(b.dir())?.count(), 2);
    assert_eq!(fs::read(copy)?, b"");
    assert_eq!(fs::read(original)?, bytes);
    close(&bob)?;
    close(&alice)
}

#[test]
fn large_index_is_paged_and_uses_one_slot_without_fetching_other_files() -> Result<()> {
    let [a, b] = [Disk::new()?, Disk::new()?];
    let alice = owner(&a)?;
    let bob = Device::join(invite(&alice, 0, false)?, profile(1))?.start(b.clone())?;
    connections(&[&alice, &bob])?;
    let folder = a.root.path().join("Lote");
    fs::create_dir(&folder)?;
    for i in 0..513 {
        fs::write(
            folder.join(format!("{i:04}-{}.txt", "descrição".repeat(5))),
            i.to_string(),
        )?;
    }
    let id = announce(&alice, &[folder])?;
    wait_for(&bob, "paged manifest and complete coverage", |v| {
        v.publication(id)
            .is_some_and(|p| p.count() == 513 && p.seeds() == 1)
    })?;
    let last = Id { file: 513, ..id };
    choose(&bob, id, &[last], b.dir())?;
    complete(&bob, last, b"512")?;
    assert_eq!(fs::read_dir(b.dir().join("Lote"))?.count(), 1);
    assert!(
        hub(&alice)
            .files
            .iter()
            .all(|f| f.id == last || f.sent == 0)
    );
    let other = publish(&alice, &a.source("v1.txt", b"legacy")?)?;
    assert_eq!(other.slot, id.slot + 1);
    copies(&bob, other, 1)?;
    assert_eq!(hub(&bob).catalog.len(), 2);
    close(&bob)?;
    close(&alice)
}

#[test]
fn restricted_package_cannot_escape_via_an_authorized_seed_or_a_reused_slot() -> Result<()> {
    let [a, b, c, d] = [Disk::new()?, Disk::new()?, Disk::new()?, Disk::new()?];
    let left = Channel::new("A", Kind::Text, 0);
    let right = Channel::new("B", Kind::Text, 1);
    let (first, second) = (left.id, right.id);
    let alice = create(Policy::Isolated, vec![left, right])?.start(a.clone())?;
    let code = invite(&alice, first, false)?;
    let bob = Device::join(code.clone(), profile(1))?.start(b.clone())?;
    let carol = Device::join(code, profile(2))?.start(c.clone())?;
    connections(&[&alice, &bob, &carol])?;
    let legacy = publish(&bob, &b.source("old.txt", b"old")?)?;
    copies(&carol, legacy, 1)?;
    close(&carol)?;
    act(&bob, Request::Withdraw(legacy))?;
    let id = announce(&bob, &[b.source("in-scope.txt", b"left")?])?;
    assert_eq!(id.slot, legacy.slot);
    assert!(id.revision > legacy.revision);
    seeds(&alice, id, 1, 0)?;
    let member = Id { file: 1, ..id };
    choose(&alice, id, &[member], a.dir())?;
    complete(&alice, member, b"left")?;
    let carol = c.resume()?;
    connections(&[&alice, &bob, &carol])?;
    seeds(&carol, id, 2, 0)?;
    assert!(hub(&carol).file(legacy).is_none());
    let dan = Device::join(invite(&alice, second, true)?, profile(3))?.start(d.clone())?;
    let public = announce(&alice, &[a.source("all.txt", b"all")?])?;
    seeds(&dan, public, 1, 0)?;
    assert!(hub(&dan).publication(id).is_none());
    assert!(choose(&dan, id, &[member], d.dir()).is_err());
    carol
        .control
        .request(Command::BlockDevice { device: id.author })?;
    wait_for(&carol, "blocked package", |v| {
        v.publication(id).is_none() && v.file(member).is_none()
    })?;
    assert!(choose(&carol, id, &[member], c.dir()).is_err());
    carol
        .control
        .request(Command::UnblockDevice { device: id.author })?;
    wait_for(&carol, "unblocked package", |v| {
        v.file(member).is_some_and(|f| f.available)
    })?;
    choose(&carol, id, &[member], c.dir())?;
    complete(&carol, member, b"left")?;
    assert!(hub(&dan).file(member).is_none());
    for n in [&dan, &carol, &bob, &alice] {
        close(n)?;
    }
    Ok(())
}

#[test]
#[ignore = "creates 4096 real sources, their indexes and two isolated nodes"]
fn maximum_file_count_uses_a_bounded_manifest_and_only_one_requested_copy() -> Result<()> {
    let [a, b] = [Disk::new()?, Disk::new()?];
    let alice = owner(&a)?;
    let bob = Device::join(invite(&alice, 0, false)?, profile(1))?.start(b.clone())?;
    connections(&[&alice, &bob])?;
    let dir = a.root.path().join("Catálogo");
    fs::create_dir(&dir)?;
    for n in 1..=hub::MAX_FILES {
        fs::write(
            dir.join(format!("{n:04}-{}.txt", "seção".repeat(14))),
            n.to_string(),
        )?;
    }
    let start = Instant::now();
    let id = announce(&alice, &[dir])?;
    seeds(&bob, id, 1, 0)?;
    let elapsed = start.elapsed();
    let count = hub::MAX_FILES;
    assert_eq!(hub(&bob).catalog.len(), 1);
    assert_eq!(hub(&bob).files.len(), count);
    let bytes = a.saved.lock().unwrap().clone().unwrap();
    let state: serde_json::Value = serde_json::from_slice(&bytes)?;
    let index = state["packages"][0]["data"].as_str().unwrap().len() * 3 / 4;
    assert!(index <= 1024 * 1024);
    eprintln!(
        "{count} members, {index} bytes for the paged index, {} bytes for the source checkpoint, published in {elapsed:?}",
        bytes.len()
    );
    let last = Id {
        file: count.try_into()?,
        ..id
    };
    choose(&bob, id, &[last], b.dir())?;
    complete(&bob, last, count.to_string().as_bytes())?;
    assert_eq!(fs::read_dir(b.dir().join("Catálogo"))?.count(), 1);
    assert!(
        hub(&alice)
            .files
            .iter()
            .all(|f| f.id == last || f.sent == 0)
    );
    close(&bob)?;
    close(&alice)
}
