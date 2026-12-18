//! A controlled disk stall while two authenticated loopback peers are talking.
mod common;
#[path = "common/photo.rs"]
mod picture;
use anyhow::{Result, bail};
use common::*;
use crossbeam_channel::{Receiver, Sender, bounded};
use peer_rooms::{model::*, *};
use picture::photo;
use std::time::{Duration, Instant};

#[derive(Clone)]
struct Slow {
    disk: Memory,
    entered: Sender<()>,
    release: Receiver<bool>,
    background: bool,
}

fn stall() -> (Slow, Receiver<()>, Sender<bool>) {
    let (entered, started) = bounded(2);
    let (resume, release) = bounded(2);
    (
        Slow {
            disk: Memory::default(),
            entered,
            release,
            background: false,
        },
        started,
        resume,
    )
}

impl Vault for Slow {
    fn background_writer(&self) -> Option<Box<dyn Vault>> {
        Some(Box::new(Self {
            background: true,
            ..self.clone()
        }))
    }
    fn store(&mut self, info: &Summary, private: &[u8]) -> Result<()> {
        if self.background {
            self.entered.send(())?;
            if !self.release.recv_timeout(Duration::from_secs(8))? {
                bail!("Simulated disk failure")
            }
        }
        self.disk.store(info, private)
    }
}

fn received(node: &Node, text: &str) -> Result<()> {
    wait(2, || {
        node.rx.try_iter().any(|p| matches!(p,
        Packet::Control(Server::History { messages, .. }) if messages.iter().any(|m| m.text == text)
    ))
    })
}

#[test]
fn stalled_history_allows_voice_and_cannot_overwrite_a_newer_revocation() -> Result<()> {
    let (vault, started, resume) = stall();
    let disk = vault.disk.clone();
    let channel = Channel::new("Test", Kind::Voice, 1);
    let room = channel.id;
    let owner = create(Policy::Isolated, vec![channel])?.start(vault)?;
    let ticket = invite(&owner, 0, false)?;
    let guest = Device::join(ticket.clone(), profile(1))?.start(Ephemeral)?;
    let nodes = [owner, guest];
    converge(&nodes, false, 4)?;
    for n in &nodes {
        command(n, Client::Join { room })?;
    }
    converge(&nodes, true, 4)?;
    let [owner, guest] = nodes;
    started.recv_timeout(Duration::from_secs(4))?;
    owner.control.request(Command::SetPhoto(Some(photo(15)?)))?;
    command(
        &owner,
        Client::Say {
            text: "added during write".into(),
        },
    )?;
    received(&guest, "added during write")?;
    command(
        &owner,
        Client::Status {
            room,
            mic: true,
            deaf: false,
        },
    )?;
    wait(2, || {
        guest.rx.try_iter().any(|p| matches!(p,
        Packet::Control(Server::State { online, .. }) if online.iter().any(|p| p.host && p.mic)
    ))
    })?;
    let clock = Instant::now();
    for n in 1..=50 {
        let pcm = (0..480)
            .flat_map(|i| {
                (if (n * 480 + i) % 48 < 24 {
                    6000i16
                } else {
                    -6000i16
                })
                .to_le_bytes()
            })
            .collect::<Vec<_>>();
        owner
            .tx
            .send(Packet::Audio(Audio::pcm(1, 0, pcm.into())))
            .map_err(|_| anyhow::anyhow!("Engine stopped"))?;
        std::thread::sleep(
            (clock + Duration::from_millis(n * 10)).saturating_duration_since(Instant::now()),
        );
    }
    let mut received_audio = 0;
    wait(2, || {
        received_audio += guest.rx.try_iter().filter(|p| matches!(p, Packet::Audio(a) if a.user == 1 && a.stream == 0 && a.data.len() == 960)).count();
        received_audio == 50
    })?;
    assert!(owner.control.view().saving);
    owner.control.request(Command::Revoke { ticket: 0 })?;
    std::thread::sleep(Duration::from_millis(100));
    assert!(!owner.control.view().tickets.is_empty());
    assert!(started.is_empty(), "Only one writer may run");
    resume.send(true)?;
    wait(3, || {
        owner.control.view().tickets.is_empty() && !owner.control.view().saving
    })?;
    guest.control.shutdown();
    owner.control.shutdown();
    let restored = disk.resume()?;
    ready(&restored)?;
    assert!(restored.control.view().tickets.is_empty());
    received(&restored, "added during write")?;
    restored.control.shutdown();
    Ok(())
}

#[test]
fn failed_periodic_writes_are_repaired_before_shutdown() -> Result<()> {
    let (vault, started, resume) = stall();
    let disk = vault.disk.clone();
    let owner =
        create(Policy::Isolated, vec![Channel::new("Test", Kind::Text, 1)])?.start(vault)?;
    ready(&owner)?;
    command(
        &owner,
        Client::Say {
            text: "first".into(),
        },
    )?;
    started.recv_timeout(Duration::from_secs(4))?;
    command(
        &owner,
        Client::Say {
            text: "second".into(),
        },
    )?;
    received(&owner, "second")?;
    resume.send(false)?;
    owner.control.shutdown();
    let restored = disk.resume()?;
    ready(&restored)?;
    received(&restored, "second")?;
    restored.control.shutdown();
    Ok(())
}

#[test]
fn a_server_can_reopen_only_after_its_vault_has_closed() -> Result<()> {
    struct Guard(Sender<()>, Receiver<()>);
    impl Vault for Guard {
        fn store(&mut self, _: &Summary, _: &[u8]) -> Result<()> {
            Ok(())
        }
    }
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.send(());
            let _ = self.1.recv_timeout(Duration::from_secs(4));
        }
    }
    let (tx, closing) = bounded(1);
    let (release, rx) = bounded(1);
    let room = Channel::new("Team", Kind::Text, 1);
    let node = create(Policy::Isolated, vec![room])?.start(Guard(tx, rx))?;
    wait(4, || node.control.view().ready)?;
    node.control.request(Command::Shutdown)?;
    closing.recv_timeout(Duration::from_secs(4))?;
    assert!(!node.control.is_stopped());
    release.send(())?;
    wait(4, || node.control.is_stopped())?;
    assert!(node.control.clone().is_stopped());
    Ok(())
}

#[test]
fn delayed_or_failed_photo_writes_cannot_announce_the_wrong_revision() -> Result<()> {
    let (vault, started, resume) = stall();
    let owner = create(Policy::Isolated, vec![Channel::new("A", Kind::Text, 0)])?.start(vault)?;
    let ticket = invite(&owner, 0, false)?;
    let guest = Device::join(ticket, profile(1))?.start(Ephemeral)?;
    wait(5, || owner.control.view().online == 2)?;
    let current = || {
        guest
            .control
            .view()
            .roster
            .iter()
            .find(|m| m.profile.name == "Peer 0")
            .and_then(|m| m.photo.clone())
    };
    // The first periodic write contains the new contact. Let it finish.
    started.recv_timeout(Duration::from_secs(4))?;
    resume.send(true)?;
    wait(4, || !owner.control.view().saving)?;
    let first = photo(11)?;
    let second = photo(12)?;
    owner.control.request(Command::SetPhoto(Some(first)))?;
    started.recv_timeout(Duration::from_secs(4))?;
    assert!(current().is_none());
    owner
        .control
        .request(Command::SetPhoto(Some(second.clone())))?;
    command(
        &owner,
        Client::Say {
            text: "still responsive".into(),
        },
    )?;
    received(&guest, "still responsive")?;
    resume.send(true)?;
    started.recv_timeout(Duration::from_secs(4))?;
    assert!(
        current().is_none(),
        "First write must not publish either choice"
    );
    resume.send(false)?;
    started.recv_timeout(Duration::from_secs(4))?;
    assert!(matches!(
        owner.control.notices.try_recv(),
        Ok(Notice::Error(_))
    ));
    assert!(current().is_none(), "Failed write must not be advertised");
    resume.send(true)?;
    wait(4, || current().as_ref() == Some(&second))?;
    owner.control.shutdown();
    guest.control.shutdown();
    Ok(())
}
