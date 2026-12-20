//! A display name is mutable and non-unique. A reconnection can raise a key
//! change only when the user selected an expected device and the supplied card
//! has a valid server grant and a valid device signature.
use super::*;
use crate::{IdentityChange, RelayStatus, SecurityView};

impl Engine<'_> {
    pub(super) fn security_view(&self) -> SecurityView {
        let trust = &self.m.trust;
        SecurityView {
            relay: self.relay_status,
            confirmable: self
                .m
                .contacts
                .items
                .keys()
                .filter(|key| self.confirmable_contact(**key).is_ok())
                .copied()
                .collect(),
            verified: trust.verified.iter().copied().collect(),
            blocked: trust.blocked.iter().copied().collect(),
            changes: trust
                .changes
                .iter()
                .map(|(&presented, &expected)| IdentityChange {
                    expected,
                    presented,
                })
                .collect(),
            failed: self.protection_failures.iter().copied().collect(),
        }
    }

    pub(super) fn pause_device(
        &mut self,
        key: PublicKey,
        previous: Option<PublicKey>,
    ) -> Result<()> {
        ensure!(
            key != self.m.me.device
                && (self.m.sound_author(key).is_some() || self.m.profiles.contains_key(&key)),
            "Dispositivo desconhecido."
        );
        if previous.is_none() {
            ensure!(
                self.m.trust.blocked.len() < crate::access::MAX_DEVICES
                    || self.m.trust.blocked.contains(&key),
                "Limite de dispositivos bloqueados."
            );
        }
        self.m.trust.verified.remove(&key);
        if let Some(expected) = previous {
            self.m.trust.changes.insert(key, expected);
        } else {
            self.m.trust.blocked.insert(key);
        }
        self.pending.retain(|_, p| p.pipe.peer != key);
        self.retry.remove(&key);
        self.protection_failures.remove(&key);
        self.gone(key);
        self.check_preview();
        self.refresh();
        self.history();
        // Tighten in memory first. Keep trying to save on a disk fault.
        self.save()
            .context("Conexão pausada nesta sessão. Não foi possível salvar o bloqueio.")
    }

    /// A held replacement key must remain possible to confirm after a human
    /// check. An explicit block must first be lifted as a separate decision.
    pub(super) fn confirmable_contact(&self, key: PublicKey) -> Result<()> {
        ensure!(
            self.m.contacts.items.get(&key).is_some_and(|c| self
                .m
                .directory
                .charter
                .permits(&c.permit)),
            "Dispositivo sem acesso confirmado."
        );
        ensure!(
            !self.m.trust.blocked.contains(&key),
            "Desbloqueie o dispositivo antes de verificar."
        );
        Ok(())
    }

    pub(super) fn verify_device(&mut self, key: PublicKey) -> Result<()> {
        self.confirmable_contact(key)?;
        let before = self.m.trust.clone();
        self.m.trust.changes.remove(&key);
        self.m.trust.verified.insert(key);
        self.commit_trust(key, before)
    }

    pub(super) fn unblock_device(&mut self, key: PublicKey) -> Result<()> {
        let before = self.m.trust.clone();
        ensure!(
            self.m.trust.blocked.remove(&key),
            "Este dispositivo não está bloqueado."
        );
        self.commit_trust(key, before)
    }

    /// Loosening restrictions must be durable before dialing or accepting.
    fn commit_trust(&mut self, key: PublicKey, before: crate::security::Trust) -> Result<()> {
        if let Err(error) = self.save() {
            self.m.trust = before;
            return Err(error);
        }
        self.retry.remove(&key);
        self.refresh();
        self.history();
        Ok(())
    }

    pub(super) fn protection_failed(&mut self, key: PublicKey) {
        // A failed second connection must not invalidate the protected first
        // one or let unsolicited traffic from a stranger raise an alert.
        if !self.peers.contains_key(&key)
            && self.m.contacts.items.contains_key(&key)
            && !self.m.trust.paused(key)
            && self.protection_failures.insert(key)
        {
            self.app
                .error("Falha na proteção da conexão. Confira a versão e o código do dispositivo.");
            self.refresh();
        }
    }

    pub(super) fn relay_availability(&mut self, up: bool) {
        if !self.info.choices.relay_only {
            return;
        }
        let status = if up {
            RelayStatus::Connected
        } else {
            RelayStatus::Unavailable
        };
        if self.relay_status == status {
            return;
        }
        self.relay_status = status;
        self.retry.clear();
        if !up {
            self.pending.clear();
            for p in self.peers.values() {
                p.pipe.cut_off();
            }
            self.peers.clear();
            self.distribution = Default::default();
            self.app
                .error("Relay indisponível. Aguardando uma rota permitida.");
        }
        self.state();
    }
}
