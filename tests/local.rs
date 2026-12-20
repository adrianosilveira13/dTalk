//! Desktop regression cases. Deliberately reuse names and local channel IDs
//! in independent peer servers to exercise identity and history isolation.
#[path = "../mesh/tests/common/mod.rs"]
mod common;
use anyhow::{Result, bail};
use common::*;
use peer_rooms::{model::*, *};
use std::time::{Duration, Instant};

fn until(n: &Node, mut find: impl FnMut(Server) -> bool) -> Result<()> {
    let start = Instant::now();
    while let Some(left) = Duration::from_secs(6).checked_sub(start.elapsed()) {
        if let Packet::Control(event) = n.rx.recv_timeout(left)? {
            if let Server::Denied { message } = &event {
                bail!("{message}");
            }
            if find(event) {
                return Ok(());
            }
        }
    }
    bail!("Missing local event")
}

fn history(n: &Node, room: Id, expected: &[&str]) -> Result<()> {
    drain(n);
    command(n, Client::Join { room })?;
    until(n, |event| match event {
        Server::History { room: id, messages } if id == room => {
            assert_eq!(
                messages.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(),
                expected
            );
            true
        }
        _ => false,
    })
}

fn post(n: &Node, text: &str) -> Result<()> {
    command(n, Client::Say { text: text.into() })?;
    until(n, |event| {
        matches!(&event,Server::History { messages,.. } if messages.iter().any(|m|m.text==text))
            || matches!(&event,Server::Message { message,.. } if message.text==text)
    })
}

#[test]
fn reopening_in_reverse_preserves_each_history_and_owner_key() -> Result<()> {
    let text = Channel::new("general", Kind::Text, 0);
    let make = || create(Policy::Isolated, vec![text.clone()]);
    let a = Memory::default();
    let b = Memory::default();
    let first = make()?.start(a.clone())?;
    let second = make()?.start(b.clone())?;
    ready(&first)?;
    ready(&second)?;
    let id_a = first.control.view().device;
    let id_b = second.control.view().device;
    assert_ne!(id_a, id_b);
    post(&first, "Only on server A")?;
    post(&second, "Only on server B")?;
    command(
        &first,
        Client::SaveGuild {
            photo: None,
            guild: Some(1),
            name: "Renamed".into(),
            icon: 3,
        },
    )?;
    wait(4, || first.control.view().info.name == "Renamed")?;
    first.control.shutdown();
    assert!(second.control.view().ready);
    post(&second, "B is still open")?;
    second.control.shutdown();
    let reopened_b = b.resume()?;
    let reopened_a = a.resume()?;
    ready(&reopened_b)?;
    ready(&reopened_a)?;
    assert_eq!(reopened_b.control.view().device, id_b);
    assert_eq!(reopened_a.control.view().device, id_a);
    assert_eq!(reopened_a.control.view().info.name, "Renamed");
    assert_eq!(reopened_b.control.view().info.name, "Arcade");
    history(&reopened_a, text.id, &["Only on server A"])?;
    history(
        &reopened_b,
        text.id,
        &["Only on server B", "B is still open"],
    )?;
    reopened_a.control.shutdown();
    reopened_b.control.shutdown();
    Ok(())
}

#[test]
fn an_unrelated_server_can_connect_and_leave_while_voice_continues() -> Result<()> {
    let text = Channel::new("general", Kind::Text, 0);
    let voice = Channel::new("Gameplay", Kind::Voice, 1);
    let make = || create(Policy::Isolated, vec![text.clone(), voice.clone()]);
    let first = make()?.start(Ephemeral)?;
    let friend = Device::join(invite(&first, 0, true)?, profile(1))?.start(Ephemeral)?;
    let pair = [first, friend];
    converge(&pair, false, 5)?;
    for n in &pair {
        command(n, Client::Join { room: voice.id })?;
    }
    converge(&pair, true, 5)?;
    let b = make()?.start(Ephemeral)?;
    ready(&b)?;
    post(&b, "Another group")?;
    assert_eq!(b.control.view().online, 1);
    assert_eq!(b.control.view().gauges.voice, 0);
    history(&b, text.id, &["Another group"])?;
    b.control.shutdown();
    for n in &pair {
        assert_eq!(n.control.view().gauges.voice, 2);
        assert_eq!(n.control.view().online, 2);
        history(n, text.id, &[])?;
        assert_eq!(n.control.view().gauges.voice, 2);
    }
    for n in &pair {
        n.control.shutdown();
    }
    Ok(())
}
