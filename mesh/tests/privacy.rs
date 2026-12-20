//! Local synthetic devices only. Exercises public UI operations at the
//! authenticated boundary, including restart, stale backups and revocation.
mod common;
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use common::*;
use peer_rooms::{model::*, *};
use serde_json::Value;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

fn stop(device: &Node) -> Result<()> {
    device.control.shutdown();
    wait(4, || device.control.is_stopped())
}

fn denied(device: &Node) -> Result<()> {
    wait(5, || {
        device
            .rx
            .try_iter()
            .any(|p| matches!(p, Packet::Control(Server::Denied { .. })))
    })
}

fn history(device: &Node, room: Id, texts: &[&str]) -> Result<()> {
    wait(5, || {
        device.rx.try_iter().any(|p| match p {
            Packet::Control(Server::History { room: r, messages }) if r == room => {
                messages.len() == texts.len()
                    && texts
                        .iter()
                        .all(|&expected| messages.iter().any(|m| m.text == expected))
            }
            _ => false,
        })
    })
}

fn error(device: &Node) -> Result<String> {
    match device
        .control
        .notices
        .recv_timeout(Duration::from_secs(4))?
    {
        Notice::Error(message) => Ok(message),
        _ => bail!("Expected a local error"),
    }
}

#[derive(Clone, Default)]
struct Faulty {
    offline: Arc<AtomicBool>,
    stored: Memory,
}
impl Vault for Faulty {
    fn store(&mut self, info: &Summary, data: &[u8]) -> Result<()> {
        ensure!(
            !self.offline.load(Ordering::Acquire),
            "Synthetic write failure"
        );
        self.stored.store(info, data)
    }
}

#[test]
fn invalid_codes_and_saved_records_never_echo_untrusted_fields() -> Result<()> {
    let raw = br#"{"synthetic-private-field":"value"}"#;
    let encoded = B64.encode(raw);
    let reject = |e: anyhow::Error| {
        let description = format!("{e:#} {e:?}");
        assert!(
            !description.contains("synthetic-private-field") && !description.contains(&encoded)
        );
    };
    reject(
        Invitation::parse(&format!("{PREFIX}{encoded}"))
            .err()
            .unwrap(),
    );
    reject(Device::restore(raw).err().unwrap());
    #[cfg(feature = "custom-relays")]
    {
        reject(
            RelayCredential::parse(&format!("P2PN1-{encoded}"))
                .err()
                .unwrap(),
        );
        reject(
            RelayCredential::new(
                "https://synthetic-private-field@example.invalid/",
                &[0],
                &[0; 32],
            )
            .err()
            .unwrap(),
        );
    }
    let node =
        create(Policy::Isolated, vec![Channel::new("QA", Kind::Voice, 0)])?.start(Ephemeral)?;
    ready(&node)?;
    node.control.request(Command::Reconnect {
        code: format!("{RECOVERY_PREFIX}{encoded}"),
    })?;
    assert_eq!(
        error(&node)?,
        "Confira o código e se ele pertence a este servidor."
    );
    stop(&node)
}

#[test]
fn saving_transport_consent_is_atomic_and_ordinary_configuration_cannot_lower_it() -> Result<()> {
    let new = |policy| create(policy, vec![Channel::new("Room", Kind::Voice, 1)]);
    let mut owner = new(Policy::Hybrid)?;
    let mut vault = Faulty::default();
    owner.set_relay_only(true, &mut vault)?;
    vault.offline.store(true, Ordering::Release);
    assert!(owner.set_relay_only(false, &mut vault).is_err());
    assert!(owner.summary().choices.relay_only);
    assert!(
        owner
            .configure(profile(0), Default::default(), Default::default())
            .is_err()
    );
    let stored = Device::restore(&vault.stored.0.lock().unwrap())?;
    let offline = stored.configure(
        profile(0),
        Default::default(),
        Choices {
            internet: false,
            ..Default::default()
        },
    )?;
    assert!(offline.summary().choices.relay_only);
    let offline = offline.start(Ephemeral)?;
    denied(&offline)?;
    wait(3, || offline.control.is_stopped())?;
    assert!(!offline.control.view().ready);
    let mut owner = Device::restore(&vault.stored.0.lock().unwrap())?;
    vault.offline.store(false, Ordering::Release);
    owner.set_relay_only(false, &mut vault)?;
    assert!(
        !Device::restore(&vault.stored.0.lock().unwrap())?
            .summary()
            .choices
            .relay_only
    );
    let mut isolated = new(Policy::Isolated)?;
    assert!(isolated.set_relay_only(true, &mut vault).is_err());
    assert!(
        isolated
            .configure(
                profile(0),
                Default::default(),
                Choices {
                    relay_only: true,
                    ..Default::default()
                }
            )
            .is_err()
    );
    Ok(())
}

#[test]
fn explicit_mismatch_holds_only_the_presented_key_across_restart() -> Result<()> {
    let room = Channel::new("Lobby", Kind::Text, 1);
    let id = room.id;
    let saved = Memory::default();
    let owner = create(Policy::Isolated, vec![room])?.start(saved.clone())?;
    let ticket = invite(&owner, 0, false)?;
    // Identical (even mutable) profiles cannot trigger a key-change warning.
    let a = Device::join(ticket.clone(), profile(1))?.start(Ephemeral)?;
    let b = Device::join(ticket, profile(1))?.start(Ephemeral)?;
    let nodes = [owner, a, b];
    converge(&nodes, false, 6)?;
    let [owner, a, b] = nodes;
    let expected = a.control.view().device;
    let presented = b.control.view().device;
    assert_ne!(expected, presented);
    assert!(owner.control.view().security.changes.is_empty());
    let security = owner.control.view().security;
    assert_eq!(security.confirmable.len(), 2);
    assert!(security.confirmable.contains(&expected));
    assert!(security.confirmable.contains(&presented));
    owner
        .control
        .request(Command::VerifyDevice { device: expected })?;
    wait(3, || {
        owner.control.view().security.verified.contains(&expected)
    })?;
    let server = owner.control.view().info.server;
    assert_eq!(
        verification_code(server, server, expected),
        verification_code(server, expected, server)
    );
    command(
        &b,
        Client::Say {
            text: "before".into(),
        },
    )?;
    history(&owner, id, &["before"])?;
    let code = b.control.view().recovery_code()?;
    owner.control.request(Command::ReconnectDevice {
        expected,
        code: code.clone(),
    })?;
    ensure!(error(&owner)?.contains("outro dispositivo"));
    wait(3, || {
        owner.control.view().online == 2
            && owner.control.view().security.changes.as_ref()
                == [IdentityChange {
                    expected,
                    presented,
                }]
    })?;
    history(&owner, id, &[])?;
    owner
        .control
        .request(Command::Reconnect { code: code.clone() })?;
    ensure!(error(&owner)?.contains("pausado"));
    owner
        .control
        .request(Command::BlockDevice { device: presented })?;
    wait(3, || {
        owner.control.view().security.blocked.contains(&presented)
    })?;
    assert_eq!(
        owner.control.view().security.confirmable.as_ref(),
        [expected]
    );
    owner.control.request(Command::ReconnectDevice {
        expected: presented,
        code: code.clone(),
    })?;
    ensure!(error(&owner)?.contains("Desbloqueie"));
    owner
        .control
        .request(Command::VerifyDevice { device: presented })?;
    ensure!(error(&owner)?.contains("Desbloqueie"));
    owner
        .control
        .request(Command::UnblockDevice { device: presented })?;
    wait(3, || owner.control.view().security.blocked.is_empty())?;
    assert!(owner.control.view().security.paused(presented));
    assert!(
        owner
            .control
            .view()
            .security
            .confirmable
            .contains(&presented)
    );
    stop(&owner)?;
    // A sends its stored B-authored history during reconciliation. An
    // authorized intermediary must not bypass a local identity hold.
    command(
        &b,
        Client::Say {
            text: "while away".into(),
        },
    )?;
    history(&a, id, &["before", "while away"])?;
    let owner = saved.resume()?;
    ready(&owner)?;
    wait(6, || owner.control.view().online == 2)?;
    let v = owner.control.view();
    assert!(v.security.verified.contains(&expected));
    assert!(v.security.paused(presented));
    command(
        &a,
        Client::Say {
            text: "known device".into(),
        },
    )?;
    history(&owner, id, &["known device"])?;
    std::thread::sleep(Duration::from_millis(450));
    for packet in owner.rx.try_iter() {
        if let Packet::Control(Server::History { messages, .. }) = packet {
            assert!(messages.iter().all(|m| m.text == "known device"));
        }
    }
    assert_eq!(owner.control.view().online, 2);
    owner
        .control
        .request(Command::VerifyDevice { device: presented })?;
    wait(6, || {
        owner.control.view().online == 3
            && owner.control.view().security.verified.contains(&presented)
    })?;
    history(&owner, id, &["before", "while away", "known device"])?;
    assert!(owner.control.view().security.changes.is_empty());
    for n in [&owner, &a, &b] {
        stop(n)?;
    }
    Ok(())
}

#[test]
fn storage_failure_keeps_immediate_veto_and_prevents_unsafe_unblock() -> Result<()> {
    let disk = Faulty::default();
    let owner =
        create(Policy::Isolated, vec![Channel::new("Chat", Kind::Text, 0)])?.start(disk.clone())?;
    let guest = Device::join(invite(&owner, 0, true)?, profile(1))?.start(Ephemeral)?;
    let nodes = [owner, guest];
    converge(&nodes, false, 6)?;
    let [owner, guest] = nodes;
    let device = guest.control.view().device;
    disk.offline.store(true, Ordering::Release);
    owner.control.request(Command::BlockDevice { device })?;
    ensure!(error(&owner)?.contains("pausada"));
    wait(3, || {
        owner.control.view().security.paused(device) && guest.control.view().online == 1
    })?;
    owner.control.request(Command::UnblockDevice { device })?;
    error(&owner)?;
    assert!(owner.control.view().security.paused(device));
    disk.offline.store(false, Ordering::Release);
    stop(&owner)?;
    let owner = disk.stored.resume()?;
    ready(&owner)?;
    assert!(owner.control.view().security.paused(device));
    owner.control.request(Command::UnblockDevice { device })?;
    wait(6, || guest.control.view().online == 2)?;
    stop(&guest)?;
    stop(&owner)?;
    Ok(())
}

fn watch(device: &Node, room: Id, stream: u64) -> Result<()> {
    let mut screen = None;
    wait(5, || {
        for event in device.rx.try_iter() {
            if let Packet::Control(Server::State { rooms, .. }) = event {
                screen = rooms
                    .iter()
                    .find(|r| r.id == room)
                    .and_then(|r| r.broadcasts.iter().find(|b| b.stream == stream))
                    .map(Broadcast::screen);
            }
        }
        screen.is_some()
    })?;
    command(device, Client::SelectScreen { room, screen })
}

#[test]
fn revoking_a_watcher_rotates_screen_keys_and_reentry_needs_fresh_authority() -> Result<()> {
    let voice = Channel::new("Call", Kind::Voice, 0);
    let room = voice.id;
    let host = create(Policy::Isolated, vec![voice])?.start(Ephemeral)?;
    let shared = invite(&host, 0, false)?;
    let saved = Memory::default();
    let removed = Device::join(shared.clone(), profile(1))?.start(saved.clone())?;
    let survivor = Device::join(shared.clone(), profile(2))?.start(Ephemeral)?;
    let nodes = [host, removed, survivor];
    converge(&nodes, false, 7)?;
    for n in &nodes {
        command(n, Client::Join { room })?;
    }
    converge(&nodes, true, 5)?;
    let [host, removed, survivor] = nodes;
    let old_key = removed.control.view().device;
    let id = short_id(host.control.view().device, old_key);
    host.control
        .request(Command::VerifyDevice { device: old_key })?;
    wait(3, || {
        host.control.view().security.verified.contains(&old_key)
    })?;
    command(
        &host,
        Client::Say {
            text: "still accessible".into(),
        },
    )?;
    history(&removed, room, &["still accessible"])?;
    command(
        &removed,
        Client::Say {
            text: "no longer authorized".into(),
        },
    )?;
    history(
        &survivor,
        room,
        &["still accessible", "no longer authorized"],
    )?;
    let stream = 8317;
    command(
        &host,
        Client::Start {
            room,
            replace: None,
            quality: Quality::default(),
            audio: true,
            demo: true,
            stream,
        },
    )?;
    watch(&removed, room, stream)?;
    watch(&survivor, room, stream)?;
    let viewers = |n| host.control.view().gauges.video.and_then(|v| v.viewers) == Some(n);
    wait(4, || viewers(2))?;
    let before = host.control.view().totals.rekeys;
    let stale = saved.0.lock().unwrap().clone();
    command(&host, Client::Kick { id })?;
    denied(&removed)?;
    wait(5, || {
        removed.control.is_stopped()
            && viewers(1)
            && host.control.view().totals.rekeys > before
            && survivor.control.view().online == 2
    })?;
    let after = host.control.view().totals.rekeys;
    assert!(host.control.view().tickets.is_empty());
    assert!(host.control.view().security.verified.is_empty());
    assert!(!host.control.view().security.confirmable.contains(&old_key));
    assert!(Device::restore(&saved.0.lock().unwrap()).is_err());
    // A backup made before removal has an authentic but stale permit. It can
    // only obtain the signed revocation from an up-to-date participant.
    let restored = Device::restore(&stale)?.start(Ephemeral)?;
    denied(&restored)?;
    wait(5, || restored.control.is_stopped())?;
    assert_eq!(host.control.view().online, 2);
    let old_ticket = Device::join(shared, profile(1))?.start(Ephemeral)?;
    denied(&old_ticket)?;
    let replacement = Device::join(invite(&host, room, true)?, profile(1))?.start(Ephemeral)?;
    ready(&replacement)?;
    assert_ne!(replacement.control.view().device, old_key);
    assert!(host.control.view().security.verified.is_empty());
    command(&replacement, Client::Join { room })?;
    watch(&replacement, room, stream)?;
    wait(6, || {
        viewers(2) && host.control.view().totals.rekeys > after
    })?;
    command(
        &survivor,
        Client::Say {
            text: "new participant".into(),
        },
    )?;
    history(&replacement, room, &["still accessible", "new participant"])?;
    for n in [&host, &survivor, &replacement] {
        stop(n)?;
    }
    Ok(())
}

// Build signed fixtures from disposable test keys only. Neither the key
// nor an encoded invitation or recovery value appears in assertion output.
fn fixture_signature(data: &mut Value, seed: &Value, domain: &[u8]) -> Result<()> {
    let key = iroh::SecretKey::from_bytes(
        &B64.decode(seed.as_str().context("Seed")?)?
            .try_into()
            .ok()
            .context("Key size")?,
    );
    let raw = B64.decode(data["data"].as_str().context("Data")?)?;
    let proof = key.sign(&[domain, b"\0", &raw].concat());
    data["sig"] = B64.encode(proof.to_bytes()).into();
    Ok(())
}

#[test]
fn incompatible_endpoint_gets_no_application_record_and_marks_only_the_known_device() -> Result<()>
{
    use std::io::{Read, Write};
    use std::net::TcpListener;
    let disk = Memory::default();
    let owner =
        create(Policy::Isolated, vec![Channel::new("Chat", Kind::Text, 0)])?.start(Ephemeral)?;
    let guest = Device::join(invite(&owner, 0, true)?, profile(1))?.start(disk.clone())?;
    ready(&guest)?;
    wait(4, || owner.control.view().online == 2)?;
    let expected = guest.control.view().device;
    let code = guest.control.view().recovery_code()?;
    stop(&guest)?;
    wait(4, || owner.control.view().online == 1)?;
    // The known guest signs a new address. The service at that address has
    // an incompatible handshake. A valid address is not a session key.
    let endpoint = TcpListener::bind(("127.0.0.1", 0))?;
    let mut card: Value =
        serde_json::from_slice(&B64.decode(code.strip_prefix(RECOVERY_PREFIX).unwrap())?)?;
    let route = &mut card["route"];
    let mut advert: Value = serde_json::from_slice(&B64.decode(route["data"].as_str().unwrap())?)?;
    advert["route"]["lan"] = endpoint.local_addr()?.to_string().into();
    let next = advert["counter"].as_u64().unwrap() + 1;
    advert["counter"] = next.into();
    route["data"] = B64.encode(serde_json::to_vec(&advert)?).into();
    let mut saved = saved(&disk)?;
    fixture_signature(route, &saved["seed"], b"p2p-room/2/route")?;
    let code = format!(
        "{RECOVERY_PREFIX}{}",
        B64.encode(serde_json::to_vec(&card)?)
    );
    owner
        .control
        .request(Command::ReconnectDevice { expected, code })?;
    ensure!(matches!(
        owner.control.notices.recv_timeout(Duration::from_secs(3))?,
        Notice::Info(_)
    ));
    endpoint.set_nonblocking(true)?;
    let mut peer = None;
    wait(4, || {
        peer = endpoint.accept().ok();
        peer.is_some()
    })?;
    let (mut peer, _) = peer.unwrap();
    peer.set_nonblocking(false)?;
    peer.set_read_timeout(Some(Duration::from_secs(4)))?;
    let mut first = [0; 34];
    peer.read_exact(&mut first)?;
    assert_eq!(&first[..2], [0, 32]);
    peer.write_all(&[0, 32])?;
    assert_eq!(peer.read(&mut first)?, 0);
    ensure!(error(&owner)?.contains("proteção"));
    wait(3, || {
        owner.control.view().security.failed.as_ref() == [expected]
    })?;
    let v = owner.control.view();
    assert_eq!(v.online, 1);
    assert!(v.security.changes.is_empty());
    drop(endpoint);
    // A valid later signed card and authenticated session clear the error.
    saved["serial"] = next.into();
    let guest = Device::restore(&serde_json::to_vec(&saved)?)?.start(disk)?;
    ready(&guest)?;
    wait(6, || {
        owner.control.view().online == 2 && owner.control.view().security.failed.is_empty()
    })?;
    stop(&guest)?;
    stop(&owner)?;
    Ok(())
}
fn saved(disk: &Memory) -> Result<Value> {
    Ok(serde_json::from_slice(&disk.0.lock().unwrap())?)
}
fn from_v1(data: &mut Value) -> Result<Device> {
    data["format"] = 1.into();
    data.as_object_mut().unwrap().remove("trust");
    Device::restore(&serde_json::to_vec(data)?)
}

#[test]
fn saved_server_icons_follow_only_the_verified_charter() -> Result<()> {
    let (first, second) = (Memory::default(), Memory::default());
    let host = create(Policy::Isolated, vec![Channel::new("Chat", Kind::Text, 0)])?;
    assert_eq!(host.summary().icon, 1);
    let owner = host.start(first.clone())?;
    let guest = Device::join(invite(&owner, 0, false)?, profile(1))?;
    assert_eq!(guest.summary().icon, 0);
    let nodes = [owner, guest.start(second.clone())?];
    converge(&nodes, false, 5)?;
    let [owner, guest] = nodes;
    let mut legacy = saved(&second)?;
    assert_eq!(legacy["summary"]["icon"], 1);
    legacy["summary"].as_object_mut().unwrap().remove("icon");
    let index: Summary = serde_json::from_value(legacy["summary"].clone())?;
    assert_eq!(index.icon, 0);
    assert_eq!(from_v1(&mut legacy)?.summary().icon, 1);

    command(
        &owner,
        Client::SaveGuild {
            photo: None,
            guild: Some(1),
            name: "New name".into(),
            icon: 3,
        },
    )?;
    wait(6, || {
        [&first, &second].iter().all(|disk| {
            saved(disk).is_ok_and(|value| {
                value["summary"]["name"] == "New name" && value["summary"]["icon"] == 3
            })
        })
    })?;
    stop(&guest)?;
    stop(&owner)?;
    for disk in [&first, &second] {
        let mut stale = saved(disk)?;
        stale["summary"]["icon"] = 2.into();
        let restored = Device::restore(&serde_json::to_vec(&stale)?)?;
        assert_eq!(restored.summary().icon, 3);
        assert_eq!(restored.summary().name, "New name");
    }
    Ok(())
}

#[test]
fn v1_members_migrate_locally_but_v1_codes_cannot_be_relabelled() -> Result<()> {
    let (first, second) = (Memory::default(), Memory::default());
    let owner = create(Policy::Isolated, vec![Channel::new("Chat", Kind::Text, 0)])?
        .start(first.clone())?;
    ready(&owner)?;
    owner.control.request(Command::Invite {
        scope: 0,
        single: false,
        lifetime_secs: 600,
    })?;
    let Notice::Invitation(code) = owner.control.notices.recv_timeout(Duration::from_secs(4))?
    else {
        bail!("Current invitation");
    };
    let guest = Device::join(Invitation::parse(&code)?, profile(1))?.start(second.clone())?;
    let nodes = [owner, guest];
    converge(&nodes, false, 5)?;
    let [owner, guest] = nodes;
    let old = guest.control.view().device;
    let mut host_data = saved(&first)?;
    let guest_data = saved(&second)?;
    let mut invite: Value = serde_json::from_slice(
        &B64.decode(
            code.strip_prefix("P2P2-")
                .context("Current invitation prefix")?,
        )?,
    )?;
    fixture_signature(&mut invite, &host_data["seed"], b"p2p-room/1/invite")?;
    let body = B64.encode(serde_json::to_vec(&invite)?);
    assert!(
        Invitation::parse(&format!("P2P1-{body}"))
            .err()
            .unwrap()
            .to_string()
            .contains("1.x")
    );
    assert!(Invitation::parse(&format!("P2P2-{body}")).is_err());
    let mut card: Value = serde_json::from_slice(
        &B64.decode(
            guest
                .control
                .view()
                .recovery_code()?
                .strip_prefix("P2PR2-")
                .context("Current recovery prefix")?,
        )?,
    )?;
    fixture_signature(&mut card["route"], &guest_data["seed"], b"p2p-room/1/route")?;
    let body = B64.encode(serde_json::to_vec(&card)?);
    for prefix in ["P2PR1-", "P2PR2-"] {
        owner.control.request(Command::ReconnectDevice {
            expected: old,
            code: format!("{prefix}{body}"),
        })?;
        let message = error(&owner)?;
        if prefix == "P2PR1-" {
            assert!(message.contains("1.x"));
        }
    }
    assert!(owner.control.view().security.changes.is_empty());
    stop(&owner)?;
    stop(&guest)?;
    host_data = saved(&first)?;
    let mut guest_data = saved(&second)?;
    host_data["contacts"][0] = card;
    fixture_signature(
        &mut guest_data["contacts"][0]["route"],
        &host_data["seed"],
        b"p2p-room/1/route",
    )?;
    let owner = from_v1(&mut host_data)?;
    let guest = from_v1(&mut guest_data)?;
    assert_eq!(guest.public_key(), old);
    let mut upgraded: Value = serde_json::from_slice(&owner.snapshot()?)?;
    assert_eq!(upgraded["format"], 2);
    assert!(upgraded["tickets"].as_array().unwrap().is_empty());
    upgraded.as_object_mut().unwrap().remove("trust");
    assert!(Device::restore(&serde_json::to_vec(&upgraded)?).is_err());
    let restored = [owner.start(first)?, guest.start(second)?];
    converge(&restored, false, 7)?;
    for n in &restored {
        stop(n)?;
    }
    Ok(())
}
