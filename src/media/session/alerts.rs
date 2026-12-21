//! Derive notification sounds from confirmed local state, never from clicks,
//! packet counts, the selected text channel or the current UI frame.
use super::*;
use audio::Sound;
use std::collections::{HashSet, VecDeque};

// A voluntary move or exit arrives as an explicit room change. A disappearing
// peer may just be changing routes. Allow a full reconnect attempt first.
const RECONNECT_GRACE: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Conversation {
    Pair(Id),
    Group([u8; 32]),
}
#[derive(Default)]
pub(super) struct Alerts {
    room: Id,
    mic: bool,
    deaf: bool,
    members: HashMap<Id, Option<Instant>>,
    broadcasters: HashSet<Id>,
    messages: VecDeque<(Conversation, u64)>,
    muted: HashSet<Conversation>,
    topics: HashMap<Conversation, Vec<u64>>,
}

impl Alerts {
    pub fn mute(&mut self, id: Id, on: bool, topics: Vec<u64>) {
        self.set_muted(Conversation::Pair(id), on, topics);
    }
    pub fn mute_group(&mut self, id: [u8; 32], on: bool, topics: Vec<u64>) {
        self.set_muted(Conversation::Group(id), on, topics);
    }
    fn set_muted(&mut self, id: Conversation, on: bool, topics: Vec<u64>) {
        if topics.is_empty() {
            self.topics.remove(&id);
        } else {
            self.topics.insert(id, topics);
        }
        if on {
            self.muted.insert(id);
        } else {
            self.muted.remove(&id);
        }
    }
    pub fn direct(&mut self, me: Id, peer: Id, update: &DirectUpdate) -> Option<Sound> {
        self.incoming(Conversation::Pair(peer), me, peer, update)
    }
    pub fn group(
        &mut self,
        me: Id,
        id: [u8; 32],
        author: Id,
        update: &DirectUpdate,
    ) -> Option<Sound> {
        self.incoming(Conversation::Group(id), me, author, update)
    }
    fn incoming(
        &mut self,
        conversation: Conversation,
        me: Id,
        peer: Id,
        update: &DirectUpdate,
    ) -> Option<Sound> {
        let DirectUpdate::Message(message) = update else {
            return None;
        };
        let key = (conversation, message.id);
        if peer == me || message.author != peer || self.messages.contains(&key) {
            return None;
        }
        if self.messages.len() == MAX_CHAT {
            self.messages.pop_front();
        }
        self.messages.push_back(key);
        let (reference, silent, _) = reference::contents(&message.text);
        if silent {
            return None;
        }
        if let Some(roots) = self.topics.get(&conversation)
            && let Some(root) = reference.and_then(reference::Reference::topic)
            && roots.contains(&root)
        {
            return None;
        }
        (!self.muted.contains(&conversation)).then_some(Sound::Message)
    }

    pub fn state(
        &mut self,
        me: Id,
        channel: Option<&Room>,
        online: &[Person],
        mic: bool,
        now: Instant,
    ) -> Vec<Sound> {
        let mut events = vec![];
        let Some(room) = channel else {
            self.room = 0;
            self.members.clear();
            self.broadcasters.clear();
            return events;
        };
        let Some(local) = room.members.iter().find(|p| p.id == me) else {
            return events;
        };
        let mut incoming: HashSet<_> = room.broadcasts.iter().map(|s| s.user).collect();
        let entered = self.room != room.id;
        if entered {
            // Seed the roster, mic and stream atomically. Joining a busy room
            // must never announce its existing members or ongoing stream.
            self.room = room.id;
            self.members.clear();
            self.broadcasters.clone_from(&incoming);
            events.push(Sound::Join);
        } else if self.mic != mic && !self.deaf {
            events.push(if mic { Sound::MicOn } else { Sound::MicOff });
        }
        // The recorder can already be active when the first roster still
        // reports mic=false. Its status acknowledgement is not a second cue.
        self.mic = mic;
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
        incoming.extend(
            self.broadcasters
                .iter()
                .copied()
                .filter(|id| self.members.get(id).is_some_and(Option::is_some)),
        );
        if !self.broadcasters.is_subset(&incoming) {
            events.push(Sound::StreamEnded);
        }
        if !incoming.is_subset(&self.broadcasters) {
            events.push(Sound::StreamStarted);
        }
        self.broadcasters = incoming;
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
            ended |= expired && self.broadcasters.remove(id);
            !expired
        });
        let mut events = vec![];
        if count != self.members.len() {
            events.push(Sound::PeerLeft);
            if ended {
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
            broadcasts: vec![],
            watching: None,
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
            let mic = room.members.iter().any(|p| p.id == me && p.mic);
            self.state(me, Some(room), &room.members, mic, Instant::now())
        }
    }

    #[test]
    fn watching_and_reconfiguring_a_second_screen_do_not_replay_alerts() {
        let mut listener = Alerts::default();
        let mut channel = room();
        channel.members.push(person(2));
        channel.broadcasts = vec![live(1)];
        assert_eq!(listener.observe(1, &channel), [Join]);
        channel.broadcasts.push(live(2));
        assert_eq!(listener.observe(1, &channel), [StreamStarted]);
        channel.broadcasts[1].stream += 1;
        channel.watching = Some(channel.broadcasts[1].screen());
        assert!(listener.observe(1, &channel).is_empty());
        channel.broadcasts.remove(0);
        assert_eq!(listener.observe(1, &channel), [StreamEnded]);
        assert!(listener.observe(1, &channel).is_empty());
    }

    #[test]
    fn each_listener_gets_only_their_side_of_a_join_or_exit() {
        let (mut first, mut second) = (Alerts::default(), Alerts::default());
        let mut channel = room();
        assert_eq!(first.observe(1, &channel), [Join]);
        channel.broadcasts = vec![live(1)];
        assert_eq!(first.observe(1, &channel), [StreamStarted]);
        channel.members.push(person(2));
        assert_eq!(first.observe(1, &channel), [PeerJoined]);
        assert_eq!(second.observe(2, &channel), [Join]);
        channel.broadcasts[0].stream += 1;
        channel.members[0].watching = true;
        assert!(first.observe(1, &channel).is_empty());
        assert!(second.observe(2, &channel).is_empty());
        channel.broadcasts.clear();
        assert_eq!(first.observe(1, &channel), [StreamEnded]);
        assert_eq!(second.observe(2, &channel), [StreamEnded]);
        let mut elsewhere = channel.members.pop().unwrap();
        elsewhere.room = 0;
        let online = [person(1), elsewhere];
        let at = Instant::now();
        assert_eq!(
            first.state(1, Some(&channel), &online, false, at),
            [PeerLeft]
        );
        assert!(
            first
                .state(1, Some(&channel), &online, false, at)
                .is_empty()
        );
        assert!(second.state(2, None, &online, false, at).is_empty());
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
        channel.broadcasts = vec![live(2)];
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
        channel.broadcasts = vec![live(2)];
        a.observe(1, &channel);
        let solo = room();
        let t = Instant::now();
        assert!(a.state(1, Some(&solo), &solo.members, false, t).is_empty());
        assert!(a.expire(t + RECONNECT_GRACE / 2).is_empty());
        assert!(a.observe(1, &channel).is_empty());
        assert!(a.expire(t + RECONNECT_GRACE).is_empty());
        assert!(a.state(1, Some(&solo), &solo.members, false, t).is_empty());
        assert!(
            a.state(
                1,
                Some(&solo),
                &solo.members,
                false,
                t + RECONNECT_GRACE / 2
            )
            .is_empty()
        );
        assert_eq!(a.expire(t + RECONNECT_GRACE), [PeerLeft, StreamEnded]);
        assert!(a.expire(t + RECONNECT_GRACE * 2).is_empty());
        channel.broadcasts = vec![live(1)];
        a.observe(1, &channel);
        channel.members.pop();
        a.state(1, Some(&channel), &channel.members, false, t);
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
            pinned: false,
        };
        let incoming = DirectUpdate::Message(msg.clone());
        assert_eq!(a.direct(1, 2, &incoming), Some(Message));
        assert_eq!(a.direct(1, 2, &incoming), None);
        assert_eq!(a.direct(1, 2, &DirectUpdate::Changed(msg.clone())), None);
        assert_eq!(a.direct(1, 2, &DirectUpdate::Removed(5)), None);
        assert_eq!(a.direct(1, 2, &DirectUpdate::Typing), None);
        let mut quiet = msg.clone();
        quiet.id = 899;
        quiet.text = reference::Reference::Reply(5, true).header() + "@silent Já volto.";
        let quiet = DirectUpdate::Message(quiet);
        assert_eq!(a.direct(1, 2, &quiet), None);
        assert_eq!(a.group(1, [7; 32], 2, &quiet), None);
        let group = [2; 32];
        assert_eq!(a.group(1, group, 2, &incoming), Some(Message));
        assert_eq!(a.group(1, group, 2, &incoming), None);
        a.mute_group([3; 32], true, vec![]);
        assert_eq!(a.group(1, [3; 32], 2, &incoming), None);
        a.mute_group([3; 32], false, vec![]);
        assert_eq!(a.group(1, [3; 32], 2, &incoming), None);
        assert_eq!(a.group(1, [4; 32], 1, &incoming), None);
        a.observe(1, &room());
        assert_eq!(a.direct(1, 2, &incoming), None);
        msg.id += 1;
        msg.author = 1;
        assert_eq!(a.direct(1, 2, &DirectUpdate::Message(msg.clone())), None);
        msg.author = 2;
        a.mute(2, true, vec![]);
        assert_eq!(a.direct(1, 2, &DirectUpdate::Message(msg.clone())), None);
        a.mute(2, false, vec![]);
        assert_eq!(a.direct(1, 2, &DirectUpdate::Message(msg.clone())), None);
        msg.id += 1;
        assert_eq!(
            a.direct(1, 2, &DirectUpdate::Message(msg.clone())),
            Some(Message)
        );
        a.mute(2, false, vec![5]);
        msg.id += 1;
        msg.text = reference::Reference::Thread(5).header() + "hidden";
        let topic = DirectUpdate::Message(msg.clone());
        assert_eq!(a.direct(1, 2, &topic), None);
        assert_eq!(a.group(1, group, 2, &topic), Some(Message));
        msg.id += 1;
        msg.text = reference::Reference::Thread(6).header() + "visible";
        assert_eq!(a.direct(1, 2, &DirectUpdate::Message(msg)), Some(Message));
    }
}
