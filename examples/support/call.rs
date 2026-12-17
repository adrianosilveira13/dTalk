//! Shared in-memory test participants. Always verify direct paths before load.
use anyhow::{Result, bail, ensure};
use peer_rooms::{model::*, *};
use std::{
    thread,
    time::{Duration, Instant},
};

pub fn person(name: &str, avatar: u8) -> Profile {
    Profile {
        name: name.into(),
        avatar,
    }
}

pub fn command(node: &Node, value: impl Into<Packet<Client>>) -> Result<()> {
    ensure!(
        node.tx.try_send(value.into()).is_ok(),
        "Application queue not ready"
    );
    Ok(())
}

pub fn invite(node: &Node, room: Id) -> Result<String> {
    node.control.request(Command::Invite {
        scope: room,
        single: true,
        lifetime_secs: 90,
    })?;
    let Notice::Invitation(code) = node.control.notices.recv_timeout(Duration::from_secs(4))?
    else {
        bail!("Invitation unavailable")
    };
    Ok(code)
}

pub fn await_ready(nodes: &[&Node], total: u32, voice: bool) -> Result<()> {
    let start = Instant::now();
    loop {
        let mut ready = true;
        for node in nodes {
            for event in node.rx.try_iter() {
                if let Packet::Control(Server::Denied { .. } | Server::Ending) = event {
                    bail!("Could not establish test connection");
                }
            }
            let status = node.control.view();
            ready &= status.ready
                && status.online == total
                && status.gauges.direct + 1 == total
                && (!voice || status.gauges.voice == total);
        }
        if ready {
            return Ok(());
        }
        if start.elapsed().as_secs() >= 32 {
            let s = nodes[0].control.view();
            bail!(
                "Direct paths unavailable. Online {}, direct {}, relayed {}, in voice {}",
                s.online,
                s.gauges.direct,
                s.gauges.relay,
                s.gauges.voice
            );
        }
        thread::sleep(Duration::from_millis(50));
    }
}
