//! Server-private contact exchange. Never trust an advertised route without
//! both the owner's grant and the device's signature on the endpoint record.
use crate::{
    LocalAddress, Policy,
    access::{Charter, MAX_DEVICES, Permit},
    identity::{Signed, decode, encode, short_id},
    policy::Route,
};
use anyhow::{Context, Result, ensure};
use iroh::{PublicKey, SecretKey};
use room_model::MAX_PEOPLE;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, net::Ipv4Addr};

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Card {
    pub proof: Signed,
    pub route: Signed,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Advert {
    server: PublicKey,
    device: PublicKey,
    counter: u64,
    route: Route,
}

#[derive(Clone)]
pub(crate) struct Contact {
    pub permit: Permit,
    pub card: Card,
    pub route: Route,
    pub counter: u64,
}

pub const RECOVERY_PREFIX: &str = "P2PR2-";

impl Card {
    /// This carries a public membership proof and a signed address. It cannot
    /// be redeemed as an invitation or replace proof of the private key.
    pub fn recovery_code(&self) -> Result<String> {
        let value = format!("{RECOVERY_PREFIX}{}", encode(serde_json::to_vec(self)?));
        ensure!(value.len() <= 2048, "Código longo demais.");
        Ok(value)
    }

    pub fn from_code(value: &str) -> Result<Self> {
        ensure!(value.len() <= 2048, "Código longo demais.");
        ensure!(
            !value.trim().starts_with("P2PR1-"),
            "Código de reconexão do Manga 1.x. Peça um novo código P2PR2- após atualizar."
        );
        let body = value
            .trim()
            .strip_prefix(RECOVERY_PREFIX)
            .context("Use um código de reconexão P2PR2-.")?;
        let message = "Confira o código e se ele pertence a este servidor.";
        crate::identity::private_json(&decode(body).ok().context(message)?, message)
    }

    pub fn publish(
        key: &SecretKey,
        me: &Permit,
        proof: Signed,
        route: Route,
        counter: u64,
    ) -> Result<Self> {
        let advert = Advert {
            server: me.server,
            device: key.public(),
            counter,
            route,
        };
        Ok(Self {
            proof,
            route: Signed::make(key, "route", &advert)?,
        })
    }

    pub fn verify(
        self,
        server: PublicKey,
        policy: Policy,
        local: LocalAddress,
        ip: Option<Ipv4Addr>,
        relays: &crate::RelaySet,
    ) -> Result<Contact> {
        let contact = self.open(server, policy, relays, false)?;
        contact.route.validate(policy, Some(local), relays)?;
        if let Route::Lan(addr) = &contact.route
            && let Some(observed) = ip
        {
            ensure!(addr.ip() == &observed, "LAN route mismatch");
        }
        Ok(contact)
    }

    /// An address learned on a different adapter may be dormant. Keep the
    /// verified permission so its owner can still be recognized or blocked.
    /// Network::dial separately validates the active interface on every dial.
    pub fn stored(
        self,
        server: PublicKey,
        policy: Policy,
        relays: &crate::RelaySet,
    ) -> Result<Contact> {
        self.open(server, policy, relays, true)
    }

    fn open(
        self,
        server: PublicKey,
        policy: Policy,
        relays: &crate::RelaySet,
        migrating: bool,
    ) -> Result<Contact> {
        let permit = Permit::open(&self.proof, server)?;
        let advert: Advert = match self.route.read(permit.device, "route", 512) {
            Err(_) if migrating => self.route.read_old_local_route(permit.device)?,
            result => result?,
        };
        ensure!(
            advert.server == server && advert.device == permit.device && advert.counter > 0,
            "Bad contact"
        );
        advert.route.validate(policy, None, relays)?;
        Ok(Contact {
            permit,
            route: advert.route,
            counter: advert.counter,
            card: self,
        })
    }
}

#[derive(Default, Clone)]
pub(crate) struct Contacts {
    pub items: BTreeMap<PublicKey, Contact>,
}

impl Contacts {
    pub fn check(&self, me: &Permit, p: &Permit) -> Result<()> {
        let id = short_id(me.server, p.device);
        ensure!(
            p.device != me.device && p.overlaps(me) && id != short_id(me.server, me.device),
            "Incompatible identity"
        );
        ensure!(
            !self
                .items
                .keys()
                .any(|k| *k != p.device && short_id(me.server, *k) == id),
            "Conflicting identity"
        );
        ensure!(
            self.items.contains_key(&p.device) || self.items.len() < MAX_DEVICES,
            "Limite de dispositivos atingido."
        );
        Ok(())
    }

    pub fn remember(&mut self, me: &Permit, charter: &Charter, contact: Contact) -> Result<bool> {
        self.check(me, &contact.permit)?;
        ensure!(
            charter.permits(&contact.permit),
            "Contact no longer authorized"
        );
        let peer = contact.permit.device;
        if let Some(c) = self.items.get(&peer) {
            ensure!(c.permit.scope == contact.permit.scope, "Scope changed");
            if c.counter >= contact.counter {
                return Ok(false);
            }
        }
        self.items.insert(peer, contact);
        Ok(true)
    }

    /// XOR distance orders a bounded lookup. Never return offline devices,
    /// non-intersecting grants, the requester itself or another server's records.
    pub fn closest(
        &self,
        to: &Permit,
        target: PublicKey,
        online: impl Fn(&PublicKey) -> bool,
    ) -> Vec<Card> {
        let mut entries: Vec<_> = self
            .items
            .iter()
            .filter(|(k, c)| **k != to.device && c.permit.overlaps(to) && online(k))
            .collect();
        entries.sort_by_key(|(k, _)| {
            let mut distance = [0; 32];
            for (i, byte) in distance.iter_mut().enumerate() {
                *byte = k.as_bytes()[i] ^ target.as_bytes()[i];
            }
            distance
        });
        entries
            .into_iter()
            .take(MAX_PEOPLE - 1)
            .map(|(_, c)| c.card.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Channel, access::Directory};
    use room_model::Kind;

    #[test]
    fn exchange_requires_both_signatures_scope_and_freshness() -> Result<()> {
        let owner = SecretKey::generate();
        let me = Permit {
            device: owner.public(),
            server: owner.public(),
            scope: 0,
        };
        let a = Channel::new("a", Kind::Voice, 0);
        let b = Channel::new("b", Kind::Text, 0);
        let d = Directory::create(
            &owner,
            "teste".into(),
            0,
            Policy::Isolated,
            vec![a.clone(), b.clone()],
        )?;
        let guest = SecretKey::generate();
        let proof = Permit::issue(&owner, guest.public(), a.id)?;
        let p = Permit::open(&proof, me.server)?;
        let local = LocalAddress::default();
        let route = Route::Lan("127.0.0.1:3456".parse()?);
        let issue = |n| Card::publish(&guest, &p, proof.clone(), route.clone(), n);
        let verify = |c: Card| {
            c.verify(
                me.server,
                Policy::Isolated,
                local,
                None,
                &Default::default(),
            )
        };
        let mut book = Contacts::default();
        assert!(book.remember(&me, &d.charter, verify(issue(2)?)?)?);
        assert!(!book.remember(&me, &d.charter, verify(issue(1)?)?)?);
        let mut to = Permit {
            device: SecretKey::generate().public(),
            server: me.server,
            scope: b.id,
        };
        assert!(book.closest(&to, to.device, |_| true).is_empty());
        to.scope = 0;
        assert_eq!(book.closest(&to, to.device, |_| true).len(), 1);
        assert!(book.closest(&to, to.device, |_| false).is_empty());
        let mut bad = issue(10)?;
        bad.proof = Permit::issue(&owner, to.device, 0)?;
        assert!(verify(bad).is_err());
        assert!(
            issue(2)?
                .verify(
                    to.device,
                    Policy::Isolated,
                    local,
                    None,
                    &Default::default()
                )
                .is_err()
        );
        assert!(
            issue(2)?
                .verify(
                    me.server,
                    Policy::Isolated,
                    local,
                    Some("10.0.0.2".parse()?),
                    &Default::default()
                )
                .is_err()
        );
        Ok(())
    }
}
