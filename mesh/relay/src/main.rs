//! Optional self-hosted Iroh transport, independent of the room protocol.
mod service;
mod state;
use anyhow::{Result, bail};
use std::path::Path;

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let credential = match args.as_slice() {
        [cmd, dir, host, rest @ ..] if cmd == "init" && rest.len() <= 1 => {
            let port = rest.first().map(|s| s.parse()).transpose()?.unwrap_or(8443);
            state::init(Path::new(dir), host, port)?
        }
        [cmd, dir] if cmd == "rotate" => {
            let dir = Path::new(dir);
            state::Locked::open(dir)?.rotate(dir)?
        }
        [cmd, dir] if cmd == "check" => {
            let dir = Path::new(dir);
            let locked = state::Locked::open(dir)?;
            service::tls(&locked.identity)?;
            locked.access(dir)?
        }
        [cmd, dir, bind, rest @ ..] if cmd == "serve" && rest.len() <= 2 => {
            let mbps = rest.first().map(|s| s.parse()).transpose()?.unwrap_or(12);
            let slots = rest.get(1).map(|s| s.parse()).transpose()?.unwrap_or(32);
            return service::serve(Path::new(dir), bind.parse()?, mbps, slots);
        }
        _ => bail!(
            "Usage\n  room-relay init NEW_DIRECTORY HOST [HTTPS_PORT]\n  room-relay check DIRECTORY\n  room-relay rotate DIRECTORY\n  room-relay serve DIRECTORY BIND_IP [MBPS_PER_CLIENT [CONNECTIONS]]"
        ),
    };
    println!(
        "Relay {}\nNetwork ID {}\nKeep operator.json private. Share network.txt confidentially with trusted participants only.",
        credential.url(),
        credential.id()
    );
    Ok(())
}
