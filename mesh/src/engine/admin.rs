use super::*;
use crate::Channel;
use room_model::clean_name;

impl Engine<'_> {
    pub(super) fn manage(&mut self, cmd: Client) -> Result<()> {
        ensure!(
            self.info.owned_by(self.key.public()),
            "Só o proprietário pode editar o servidor."
        );
        let mut charter = self.m.directory.charter.clone();
        let mut channels = self.m.directory.channels.clone();
        let mut tickets = self.m.tickets.clone();
        let mut image = self.info.photo.clone();
        match cmd {
            Client::SaveGuild {
                guild: Some(1),
                photo,
                name,
                icon,
            } => {
                charter.name = clean_name(&name).context("Nome do servidor inválido.")?;
                charter.icon = icon;
                image = photo;
            }
            Client::SaveRoom {
                guild: 1,
                room,
                kind,
                name,
                icon,
            } => {
                let name = clean_name(&name).context("Nome do canal inválido.")?;
                ensure!(
                    !channels.iter().any(|r| Some(r.id) != room
                        && r.kind == kind
                        && r.name.to_lowercase() == name.to_lowercase()),
                    "Já existe um canal com esse nome."
                );
                if let Some(id) = room {
                    let c = channels
                        .iter_mut()
                        .find(|r| r.id == id)
                        .context("Canal indisponível.")?;
                    ensure!(c.kind == kind, "Crie outro canal para trocar o tipo.");
                    c.name = name;
                    c.icon = icon;
                } else {
                    channels.push(Channel::new(name, kind, icon));
                }
            }
            Client::DeleteRoom { room } => {
                ensure!(
                    channels.len() > 1 && channels.iter().any(|r| r.id == room),
                    "Mantenha pelo menos um canal."
                );
                channels.retain(|r| r.id != room);
                for ticket in tickets.list().iter().filter(|t| t.scope == room) {
                    tickets.revoke(ticket.id);
                }
            }
            Client::Kick { id } => {
                let key = self
                    .m
                    .contacts
                    .items
                    .keys()
                    .find(|k| self.peer_id(**k) == id)
                    .context("Dispositivo desconhecido.")?;
                charter.banned.push(*key);
                // Otherwise a removed participant can immediately create a new
                // device with any unexpired reusable token they retained.
                tickets.revoke(0);
            }
            Client::Clear => {
                let c = channels
                    .iter_mut()
                    .find(|r| r.id == self.focus)
                    .context("Canal indisponível.")?;
                c.generation = random_id();
            }
            _ => bail!("A operação não pertence a este servidor."),
        }
        let new = Directory::publish(&self.key, charter, channels)?;
        // A signed revision cannot be rolled back on another client. Commit
        // contacts, revocations and history together before publishing it.
        let mut membership = self.m.clone();
        let mut info = self.info.clone();
        info.name = new.charter.name.clone();
        info.icon = new.charter.icon;
        // Rebind an existing photo when a channel, permission or name changes.
        // Clearing it creates a new revision that rejects every old picture.
        membership.server_image = image
            .as_ref()
            .map(|pixels| new.sign_image(&self.key, pixels.clone()).map(Arc::new))
            .transpose()?;
        info.photo = image;
        membership.tickets = tickets;
        membership.install(new);
        self.finish_backup();
        device::persist(self.vault, &info, &self.key, &membership)
            .context("Alteração cancelada. Não foi possível salvar o servidor neste PC.")?;
        self.info = info;
        self.m = membership;
        self.confirm_saved();
        self.directory_changed();
        Ok(())
    }

    /// Announce revocation over an already authenticated session. No private
    /// descriptors are disclosed. Detach immediately but let the last write drain.
    pub(super) fn retire(&mut self, pipe: Pipe, permit: &Permit) {
        pipe.cut_off();
        let mut catalog = self.m.directory.export(permit);
        catalog.entries.clear();
        if let Ok(bytes) = (Op::Directory { catalog }).pack() {
            pipe.retire(bytes);
        }
        if self.retiring.len() < MAX_PEOPLE {
            self.retiring.push((Instant::now(), pipe));
        }
    }
}
