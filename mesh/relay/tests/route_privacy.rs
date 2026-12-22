//! Real private relay outage. Disposable keys, pinned certificates and a
//! loopback relay only. An unsolicited direct route would succeed on these
//! hosts, so a fail-open reconnect is observable even without a firewall.
#[path = "route_privacy/chat.rs"]
mod chat;
#[path = "route_privacy/hub.rs"]
mod hub;

use anyhow::{Context, Result, ensure};
use peer_rooms::{
    Channel, Choices, Command, Device, Invitation, Node, Notice, PathKind, Policy, RelayCredential,
    RelaySet, RelayStatus, Summary, Vault,
    model::{Kind, Profile},
};
use std::{
    fs,
    io::{BufRead, BufReader},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener},
    path::PathBuf,
    process::{Child, ChildStdout, Command as Process, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime},
};

#[derive(Clone, Default)]
struct Memory(Arc<Mutex<Vec<u8>>>);
impl Vault for Memory {
    fn store(&mut self, _: &Summary, data: &[u8]) -> Result<()> {
        *self.0.lock().unwrap() = data.to_vec();
        Ok(())
    }
}
impl Memory {
    fn device(&self, network: &RelaySet) -> Result<Device> {
        network.restore(&self.0.lock().unwrap())
    }
}
// Each relay has its own TCP port, but the UDP discovery listener binds
// port 7842. Reserve it across restarts, including the simulated outage.
static RELAY_PORT: Mutex<()> = Mutex::new(());
struct Relay {
    _port: std::sync::MutexGuard<'static, ()>,
    directory: PathBuf,
    ip: IpAddr,
    child: Option<Child>,
    output: Option<BufReader<ChildStdout>>,
}
fn executable() -> Process {
    let path = std::env::var_os("ROOM_RELAY_TEST_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_room-relay").into());
    Process::new(path)
}

impl Relay {
    fn create(ip: IpAddr) -> Result<(Self, RelaySet)> {
        ensure!(ip.is_loopback());
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("private-route-{}-{stamp}", std::process::id()));
        let port = TcpListener::bind((ip, 0))?.local_addr()?.port();
        // The IPv6 relay listens on ::1 exclusively. Its certificate uses
        // the DNS name, matching an IPv6-only deployment with an AAAA record.
        let host = if ip.is_ipv6() {
            "localhost".to_string()
        } else {
            ip.to_string()
        };
        ensure!(
            executable()
                .arg("init")
                .arg(&directory)
                .arg(host)
                .arg(port.to_string())
                .stdout(Stdio::null())
                .status()?
                .success(),
            "Relay init"
        );
        let mut relay = Self {
            _port: RELAY_PORT.lock().unwrap_or_else(|e| e.into_inner()),
            directory,
            ip,
            child: None,
            output: None,
        };
        let code =
            zeroize::Zeroizing::new(fs::read_to_string(relay.directory.join("network.txt"))?);
        let network = RelayCredential::parse(&code)?.into_relays();
        relay.start()?;
        Ok((relay, network))
    }
    fn start(&mut self) -> Result<()> {
        let mut child = executable()
            .arg("serve")
            .arg(&self.directory)
            .arg(self.ip.to_string())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut ready = BufReader::new(child.stdout.take().context("Relay output")?);
        self.child = Some(child);
        let mut line = String::new();
        ready.read_line(&mut line)?;
        ensure!(line.starts_with("Ready "), "Relay startup");
        self.output = Some(ready);
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        if let Some(mut child) = self.child.take() {
            child.kill()?;
            child.wait()?;
            self.output = None;
        }
        Ok(())
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        let _ = self.stop();
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn profile(n: u8) -> Profile {
    Profile {
        name: format!("Profile {n}"),
        avatar: n,
    }
}

fn start(device: Device, vault: &(impl Vault + Clone)) -> Result<Node> {
    let profile = device.summary().profile.clone();
    device
        .configure(
            profile,
            Default::default(),
            Choices {
                relay_only: true,
                ..Default::default()
            },
        )?
        .start(vault.clone())
}

fn check(nodes: &[&Node], step: &str, mut done: impl FnMut() -> bool) -> Result<()> {
    let started = Instant::now();
    loop {
        for n in nodes {
            let v = n.control.view();
            ensure!(
                v.info.choices.relay_only
                    && v.gauges.direct == 0
                    && v.links.iter().all(|l| l.path != PathKind::Direct),
                "Route downgrade at {step}"
            );
            ensure!(!n.control.is_stopped(), "Device stopped at {step}");
        }
        if done() {
            return Ok(());
        }
        ensure!(
            started.elapsed() < Duration::from_secs(30),
            "Timeout at {step}"
        );
        thread::sleep(Duration::from_millis(20));
    }
}
fn linked(nodes: &[&Node]) -> bool {
    nodes.iter().all(|n| {
        let v = n.control.view();
        v.ready
            && v.security.relay == RelayStatus::Connected
            && v.gauges.relay == 1
            && v.online == 2
    })
}
fn stop(n: &Node) -> Result<()> {
    n.control.shutdown();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !n.control.is_stopped() {
        ensure!(Instant::now() < deadline, "Device shutdown");
        thread::sleep(Duration::from_millis(15));
    }
    Ok(())
}

fn outage(ip: IpAddr) -> Result<()> {
    let (mut relay, network) = Relay::create(ip)?;
    let mut local = Memory::default();
    let remote = Memory::default();
    let room = Channel::new("Voice", Kind::Voice, 1);
    let owner = start(
        network.create("Test".into(), 0, Policy::Hybrid, vec![room], profile(0))?,
        &local,
    )?;
    check(&[&owner], "start", || owner.control.view().ready)?;
    owner.control.request(Command::Invite {
        scope: 0,
        single: true,
        lifetime_secs: 180,
    })?;
    let Notice::Invitation(code) = owner.control.notices.recv_timeout(Duration::from_secs(5))?
    else {
        anyhow::bail!("Test invitation");
    };
    let ticket = Invitation::parse_on(&code, &network)?;
    let guest = start(network.join(ticket, profile(1))?, &remote)?;
    let pair = [&owner, &guest];
    check(&pair, "initial relay", || linked(&pair))?;
    let device = guest.control.view().device;
    let code = guest.control.view().recovery_code()?;
    owner
        .control
        .request(Command::Configure(Choices::default()))?;
    ensure!(matches!(
        owner.control.notices.recv_timeout(Duration::from_secs(3))?,
        Notice::Error(_)
    ));
    relay.stop()?;
    check(&pair, "fail closed", || {
        pair.iter().all(|n| {
            let view = n.control.view();
            view.online == 1
                && view.links.is_empty()
                && view.security.relay == RelayStatus::Unavailable
        })
    })?;
    owner.control.request(Command::ReconnectDevice {
        expected: device,
        code,
    })?;
    let start = Instant::now();
    check(&pair, "offline retry", || {
        start.elapsed() > Duration::from_millis(1400)
    })?;
    ensure!(pair.iter().all(|n| n.control.view().online == 1));
    relay.start()?;
    check(&pair, "same relay after restart", || linked(&pair))?;
    owner.control.request(Command::BlockDevice { device })?;
    check(&pair, "local veto", || {
        owner.control.view().security.paused(device)
            && owner.control.view().online == 1
            && guest.control.view().online == 1
    })?;
    stop(&owner)?;
    let mut saved = local.device(&network)?;
    ensure!(saved.summary().choices.relay_only);
    // Changing transport consent must not remove an identity veto.
    saved.set_relay_only(false, &mut local)?;
    let mut saved = local.device(&network)?;
    ensure!(!saved.summary().choices.relay_only);
    saved.set_relay_only(true, &mut local)?;
    let owner = local.device(&network)?.start(local.clone())?;
    let pair = [&owner, &guest];
    check(&pair, "restore choices", || owner.control.view().ready)?;
    let start = Instant::now();
    check(&pair, "restored block", || {
        start.elapsed() > Duration::from_millis(1400)
    })?;
    ensure!(owner.control.view().security.paused(device) && owner.control.view().online == 1);
    owner.control.request(Command::UnblockDevice { device })?;
    check(&pair, "explicit release", || linked(&pair))?;
    stop(&owner)?;
    stop(&guest)?;
    Ok(())
}

#[test]
fn relay_only_never_dials_direct_even_after_loss_recovery_and_new_device_sessions() -> Result<()> {
    outage(Ipv4Addr::LOCALHOST.into()).context("IPv4")?;
    // Some CI images disable IPv6 in their network namespace.
    if TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).is_ok() {
        outage(Ipv6Addr::LOCALHOST.into()).context("IPv6")?;
    } else {
        eprintln!("IPv6 loopback unavailable. IPv4 only.");
    }
    Ok(())
}
