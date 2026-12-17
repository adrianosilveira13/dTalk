//! Derive notification sounds from confirmed local state, never from clicks,
//! packet counts, the selected text channel or the current UI frame.
use super::*;
use audio::Sound;
use std::collections::VecDeque;

// A voluntary move or exit arrives as an explicit room change. A disappearing
// peer may just be changing routes. Allow a full reconnect attempt first.
const RECONNECT_GRACE: Duration = Duration::from_secs(6);

#[derive(Default)]
pub(super) struct Alerts {
    room: Id,
    mic: bool,
    deaf: bool,
    members: HashMap<Id, Option<Instant>>,
    broadcaster: Option<Id>,
    messages: VecDeque<(Id, u64)>,
}

impl Alerts {
    pub fn direct(&mut self, me: Id, peer: Id, update: &DirectUpdate) -> Option<Sound> {
        let DirectUpdate::Message(message) = update else {
            return None;
        };
        let key = (peer, message.id);
        if peer == me || message.author != peer || self.messages.contains(&key) {
            return None;
        }
        if self.messages.len() == MAX_CHAT {
            self.messages.pop_front();
        }
        self.messages.push_back(key);
        Some(Sound::Message)
    }

    pub fn state(
        &mut self,
        me: Id,
        channel: Option<&Room>,
        online: &[Person],
        now: Instant,
    ) -> Vec<Sound> {
        let mut events = vec![];
        let Some(room) = channel else {
            self.room = 0;
            self.members.clear();
            self.broadcaster = None;
            return events;
        };
        let Some(local) = room.members.iter().find(|p| p.id == me) else {
            return events;
        };
        let incoming = room.live.as_ref().map(|s| s.user);
        let entered = self.room != room.id;
        if entered {
            // Seed the roster, mic and stream atomically. Joining a busy room
            // must never announce its existing members or ongoing stream.
            self.room = room.id;
            self.members.clear();
            self.broadcaster = incoming;
            events.push(Sound::Join);
        } else if self.mic != local.mic && !self.deaf {
            events.push(if local.mic {
                Sound::MicOn
            } else {
                Sound::MicOff
            });
        }
        self.mic = local.mic;
        self.deaf = local.deaf;
        for missing in self.members.values_mut() {
            missing.get_or_insert(now);
        }
        let mut joined = false;
        let mut left = false;
        for person in online.iter().filter(|p| p.id != me) {
            if person.room == room.id {
                joined |= self.members.insert(person.id, None).is_none();
            } else {
                left |= self.members.remove(&person.id).is_some();
            }
        }
        if !entered && joined {
            events.push(Sound::PeerJoined);
        }
        if left {
            events.push(Sound::PeerLeft);
        }
        // A source or quality change can replace a stream ID without ending
        // the broadcast. Track the presenter instead.
        let reconnecting = self
            .broadcaster
            .is_some_and(|id| self.members.get(&id).is_some_and(Option::is_some));
        if incoming != self.broadcaster && (incoming.is_some() || !reconnecting) {
            if self.broadcaster.is_some() {
                events.push(Sound::StreamEnded);
            }
            if incoming.is_some() {
                events.push(Sound::StreamStarted);
            }
            self.broadcaster = incoming;
        }
        if self.deaf {
            events.clear();
        }
        events
    }

    pub fn expire(&mut self, now: Instant) -> Vec<Sound> {
        let count = self.members.len();
        let mut ended = false;
        self.members.retain(|id, missing| {
            let expired = missing.is_some_and(|at| now.duration_since(at) >= RECONNECT_GRACE);
            ended |= expired && Some(*id) == self.broadcaster;
            !expired
        });
        let mut events = vec![];
        if count != self.members.len() {
            events.push(Sound::PeerLeft);
            if ended {
                self.broadcaster = None;
                events.push(Sound::StreamEnded);
            }
        }
        if self.deaf {
            events.clear();
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Sound::*;

    const HERE: Id = 5;
    fn person(id: Id) -> Person {
        Person {
            id,
            room: HERE,
            profile: Profile {
                name: "Test".into(),
                avatar: 0,
            },
            mic: false,
            deaf: false,
            host: false,
            watching: false,
        }
    }

    fn room() -> Room {
        Room {
            id: HERE,
            guild: 1,
            kind: Kind::Voice,
            name: "Audio".into(),
            icon: 0,
            live: None,
            members: vec![person(1)],
        }
    }

    fn live(user: Id) -> Broadcast {
        Broadcast {
            user,
            stream: 7,
            since: 1,
            quality: Quality::default(),
            audio: true,
            demo: false,
        }
    }

    impl Alerts {
        fn observe(&mut self, me: Id, room: &Room) -> Vec<Sound> {
            self.state(me, Some(room), &room.members, Instant::now())
        }
    }

    #[test]
    fn each_listener_gets_only_their_side_of_a_join_or_exit() {
        let (mut first, mut second) = (Alerts::default(), Alerts::default());
        let mut channel = room();
        assert_eq!(first.observe(1, &channel), [Join]);
        channel.live = Some(live(1));
        assert_eq!(first.observe(1, &channel), [StreamStarted]);
        channel.members.push(person(2));
        assert_eq!(first.observe(1, &channel), [PeerJoined]);
        assert_eq!(second.observe(2, &channel), [Join]);
        channel.live.as_mut().unwrap().stream += 1;
        channel.members[0].watching = true;
        assert!(first.observe(1, &channel).is_empty());
        assert!(second.observe(2, &channel).is_empty());
        channel.live = None;
        assert_eq!(first.observe(1, &channel), [StreamEnded]);
        assert_eq!(second.observe(2, &channel), [StreamEnded]);
        let mut elsewhere = channel.members.pop().unwrap();
        elsewhere.room = 0;
        let online = [person(1), elsewhere];
        let at = Instant::now();
        assert_eq!(first.state(1, Some(&channel), &online, at), [PeerLeft]);
        assert!(first.state(1, Some(&channel), &online, at).is_empty());
        assert!(second.state(2, None, &online, at).is_empty());
        channel.members.push(person(2));
        assert_eq!(first.observe(1, &channel), [PeerJoined]);
        assert_eq!(second.observe(2, &channel), [Join]);
    }

    #[test]
    fn local_mic_only_and_deafening_skips_events_instead_of_delaying_them() {
        let mut a = Alerts::default();
        let mut channel = room();
        a.observe(1, &channel);
        channel.members[0].mic = true;
        assert_eq!(a.observe(1, &channel), [MicOn]);
        channel.members[0].mic = false;
        assert_eq!(a.observe(1, &channel), [MicOff]);
        channel.members[0].deaf = true;
        channel.members.push(person(2));
        channel.live = Some(live(2));
        assert!(a.observe(1, &channel).is_empty());
        channel.members[0].deaf = false;
        channel.members[0].mic = true;
        channel.members[1].mic = true;
        assert!(a.observe(1, &channel).is_empty());
        channel.members[1].mic = false;
        assert!(a.observe(1, &channel).is_empty());
        channel.id += 1;
        for p in &mut channel.members {
            p.room = channel.id;
        }
        assert_eq!(a.observe(1, &channel), [Join]);
    }

    #[test]
    fn network_flaps_do_not_replay_join_or_broadcast_sounds() {
        let mut a = Alerts::default();
        let mut channel = room();
        channel.members.push(person(2));
        channel.live = Some(live(2));
        a.observe(1, &channel);
        let solo = room();
        let t = Instant::now();
        assert!(a.state(1, Some(&solo), &solo.members, t).is_empty());
        assert!(a.expire(t + RECONNECT_GRACE / 2).is_empty());
        assert!(a.observe(1, &channel).is_empty());
        assert!(a.expire(t + RECONNECT_GRACE).is_empty());
        assert!(a.state(1, Some(&solo), &solo.members, t).is_empty());
        assert!(
            a.state(1, Some(&solo), &solo.members, t + RECONNECT_GRACE / 2)
                .is_empty()
        );
        assert_eq!(a.expire(t + RECONNECT_GRACE), [PeerLeft, StreamEnded]);
        assert!(a.expire(t + RECONNECT_GRACE * 2).is_empty());
        channel.live = Some(live(1));
        a.observe(1, &channel);
        channel.members.pop();
        a.state(1, Some(&channel), &channel.members, t);
        assert_eq!(a.expire(t + RECONNECT_GRACE), [PeerLeft]);
        assert!(a.observe(1, &channel).is_empty());
    }

    #[test]
    fn private_alerts_require_a_new_received_message_and_no_call() {
        let mut a = Alerts::default();
        let mut msg = Chat {
            id: 5,
            author: 2,
            profile: person(2).profile,
            time: 0,
            text: "Test".into(),
            edited: false,
            reactions: vec![],
        };
        let incoming = DirectUpdate::Message(msg.clone());
        assert_eq!(a.direct(1, 2, &incoming), Some(Message));
        assert_eq!(a.direct(1, 2, &incoming), None);
        assert_eq!(a.direct(1, 2, &DirectUpdate::Changed(msg.clone())), None);
        assert_eq!(a.direct(1, 2, &DirectUpdate::Removed(5)), None);
        assert_eq!(a.direct(1, 2, &DirectUpdate::Typing), None);
        a.observe(1, &room());
        assert_eq!(a.direct(1, 2, &incoming), None);
        msg.id += 1;
        msg.author = 1;
        assert_eq!(a.direct(1, 2, &DirectUpdate::Message(msg.clone())), None);
        msg.author = 2;
        assert_eq!(a.direct(1, 2, &DirectUpdate::Message(msg)), Some(Message));
    }
}
