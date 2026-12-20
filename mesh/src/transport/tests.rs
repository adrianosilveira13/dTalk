use super::*;
use anyhow::{Context, bail};
use std::sync::Arc;

fn ready(n: &Network) -> Result<Route> {
    match n.rx.recv_timeout(Duration::from_secs(25))? {
        Event::Ready(route) => Ok(route),
        Event::Unavailable(s) => bail!(s),
        _ => bail!("Expected local address"),
    }
}
fn pipe(n: &Network) -> Result<Pipe> {
    match n.rx.recv_timeout(Duration::from_secs(25))? {
        Event::Opened(p) => Ok(p),
        _ => bail!("Expected connection"),
    }
}
fn receive(n: &Network, id: u64, tag: u8, size: usize) -> Result<()> {
    loop {
        match n.rx.recv_timeout(Duration::from_secs(10))? {
            Event::Packet { id: got, bytes, .. } => {
                ensure!(
                    got == id && bytes.len() == size && bytes.iter().all(|b| *b == tag),
                    "Packet mismatch"
                );
                return Ok(());
            }
            Event::Path { .. } => continue,
            _ => bail!("Expected packet"),
        }
    }
}

fn exchange(policy: Policy) -> Result<()> {
    let server = SecretKey::generate().public();
    let a = Network::start(
        SecretKey::generate(),
        server,
        policy,
        LocalAddress::default(),
        Default::default(),
        Default::default(),
    )?;
    let b = Network::start(
        SecretKey::generate(),
        server,
        policy,
        LocalAddress::default(),
        Default::default(),
        Default::default(),
    )?;
    let ra = ready(&a)?;
    let _rb = ready(&b)?;
    b.dial(a.me, ra)?;
    let tx = pipe(&b).context("dialer")?;
    let rx = pipe(&a).context("acceptor")?;
    assert_eq!((tx.peer, rx.peer), (a.me, b.me));
    for (tag, size) in [(0, 280), (1, 192), (2, 311_111)] {
        let bytes: Arc<[u8]> = vec![tag; size].into();
        assert!(tx.offer(bytes.clone()));
        receive(&a, rx.id, tag, size)?;
        assert!(rx.offer(bytes));
        receive(&b, tx.id, tag, size)?;
    }
    Ok(())
}

#[test]
fn two_local_endpoints() -> Result<()> {
    exchange(Policy::Isolated)
}

#[test]
fn personal_veto_prevents_public_bind() {
    assert!(
        Network::start(
            SecretKey::generate(),
            SecretKey::generate().public(),
            Policy::Hybrid,
            LocalAddress::default(),
            crate::Choices {
                internet: false,
                ..Default::default()
            },
            Default::default(),
        )
        .is_err()
    );
}

#[test]
#[ignore = "requires access to the public Iroh relay network; no user data"]
fn two_public_endpoints() -> Result<()> {
    exchange(Policy::Hybrid)
}

#[test]
fn admission_retries_a_lost_reply_with_the_original_identity() -> Result<()> {
    use crate::{
        Channel, Device, Ephemeral, Invitation,
        access::{Directory, Permit},
        contacts::Card,
        invite::Tickets,
        model::{Kind, Profile},
        wire::Op,
    };
    let key = SecretKey::generate();
    let owner = Network::start(
        key.clone(),
        key.public(),
        Policy::Isolated,
        LocalAddress::default(),
        Default::default(),
        Default::default(),
    )?;
    let route = ready(&owner)?;
    let directory = Directory::create(
        &key,
        "Test".into(),
        0,
        Policy::Isolated,
        vec![Channel::new("Test", Kind::Text, 0)],
    )?;
    let proof = Permit::issue(&key, owner.me, 0)?;
    let access = Permit::open(&proof, owner.me)?;
    let card = Card::publish(&key, &access, proof, route.clone(), 1)?;
    let mut tickets = Tickets::default();
    let code = tickets.issue(&key, &directory, (route, &owner.relays), 0, true, 60)?;
    let device = Device::join(
        Invitation::parse(&code)?,
        Profile {
            name: "Test".into(),
            avatar: 0,
        },
    )?;
    let id = device.public_key();
    let client = device.start(Ephemeral)?;
    let mut pending = None;
    let mut attempt = 0;
    loop {
        match owner.rx.recv_timeout(Duration::from_secs(4))? {
            Event::Opened(pipe) => {
                assert_eq!(pipe.peer, id);
                pending = Some(pipe);
            }
            Event::Packet { bytes, .. } => {
                let Op::Enroll { token } = Op::unpack(&bytes)? else {
                    bail!("Expected enrollment")
                };
                let grant = tickets.redeem(&key, &directory, id, &token)?;
                let peer = Permit::open(&grant, owner.me)?;
                attempt += 1;
                if attempt == 1 {
                    // Close after binding the invitation, before replying.
                    drop(pending.take());
                } else {
                    let out = Op::Grant {
                        owner: card,
                        proof: grant,
                        catalog: directory.export(&peer),
                    };
                    assert!(pending.as_ref().unwrap().offer(out.pack()?));
                    break;
                }
            }
            Event::Gone { .. } => {}
            _ => bail!("Unexpected event"),
        }
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while !client.control.view().ready {
        ensure!(
            std::time::Instant::now() < deadline,
            "Client did not redeem retry"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(tickets.list()[0].uses, 1);
    client.control.shutdown();
    Ok(())
}
