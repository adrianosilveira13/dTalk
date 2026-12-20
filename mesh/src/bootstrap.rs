//! The only time the owner is required is when enrolling a new key.
use crate::{
    Command, Device, Invitation, Summary, Vault,
    access::{Directory, Permit},
    api::App,
    contacts::Card,
    device::{self, Entry, Membership},
    policy::Route,
    transport::{Event, Network, Pipe},
    wire::Op,
};
use anyhow::{Context, Result, bail, ensure};
use crossbeam_channel::{after, select};
use iroh::{PublicKey, SecretKey};
use std::time::Duration;

pub(crate) struct Online {
    pub info: Summary,
    pub key: SecretKey,
    pub m: Membership,
    pub route: Route,
    pub card: Card,
    pub network: Network,
    pub first: Option<Pipe>,
}

fn next(app: &App, network: &Network, seconds: u64) -> Result<Event> {
    let deadline = after(Duration::from_secs(seconds));
    loop {
        select! {
            recv(app.commands)->cmd=>if matches!(cmd,Ok(Command::Shutdown)|Err(_)){bail!("Conexão cancelada.")},
            recv(app.input)->msg=>if msg.is_err(){bail!("O cliente encerrou a conexão.")},
            recv(deadline)->_=>bail!("Sem resposta. Para um novo convite, o proprietário precisa estar online."),
            recv(network.rx)->event=>match event{
                Ok(Event::Unavailable(s))=>bail!(s),
                Ok(e)=>return Ok(e),
                Err(_)=>bail!("Conexão encerrada."),
            }
        }
    }
}

fn redeem(
    invite: Invitation,
    me: PublicKey,
    app: &App,
    n: &Network,
    local: crate::LocalAddress,
) -> Result<(Membership, Pipe)> {
    let owner = invite.server();
    n.dial(owner, invite.route())?;
    let mut link: Option<Pipe> = None;
    let start = std::time::Instant::now();
    let mut retried = false;
    while let Some(remaining) = Duration::from_secs(28).checked_sub(start.elapsed()) {
        match next(app, n, remaining.as_secs().clamp(1, 24))? {
            Event::Opened(p) if p.peer == owner && p.outgoing => {
                ensure!(
                    p.offer(
                        Op::Enroll {
                            token: invite.token()
                        }
                        .pack()?
                    ),
                    "Falha ao enviar convite."
                );
                link = Some(p);
            }
            Event::Packet { id, bytes, .. } if link.as_ref().is_some_and(|p| p.id == id) => {
                let Op::Grant {
                    owner: card,
                    proof,
                    catalog,
                } = Op::unpack(&bytes)
                    .ok()
                    .context("Convite recusado. Verifique se está válido e se há vagas.")?
                else {
                    bail!("Convite recusado. Verifique se está válido e se há vagas.")
                };
                let permit = Permit::open(&proof, owner)
                    .ok()
                    .context("O acesso recebido diverge do convite.")?;
                ensure!(
                    permit.device == me && permit.scope == invite.scope(),
                    "O acesso recebido diverge do convite."
                );
                let directory = Directory::import(catalog, &permit, invite.policy(), None)
                    .ok()
                    .context("Sem acesso ao servidor.")?;
                ensure!(
                    directory.charter.permits(&permit) && !directory.channels.is_empty(),
                    "Sem acesso ao servidor."
                );
                let link = link.unwrap();
                let contact = card
                    .verify(owner, invite.policy(), local, link.observed_ip, &n.relays)
                    .ok()
                    .context("Rota do proprietário inválida.")?;
                ensure!(
                    contact.permit.device == owner,
                    "Rota do proprietário inválida."
                );
                let mut state = Membership::fresh(permit, proof, directory);
                state
                    .contacts
                    .remember(&state.me, &state.directory.charter, contact)?;
                return Ok((state, link));
            }
            Event::Gone { id } if link.as_ref().is_some_and(|p| p.id == id) => {
                // A single-use ticket may already be bound to this key. Retry
                // a lost reply once, without generating a new guest identity.
                ensure!(!retried, "A conexão foi interrompida durante a entrada.");
                retried = true;
                link = None;
                n.dial(owner, invite.route())?;
            }
            Event::DialFailed(peer) if peer == owner => bail!(
                "Confira se o proprietário está online, se o convite é atual e se ambos usam Manga 2 ou superior."
            ),
            Event::ProtectionFailed(peer) if peer == owner => bail!(
                "A proteção da conexão falhou. Confira a identidade e se ambos usam Manga 2 ou superior."
            ),
            Event::Relay(false) => bail!("Relay indisponível. Tente novamente sem mudar de rota."),
            _ => {}
        }
    }
    bail!("O proprietário não confirmou a entrada a tempo.")
}

pub(crate) fn connect(device: Device, app: &App, vault: &mut dyn Vault) -> Result<Online> {
    let Device {
        mut info,
        key,
        entry,
        relays,
    } = device;
    let network = Network::start(
        key.clone(),
        info.server,
        info.policy,
        info.local,
        info.choices,
        relays,
    )?;
    let route = match next(app, &network, 24)? {
        Event::Ready(route) => route,
        _ => bail!("Erro ao preparar o endereço."),
    };
    if let Route::Lan(addr) = &route {
        info.local.port = addr.port();
    }
    let (mut m, first) = match entry {
        Entry::Known(m) => (*m, None),
        Entry::New(invitation) => {
            let (m, pipe) = redeem(invitation, key.public(), app, &network, info.local)?;
            (m, Some(pipe))
        }
    };
    info.name = m.directory.charter.name.clone();
    info.icon = m.directory.charter.icon;
    m.serial = m.serial.checked_add(1).context("Serial overflow")?;
    let card = Card::publish(&key, &m.me, m.proof.clone(), route.clone(), m.serial)?;
    device::persist(vault, &info, &key, &m)
        .context("Não foi possível proteger a identidade do servidor neste computador.")?;
    Ok(Online {
        info,
        key,
        m,
        route,
        card,
        network,
        first,
    })
}
