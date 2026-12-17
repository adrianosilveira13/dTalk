//! Exercise the separate relay program over loopback with no public relay.
//! A revoked credential and a valid one coexist without a process-wide profile.
use anyhow::{Context, Result, bail, ensure};
use peer_rooms::{model::*, *};
use std::{
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command as Process, Stdio},
    thread,
    time::{Duration, Instant, SystemTime},
};

struct Trial(PathBuf, Option<Child>);
impl Drop for Trial {
    fn drop(&mut self) {
        if let Some(child) = &mut self.1 {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn profile(label: &str) -> Profile {
    Profile {
        name: label.into(),
        avatar: 1,
    }
}
fn open(d: Device) -> Result<Node> {
    let summary = d.summary().clone();
    d.configure(
        summary.profile,
        summary.local,
        Choices {
            relay_only: true,
            ..Default::default()
        },
    )?
    .start(Ephemeral)
}
fn create(relays: &RelaySet) -> Result<(Node, Id)> {
    let voice = Channel::new("Voice", Kind::Voice, 0);
    let id = voice.id;
    let d = relays.create(
        "QA".into(),
        1,
        Policy::Hybrid,
        vec![voice],
        profile("Owner"),
    )?;
    let snapshot = d.snapshot()?;
    ensure!(
        RelaySet::default().restore(&snapshot).is_err(),
        "Private state opened on public relays"
    );
    let restored = relays.restore(&snapshot)?;
    ensure!(restored.summary().network.is_some(), "Not pinned");
    Ok((open(restored)?, id))
}
fn wait(nodes: &[&Node], mut condition: impl FnMut() -> bool) -> Result<()> {
    let start = Instant::now();
    while !condition() {
        for n in nodes {
            if let Ok(Notice::Error(e)) = n.control.notices.try_recv() {
                bail!(e)
            }
        }
        ensure!(start.elapsed() < Duration::from_secs(20), "Timed out");
        thread::sleep(Duration::from_millis(12));
    }
    Ok(())
}
fn reject(path: &Path) -> Result<()> {
    let revoked = RelayCredential::parse(&fs::read_to_string(path)?)?.into_relays();
    let (node, _) = create(&revoked)?;
    let result = node.control.notices.recv_timeout(Duration::from_secs(9))?;
    ensure!(!node.control.view().ready, "Revoked access was accepted");
    node.control.shutdown();
    match result {
        Notice::Error(error) if error.contains("relay recusou") => Ok(()),
        Notice::Error(error) => bail!(error),
        _ => bail!("Expected a denial"),
    }
}
#[test]
fn private_relay_authenticates_and_carries_an_ownerless_call() -> Result<()> {
    let exe = std::env::var_os("ROOM_RELAY_TEST_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_room-relay").into());
    let ts = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("private-relay-{}-{ts}", std::process::id()));
    let port = TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
    ensure!(
        Process::new(&exe)
            .arg("init")
            .arg(&dir)
            .arg("127.0.0.1")
            .arg(port.to_string())
            .stdout(Stdio::null())
            .status()?
            .success()
    );
    let mut trial = Trial(dir.clone(), None);
    let access = dir.join("network.txt");
    let revoked = dir.join("previous.txt");
    fs::copy(&access, &revoked)?;
    ensure!(
        Process::new(&exe)
            .arg("rotate")
            .arg(&dir)
            .stdout(Stdio::null())
            .status()?
            .success()
    );
    let mut child = Process::new(&exe)
        .arg("serve")
        .arg(&dir)
        .args(["127.0.0.1", "12", "3"])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut out = BufReader::new(child.stdout.take().context("Missing service output")?);
    trial.1 = Some(child);
    let mut ready = String::new();
    out.read_line(&mut ready)?;
    ensure!(ready.starts_with("Ready"), "Could not start private relay");
    let read = || RelayCredential::parse(&fs::read_to_string(&access)?);
    let relays = read()?.into_relays();
    let (owner, room) = create(&relays)?;
    wait(&[&owner], || owner.control.view().ready)?;
    reject(&revoked)?;
    ensure!(owner.control.view().ready);
    owner.control.request(Command::Invite {
        scope: room,
        single: false,
        lifetime_secs: 300,
    })?;
    let Notice::Invitation(invitation) =
        owner.control.notices.recv_timeout(Duration::from_secs(4))?
    else {
        bail!("Expected invite")
    };
    let join = |label| -> Result<Node> {
        let preview = Invitation::parse_with_relay(&invitation, &read()?)?;
        assert_eq!(preview.server(), owner.control.view().info.server);
        ensure!(Invitation::parse_on(&invitation, &RelaySet::default()).is_err());
        open(relays.join(Invitation::parse_on(&invitation, &relays)?, profile(label))?)
    };
    let a = join("A")?;
    wait(&[&owner, &a], || a.control.view().ready)?;
    let b = join("B")?;
    let group = [&owner, &a, &b];
    wait(&group, || {
        group.iter().all(|n| n.control.view().gauges.relay == 2)
    })?;
    for n in group {
        n.tx.send(Client::Join { room }.into())
            .ok()
            .context("Join")?;
    }
    wait(&group, || {
        group.iter().all(|n| n.control.view().gauges.voice == 3)
    })?;
    let (extra, _) = create(&relays)?;
    let rejected = extra.control.notices.recv_timeout(Duration::from_secs(8))?;
    assert!(matches!(rejected, Notice::Error(ref message) if message.contains("relay recusou")));
    extra.control.shutdown();
    owner.control.shutdown();
    let pair = [&a, &b];
    wait(&pair, || {
        pair.iter().all(|n| {
            let view = n.control.view();
            view.online == 2
                && view.gauges.relay == 1
                && view.gauges.direct == 0
                && view.gauges.voice == 2
        })
    })?;
    a.tx.send(
        Client::Status {
            room,
            mic: true,
            deaf: false,
        }
        .into(),
    )
    .ok()
    .context("Mic status")?;
    for _ in 0..40 {
        a.tx.send(Packet::Audio(Audio::pcm(0, 0, vec![4; 960].into())))
            .ok()
            .context("Tone")?;
        thread::sleep(Duration::from_millis(10));
    }
    wait(&pair, || b.control.view().totals.voice_in >= 30)?;
    for n in pair {
        n.control.shutdown();
    }
    Ok(())
}
