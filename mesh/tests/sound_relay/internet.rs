//! Opt in only. Fresh identities and short synthetic tones, in memory.
use super::*;
use peer_rooms::{
    Choices, LocalAddress, PathKind,
    model::{Audio, Packet},
};
use std::time::Instant;

fn hybrid(relay_only: bool) -> Result<()> {
    let voice = Channel::new("Synthetic", Kind::Voice, 0);
    let room = voice.id;
    let settings = Choices {
        relay_only,
        ..Default::default()
    };
    let configure = |d: Device, i| d.configure(profile(i), LocalAddress::default(), settings);
    let owner = configure(create(Policy::Hybrid, vec![voice])?, 0)?.start(Disk {
        manual: true,
        private: true,
        ..Default::default()
    })?;
    let code = invite(&owner, 0, false)?;
    let guest = |i| configure(Device::join(code.clone(), profile(i))?, i);
    let author = guest(1)?.start(Ephemeral)?;
    let helper = guest(2)?.start(Ephemeral)?;
    ready(&author)?;
    ready(&helper)?;
    wait(30, || {
        author.control.view().online == 3 && helper.control.view().online == 3
    })
    .context("First three Hybrid profiles")?;
    let clip = audio(2)?;
    let label = labels("Test");
    let id = publish(&author, label.clone(), &clip)?;
    ready_copy(&helper, id, &label, &clip)?;
    stop(&author)?;
    wait(20, || {
        owner.control.view().online == 2 && helper.control.view().online == 2
    })?;
    let reader = guest(3)?.start(Disk {
        manual: true,
        ..Default::default()
    })?;
    ready(&reader)?;
    let owner_id = owner.control.view().device;
    let holder = helper.control.view().device;
    let peer_id = short_id(owner_id, holder);
    let path = || {
        reader
            .control
            .view()
            .links
            .iter()
            .find(|l| l.id == peer_id)
            .map(|l| l.path)
    };
    wait(30, || {
        reader.control.view().online == 3
            && source(&reader, id) == Some(holder)
            && matches!(path(), Some(PathKind::Direct | PathKind::Relay))
    })
    .context("Discover the sole eligible remote copy")?;
    eprintln!("Hybrid holder at download: {:?}", path());
    if relay_only {
        assert_eq!(path(), Some(PathKind::Relay));
    }
    assert!(ask(&reader, Request::Download(id))?.is_none());
    ready_copy(&reader, id, &label, &clip)?;
    assert!(reader.control.effects.is_empty());
    for n in [&helper, &reader, &owner] {
        command(n, Client::Join { room })?;
    }
    wait(15, || {
        [&helper, &reader, &owner]
            .iter()
            .all(|n| n.control.view().links.iter().filter(|l| l.in_voice).count() == 2)
    })?;
    command(
        &helper,
        Client::Status {
            room,
            mic: true,
            deaf: false,
        },
    )?;
    let start = Instant::now();
    let mut blocks = 0;
    let mut actions = 0;
    for frame in 0..100 {
        if frame < 60 {
            let tone = (0..480)
                .flat_map(|i| {
                    ((((frame * 480 + i) as f32 * 0.04).sin() * 12000.) as i16).to_le_bytes()
                })
                .collect::<Vec<_>>();
            anyhow::ensure!(
                helper
                    .tx
                    .send(Packet::Audio(Audio::pcm(1, 0, tone.into())))
                    .is_ok()
            );
        }
        if frame == 25 {
            for _ in 0..4 {
                ask(&reader, Request::Play(id))?;
            }
        }
        std::thread::sleep(
            (start + Duration::from_millis((frame + 1) * 10))
                .saturating_duration_since(Instant::now()),
        );
        for packet in reader.rx.try_iter() {
            if let Packet::Audio(a) = packet
                && a.user == peer_id
                && a.stream == 0
                && a.data.len() == 960
            {
                blocks += 1;
            }
        }
        for event in helper.control.effects.try_iter() {
            assert!(
                event.sound == id
                    && event.room == room
                    && event.sender == reader.control.view().device
            );
            actions += 1;
        }
    }
    eprintln!(
        "Hybrid holder at finish: {:?}, bytes {}, voice {blocks}/60, events {actions}/4",
        path(),
        clip.bytes().len()
    );
    assert!(blocks >= 30);
    assert_eq!(actions, 4);
    assert!(owner.control.effects.is_empty());
    if relay_only {
        assert_eq!(path(), Some(PathKind::Relay));
    }
    stop(&reader)?;
    stop(&helper)?;
    stop(&owner)
}

#[test]
#[ignore = "requires public Iroh connectivity, ephemeral synthetic profiles only"]
fn hybrid_offline_transfer_voice_and_burst() -> Result<()> {
    hybrid(false)
}

#[test]
#[ignore = "requires the public Iroh relay, ephemeral synthetic profiles only"]
fn relay_only_offline_transfer_voice_and_burst() -> Result<()> {
    hybrid(true)
}
