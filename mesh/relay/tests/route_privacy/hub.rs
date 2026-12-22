//! A lost private relay must leave verified pieces in the queue. On
//! reconnection the same transfer continues, still using only the relay.
use super::*;
use peer_rooms::{
    PublicKey,
    hub::{Request, Selection, Status, Store},
};

#[derive(Clone)]
struct Disk(PathBuf);

impl Vault for Disk {
    fn store(&mut self, _: &Summary, _: &[u8]) -> Result<()> {
        Ok(())
    }
    fn hub_store(&self) -> Option<Box<dyn Store>> {
        Some(Box::new(self.clone()))
    }
}

impl Store for Disk {
    fn upload_rate(&self) -> Option<u64> {
        Some(2 * 1024 * 1024)
    }
    fn directory(&self, _: PublicKey, _: PublicKey) -> Result<PathBuf> {
        fs::create_dir_all(&self.0)?;
        Ok(self.0.clone())
    }
    fn load(&self, _: PublicKey, _: PublicKey) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }
    fn save(&mut self, _: PublicKey, _: PublicKey, _: &[u8]) -> Result<()> {
        Ok(())
    }
}

fn act(n: &Node, request: Request) -> Result<()> {
    n.control
        .hub(request)?
        .recv_timeout(Duration::from_secs(5))?
}

#[test]
fn verified_parts_survive_a_private_relay_outage() -> Result<()> {
    let (mut relay, network) = Relay::create(Ipv4Addr::LOCALHOST.into())?;
    let room = Channel::new("Test", Kind::Text, 0);
    let host = start(
        network.create("Local".into(), 1, Policy::Hybrid, vec![room], profile(0))?,
        &Disk(relay.directory.join("host")),
    )?;
    check(&[&host], "hub host", || host.control.view().ready)?;
    host.control.request(Command::Invite {
        scope: 0,
        single: true,
        lifetime_secs: 120,
    })?;
    let Notice::Invitation(code) = host.control.notices.recv_timeout(Duration::from_secs(5))?
    else {
        anyhow::bail!("No invitation");
    };
    let ticket = Invitation::parse_on(&code, &network)?;
    let guest = start(
        network.join(ticket, profile(1))?,
        &Disk(relay.directory.join("guest")),
    )?;
    let both = [&host, &guest];
    check(&both, "initial hub routes", || linked(&both))?;
    let bytes: Vec<_> = (0..5 * 1024 * 1024 + 89)
        .map(|i| (i ^ (i / 1879)) as u8)
        .collect();
    let source = relay.directory.join("via-relay.bin");
    let downloads = relay.directory.join("downloads");
    fs::create_dir(&downloads)?;
    fs::write(&source, &bytes)?;
    act(&host, Request::Publish(Selection::inspect(&source)?))?;
    check(&both, "publication", || {
        guest
            .control
            .view()
            .hub
            .files
            .first()
            .is_some_and(|f| f.seeds() == 1)
    })?;
    let id = guest.control.view().hub.files[0].id;
    act(
        &guest,
        Request::Download {
            id,
            directory: downloads.clone(),
            seed: true,
        },
    )?;
    let transfer = || guest.control.view().hub.file(id)?.download.clone();
    check(&both, "initial pieces", || {
        transfer().is_some_and(|d| d.received > 0 && d.status == Status::Downloading)
    })?;
    let before = transfer().unwrap().received;
    relay.stop()?;
    check(&both, "queued during outage", || {
        both.iter().all(|n| n.control.view().links.is_empty())
            && transfer().is_some_and(|d| d.status == Status::Waiting)
    })?;
    let saved = transfer().unwrap().received;
    ensure!(saved >= before && saved < bytes.len() as u64);
    relay.start()?;
    check(&both, "resumed over relay", || {
        linked(&both) && transfer().is_some_and(|d| d.resumed && d.received > saved)
    })?;
    check(&both, "completed over relay", || {
        linked(&both)
            && transfer().is_some_and(|d| d.status == Status::Complete)
            && host
                .control
                .view()
                .hub
                .file(id)
                .is_some_and(|f| f.seeds() == 2)
    })?;
    let target = downloads.join("via-relay.bin");
    ensure!(fs::read(&target)? == bytes);
    act(&host, Request::Withdraw(id))?;
    check(&both, "withdrawal", || {
        guest.control.view().hub.file(id).is_none()
    })?;
    ensure!(fs::read(target)? == bytes);
    stop(&guest)?;
    stop(&host)
}
