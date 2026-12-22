//! Wire grammar. Local desktop commands do not implement the network protocol.
use crate::{
    Help,
    access::{Catalog, Directory, Permit, check_profile},
    contacts::Card,
    history::Event,
    identity::{Signed, short_id},
    transport::MAX_CONTROL,
};
use anyhow::{Result, ensure};
use iroh::PublicKey;
use room_model::{Broadcast, Id, Kind, Person, Profile, Screen};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// An incoming offer is mandatory on every authenticated connection.
pub(crate) const PHOTO_OFFER: u64 = u64::from_be_bytes(*b"dTpic001");

/// These offers apply to a single authenticated connection.
pub(crate) const GROUP_DELIVERY: u64 = u64::from_be_bytes(*b"dTgrp002");
pub(crate) const GROUP_OFFER: u64 = u64::from_be_bytes(*b"dTgrp001");
pub(crate) const FEEDBACK_OFFER: u64 = u64::from_be_bytes(*b"dTfdb001");
pub(crate) const PACKAGE_OFFER: u64 = u64::from_be_bytes(*b"dThub002");
pub(crate) const HUB_OFFER: u64 = u64::from_be_bytes(*b"dThub001");
pub(crate) const ATTACHMENT_OFFER: u64 = u64::from_be_bytes(*b"dTatt001");

/// Server gallery and owner-only submissions. A pong is never an offer.
pub(crate) const WALL_OFFER: u64 = u64::from_be_bytes(*b"dTwal002");

/// Requires an incoming dTsnd001 first. Supports helpers and call effects.
pub(crate) const SOUND_CACHE_OFFER: u64 = u64::from_be_bytes(*b"dTsnd002");

/// Requires dTsnd002 first. Route-free author grants and transfer feedback.
pub(crate) const SOUND_RELAY_OFFER: u64 = u64::from_be_bytes(*b"dTsnd003");

/// Only on a link which has already negotiated direct profile photos.
pub(crate) const PHOTO_CACHE_OFFER: u64 = u64::from_be_bytes(*b"dTpic002");

/// Direct library metadata and user-requested audio, never a playback command.
pub(crate) const SOUND_OFFER: u64 = u64::from_be_bytes(*b"dTsnd001");

/// As with screen selection, support requires an incoming offer ping.
pub(crate) const ROSTER_OFFER: u64 = u64::from_be_bytes(*b"dTlist01");

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Listing {
    pub device: PublicKey,
    pub scope: Id,
    pub profile: Profile,
    pub status: crate::Availability,
}

/// An inbound ping is required before sending a signed server thumbnail.
/// Legacy links see the normal directory and its fallback icon as before.
pub(crate) const SERVER_IMAGE_OFFER: u64 = u64::from_be_bytes(*b"dTsrv001");

/// Optional screen selection. Only an inbound ping, never its
/// ordinary pong echo, advertises support on this authenticated connection.
pub(crate) const SCREEN_OFFER: u64 = u64::from_be_bytes(*b"dTview01");

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Presence {
    pub profile: Profile,
    pub room: Id,
    pub mic: bool,
    pub deaf: bool,
    pub watching: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<Screen>,
    pub help: Help,
    pub mbps: u32,
    pub live: Option<Broadcast>,
}

impl Presence {
    pub fn idle(profile: Profile) -> Self {
        Self {
            profile,
            room: 0,
            mic: false,
            deaf: false,
            watching: false,
            screen: None,
            help: Help::Never,
            mbps: 0,
            live: None,
        }
    }
    pub fn for_peer(&self, to: &Permit, selective: bool, remote: Option<&Self>) -> Self {
        if !to.allows(self.room) {
            let mut idle = Self::idle(self.profile.clone());
            idle.deaf = self.deaf;
            idle
        } else {
            let mut state = self.clone();
            if !selective {
                // A pre-extension sender interprets a bare true as a
                // subscription to its broadcast. Never send it to a bystander.
                state.watching = state
                    .screen
                    .take()
                    .is_some_and(|s| s.user == short_id(to.server, to.device));
                state.help = Help::Never;
                state.mbps = 0;
                // Legacy senders resolve concurrent starts by stopping their
                // own broadcast. Wait for their first presence, and only
                // announce our broadcast to them while they are viewers.
                if remote.is_none_or(|p| p.live.is_some()) {
                    state.live = None;
                }
            }
            state
        }
    }
    pub fn person(&self, permit: &Permit) -> Person {
        Person {
            id: short_id(permit.server, permit.device),
            room: self.room,
            profile: self.profile.clone(),
            mic: self.mic,
            deaf: self.deaf,
            host: permit.server == permit.device,
            watching: self.watching,
        }
    }
    pub fn validate(&self, from: &Permit, me: &Permit, directory: &Directory) -> Result<()> {
        check_profile(&self.profile)?;
        ensure!(self.mbps <= 200, "Invalid contribution");
        if let Some(screen) = self.screen {
            ensure!(
                self.watching
                    && screen.user != 0
                    && screen.stream != 0
                    && screen.user != short_id(from.server, from.device),
                "Invalid screen selection"
            );
        }
        if self.room == 0 {
            ensure!(
                self.live.is_none() && !self.mic && !self.watching,
                "Not in voice"
            );
        } else {
            ensure!(
                from.allows(self.room)
                    && me.allows(self.room)
                    && directory
                        .channel(self.room)
                        .is_some_and(|c| c.kind == Kind::Voice),
                "Voice not allowed"
            );
        }
        if let Some(live) = &self.live {
            ensure!(
                live.user == short_id(from.server, from.device)
                    && live.stream != 0
                    && live.quality.valid(),
                "Invalid stream"
            );
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Whisper {
    Say { id: u64, text: String },
    Edit { id: u64, text: String },
    React { id: u64, icon: u8 },
    Remove { id: u64 },
    Typing,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum FeedbackFrame {
    Have {
        generation: u64,
        fingerprints: Vec<u64>,
    },
    Update {
        events: Vec<Event>,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Op {
    Feedback {
        room: Id,
        frame: FeedbackFrame,
    },
    Plan {
        assignment: Assignment,
    },
    Fallback {
        stream: u64,
        epoch: u64,
    },
    Enroll {
        token: String,
    },
    Grant {
        owner: Card,
        proof: Signed,
        catalog: Catalog,
    },
    Refuse,
    Hello {
        card: Card,
    },
    Welcome {
        card: Card,
    },
    Directory {
        catalog: Catalog,
    },
    ServerImage {
        proof: Arc<Signed>,
    },
    Presence {
        state: Presence,
    },
    Away {
        away: bool,
    },
    Roster {
        members: Vec<Listing>,
    },
    SoundUpdate {
        update: Signed,
    },
    SoundEdit {
        slot: u8,
        revision: u64,
        labels: crate::soundboard::Labels,
    },
    SoundGet {
        slot: u8,
        revision: u64,
        request: u64,
    },
    SoundCached {
        author: PublicKey,
        update: Signed,
        available: bool,
    },
    SoundShared {
        proof: Signed,
        update: Signed,
        available: bool,
    },
    SoundMiss {
        request: u64,
    },
    SoundCancel {
        request: u64,
    },
    SoundCacheGet {
        author: PublicKey,
        slot: u8,
        revision: u64,
        request: u64,
    },
    SoundPlay {
        room: Id,
        author: PublicKey,
        slot: u8,
        revision: u64,
    },
    SoundPause {
        room: Id,
        author: PublicKey,
        slot: u8,
        revision: u64,
        paused: bool,
    },
    SoundChunk {
        request: u64,
        offset: u32,
        data: String,
    },
    PhotoUpdate {
        update: Signed,
    },
    Hub {
        frame: crate::hub::Frame,
    },
    Attachment {
        frame: crate::attachment::Frame,
    },
    Wall {
        frame: crate::wall::Frame,
    },
    PhotoGet {
        version: u64,
    },
    PhotoData {
        version: u64,
        png: String,
    },
    PhotoCached {
        author: PublicKey,
        update: Signed,
        available: bool,
    },
    PhotoCacheGet {
        author: PublicKey,
        version: u64,
    },
    PhotoCacheData {
        author: PublicKey,
        version: u64,
        png: String,
    },
    Find {
        target: PublicKey,
    },
    Peers {
        cards: Vec<Card>,
    },
    Have {
        room: Id,
        generation: u64,
        fingerprints: Vec<u64>,
    },
    History {
        room: Id,
        events: Vec<Event>,
        fresh: bool,
    },
    Typing {
        room: Id,
    },
    Direct {
        note: Whisper,
    },
    GroupSync {
        members: Vec<PublicKey>,
        frame: crate::group::mail::Frame,
    },
    Group {
        members: Vec<PublicKey>,
        note: Whisper,
    },
    Ping {
        nonce: u64,
    },
    Cut {
        stream: u64,
    },
    Pong {
        nonce: u64,
        clock: u64,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Assignment {
    pub room: Id,
    pub stream: u64,
    pub epoch: u64,
    pub first_seq: u64,
    pub via: PublicKey,
    pub forward: Vec<PublicKey>,
    pub secret: Option<String>,
}
impl Op {
    pub fn pack(&self) -> Result<Arc<[u8]>> {
        let mut out = vec![0];
        serde_json::to_writer(&mut out, self)?;
        ensure!(out.len() <= MAX_CONTROL, "Control packet too large");
        Ok(out.into())
    }
    pub fn unpack(frame: &[u8]) -> Result<Self> {
        ensure!(
            frame.len() <= MAX_CONTROL && frame.first() == Some(&0),
            "Bad control frame"
        );
        crate::identity::private_json(&frame[1..], "Invalid control message")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::SecretKey;
    #[test]
    fn no_remote_desktop_commands_or_hidden_channel_status() {
        for invalid in [
            "{\"t\":\"kick\",\"id\":1}",
            "{\"t\":\"ping\",\"nonce\":5,\"admin\":true}",
            "{\"t\":\"save_guild\"}",
        ] {
            assert!(Op::unpack(&[&[0][..], invalid.as_bytes()].concat()).is_err());
        }
        let to = Permit {
            server: SecretKey::generate().public(),
            device: SecretKey::generate().public(),
            scope: 999,
        };
        let mut p = Presence::idle(Profile {
            name: "A".into(),
            avatar: 0,
        });
        p.room = 888;
        p.mic = true;
        p.watching = true;
        let visible = p.for_peer(&to, true, None);
        assert_eq!(
            (visible.room, visible.mic, visible.watching),
            (0, false, false)
        );
    }

    #[test]
    fn a_legacy_publisher_can_keep_sending_until_it_stops() {
        let peer = Permit {
            server: SecretKey::generate().public(),
            device: SecretKey::generate().public(),
            scope: 0,
        };
        let mut ours = Presence::idle(Profile {
            name: "A".into(),
            avatar: 0,
        });
        let mut remote = ours.clone();
        ours.room = 37;
        remote.room = ours.room;
        ours.live = Some(Broadcast {
            user: 1,
            quality: Default::default(),
            audio: true,
            demo: true,
            since: 1,
            stream: 17,
        });
        ours.watching = true;
        ours.help = Help::Viewing;
        ours.mbps = 20;
        ours.screen = Some(Screen {
            user: short_id(peer.server, peer.device),
            stream: 17,
        });
        assert!(ours.for_peer(&peer, false, None).live.is_none());
        remote.live = ours.live.clone();
        remote.live.as_mut().unwrap().user = ours.screen.unwrap().user;
        let state = ours.for_peer(&peer, false, Some(&remote));
        assert!(state.live.is_none() && state.watching && state.screen.is_none());
        assert_eq!((state.help, state.mbps), (Help::Never, 0));
        assert!(ours.for_peer(&peer, true, Some(&remote)) == ours);
        remote.live = None;
        ours.screen = None;
        ours.watching = false;
        assert_eq!(ours.for_peer(&peer, false, Some(&remote)).live, ours.live);
    }
}
