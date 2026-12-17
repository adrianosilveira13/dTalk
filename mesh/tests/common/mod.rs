#![allow(dead_code)]
use anyhow::{Result, bail, ensure};
use peer_rooms::{model::*, *};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct Memory(pub Arc<Mutex<Vec<u8>>>);
impl Vault for Memory {
    fn store(&mut self, _: &Summary, data: &[u8]) -> Result<()> {
        self.0.lock().unwrap().clone_from(&data.to_vec());
        Ok(())
    }
}
impl Memory {
    pub fn resume(&self) -> Result<Node> {
        let d = Device::restore(&self.0.lock().unwrap())?;
        d.start(self.clone())
    }
}
pub fn profile(n: usize) -> Profile {
    Profile {
        name: format!("Peer {n}"),
        avatar: (n % 8) as u8,
    }
}
pub fn create(policy: Policy, rooms: Vec<Channel>) -> Result<Device> {
    Device::create("Arcade".into(), 1, policy, rooms, profile(0))
}
pub fn command(n: &Node, c: Client) -> Result<()> {
    ensure!(n.tx.send(c.into()).is_ok(), "Local command queue closed");
    Ok(())
}
pub fn wait(seconds: u64, mut condition: impl FnMut() -> bool) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(seconds) {
        if condition() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    bail!("Condition timed out after {seconds} s")
}
pub fn invite(n: &Node, scope: Id, single: bool) -> Result<Invitation> {
    wait(25, || n.control.view().ready)?;
    n.control.request(Command::Invite {
        scope,
        single,
        lifetime_secs: 600,
    })?;
    match n.control.notices.recv_timeout(Duration::from_secs(4))? {
        Notice::Invitation(code) => Invitation::parse(&code),
        Notice::Error(s) | Notice::Info(s) => bail!(s),
    }
}
pub fn ready(n: &Node) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(32) {
        if n.control.view().ready {
            return Ok(());
        }
        if let Ok(Notice::Error(message)) = n.control.notices.try_recv() {
            bail!(message);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    bail!("Not ready")
}
pub fn drain(n: &Node) {
    while let Ok(packet) = n.rx.try_recv() {
        if let Packet::Control(Server::Denied { message }) = packet {
            panic!("Admission failed {message}");
        }
    }
}
pub fn converge(nodes: &[Node], voice: bool, seconds: u64) -> Result<()> {
    let test = wait(seconds, || {
        for n in nodes {
            drain(n);
        }
        nodes.iter().all(|n| {
            let s = n.control.view();
            s.ready && s.online == nodes.len() as u32 && (!voice || s.gauges.voice == s.online)
        })
    });
    if test.is_err() {
        for (index, n) in nodes.iter().enumerate() {
            let s = n.control.view();
            eprintln!(
                "peer {index}: ready {}, online {}, voice {}, opens {}, departures {}",
                s.ready, s.online, s.gauges.voice, s.totals.opens, s.totals.departures
            );
        }
    }
    test
}
