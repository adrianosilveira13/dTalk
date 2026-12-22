//! A single-use, loopback-only interoperability fixture. Never persist an invite.
mod common;
use anyhow::{Result, bail};
use peer_rooms::model::{Client, Kind, Packet, Server};
use std::time::Duration;

fn main() -> Result<()> {
    let (host, scope, started) = common::launch(Kind::Text, peer_rooms::Ephemeral)?;
    let mut answered = false;
    let mut ack = false;
    while started.elapsed() < common::TIMEOUT {
        if let Ok(Packet::Control(Server::History { room, messages })) =
            host.rx.recv_timeout(Duration::from_millis(100))
            && room == scope
        {
            for msg in messages.iter().filter(|m| m.author != 1) {
                if !answered && msg.text == "Olá, Rust 👋" {
                    host.tx
                        .send(
                            Client::Say {
                                text: "Olá, Python 👋".into(),
                            }
                            .into(),
                        )
                        .map_err(|_| anyhow::anyhow!("Server closed"))?;
                    answered = true;
                } else if answered && msg.text == "ack" {
                    ack = true;
                }
            }
        }
        if ack && host.control.view().totals.reconnects > 0 {
            host.control.shutdown();
            return Ok(());
        }
    }
    bail!("No signed reply after reconnect")
}
