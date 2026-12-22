//! Two loopback Rust devices and the independent Python participant.
//! Only the first Rust device is the owner. The second knows no Python secrets.
mod common;
use anyhow::{Result, bail, ensure};
use peer_rooms::{Device, Ephemeral, Invitation, Node, model::*};
use std::time::Duration;

fn say(peer: &Node, text: &str) -> Result<()> {
    peer.tx
        .send(Client::Say { text: text.into() }.into())
        .map_err(|_| anyhow::anyhow!("Link closed"))
}

fn main() -> Result<()> {
    let (owner, scope, started) = common::launch(Kind::Text, peer_rooms::Ephemeral)?;
    let witness = Device::join(
        Invitation::parse(&common::issue(&owner, scope)?)?,
        Profile {
            name: "Witness".into(),
            avatar: 3,
        },
    )?
    .start(Ephemeral)?;

    #[derive(PartialEq)]
    enum Stage {
        Discover,
        Together,
        Closing,
        Offline,
        Confirmed,
        Complete,
    }
    use Stage::*;
    let mut stage = Discover;
    while started.elapsed() < common::TIMEOUT {
        if let Ok(Packet::Control(Server::History { room, messages })) =
            witness.rx.recv_timeout(Duration::from_millis(25))
            && room == scope
        {
            let me = witness.control.view();
            let own_id = peer_rooms::short_id(me.info.server, me.device);
            for msg in messages
                .iter()
                .filter(|m| m.author != 1 && m.author != own_id)
            {
                match msg.text.as_str() {
                    "together" if stage == Discover => stage = Together,
                    "after exit" if stage == Offline => {
                        say(&witness, "confirmed")?;
                        stage = Confirmed;
                    }
                    "replayed" if stage == Confirmed => stage = Complete,
                    _ => {}
                }
            }
        }

        let view = witness.control.view();
        if stage == Together && view.online == 3 && owner.control.view().online == 3 {
            owner.control.shutdown();
            stage = Closing;
        }
        if stage == Closing && view.online == 2 && view.links.iter().all(|l| l.id != 1) {
            ensure!(
                view.coordinator != 1 && !view.info.owner,
                "Invalid role after departure"
            );
            say(&witness, "owner offline")?;
            stage = Offline;
        }
        if stage == Complete && view.totals.reconnects > 0 {
            witness.control.shutdown();
            return Ok(());
        }
    }
    bail!("The two non-owner clients did not finish")
}
