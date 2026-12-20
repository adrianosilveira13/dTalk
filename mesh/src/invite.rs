//! Short-lived bearer invitations are separate from persistent device permits.
use crate::{
    Policy,
    access::{Directory, Permit},
    identity::{Signed, bytes, decode, digest, encode, now, random, random_id},
    policy::Route,
};
use anyhow::{Context, Result, ensure};
use iroh::{PublicKey, SecretKey};
use room_model::Id;
use serde::{Deserialize, Serialize};

pub const PREFIX: &str = "P2P2-";
const MAX_TICKETS: usize = 40;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Offer {
    server: PublicKey,
    name: String,
    policy: Policy,
    route: Route,
    token: String,
    expires: u64,
    single: bool,
    scope: Id,
}

#[derive(Clone)]
pub struct Invitation(Offer);

impl Invitation {
    pub fn parse(input: &str) -> Result<Self> {
        let parsed = Self::inspect(input)?;
        let relays = crate::RelaySet::installed(parsed.policy());
        parsed.on_network(&relays)
    }

    /// Verify a code against an explicit local network.
    pub fn parse_on(input: &str, relays: &crate::RelaySet) -> Result<Self> {
        Self::inspect(input)?.on_network(relays)
    }
    fn on_network(self, relays: &crate::RelaySet) -> Result<Self> {
        self.0.route.validate(self.policy(), None, relays)?;
        Ok(self)
    }
    /// Preview using a locally authorized credential. Joining requires
    /// the matching relay set.
    #[cfg(feature = "custom-relays")]
    pub fn parse_with_relay(input: &str, credential: &crate::RelayCredential) -> Result<Self> {
        let parsed = Self::inspect(input)?;
        ensure!(
            parsed.0.policy != Policy::Isolated
                && matches!(&parsed.0.route, Route::Quic(hint) if credential.matches_hint(hint)),
            "Este convite não usa essa rede."
        );
        Ok(parsed)
    }
    /// Inspect only a signed, unexpired offer's short lookup hint. This
    /// conveys no authority to contact the relay or change a trust store.
    #[cfg(feature = "custom-relays")]
    pub fn relay_hint(input: &str) -> Result<Option<String>> {
        let parsed = Self::inspect(input)?;
        Ok(match parsed.0.route {
            Route::Quic(hint) if parsed.0.policy != Policy::Isolated => Some(hint),
            _ => None,
        })
    }
    fn inspect(input: &str) -> Result<Self> {
        ensure!(input.len() <= 2048, "Convite longo demais.");
        ensure!(
            !input.trim().starts_with("P2P1-"),
            "Convite do Manga 1.x. Peça ao proprietário para atualizar e criar um convite P2P2-."
        );
        let code = input
            .trim()
            .strip_prefix(PREFIX)
            .context("O convite P2P deve começar com P2P2-.")?;
        let invalid = "Convite inválido ou expirado. Confira o código ou peça um novo.";
        let doc: Signed =
            crate::identity::private_json(&decode(code).ok().context(invalid)?, invalid)?;
        let offer: Offer = doc
            .inspect("invite", 920, |v: &Offer| v.server)
            .ok()
            .context(invalid)?;
        ensure!(
            offer.expires == 0 || offer.expires > now(),
            "Este convite expirou."
        );
        ensure!(
            room_model::clean_name(&offer.name).as_ref() == Some(&offer.name),
            "Nome inválido."
        );
        bytes::<32>(&offer.token).ok().context(invalid)?;
        Ok(Self(offer))
    }
    pub fn name(&self) -> &str {
        &self.0.name
    }
    pub fn server(&self) -> PublicKey {
        self.0.server
    }
    pub fn policy(&self) -> Policy {
        self.0.policy
    }
    pub fn scope(&self) -> Id {
        self.0.scope
    }
    pub fn expires(&self) -> u64 {
        self.0.expires
    }
    pub fn single(&self) -> bool {
        self.0.single
    }
    pub(crate) fn route(&self) -> Route {
        self.0.route.clone()
    }
    pub(crate) fn token(&self) -> String {
        self.0.token.clone()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Ticket {
    pub id: u64,
    pub scope: Id,
    pub single: bool,
    pub expires: u64,
    pub uses: u32,
    hash: [u8; 32],
    spent: Option<PublicKey>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Tickets(Vec<Ticket>);

impl Tickets {
    pub fn list(&self) -> Vec<Ticket> {
        self.0
            .iter()
            .filter(|t| t.expires == 0 || t.expires > now())
            .cloned()
            .collect()
    }
    pub fn revoke(&mut self, id: u64) {
        self.0.retain(|t| t.id != id && id != 0);
    }
    pub fn issue(
        &mut self,
        key: &SecretKey,
        directory: &Directory,
        (route, relays): (Route, &crate::RelaySet),
        scope: Id,
        single: bool,
        lifetime_secs: u32,
    ) -> Result<String> {
        let c = &directory.charter;
        ensure!(
            key.public() == c.server,
            "Apenas o proprietário cria convites."
        );
        route.validate(c.policy, None, relays)?;
        ensure!(
            scope == 0 || directory.channel(scope).is_some(),
            "Canal indisponível."
        );
        self.0 = self.list();
        if self.0.len() >= MAX_TICKETS {
            self.0.retain(|t| t.spent.is_none());
        }
        ensure!(
            self.0.len() < MAX_TICKETS,
            "Revogue um convite antes de gerar outro."
        );
        let expires = if lifetime_secs == 0 {
            0
        } else {
            now() + u64::from(lifetime_secs) * 1000
        };
        let token = random::<32>();
        let offer = Offer {
            server: c.server,
            name: c.name.clone(),
            policy: c.policy,
            route,
            token: encode(token),
            expires,
            single,
            scope,
        };
        let code = format!(
            "{}{}",
            PREFIX,
            encode(serde_json::to_vec(&Signed::make(key, "invite", &offer)?)?)
        );
        ensure!(code.len() <= 2048, "Convite longo demais.");
        self.0.push(Ticket {
            id: random_id(),
            scope,
            single,
            expires,
            uses: 0,
            hash: digest(token),
            spent: None,
        });
        Ok(code)
    }
    /// Called only after a mutually authenticated channel has proved 'device'.
    /// Allow a retry from that exact key if the first reply was lost.
    pub fn redeem(
        &mut self,
        key: &SecretKey,
        directory: &Directory,
        device: PublicKey,
        token: &str,
    ) -> Result<Signed> {
        let c = &directory.charter;
        ensure!(
            device != c.server && key.public() == c.server,
            "Invalid enrollment"
        );
        let hash = digest(bytes::<32>(token)?);
        let ticket = self
            .0
            .iter_mut()
            .find(|t| {
                t.hash == hash
                    && (t.expires == 0 || t.expires > now())
                    && t.spent.is_none_or(|d| d == device)
            })
            .context("Convite expirado, revogado ou já utilizado.")?;
        let permit = Permit {
            server: c.server,
            device,
            scope: ticket.scope,
        };
        ensure!(c.permits(&permit), "Acesso negado.");
        let proof = Permit::issue(key, device, ticket.scope)?;
        if ticket.spent.is_none() {
            ticket.uses = ticket.uses.saturating_add(1);
        }
        if ticket.single {
            ticket.spent = Some(device);
        }
        Ok(proof)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Channel;
    use room_model::Kind;
    #[test]
    fn bearer_ticket_is_revocable_single_device_and_redacted_at_rest() -> Result<()> {
        let key = SecretKey::generate();
        let a = SecretKey::generate().public();
        let b = SecretKey::generate().public();
        let r = Channel::new("voz", Kind::Voice, 0);
        let d = Directory::create(&key, "Nós".into(), 0, Policy::Isolated, vec![r.clone()])?;
        let mut tickets = Tickets::default();
        let route = Route::Lan("127.0.0.1:3401".parse()?);
        let code = tickets.issue(
            &key,
            &d,
            (route.clone(), &Default::default()),
            r.id,
            true,
            60,
        )?;
        let i = Invitation::parse(&code)?;
        assert!(!serde_json::to_string(&tickets)?.contains(&i.token()));
        let cert = tickets.redeem(&key, &d, a, &i.token())?;
        assert_eq!(Permit::open(&cert, key.public())?.scope, r.id);
        assert!(tickets.redeem(&key, &d, a, &i.token()).is_ok());
        assert_eq!(tickets.list()[0].uses, 1);
        assert!(tickets.redeem(&key, &d, b, &i.token()).is_err());
        let reuse = Invitation::parse(&tickets.issue(
            &key,
            &d,
            (route, &Default::default()),
            0,
            false,
            0,
        )?)?;
        tickets.redeem(&key, &d, a, &reuse.token())?;
        tickets.redeem(&key, &d, b, &reuse.token())?;
        tickets.revoke(tickets.list()[1].id);
        assert!(tickets.redeem(&key, &d, a, &reuse.token()).is_err());
        let mut wrong = i.0;
        wrong.expires = 1;
        assert!(
            Invitation::parse(&format!(
                "{}{}",
                PREFIX,
                encode(serde_json::to_vec(&Signed::make(&key, "invite", &wrong)?)?)
            ))
            .is_err()
        );
        assert!(Invitation::parse(&code[..code.len() - 3]).is_err());
        Ok(())
    }
}
