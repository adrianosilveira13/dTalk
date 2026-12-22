//! Single-use fixtures for the Python interoperability clients.
use anyhow::{Result, bail, ensure};
use peer_rooms::{
    model::{Id, Kind, Profile},
    *,
};
use std::{
    io::{Write, stdout},
    time::{Duration, Instant},
};

pub const TIMEOUT: Duration = Duration::from_secs(60);

pub fn launch(kind: Kind, vault: impl Vault) -> Result<(Node, Id, Instant)> {
    let channel = Channel::new("Shared", kind, 0);
    let hidden = if kind == Kind::Text {
        Kind::Voice
    } else {
        Kind::Text
    };
    let scope = channel.id;
    let device = Device::create(
        "Example".into(),
        1,
        Policy::Isolated,
        vec![channel, Channel::new("Hidden", hidden, 1)],
        Profile {
            name: "Rust".into(),
            avatar: 1,
        },
    )?;
    let host = device.start(vault)?;
    let started = Instant::now();
    while !host.control.view().ready {
        if let Ok(Notice::Error(message)) = host.control.notices.try_recv() {
            bail!(message);
        }
        ensure!(started.elapsed() < TIMEOUT, "Failed to start server");
        std::thread::sleep(Duration::from_millis(20));
    }
    let code = issue(&host, scope)?;
    // stdout is a pipe to the client, never a log.
    println!("{code}");
    stdout().flush()?;
    Ok((host, scope, started))
}

pub fn issue(host: &Node, scope: Id) -> Result<String> {
    host.control.request(Command::Invite {
        scope,
        single: true,
        lifetime_secs: 60,
    })?;
    let Notice::Invitation(code) = host.control.notices.recv_timeout(Duration::from_secs(3))?
    else {
        bail!("Could not issue invitation")
    };
    Ok(code)
}
