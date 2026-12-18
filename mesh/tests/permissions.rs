mod common;

use anyhow::Result;
use common::*;
use peer_rooms::{model::*, *};
use std::time::Duration;

#[test]
fn roles_follow_the_server_key_through_profile_changes_and_restore() -> Result<()> {
    let owner_store = Memory::default();
    let member_store = Memory::default();
    let owner = create(Policy::Isolated, vec![Channel::new("Call", Kind::Voice, 1)])?
        .start(owner_store.clone())?;
    let ticket = invite(&owner, 0, false)?;
    let member = Device::join(ticket, profile(1))?.start(member_store.clone())?;
    ready(&member)?;
    let key = owner.control.view().device;
    for node in [&owner, &member] {
        node.control.request(Command::UpdateProfile(profile(5)))?;
        wait(3, || node.control.view().info.profile == profile(5))?;
    }
    assert!(owner.control.view().is_owner());
    assert!(!member.control.view().is_owner());
    let mut stale = owner.control.view();
    stale.ready = false;
    assert!(!stale.is_owner());
    let mut stale = member.control.view();
    stale.info.owner = true;
    assert!(!stale.is_owner());
    member.control.shutdown();
    owner.control.shutdown();

    let owner = owner_store.resume()?;
    ready(&owner)?;
    let member = member_store.resume()?;
    ready(&member)?;
    let own = owner.control.view();
    let guest = member.control.view();
    assert_eq!(own.device, key);
    assert_eq!(guest.info.server, key);
    assert_eq!(guest.info.profile, profile(5));
    assert_eq!(own.info.profile, guest.info.profile);
    assert!(own.is_owner());
    assert!(!guest.is_owner());
    let ticket = own.tickets[0].id;
    for cmd in [
        Command::Invite {
            scope: 0,
            single: false,
            lifetime_secs: 120,
        },
        Command::Revoke { ticket },
    ] {
        member.control.request(cmd)?;
        assert!(matches!(
            member
                .control
                .notices
                .recv_timeout(Duration::from_secs(3))?,
            Notice::Error(_)
        ));
    }
    assert!(owner.control.view().tickets.iter().any(|t| t.id == ticket));
    invite(&owner, 0, false)?;
    member.control.shutdown();
    owner.control.shutdown();

    // An edited local label must also fail at the storage boundary.
    let mut edited: serde_json::Value = serde_json::from_slice(&member_store.0.lock().unwrap())?;
    edited["summary"]["owner"] = serde_json::Value::Bool(true);
    assert!(Device::restore(&serde_json::to_vec(&edited)?).is_err());
    Ok(())
}

#[test]
fn recording_and_forwarding_are_independent_device_preferences() -> Result<()> {
    let owner =
        create(Policy::Isolated, vec![Channel::new("Call", Kind::Voice, 1)])?.start(Ephemeral)?;
    let vault = Memory::default();
    let member = Device::join(invite(&owner, 0, false)?, profile(1))?.start(vault.clone())?;
    ready(&member)?;
    for node in [&owner, &member] {
        let view = node.control.view();
        assert!(!view.info.choices.metrics);
        assert!(view.current_recording.is_none());
    }
    member.control.request(Command::Metrics(true))?;
    member.control.request(Command::Forwarding(Help::Blind))?;
    member.control.request(Command::UploadLimit(3))?;
    member.control.request(Command::SessionLimit(128))?;
    wait(3, || {
        let view = member.control.view();
        view.current_recording.is_some() && view.info.choices.limit_mib == 128
    })?;
    let choices = member.control.view().info.choices;
    assert_eq!(choices.help, Help::Never);
    assert_eq!(choices.mbps, 3);
    assert!(choices.metrics);
    assert!(!choices.internet);
    assert!(!owner.control.view().info.choices.metrics);
    assert!(owner.control.view().current_recording.is_none());
    assert_eq!(
        owner.control.view().info.choices.mbps,
        Choices::default().mbps
    );
    member.control.request(Command::Metrics(false))?;
    wait(3, || member.control.view().current_recording.is_none())?;
    member.control.shutdown();
    let member = vault.resume()?;
    ready(&member)?;
    let view = member.control.view();
    assert_eq!(
        view.info.choices,
        Choices {
            metrics: false,
            ..choices
        }
    );
    assert!(view.current_recording.is_none());
    member.control.shutdown();
    owner.control.shutdown();
    Ok(())
}
