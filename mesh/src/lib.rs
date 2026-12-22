//! Portable implementation of Manga's v2 P2P protocol. No UI dependencies.
pub use room_model as model;
pub mod attachment;
pub mod flv;
pub mod hub;
mod identity;
mod photo;
pub mod wall;
pub use photo::{Photo, PhotoCache};
pub mod sound;
pub mod soundboard;
pub use identity::short_id;
pub use iroh::PublicKey;
mod security;
pub use security::{IdentityChange, RelayStatus, SecurityView, verification_code};
mod policy;
#[cfg(feature = "custom-relays")]
mod relays;
pub use policy::{Choices, Help, LocalAddress, Policy, RelaySet};
#[cfg(feature = "custom-relays")]
pub use relays::{MAX_RELAY_CODE, RelayCredential, install_relay_profile};
mod adaptation;
pub use adaptation::VideoPressure;
mod access;
pub use access::Channel;
mod invite;
pub use invite::{Invitation, PREFIX, Ticket};
mod contacts;
pub use contacts::RECOVERY_PREFIX;
mod device;
mod group;
mod history;
pub use group::{GroupId, GroupLog, GroupStore, MAX_GROUP, MAX_PRIVATE_GROUPS, PrivateGroup};
mod transport;
pub use device::{Device, MAX_SNAPSHOT, Summary};
mod api;
pub mod metrics;
pub mod upload;
mod wire;
pub use api::{
    Availability, ChannelSnapshot, ChatTarget, Command, Controller, Ephemeral, LinkCheck, LinkInfo,
    Member, Node, Notice, PathKind, RosterMember, Vault, VideoEdge, View,
};
mod bootstrap;
mod distribution;
mod engine;
#[cfg(test)]
mod vectors;
mod video;
