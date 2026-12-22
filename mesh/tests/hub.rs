//! Real isolated transport, fresh accounts, synthetic payloads only.
mod common;
#[path = "common/group_store.rs"]
mod group_store;
use anyhow::{Context, Result, ensure};
use common::*;
use group_store::ProfileStore;
use peer_rooms::{
    hub::{Id, Request, Selection, Status, Store},
    model::Kind,
    *,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone)]
struct Disk {
    root: Arc<tempfile::TempDir>,
    account: ProfileStore,
    saved: Arc<Mutex<Option<Vec<u8>>>>,
    writable: Arc<Mutex<bool>>,
    last_stage: Arc<Mutex<Option<Vec<u8>>>>,
    disposable: bool,
}
impl Disk {
    fn new() -> Result<Self> {
        Ok(Self {
            root: Arc::new(tempfile::tempdir()?),
            account: ProfileStore::default(),
            saved: Default::default(),
            writable: Arc::new(Mutex::new(true)),
            last_stage: Default::default(),
            disposable: false,
        })
    }
    fn resume(&self) -> Result<Node> {
        let device = Device::restore(&self.account.membership.0.lock().unwrap())?;
        device.start(self.clone())
    }
    fn dir(&self) -> PathBuf {
        self.root.path().join("downloads")
    }
    fn source(&self, name: &str, body: &[u8]) -> Result<PathBuf> {
        let path = self.root.path().join(name);
        fs::write(&path, body)?;
        Ok(path)
    }
}
impl Store for Disk {
    fn disposable(&self) -> bool {
        self.disposable
    }
    fn directory(&self, _: PublicKey, _: PublicKey) -> Result<PathBuf> {
        let dir = self.root.path().join("hub");
        fs::create_dir_all(&dir)?;
        fs::create_dir_all(self.dir())?;
        Ok(dir)
    }
    fn load(&self, _: PublicKey, _: PublicKey) -> Result<Option<Vec<u8>>> {
        Ok(self.saved.lock().unwrap().clone())
    }
    fn save(&mut self, _: PublicKey, _: PublicKey, bytes: &[u8]) -> Result<()> {
        ensure!(
            *self.writable.lock().unwrap(),
            "Simulated profile write failure"
        );
        if bytes.windows(9).any(|w| w == br#""staged":"#) {
            *self.last_stage.lock().unwrap() = Some(bytes.to_vec());
        }
        *self.saved.lock().unwrap() = Some(bytes.to_vec());
        Ok(())
    }
}
impl Vault for Disk {
    fn store(&mut self, info: &Summary, bytes: &[u8]) -> Result<()> {
        self.account.store(info, bytes)
    }
    fn group_store(&self) -> Option<Box<dyn GroupStore>> {
        self.account.group_store()
    }
    fn hub_store(&self) -> Option<Box<dyn Store>> {
        Some(Box::new(self.clone()))
    }
}
fn act(node: &Node, request: Request) -> Result<()> {
    node.control
        .hub(request)?
        .recv_timeout(Duration::from_secs(8))?
}
fn hub(n: &Node) -> Arc<hub::View> {
    n.control.view().hub
}
fn wait_for(n: &Node, what: &str, predicate: impl Fn(&hub::View) -> bool) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(16) {
        let v = hub(n);
        if predicate(&v) {
            return Ok(());
        }
        ensure!(v.error.is_none(), "Hub failure waiting for {what}: {v:?}");
        std::thread::sleep(Duration::from_millis(12));
    }
    anyhow::bail!(
        "No {what}, {} online, {:?}",
        n.control.view().online,
        hub(n)
    )
}
fn connections(nodes: &[&Node]) -> Result<()> {
    for node in nodes {
        wait_for(node, "connections", |v| {
            v.enabled && v.connections == nodes.len() - 1
        })?;
    }
    Ok(())
}
fn publish(n: &Node, path: &Path) -> Result<Id> {
    let file = Selection::inspect(path)?;
    let name = file.name().to_owned();
    act(n, Request::Publish(file))?;
    wait_for(n, "publication", |v| {
        v.files.iter().any(|f| f.name == name && f.seeding)
    })?;
    Ok(hub(n).files.iter().find(|f| f.name == name).unwrap().id)
}
fn download(n: &Node, id: Id, d: &Disk) -> Result<()> {
    wait_for(n, "catalog", |v| v.file(id).is_some())?;
    act(
        n,
        Request::Download {
            id,
            directory: d.dir(),
        },
    )
}
fn file(n: &Node, id: Id) -> hub::File {
    hub(n).file(id).unwrap().clone()
}
fn status(v: &hub::View, id: Id, expected: Status) -> bool {
    v.file(id)
        .and_then(|f| f.download.as_ref())
        .is_some_and(|d| d.status == expected)
}
fn copies(n: &Node, id: Id, count: usize) -> Result<()> {
    wait_for(n, "seeds", |v| {
        v.file(id).is_some_and(|f| f.seeds() == count)
    })
}
fn complete(n: &Node, id: Id, expected: &[u8]) -> Result<PathBuf> {
    wait_for(n, "completion", |v| status(v, id, Status::Complete))?;
    let path = file(n, id).download.context("missing download")?.path;
    ensure!(fs::read(&path)? == expected, "Received file differs");
    Ok(path)
}
fn close(node: &Node) -> Result<()> {
    node.control.shutdown();
    wait(5, || node.control.is_stopped())
}
fn owner(vault: &Disk) -> Result<Node> {
    create(Policy::Isolated, vec![Channel::new("Lobby", Kind::Text, 1)])?.start(vault.clone())
}
fn payload(len: usize) -> Vec<u8> {
    (0..len).map(|i| ((i * 31) ^ (i / 1879)) as u8).collect()
}

#[test]
fn secondary_seed_can_finish_without_author_and_withdrawal_keeps_every_copy() -> Result<()> {
    let [a, b, c] = [Disk::new()?, Disk::new()?, Disk::new()?];
    let alice = owner(&a)?;
    let code = invite(&alice, 0, false)?;
    let bob = Device::join(code.clone(), profile(1))?.start(b.clone())?;
    let carol = Device::join(code, profile(2))?.start(c.clone())?;
    connections(&[&alice, &bob, &carol])?;
    let bytes = payload(11 * 1024 * 1024 + 1);
    let name = "Noite na serra • 4K.mp4";
    let original = a.source(name, &bytes)?;
    let id = publish(&alice, &original)?;
    copies(&bob, id, 1)?;
    assert!(act(&bob, Request::Withdraw(id)).is_err());
    assert!(!b.dir().join(name).exists());
    download(&bob, id, &b)?;
    let second = complete(&bob, id, &bytes)?;
    copies(&carol, id, 2)?;
    close(&alice)?;
    copies(&carol, id, 1)?;
    fs::write(c.dir().join(name), b"do not overwrite")?;
    download(&carol, id, &c)?;
    let third = complete(&carol, id, &bytes)?;
    assert_ne!(third, c.dir().join(name));
    assert_eq!(fs::read(c.dir().join(name))?, b"do not overwrite");
    assert!(file(&carol, id).seeding);
    copies(&bob, id, 2)?;
    act(&carol, Request::Seed { id, enabled: false })?;
    copies(&bob, id, 1)?;
    act(&carol, Request::Seed { id, enabled: true })?;
    copies(&bob, id, 2)?;
    act(&bob, Request::Seed { id, enabled: false })?;
    copies(&carol, id, 1)?;
    let alice = a.resume()?;
    connections(&[&alice, &bob, &carol])?;
    copies(&alice, id, 2)?;
    act(&alice, Request::Withdraw(id))?;
    for n in [&alice, &bob, &carol] {
        wait_for(n, "withdrawal", |v| v.file(id).is_none())?;
    }
    for path in [&original, &second, &third] {
        assert_eq!(fs::read(path)?, bytes);
    }
    // Fresh revision, same slot. A previous seed decision cannot carry over.
    let next = publish(&alice, &original)?;
    assert_eq!(next.slot, id.slot);
    assert!(next.revision > id.revision);
    copies(&carol, next, 1)?;
    assert!(file(&carol, next).download.is_none());
    assert!(act(&alice, Request::Withdraw(id)).is_err());
    for node in [&carol, &bob, &alice] {
        close(node)?;
    }
    Ok(())
}

#[test]
fn pause_reopen_wait_resume_parallel_cancel_and_preserve_chat_limit() -> Result<()> {
    let (a, b) = (Disk::new()?, Disk::new()?);
    let alice = owner(&a)?;
    let bob = Device::join(invite(&alice, 0, false)?, profile(1))?.start(b.clone())?;
    connections(&[&alice, &bob])?;
    let bytes = payload(32 * 1024 * 1024 + 31);
    let path = a.source("Large.tar", &bytes)?;
    assert!(peer_rooms::attachment::File::new("Large.tar".into(), bytes.clone()).is_err());
    let id = publish(&alice, &path)?;
    let other = publish(&alice, &a.source("Labels.txt", b"metadata")?)?;
    download(&bob, id, &b)?;
    wait_for(&bob, "partial progress", |v| {
        v.file(id)
            .and_then(|f| f.download.as_ref())
            .is_some_and(|d| d.received > 0)
    })?;
    act(&bob, Request::Pause(id))?;
    let saved = file(&bob, id).download.unwrap().received;
    assert!(saved > 0 && saved < bytes.len() as u64);
    download(&bob, other, &b)?;
    complete(&bob, other, b"metadata")?;
    act(&alice, Request::Seed { id, enabled: false })?;
    close(&bob)?;
    let bob = b.resume()?;
    connections(&[&alice, &bob])?;
    wait_for(&bob, "persisted pause", |v| status(v, id, Status::Paused))?;
    assert_eq!(file(&bob, id).download.unwrap().received, saved);
    act(&bob, Request::Resume(id))?;
    wait_for(&bob, "waiting", |v| status(v, id, Status::Waiting))?;
    assert_eq!(file(&bob, id).download.unwrap().received, saved);
    act(&alice, Request::Seed { id, enabled: true })?;
    complete(&bob, id, &bytes)?;
    assert!(file(&bob, id).download.unwrap().resumed);
    act(&bob, Request::Forget(id))?;
    act(&alice, Request::Seed { id, enabled: false })?;
    copies(&bob, id, 0)?;
    download(&bob, id, &b)?;
    wait_for(&bob, "queued without a seed", |v| {
        status(v, id, Status::Waiting)
    })?;
    act(&bob, Request::Cancel(id))?;
    assert!(file(&bob, id).download.is_none());
    assert_eq!(fs::read(b.dir().join("Large.tar"))?, bytes);
    assert_eq!(fs::read_dir(b.dir())?.count(), 2);
    close(&bob)?;
    close(&alice)?;
    Ok(())
}

#[test]
fn peers_exchange_verified_parts_without_a_seed_then_both_finish() -> Result<()> {
    let [a, b, c] = [Disk::new()?, Disk::new()?, Disk::new()?];
    let alice = owner(&a)?;
    let code = invite(&alice, 0, false)?;
    let bob = Device::join(code.clone(), profile(1))?.start(b.clone())?;
    let carol = Device::join(code, profile(2))?.start(c.clone())?;
    connections(&[&alice, &bob, &carol])?;
    let bytes = payload(48 * 1024 * 1024 + 123);
    let id = publish(&alice, &a.source("Coop.zip", &bytes)?)?;
    download(&bob, id, &b)?;
    wait_for(&bob, "first verified pieces", |v| {
        v.file(id)
            .and_then(|f| f.download.as_ref())
            .is_some_and(|d| d.received >= 1_048_576)
    })?;
    act(&alice, Request::Seed { id, enabled: false })?;
    wait_for(&bob, "unfinished pieces", |v| {
        status(v, id, Status::Waiting)
    })?;
    let partial = file(&bob, id).download.unwrap().received;
    assert!(partial > 0 && partial < bytes.len() as u64);
    wait_for(&carol, "only partial source", |v| {
        v.file(id)
            .is_some_and(|f| f.seeds() == 0 && f.peers() == 1 && !f.available)
    })?;
    download(&carol, id, &c)?;
    wait_for(&carol, "all available parts", |v| {
        status(v, id, Status::Waiting)
            && v.file(id).unwrap().download.as_ref().unwrap().received == partial
    })?;
    // The two clients publish independent snapshots every 100 ms.
    wait_for(&bob, "upload counter", |v| {
        v.file(id).is_some_and(|f| f.sent >= partial)
    })?;
    act(&alice, Request::Seed { id, enabled: true })?;
    complete(&bob, id, &bytes)?;
    complete(&carol, id, &bytes)?;
    copies(&alice, id, 3)?;
    assert!(file(&bob, id).seeding);
    for node in [&bob, &carol, &alice] {
        close(node)?;
    }
    Ok(())
}

#[test]
fn offline_author_catalog_propagates_late_join_and_kick_excludes_cached_records() -> Result<()> {
    use peer_rooms::model::Client;
    let [a, b, c] = [Disk::new()?, Disk::new()?, Disk::new()?];
    let alice = owner(&a)?;
    let code = invite(&alice, 0, false)?;
    let bob = Device::join(code.clone(), profile(1))?.start(b.clone())?;
    connections(&[&alice, &bob])?;
    let path = b.source("Joined.txt", b"available to a later member")?;
    let id = publish(&bob, &path)?;
    let member = short_id(alice.control.view().info.server, bob.control.view().device);
    download(&alice, id, &a)?;
    let mine = complete(&alice, id, b"available to a later member")?;
    close(&bob)?;
    let carol = Device::join(code, profile(2))?.start(c.clone())?;
    connections(&[&alice, &carol])?;
    copies(&carol, id, 1)?;
    download(&carol, id, &c)?;
    let copy = complete(&carol, id, b"available to a later member")?;
    command(&alice, Client::Kick { id: member })?;
    for n in [&alice, &carol] {
        wait_for(n, "revoked author excluded", |v| v.file(id).is_none())?;
    }
    assert_eq!(fs::read(mine)?, fs::read(copy)?);
    for n in [&carol, &alice] {
        close(n)?;
    }
    Ok(())
}

#[test]
fn stale_source_legacy_link_and_unrelated_server_never_receive_payloads() -> Result<()> {
    let [a, b, c] = [Disk::new()?, Disk::new()?, Disk::new()?];
    let alice = owner(&a)?;
    let code = invite(&alice, 0, false)?;
    let legacy = Device::join(code.clone(), profile(1))?.start(Ephemeral)?;
    let carol = Device::join(code, profile(2))?.start(c.clone())?;
    let unrelated = owner(&b)?;
    connections(&[&alice, &carol])?;
    wait(7, || {
        alice.control.view().online == 3 && unrelated.control.view().ready
    })?;
    let path = a.source("single.txt", b"first")?;
    let id = publish(&alice, &path)?;
    copies(&carol, id, 1)?;
    assert!(hub(&legacy).files.is_empty() && !hub(&legacy).enabled);
    assert!(hub(&unrelated).files.is_empty());
    assert!(
        act(
            &unrelated,
            Request::Download {
                id,
                directory: b.dir(),
            }
        )
        .is_err()
    );
    fs::write(&path, b"different contents")?;
    download(&carol, id, &c)?;
    copies(&carol, id, 0)?;
    wait_for(&carol, "changed source refused", |v| {
        status(v, id, Status::Waiting)
    })?;
    assert!(!c.dir().join("single.txt").exists());
    assert_eq!(file(&carol, id).download.unwrap().received, 0);
    assert!(act(&alice, Request::Seed { id, enabled: true }).is_err());
    act(&carol, Request::Cancel(id))?;
    act(&alice, Request::Withdraw(id))?;
    let empty = publish(&alice, &a.source("empty", b"")?)?;
    download(&carol, empty, &c)?;
    complete(&carol, empty, b"")?;
    assert_eq!(alice.control.view().online, 3);
    for n in [&unrelated, &carol, &legacy, &alice] {
        close(n)?;
    }
    Ok(())
}

/// Manual stress test. Cross the u32 boundary in one transfer, using the
/// ordinary publication, network, verified download and final rename paths.
#[test]
#[ignore = "writes more than 8 GiB to the temporary directory"]
fn transfer_beyond_four_gibibytes() -> Result<()> {
    large_transfer(false, false)
}

#[test]
#[ignore = "writes more than 8 GiB to the temporary directory"]
fn package_beyond_four_gibibytes() -> Result<()> {
    large_transfer(true, false)
}

#[test]
#[ignore = "writes more than 8 GiB to the temporary directory"]
fn private_beyond_four_gibibytes() -> Result<()> {
    large_transfer(true, true)
}

fn large_transfer(package: bool, private: bool) -> Result<()> {
    use std::io::{BufReader, BufWriter, Read, Write};
    const SIZE: u64 = (1 << 32) + 37;
    let (a, b) = (Disk::new()?, Disk::new()?);
    ensure!(hub::free_space(a.root.path())? > SIZE * 2 + 128 * 1024 * 1024);
    let name = "large.bin";
    let path = a.root.path().join(name);
    {
        let mut out = BufWriter::new(fs::File::create(&path)?);
        let mut block = payload(512 * 1024);
        for i in 0_u64..8192 {
            block[..8].copy_from_slice(&i.to_le_bytes());
            out.write_all(&block)?;
        }
        out.write_all(&[42; 37])?;
        out.flush()?;
    }
    let alice = owner(&a)?;
    let bob = Device::join(invite(&alice, 0, false)?, profile(1))?.start(b.clone())?;
    connections(&[&alice, &bob])?;
    let start = Instant::now();
    let audience = hub::Audience::new(
        alice.control.view().info.server,
        alice.control.view().device,
        ChatTarget::Direct(bob.control.view().device),
    )?;
    let scope = |v: &hub::View| {
        if private {
            v.conversation(&audience)
        } else {
            Arc::new(v.clone())
        }
    };
    if package {
        wait_for(&alice, "package device", |v| v.package_connections == 1)?;
        let skipped = a.source("skip", b"do not request")?;
        let details = hub::Details {
            title: "Large file".into(),
            ..Default::default()
        };
        let entries = hub::Batch::inspect(&[path.clone(), skipped])?.entries;
        let action = if private {
            Request::PublishPrivate {
                audience: audience.clone(),
                details,
                entries,
            }
        } else {
            Request::PublishBatch { details, entries }
        };
        act(&alice, action)?;
    } else {
        act(&alice, Request::Publish(Selection::inspect(&path)?))?;
    }
    while scope(&hub(&alice)).files.is_empty() {
        ensure!(start.elapsed() < Duration::from_secs(240) && hub(&alice).error.is_none());
        std::thread::sleep(Duration::from_millis(100));
    }
    let id = scope(&hub(&alice)).files[0].id;
    if package {
        wait_for(&bob, "package with a large file", |v| {
            scope(v).file(id).is_some()
        })?;
        act(
            &bob,
            Request::Choose {
                id: id.publication(),
                files: vec![id],
                directory: b.dir(),
            },
        )?;
    } else {
        download(&bob, id, &b)?;
    }
    let mut progress = 0;
    loop {
        let v = scope(&hub(&bob));
        let file = v.file(id).context("missing publication")?;
        let d = file.download.as_ref().context("missing download")?;
        ensure!(d.received >= progress && d.received <= SIZE && d.error.is_none());
        if d.received >> 28 > progress >> 28 {
            eprintln!(
                "{} MiB after {:.1}s",
                d.received >> 20,
                start.elapsed().as_secs_f32()
            );
        }
        progress = d.received;
        if d.status == Status::Complete {
            ensure!(progress == SIZE && file.seeding);
            break;
        }
        ensure!(
            start.elapsed() < Duration::from_secs(1200),
            "stalled at {progress}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut source = BufReader::new(fs::File::open(&path)?);
    let mut copy = BufReader::new(fs::File::open(b.dir().join(name))?);
    let mut expected = vec![0; 512 * 1024];
    let mut received = expected.clone();
    loop {
        let n = source.read(&mut expected)?;
        if n == 0 {
            ensure!(copy.read(&mut received)? == 0);
            break;
        }
        copy.read_exact(&mut received[..n])?;
        ensure!(expected[..n] == received[..n], "downloaded bytes differ");
    }
    if package {
        ensure!(!b.dir().join("skip").exists() && scope(&hub(&alice)).files[1].sent == 0);
    }
    if private {
        ensure!(hub(&alice).files.is_empty() && hub(&bob).files.is_empty());
    }
    eprintln!("{SIZE} bytes verified byte for byte");
    close(&bob)?;
    close(&alice)
}
#[test]
fn forgetting_and_disposable_shutdown_delete_only_owned_incomplete_files() -> Result<()> {
    let (a, b, mut c) = (Disk::new()?, Disk::new()?, Disk::new()?);
    c.disposable = true;
    let alice = owner(&a)?;
    let code = invite(&alice, 0, false)?;
    let bob = Device::join(code.clone(), profile(1))?.start(b.clone())?;
    let carol = Device::join(code, profile(2))?.start(c.clone())?;
    connections(&[&alice, &bob, &carol])?;
    let id = publish(&alice, &a.source("later.bin", b"later")?)?;
    act(&alice, Request::Seed { id, enabled: false })?;
    let other = publish(&alice, &a.source("keep.txt", b"keep")?)?;
    for (node, vault) in [(&bob, &b), (&carol, &c)] {
        download(node, other, vault)?;
        complete(node, other, b"keep")?;
        copies(node, id, 0)?;
        download(node, id, vault)?;
        wait_for(node, "incomplete", |v| status(v, id, Status::Waiting))?;
        fs::write(
            vault.dir().join(".manga-1122334455667788.part"),
            b"unrelated",
        )?;
        close(node)?;
    }
    assert_eq!(fs::read_dir(c.dir())?.count(), 2);
    let checkpoint = b.saved.lock().unwrap().clone().unwrap();
    assert!(hub::discard_partials(bob.control.view().device, &checkpoint).is_err());
    assert_eq!(fs::read_dir(b.dir())?.count(), 3);
    hub::discard_partials(alice.control.view().info.server, &checkpoint)?;
    for vault in [b, c] {
        assert_eq!(fs::read_dir(vault.dir())?.count(), 2);
        assert_eq!(fs::read(vault.dir().join("keep.txt"))?, b"keep");
        assert_eq!(
            fs::read(vault.dir().join(".manga-1122334455667788.part"))?,
            b"unrelated"
        );
    }
    close(&alice)
}

#[test]
fn cached_copies_follow_the_original_scope_and_local_blocks() -> Result<()> {
    let [a, b, c, d] = [Disk::new()?, Disk::new()?, Disk::new()?, Disk::new()?];
    let left = Channel::new("A", Kind::Text, 0);
    let right = Channel::new("B", Kind::Text, 1);
    let (first, second) = (left.id, right.id);
    let alice = create(Policy::Isolated, vec![left, right])?.start(a.clone())?;
    let code = invite(&alice, first, false)?;
    let bob = Device::join(code.clone(), profile(1))?.start(b.clone())?;
    let carol = Device::join(code, profile(2))?.start(c.clone())?;
    connections(&[&alice, &bob, &carol])?;
    let id = publish(&bob, &b.source("restricted.txt", b"private")?)?;
    download(&alice, id, &a)?;
    complete(&alice, id, b"private")?;
    copies(&carol, id, 2)?;
    let dan = Device::join(invite(&alice, second, true)?, profile(3))?.start(d.clone())?;
    let public = publish(&alice, &a.source("public.txt", b"public")?)?;
    copies(&dan, public, 1)?;
    assert!(hub(&dan).file(id).is_none());
    assert!(
        act(
            &dan,
            Request::Download {
                id,
                directory: d.dir(),
            }
        )
        .is_err()
    );
    carol
        .control
        .request(Command::BlockDevice { device: id.author })?;
    wait_for(&carol, "blocked author", |v| {
        v.file(id).is_none() && v.connections == 1
    })?;
    assert!(
        act(
            &carol,
            Request::Download {
                id,
                directory: c.dir(),
            }
        )
        .is_err()
    );
    act(&alice, Request::Seed { id, enabled: false })?;
    act(&alice, Request::Seed { id, enabled: true })?;
    download(&carol, public, &c)?;
    complete(&carol, public, b"public")?;
    assert!(hub(&carol).file(id).is_none() && hub(&dan).file(id).is_none());
    carol
        .control
        .request(Command::UnblockDevice { device: id.author })?;
    wait_for(&carol, "unblocked publication", |v| {
        v.file(id).is_some_and(|f| f.available)
    })?;
    download(&carol, id, &c)?;
    complete(&carol, id, b"private")?;
    for n in [&dan, &carol, &bob, &alice] {
        close(n)?;
    }
    Ok(())
}

#[test]
fn a_cached_seed_retracts_availability_and_offline_peers_learn_withdrawals() -> Result<()> {
    let [a, b, c] = [Disk::new()?, Disk::new()?, Disk::new()?];
    let alice = owner(&a)?;
    let code = invite(&alice, 0, false)?;
    let bob = Device::join(code.clone(), profile(1))?.start(b.clone())?;
    let carol = Device::join(code, profile(2))?.start(c.clone())?;
    connections(&[&alice, &bob, &carol])?;
    let id = publish(&bob, &b.source("retract.txt", b"temporary")?)?;
    download(&carol, id, &c)?;
    let path = complete(&carol, id, b"temporary")?;
    copies(&alice, id, 2)?;
    carol
        .control
        .request(Command::BlockDevice { device: id.author })?;
    copies(&alice, id, 1)?;
    wait_for(&carol, "blocked publication hidden", |v| {
        v.file(id).is_none()
    })?;
    carol
        .control
        .request(Command::UnblockDevice { device: id.author })?;
    connections(&[&alice, &bob, &carol])?;
    copies(&alice, id, 2)?;
    close(&carol)?;
    connections(&[&alice, &bob])?;
    act(&bob, Request::Withdraw(id))?;
    wait_for(&alice, "signed withdrawal", |v| v.file(id).is_none())?;
    close(&bob)?;
    let carol = c.resume()?;
    connections(&[&alice, &carol])?;
    wait_for(&carol, "withdrawal while author offline", |v| {
        v.file(id).is_none()
    })?;
    assert_eq!(fs::read(path)?, b"temporary");
    assert!(hub(&alice).file(id).is_none());
    close(&carol)?;
    close(&alice)
}

#[path = "hub/packages.rs"]
mod packages;

#[path = "hub/private.rs"]
mod private;
