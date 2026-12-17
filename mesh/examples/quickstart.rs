//! Small standalone embedder. Three local clients, no files and no Internet.
use anyhow::{Result, bail, ensure};
use peer_rooms::{
    Channel, Command, Device, Ephemeral, Invitation, Node, Notice, Policy,
    model::{Client, Kind, Packet, Profile, Server},
};
use std::time::Duration;

fn profile(name: &str) -> Profile {
    Profile {
        name: name.to_owned(),
        avatar: 0,
    }
}

fn wait_for(nodes: &[Node], seats: u32) -> Result<()> {
    for _ in 0..300 {
        if nodes.iter().all(|n| n.control.view().online == seats) {
            return Ok(());
        }
        for n in nodes {
            if let Ok(Notice::Error(error)) = n.control.notices.try_recv() {
                bail!(error)
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    bail!("No convergence")
}

fn main() -> Result<()> {
    let owner = Device::create(
        "Example".into(),
        0,
        Policy::Isolated,
        vec![Channel::new("Lobby", Kind::Text, 1)],
        profile("Owner"),
    )?
    .start(Ephemeral)?;
    let mut nodes = vec![owner];
    wait_for(&nodes, 1)?;

    for name in ["Player one", "Player two"] {
        nodes[0].control.request(Command::Invite {
            scope: 0,
            single: true,
            lifetime_secs: 60,
        })?;
        let Notice::Invitation(code) = nodes[0]
            .control
            .notices
            .recv_timeout(Duration::from_secs(3))?
        else {
            bail!("Could not create a credential")
        };
        let member = Device::join(Invitation::parse(&code)?, profile(name))?;
        nodes.push(member.start(Ephemeral)?);
        wait_for(&nodes, nodes.len() as u32)?;
    }
    println!("Three clients connected");
    nodes.remove(0).control.shutdown();
    wait_for(&nodes, 2)?;

    nodes[0]
        .tx
        .send(
            Client::Say {
                text: "Still here".into(),
            }
            .into(),
        )
        .map_err(|_| anyhow::anyhow!("Client closed"))?;
    loop {
        let received = nodes[1].rx.recv_timeout(Duration::from_secs(4))?;
        if let Packet::Control(Server::History { messages, .. }) = received
            && let Some(message) = messages.last()
        {
            ensure!(message.text == "Still here");
            break;
        }
    }
    println!("Two members exchanged a signed message after the owner left");
    for n in nodes {
        n.control.shutdown();
    }
    Ok(())
}
