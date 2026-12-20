//! A filtered directory for display. It carries no routes, proofs, voice state,
//! or authority. Only a direct authenticated link can open a conversation.
use super::*;
use crate::{Availability, RosterMember, access::MAX_DEVICES, wire::Listing};
use room_model::Profile;

fn connected(away: bool) -> Availability {
    if away {
        Availability::Away
    } else {
        Availability::Online
    }
}

impl Engine<'_> {
    pub(super) fn set_away(&mut self, away: bool) {
        if self.away == away {
            return;
        }
        self.away = away;
        let recipients: Vec<_> = self
            .peers
            .iter()
            .filter_map(|(&k, peer)| peer.roster.is_some().then_some(k))
            .collect();
        for key in recipients {
            self.send(key, Op::Away { away });
        }
    }

    fn direct_status(&self, key: &PublicKey) -> Option<Availability> {
        self.peers
            .get(key)
            .filter(|p| p.presence.is_some())
            .map(|p| connected(p.away))
    }

    fn display_profile(&self, key: &PublicKey) -> Profile {
        if let Some(state) = self.peers.get(key).and_then(|p| p.presence.as_ref()) {
            return state.profile.clone();
        }
        if let Some(saved) = self.m.profiles.get(key) {
            return saved.profile.clone();
        }
        // Pre-extension snapshots saved only owner-side aliases.
        Profile {
            name: self
                .m
                .aliases
                .get(key)
                .cloned()
                .unwrap_or_else(|| format!("Membro {:08X}", self.peer_id(*key))),
            avatar: 0,
        }
    }

    pub(super) fn roster(&self) -> Vec<RosterMember> {
        let mut members = BTreeMap::new();
        members.insert(
            self.me(),
            RosterMember {
                device: self.key.public(),
                id: self.me(),
                profile: self.info.profile.clone(),
                host: self.info.owner,
                status: connected(self.away),
                photo: self.photos.local.clone(),
            },
        );
        let announced = self
            .peers
            .get(&self.info.server)
            .and_then(|p| p.roster.as_ref());
        for &key in self.m.contacts.items.keys().chain(self.m.profiles.keys()) {
            let id = self.peer_id(key);
            members.entry(id).or_insert_with(|| RosterMember {
                device: key,
                id,
                host: key == self.info.server,
                profile: self.display_profile(&key),
                photo: self.member_photo(key),
                status: if self.m.trust.paused(key) {
                    Availability::Offline
                } else {
                    self.direct_status(&key)
                        .or_else(|| {
                            announced?
                                .iter()
                                .find(|m| m.device == key)
                                .map(|m| m.status)
                        })
                        .unwrap_or(Availability::Offline)
                },
            });
        }
        let mut rows: Vec<_> = members.into_values().collect();
        rows.sort_by_cached_key(|m| {
            (
                m.status == Availability::Offline,
                m.id == self.me(),
                m.profile.name.to_lowercase(),
            )
        });
        rows
    }

    // Coalesce changes to one snapshot per second per recipient, even if
    // several participants change names or disconnect at the same time.
    pub(super) fn send_rosters(&mut self) {
        if self.info.owner {
            for key in self.peers.keys().copied().collect::<Vec<_>>() {
                self.send_roster(key);
            }
        }
    }

    pub(super) fn send_roster(&mut self, to: PublicKey) {
        let peer = &self.peers[&to];
        if !self.info.owner || peer.roster.is_none() {
            return;
        }
        let members: Vec<_> = self
            .m
            .contacts
            .items
            .iter()
            .filter(|(key, c)| **key != to && c.permit.overlaps(&peer.permit))
            .map(|(&key, c)| Listing {
                device: key,
                scope: c.permit.scope,
                profile: self.display_profile(&key),
                status: self.direct_status(&key).unwrap_or(Availability::Offline),
            })
            .collect();
        if peer.roster.as_ref() != Some(&members) {
            self.peers.get_mut(&to).unwrap().roster = Some(members.clone());
            self.send(to, Op::Roster { members });
        }
    }

    pub(super) fn receive_roster(&mut self, from: PublicKey, members: Vec<Listing>) -> Result<()> {
        ensure!(
            from == self.info.server && self.peers[&from].roster.is_some(),
            "Unexpected roster"
        );
        ensure!(members.len() < MAX_DEVICES, "Roster too large");
        let new_devices = members
            .iter()
            .filter(|m| !self.m.contacts.items.contains_key(&m.device))
            .count();
        ensure!(
            self.m.contacts.items.len() + new_devices <= MAX_DEVICES,
            "Too many identities"
        );
        let mut ids = HashSet::from([self.me(), self.peer_id(from)]);
        for entry in &members {
            ensure!(
                self.m.visible(entry.device, entry.scope) && ids.insert(self.peer_id(entry.device)),
                "Invalid roster identity"
            );
            crate::access::check_profile(&entry.profile)?;
            self.m.contacts.check(
                &self.m.me,
                &Permit {
                    server: from,
                    device: entry.device,
                    scope: entry.scope,
                },
            )?;
            ensure!(
                self.m
                    .contacts
                    .items
                    .get(&entry.device)
                    .is_none_or(|c| c.permit.scope == entry.scope),
                "Conflicting scope"
            );
        }
        let before = self.m.profiles.len();
        self.m.profiles.retain(|key, _| {
            self.m.contacts.items.contains_key(key) || members.iter().any(|m| m.device == *key)
        });
        self.dirty |= before != self.m.profiles.len();
        for entry in &members {
            if self.direct_status(&entry.device).is_none() {
                self.dirty |= self
                    .m
                    .remember_profile(entry.device, entry.scope, &entry.profile);
            }
        }
        self.peers.get_mut(&from).unwrap().roster = Some(members);
        self.refresh();
        Ok(())
    }
}
