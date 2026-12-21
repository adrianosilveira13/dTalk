//! Portable data types used at the boundary of a room client.
//! Local commands are separate from the wire grammar.
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub mod emoji;
pub mod reference;
mod server_image;
pub use server_image::ServerImage;

pub const PORT: u16 = 3876;
pub const MAX_CHAT: usize = 200;
pub const MAX_TEXT: usize = 1500;
pub const MAX_NAME: usize = 24;
pub const MAX_PEOPLE: usize = 12;
pub const MAX_ROOMS: usize = 24;
pub const MAX_GUILDS: usize = 8;
pub const ICONS: usize = 8;
pub const AVATARS: u8 = 8;
pub type Id = u32;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct Quality {
    pub height: u16,
    pub fps: u8,
}

impl Default for Quality {
    fn default() -> Self {
        Self {
            height: 1080,
            fps: 60,
        }
    }
}

impl Quality {
    pub fn valid(self) -> bool {
        matches!(self.height, 720 | 1080 | 1440) && matches!(self.fps, 30 | 60)
    }

    pub fn width(self) -> u16 {
        self.height / 9 * 16
    }

    pub fn max_mbps(self) -> u32 {
        let ceiling = match self.height {
            720 => 8,
            1440 => 32,
            _ => 18,
        };
        if self.fps == 60 {
            ceiling
        } else {
            ceiling * 2 / 3
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub avatar: u8,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Person {
    pub id: Id,
    pub room: Id,
    pub profile: Profile,
    pub mic: bool,
    pub deaf: bool,
    pub host: bool,
    pub watching: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Broadcast {
    pub user: Id,
    pub quality: Quality,
    pub audio: bool,
    pub demo: bool,
    pub since: u64,
    pub stream: u64,
}

/// A stream number belongs to a single publisher. Two participants can
/// legitimately choose the same number at the same time.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    pub user: Id,
    pub stream: u64,
}

impl Broadcast {
    pub fn screen(&self) -> Screen {
        Screen {
            user: self.user,
            stream: self.stream,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Guild {
    pub id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<ServerImage>,
    pub name: String,
    pub icon: u8,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Voice,
    Text,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Room {
    pub id: Id,
    pub guild: Id,
    pub kind: Kind,
    pub name: String,
    pub icon: u8,
    pub broadcasts: Vec<Broadcast>,
    /// The screen this device explicitly chose in this channel.
    pub watching: Option<Screen>,
    pub members: Vec<Person>,
}

impl Room {
    pub fn broadcast(&self, user: Id) -> Option<&Broadcast> {
        self.broadcasts.iter().find(|b| b.user == user)
    }
    pub fn selected(&self) -> Option<&Broadcast> {
        let screen = self.watching?;
        self.broadcast(screen.user)
            .filter(|b| b.stream == screen.stream)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Chat {
    pub id: u64,
    pub author: Id,
    pub profile: Profile,
    pub time: u64,
    pub text: String,
    #[serde(default)]
    pub edited: bool,
    #[serde(default)]
    pub reactions: Vec<Reaction>,
    /// Set by an authenticated server owner. Local bookmarks are separate.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Reaction {
    pub icon: u8,
    pub users: Vec<Id>,
}

/// Direct updates address one live peer. Clients may keep a device-local copy.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum DirectAction {
    Say { text: String },
    Typing,
    Edit { id: u64, text: String },
    React { id: u64, icon: u8 },
    Remove { id: u64 },
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum DirectUpdate {
    Message(Chat),
    Changed(Chat),
    Removed(u64),
    Typing,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Client {
    Ping {
        time: u64,
    },
    UpdateProfile {
        profile: Profile,
    },
    Join {
        room: Id,
    },
    /// Local chat navigation without joining or leaving any voice session.
    Browse {
        room: Id,
    },
    LeaveVoice,
    Watch {
        enabled: bool,
    },
    SelectScreen {
        room: Id,
        screen: Option<Screen>,
    },
    SaveGuild {
        guild: Option<Id>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        photo: Option<ServerImage>,
        name: String,
        icon: u8,
    },
    SaveRoom {
        guild: Id,
        kind: Kind,
        room: Option<Id>,
        name: String,
        icon: u8,
    },
    DeleteRoom {
        room: Id,
    },
    /// An explicit channel target and the desired state, independent of focus.
    PinMessage {
        room: Id,
        id: u64,
        pinned: bool,
    },
    /// Local API only. Keep the recipient explicit if focus changes while queued.
    ChannelChat {
        room: Id,
        action: DirectAction,
    },
    Direct {
        peer: Id,
        action: DirectAction,
    },
    Say {
        text: String,
    },
    Typing,
    Edit {
        id: u64,
        text: String,
    },
    React {
        id: u64,
        icon: u8,
    },
    Remove {
        id: u64,
    },
    Clear,
    Status {
        room: Id,
        mic: bool,
        deaf: bool,
    },
    Start {
        room: Id,
        replace: Option<u64>,
        quality: Quality,
        audio: bool,
        demo: bool,
        stream: u64,
    },
    Stop {
        stream: u64,
    },
    StopScreen {
        screen: Screen,
    },
    NoAudio {
        stream: u64,
    },
    Kick {
        id: Id,
    },
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Server {
    Welcome {
        id: Id,
        host: bool,
    },
    State {
        room: Id,
        focus: Id,
        rooms: Vec<Room>,
        guilds: Vec<Guild>,
        online: Vec<Person>,
        contacts: Vec<(Id, Profile)>,
    },
    Direct {
        peer: Id,
        update: DirectUpdate,
    },
    /// A local event from an authenticated group participant.
    Group {
        id: [u8; 32],
        members: Vec<[u8; 32]>,
        author: Id,
        update: DirectUpdate,
    },
    GroupEnded {
        id: [u8; 32],
    },
    /// A fresh, accepted peer post. Reconciliation, edits and votes are
    /// deliberately silent. This is a local notification, not a wire frame.
    Posted {
        room: Id,
        author: Id,
        message: u64,
        mentioned: bool,
        #[serde(default)]
        broadcast: bool,
        #[serde(default)]
        silent: bool,
        topic: Option<u64>,
    },
    Unread {
        room: Id,
    },
    History {
        room: Id,
        messages: Vec<Chat>,
    },
    Message {
        room: Id,
        message: Chat,
    },
    Typing {
        id: Id,
    },
    Pong {
        time: u64,
    },
    Warning {
        message: String,
    },
    Denied {
        message: String,
    },
    OffAir {
        stream: u64,
        message: String,
    },
    Ending,
}

pub fn clean_name(raw: &str) -> Option<String> {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(|c|
        c.is_control() || matches!(c, '\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{feff}'))
    { None } else { Some(name) }
}

#[derive(Clone, Debug)]
pub struct Video {
    pub stream: u64,
    pub key: bool,
    /// FLV header and AVC configuration. Included with every keyframe.
    pub init: Arc<[u8]>,
    pub frame: Arc<[u8]>,
}

#[derive(Clone, Debug)]
pub struct Audio {
    pub user: Id,
    /// Zero for voice, or the stream identifier for game audio.
    pub stream: u64,
    /// 16-bit PCM at 48 kHz, mono for voice or stereo for game audio.
    pub data: Arc<[u8]>,
    pub opus: Option<Arc<[u8]>>,
}
impl Audio {
    pub fn pcm(user: Id, stream: u64, data: Arc<[u8]>) -> Self {
        Self {
            user,
            stream,
            data,
            opus: None,
        }
    }
    pub fn compressed_bytes(&self) -> Option<usize> {
        self.opus.as_ref().map(|v| v.len())
    }
}

#[derive(Clone, Debug)]
pub enum Packet<T> {
    Control(T),
    Video(Video),
    Audio(Audio),
}

impl<T> From<T> for Packet<T> {
    fn from(value: T) -> Self {
        Self::Control(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_bounded() {
        assert_eq!(
            clean_name("  Açaí    Local \n").as_deref(),
            Some("Açaí Local")
        );
        for bad in [" ", "\u{202e}user", "nome\x00", &"á".repeat(25)] {
            assert_eq!(clean_name(bad), None);
        }
    }

    #[test]
    fn presets_match_16_by_9() {
        assert_eq!(Quality::default().width(), 1920);
        assert_eq!(
            Quality {
                height: 1440,
                fps: 60
            }
            .width(),
            2560
        );
        assert!(
            !Quality {
                height: 2160,
                fps: 60
            }
            .valid()
        );
        assert!(
            !Quality {
                height: 720,
                fps: 120
            }
            .valid()
        );
    }
}
