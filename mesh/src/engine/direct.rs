//! Pairwise messages never enter the room history, relay tree or snapshots.
use super::*;
use crate::{history::clean_text, wire::Whisper};
use room_model::{Chat, DirectAction, DirectUpdate, MAX_CHAT, Reaction};

impl Engine<'_> {
    pub(super) fn whisper(&mut self, id: Id, action: DirectAction) -> Result<()> {
        let k = self.key_for(id).context("Participante desconectado.")?;
        let note = match action {
            DirectAction::Say { text } => Whisper::Say {
                id: random_id(),
                text,
            },
            DirectAction::Edit { id, text } => Whisper::Edit { id, text },
            DirectAction::React { id, icon } => Whisper::React { id, icon },
            DirectAction::Remove { id } => Whisper::Remove { id },
            DirectAction::Typing => Whisper::Typing,
        };
        self.direct(k, &note, true)?;
        self.send(k, Op::Direct { note });
        Ok(())
    }

    pub(super) fn direct(&mut self, k: PublicKey, note: &Whisper, local: bool) -> Result<()> {
        let peer = self.peer_id(k);
        let author = if local { self.me() } else { peer };
        let p = self
            .peers
            .get_mut(&k)
            .context("Participante indisponível.")?;
        let profile = if local {
            &self.info.profile
        } else {
            &p.presence
                .as_ref()
                .context("Aguardando participante.")?
                .profile
        };
        let thread = &mut p.thread;
        let missing = "Mensagem indisponível.";
        let update = match note {
            // Only the recipient should see a typing indicator. Locally
            // echoing it would make the other member appear to be typing.
            Whisper::Typing if local => return Ok(()),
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
                };
                thread.push_back(m.clone());
                if thread.len() > MAX_CHAT {
                    thread.pop_front();
                }
                DirectUpdate::Message(m)
            }
            Whisper::Edit { id, text } => {
                let m = thread
                    .iter_mut()
                    .find(|m| m.author == author && m.id == *id)
                    .context(missing)?;
                m.text = clean_text(text)?;
                m.edited = true;
                DirectUpdate::Changed(m.clone())
            }
            Whisper::React { id, icon } => {
                ensure!(*icon < 6, "Reação inválida.");
                let m = thread.iter_mut().find(|m| m.id == *id).context(missing)?;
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
                DirectUpdate::Changed(m.clone())
            }
            Whisper::Remove { id } => {
                let i = thread
                    .iter()
                    .position(|m| m.id == *id && m.author == author)
                    .context(missing)?;
                thread.remove(i);
                DirectUpdate::Removed(*id)
            }
        };
        self.app.emit(Server::Direct { peer, update });
        Ok(())
    }
}
