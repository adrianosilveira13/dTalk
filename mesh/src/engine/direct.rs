//! Pairwise messages never enter the room history, relay tree or snapshots.
use super::*;
use crate::{history::clean_text, wire::Whisper};
use room_model::{Chat, DirectAction, DirectUpdate, MAX_CHAT, Reaction};

impl Engine<'_> {
    pub(super) fn whisper(&mut self, id: Id, action: DirectAction) -> Result<()> {
        let k = self.key_for(id).context("Participante desconectado.")?;
        let note = note(action);
        self.direct(k, note, true)
    }

    pub(super) fn direct(&mut self, k: PublicKey, note: Whisper, local: bool) -> Result<()> {
        let peer = self.peer_id(k);
        let author = if local { self.me() } else { peer };
        let p = self.peers.get(&k).context("Participante indisponível.")?;
        ensure!(p.presence.is_some(), "Participante desconectado.");
        let profile = if local {
            &self.info.profile
        } else {
            &p.presence
                .as_ref()
                .context("Aguardando participante.")?
                .profile
        };
        let update = validate(&note, author, profile, &p.thread, p.feedback)?;
        let withdrawn = removed_file(&update, &p.thread, local);
        let missing = "Mensagem indisponível.";
        if local {
            let frame = Op::Direct { note }.pack()?;
            ensure!(self.offer(k, frame), "Participante desconectado.");
        }
        let thread = &mut self.peers.get_mut(&k).context(missing)?.thread;
        if local && matches!(update, DirectUpdate::Typing) {
            return Ok(());
        }
        apply(thread, &update)?;
        if let Some(slot) = withdrawn {
            self.hub.retract_file(slot);
        }
        self.app.emit(Server::Direct { peer, update });
        Ok(())
    }
}

// Only the author deleting a live message for everyone retires the offer.
// Deleting local history, reactions and remote IDs never change our seeds.
pub(super) fn removed_file(
    update: &DirectUpdate,
    thread: &std::collections::VecDeque<Chat>,
    local: bool,
) -> Option<u64> {
    let DirectUpdate::Removed(id) = update else {
        return None;
    };
    if !local {
        return None;
    }
    let m = thread.iter().find(|m| m.id == *id)?;
    crate::hub::PrivateFile::parse(&m.text, *id).map(|file| file.slot)
}

pub(super) fn note(action: DirectAction) -> Whisper {
    match action {
        DirectAction::Say { text } => Whisper::Say {
            id: random_id(),
            text,
        },
        DirectAction::Edit { id, text } => Whisper::Edit { id, text },
        DirectAction::React { id, icon } => Whisper::React { id, icon },
        DirectAction::Remove { id } => Whisper::Remove { id },
        DirectAction::Typing => Whisper::Typing,
    }
}
pub(super) fn validate(
    note: &Whisper,
    author: Id,
    profile: &room_model::Profile,
    thread: &std::collections::VecDeque<Chat>,
    feedback: bool,
) -> Result<DirectUpdate> {
    let missing = "Mensagem indisponível.";
    // Validate the proposed change on a single cloned row first. For
    // outbound messages, only commit after the writer accepts the frame.
    Ok(match note {
        Whisper::Typing => DirectUpdate::Typing,
        Whisper::Say { id, text } => {
            ensure!(
                *id != 0 && !thread.iter().any(|m| m.id == *id),
                "Invalid message ID"
            );
            let m = Chat {
                id: *id,
                author,
                profile: profile.clone(),
                text: clean_text(text)?,
                time: now(),
                edited: false,
                reactions: vec![],
                pinned: false,
            };
            DirectUpdate::Message(m)
        }
        Whisper::Edit { id, text } => {
            let mut m = thread
                .iter()
                .find(|m| m.author == author && m.id == *id)
                .cloned()
                .context(missing)?;
            ensure!(
                crate::hub::PrivateFile::parse(&m.text, *id).is_none(),
                missing
            );
            m.text = clean_text(text)?;
            ensure!(
                crate::hub::PrivateFile::parse(&m.text, *id).is_none(),
                missing
            );
            m.edited = true;
            DirectUpdate::Changed(m)
        }
        Whisper::React { id, icon } => {
            use room_model::emoji::{BASE_ICONS, EXTRA_PER_USER, extra_icon};
            ensure!(
                *icon < BASE_ICONS || (feedback && extra_icon(*icon)),
                "Reação inválida."
            );
            let mut m = thread
                .iter()
                .find(|m| m.id == *id)
                .cloned()
                .context(missing)?;
            if *icon >= BASE_ICONS {
                let mut mine = m
                    .reactions
                    .iter()
                    .filter(|r| extra_icon(r.icon) && r.users.contains(&author))
                    .map(|r| r.icon);
                ensure!(
                    mine.clone().count() < EXTRA_PER_USER || mine.any(|i| i == *icon),
                    "Remova uma das suas reações antes de adicionar outra."
                );
            }
            if let Some(r) = m.reactions.iter_mut().find(|r| r.icon == *icon) {
                if r.users.contains(&author) {
                    r.users.retain(|id| *id != author);
                } else {
                    r.users.push(author);
                    r.users.sort();
                }
                m.reactions.retain(|r| !r.users.is_empty());
            } else {
                m.reactions.push(Reaction {
                    icon: *icon,
                    users: vec![author],
                });
            }
            m.reactions.sort_by_key(|r| r.icon);
            DirectUpdate::Changed(m)
        }
        Whisper::Remove { id } => {
            ensure!(
                thread.iter().any(|m| m.id == *id && m.author == author),
                missing
            );
            DirectUpdate::Removed(*id)
        }
    })
}
pub(super) fn apply(
    thread: &mut std::collections::VecDeque<Chat>,
    update: &DirectUpdate,
) -> Result<()> {
    let missing = "Mensagem indisponível.";
    match update {
        DirectUpdate::Typing => {}
        DirectUpdate::Message(m) => {
            thread.push_back(m.clone());
            if thread.len() > MAX_CHAT {
                thread.pop_front();
            }
        }
        DirectUpdate::Changed(m) => {
            *thread
                .iter_mut()
                .find(|old| old.id == m.id)
                .context(missing)? = m.clone()
        }
        DirectUpdate::Removed(id) => thread.retain(|m| m.id != *id),
    }

    Ok(())
}
