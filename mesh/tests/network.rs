//! This integration binary uses its own process-wide trust setting.
#![cfg(feature = "custom-relays")]
mod common;
use anyhow::Result;
use peer_rooms::{Channel, Device, Policy, install_relay_profile, model::Kind};

#[test]
fn changing_the_relay_list_cannot_silently_repurpose_a_saved_identity() -> Result<()> {
    let room = || vec![Channel::new("Call", Kind::Voice, 1)];
    let isolated = common::create(Policy::Isolated, room())?.snapshot()?;
    install_relay_profile(&["https://192.0.2.8:8443/"], vec![])?;
    assert!(install_relay_profile(&["https://192.0.2.9:8443/"], vec![]).is_err());
    assert!(Device::restore(&isolated)?.summary().network.is_none());
    for policy in [Policy::Hybrid, Policy::Community] {
        let publisher = common::create(policy, room())?;
        let data = publisher.snapshot()?;
        let active = Device::restore(&data)?;
        assert!(active.summary().network.is_some());
        assert_eq!(publisher.summary().network, active.summary().network);
        let mut outside: serde_json::Value = serde_json::from_slice(&data)?;
        for other in [serde_json::Value::Null, "different relay map".into()] {
            outside["summary"]["network"] = other;
            assert!(Device::restore(&serde_json::to_vec(&outside)?).is_err());
        }
    }
    Ok(())
}
