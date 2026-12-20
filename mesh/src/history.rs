//! Bounded, signed, per-channel state. Deletions dominate edits and reactions
//! carry absolute masks instead of toggles. Reordered delivery is idempotent.
use crate::{
    access::{Channel, Charter, Permit, check_profile},
    identity::{Signed, digest, now, random_id, short_id},
};
use anyhow::{Context, Result, bail, ensure};
use iroh::{PublicKey, SecretKey};
use room_model::{Chat, DirectAction, Id, MAX_CHAT, MAX_TEXT, Profile, Reaction};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
};

pub(crate) const MAX_VOTES: usize = 256;
pub(crate) const MAX_EVENTS: usize = MAX_CHAT + MAX_VOTES;

pub(crate) fn clean_text(text: &str) -> Result<String> {
    let value = text.trim();
    ensure!(
        !value.is_empty()
            && value.chars().count() <= MAX_TEXT
            && value.lines().count() <= 16
            && !value.chars().any(|c| c.is_control() && c != '\n'),
        "Use de 1 a 1500 caracteres e até 16 linhas."
    );
    Ok(value.to_owned())
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Event {
    proof: Signed,
    body: Signed,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Note {
    server: PublicKey,
    room: Id,
    generation: u64,
    author: PublicKey,
    nonce: u64,
    created: u64,
    revision: u32,
    change: Change,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    Post { profile: Profile, text: String },
    Erase,
    Vote { mask: u8 },
}

impl Note {
    fn id(&self) -> u64 {
        let hash = digest(
            [
                self.author.as_bytes().as_slice(),
                &self.generation.to_be_bytes(),
                &self.nonce.to_be_bytes(),
                &self.created.to_be_bytes(),
            ]
            .concat(),
        );
        u64::from_be_bytes(hash[..8].try_into().unwrap()).max(1)
    }
}

// Immutable after validation. A background snapshot shares old records while
// the current feed receives new posts, edits, votes or deletions.
struct Record {
    event: Event,
    note: Note,
    fingerprint: u64,
    signer: PublicKey,
}
impl Record {
    fn newer(&self, other: &Self) -> bool {
        let rank = |r: &Self| {
            (
                matches!(r.note.change, Change::Erase),
                r.note.revision,
                r.fingerprint,
            )
        };
        rank(self) > rank(other)
    }
}

#[derive(Clone, Default)]
pub(crate) struct Feed {
    posts: BTreeMap<(u64, u64), Arc<Record>>,
    votes: BTreeMap<(u64, u64, PublicKey), Arc<Record>>,
}

impl Feed {
    fn post(&self, id: u64) -> Result<&Record> {
        self.posts
            .values()
            .find(|r| r.note.id() == id && matches!(r.note.change, Change::Post { .. }))
            .map(Arc::as_ref)
            .context("Mensagem indisponível.")
    }
    pub fn make(
        &self,
        key: &SecretKey,
        proof: &Signed,
        channel: &Channel,
        server: PublicKey,
        profile: &Profile,
        action: DirectAction,
    ) -> Result<Event> {
        let author = key.public();
        let note = match action {
            DirectAction::Say { text } => Note {
                server,
                room: channel.id,
                generation: channel.generation,
                author,
                nonce: random_id(),
                created: now(),
                revision: 1,
                change: Change::Post {
                    profile: profile.clone(),
                    text: clean_text(&text)?,
                },
            },
            DirectAction::React { id, icon } => {
                ensure!(icon < 6, "Reação inválida.");
                let p = &self.post(id)?.note;
                let mut mask = 1 << icon;
                let mut revision = 1;
                if let Some(v) = self.votes.get(&(p.created, id, author))
                    && let Change::Vote { mask: old } = v.note.change
                {
                    mask ^= old;
                    revision = v.note.revision.saturating_add(1);
                }
                Note {
                    revision,
                    change: Change::Vote { mask },
                    ..p.clone()
                }
            }
            DirectAction::Edit { id, text } => {
                let p = &self.post(id)?.note;
                ensure!(author == p.author, "Só o autor pode editar.");
                Note {
                    revision: p.revision.saturating_add(1),
                    change: Change::Post {
                        profile: profile.clone(),
                        text: clean_text(&text)?,
                    },
                    ..p.clone()
                }
            }
            DirectAction::Remove { id } => {
                let p = &self.post(id)?.note;
                ensure!(
                    author == p.author || author == server,
                    "Sem permissão para apagar."
                );
                Note {
                    revision: p.revision.saturating_add(1),
                    change: Change::Erase,
                    ..p.clone()
                }
            }
            _ => bail!("Invalid persistent event"),
        };
        Ok(Event {
            proof: proof.clone(),
            body: Signed::make(key, "history", &note)?,
        })
    }

    pub fn merge(&mut self, event: Event, channel: &Channel, charter: &Charter) -> Result<bool> {
        self.merge_visible(event, channel, charter, |_| true)
    }

    pub fn merge_visible(
        &mut self,
        event: Event,
        channel: &Channel,
        charter: &Charter,
        visible: impl Fn(PublicKey) -> bool,
    ) -> Result<bool> {
        let signer = Permit::open(&event.proof, charter.server)?;
        ensure!(
            charter.permits(&signer) && signer.allows(channel.id),
            "History grant invalid"
        );
        let note: Note = event.body.read(signer.device, "history", 7168)?;
        if !matches!(note.change, Change::Erase)
            && (!visible(note.author) || !visible(signer.device))
        {
            return Ok(false);
        }
        ensure!(
            note.room == channel.id
                && note.generation == channel.generation
                && note.server == charter.server
                && !charter.banned.contains(&note.author)
                && note.created > 0
                && note.created <= now() + 600_000
                && note.revision > 0
                && note.nonce != 0,
            "Invalid history epoch"
        );
        match &note.change {
            Change::Post { profile, text } => {
                ensure!(
                    signer.device == note.author && clean_text(text)? == *text,
                    "Invalid post"
                );
                check_profile(profile)?;
            }
            Change::Erase => ensure!(
                signer.device == note.author || signer.device == charter.server,
                "Not a moderator"
            ),
            Change::Vote { mask } => ensure!(*mask < 64, "Invalid reactions"),
        }
        let fingerprint = u64::from_be_bytes(digest(&event.body.sig)[..8].try_into()?);
        let id = note.id();
        let time = note.created;
        let r = Record {
            event,
            note,
            fingerprint,
            signer: signer.device,
        };
        if matches!(r.note.change, Change::Vote { .. }) {
            let k = (time, id, signer.device);
            if self.votes.get(&k).is_some_and(|old| !r.newer(old)) {
                return Ok(false);
            }
            self.votes.insert(k, Arc::new(r));
            if self.votes.len() > MAX_VOTES {
                self.votes.pop_first();
            }
            Ok(self.votes.contains_key(&k))
        } else {
            let k = (time, id);
            if self.posts.get(&k).is_some_and(|old| !r.newer(old)) {
                return Ok(false);
            }
            self.posts.insert(k, Arc::new(r));
            if self.posts.len() > MAX_CHAT {
                self.posts.pop_first();
            }
            Ok(self.posts.contains_key(&k))
        }
    }

    pub fn purge(&mut self, banned: &[PublicKey]) {
        let ok = |r: &Record| !banned.contains(&r.signer) && !banned.contains(&r.note.author);
        self.posts.retain(|_, r| ok(r));
        self.votes.retain(|_, r| ok(r));
    }

    pub fn fingerprints(&self) -> Vec<u64> {
        self.posts
            .values()
            .chain(self.votes.values())
            .map(|r| r.fingerprint)
            .collect()
    }
    pub fn missing(&self, have: &[u64]) -> Vec<Event> {
        let known: HashSet<_> = have.iter().copied().collect();
        self.posts
            .values()
            .chain(self.votes.values())
            .filter(|r| !known.contains(&r.fingerprint))
            .map(|r| r.event.clone())
            .collect()
    }
    /// Pace catch-up traffic so old history cannot starve new voice.
    pub fn page(&self, known: &mut HashSet<u64>, trust: &crate::security::Trust) -> Vec<Event> {
        self.posts
            .values()
            .chain(self.votes.values())
            .filter(|r| {
                matches!(r.note.change, Change::Erase)
                    || (!trust.paused(r.signer) && !trust.paused(r.note.author))
            })
            .filter(|r| known.insert(r.fingerprint))
            .take(3)
            .map(|r| r.event.clone())
            .collect()
    }
    pub fn latest_profile(&self, device: PublicKey) -> Option<(u64, &Profile)> {
        self.posts.iter().rev().find_map(|(&(created, _), record)| {
            if record.signer == device
                && let Change::Post { profile, .. } = &record.note.change
            {
                return Some((created, profile));
            }
            None
        })
    }

    #[cfg(test)]
    pub fn messages(&self) -> Vec<Chat> {
        self.visible_messages(&Default::default())
    }
    pub fn visible_messages(&self, trust: &crate::security::Trust) -> Vec<Chat> {
        self.posts
            .iter()
            .filter(|(_, r)| !trust.paused(r.note.author))
            .filter_map(|(&(created, id), r)| {
                let Change::Post { profile, text } = &r.note.change else {
                    return None;
                };
                let mut reactions = Vec::new();
                for icon in 0..6 {
                    let users: Vec<_> = self
                        .votes
                        .iter()
                        .filter(|((time, key, _), v)| {
                            *time == created
                                && *key == id
                                && !trust.paused(v.signer)
                                && matches!(v.note.change,Change::Vote{mask} if mask&(1<<icon)!=0)
                        })
                        .map(|(_, v)| short_id(r.note.server, v.signer))
                        .collect();
                    if !users.is_empty() {
                        reactions.push(Reaction { icon, users });
                    }
                }
                Some(Chat {
                    id,
                    author: short_id(r.note.server, r.note.author),
                    profile: profile.clone(),
                    time: created,
                    text: text.clone(),
                    edited: r.note.revision > 1,
                    reactions,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Policy, access::Directory};
    use room_model::Kind;
    #[test]
    fn disconnected_history_converges_and_deleted_posts_stay_deleted() -> Result<()> {
        let owner = SecretKey::generate();
        let guest = SecretKey::generate();
        let server = owner.public();
        let r = Channel::new("geral", Kind::Text, 0);
        let c = Directory::create(
            &owner,
            "Servidor".into(),
            0,
            Policy::Hybrid,
            vec![r.clone()],
        )?
        .charter;
        let make = |log: &Feed, key: &SecretKey, action| {
            log.make(
                key,
                &Permit::issue(&owner, key.public(), 0)?,
                &r,
                server,
                &Profile {
                    name: "Convidado".into(),
                    avatar: 0,
                },
                action,
            )
        };
        let mut log = Feed::default();
        let first = make(
            &log,
            &guest,
            DirectAction::Say {
                text: "antiga".into(),
            },
        )?;
        log.merge(first.clone(), &r, &c)?;
        let id = log.messages()[0].id;
        assert!(
            make(
                &log,
                &owner,
                DirectAction::Edit {
                    id,
                    text: "outra".into()
                }
            )
            .is_err()
        );
        let edit = make(
            &log,
            &guest,
            DirectAction::Edit {
                id,
                text: "atual".into(),
            },
        )?;
        let react = make(&log, &owner, DirectAction::React { id, icon: 1 })?;
        log.merge(edit.clone(), &r, &c)?;
        log.merge(react.clone(), &r, &c)?;
        let mut remote = Feed::default();
        for e in [&react, &edit, &first, &react] {
            remote.merge(e.clone(), &r, &c)?;
        }
        assert_eq!(remote.messages()[0].text, "atual");
        assert_eq!(remote.messages()[0].reactions[0].users, vec![1]);
        assert!(log.missing(&remote.fingerprints()).is_empty());
        let mut revoked = c.clone();
        revoked.banned.push(guest.public());
        let mut filtered = remote.clone();
        filtered.purge(&revoked.banned);
        assert!(filtered.merge(react, &r, &revoked).is_err());
        assert!(filtered.fingerprints().is_empty());
        let remove = make(&log, &owner, DirectAction::Remove { id })?;
        remote.merge(remove, &r, &c)?;
        for e in remote.missing(&log.fingerprints()) {
            log.merge(e, &r, &c)?;
        }
        assert!(!log.merge(first.clone(), &r, &c)?);
        assert!(log.messages().is_empty());
        assert!(
            log.merge(
                first,
                &Channel {
                    generation: r.generation + 1,
                    ..r.clone()
                },
                &c
            )
            .is_err()
        );
        Ok(())
    }
}
