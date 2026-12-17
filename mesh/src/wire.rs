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
use room_model::{Broadcast, Id, Kind, Person, Profile};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Presence {
    pub profile: Profile,
    pub room: Id,
    pub mic: bool,
    pub deaf: bool,
    pub watching: bool,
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
            help: Help::Never,
            mbps: 0,
            live: None,
        }
    }
    pub fn for_peer(&self, to: &Permit) -> Self {
        if !to.allows(self.room) {
            let mut idle = Self::idle(self.profile.clone());
            idle.deaf = self.deaf;
            idle
        } else {
            self.clone()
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
#[serde(tag = "t", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Op {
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
    Presence {
        state: Presence,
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
        Ok(serde_json::from_slice(&frame[1..])?)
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
        let visible = p.for_peer(&to);
        assert_eq!(
            (visible.room, visible.mic, visible.watching),
            (0, false, false)
        );
    }
}
