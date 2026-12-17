//! One authenticated relay, its UDP discovery listener and aggregate counters.
use crate::state::{Identity, Locked};
use anyhow::{Result, ensure};
use iroh_relay::server::{
    Access, AccessControl, CertConfig, ClientRateLimit, ClientRequest, ConnectionId, QuicConfig,
    RelayConfig, RelayUrls, Server, ServerConfig, TlsConfig,
};
use peer_rooms::{PublicKey, RelayCredential};
use rustls::pki_types::PrivatePkcs8KeyDer;
use std::{
    fmt,
    net::{IpAddr, Ipv4Addr},
    num::NonZeroU32,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

struct Gate {
    credential: RelayCredential,
    max: usize,
    live: AtomicUsize,
    accepted: AtomicUsize,
    denied: AtomicUsize,
}
impl fmt::Debug for Gate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Private relay")
    }
}
impl Gate {
    fn new(credential: RelayCredential, max: usize) -> Self {
        Self {
            credential,
            max,
            live: AtomicUsize::new(0),
            accepted: AtomicUsize::new(0),
            denied: AtomicUsize::new(0),
        }
    }
    fn admit(&self, authorization: Option<&[u8]>) -> bool {
        let valid = authorization
            .and_then(|value| value.strip_prefix(b"Bearer "))
            .is_some_and(|bearer| self.credential.authorizes(bearer));
        if valid
            && self
                .live
                .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                    (n < self.max).then_some(n + 1)
                })
                .is_ok()
        {
            self.accepted.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            self.denied.fetch_add(1, Ordering::Relaxed);
            false
        }
    }
    fn release(&self) {
        self.live.fetch_sub(1, Ordering::AcqRel);
    }
    fn report(&self) {
        println!(
            "live={} accepted={} denied={}",
            self.live.load(Ordering::Acquire),
            self.accepted.load(Ordering::Relaxed),
            self.denied.load(Ordering::Relaxed)
        );
    }
}
impl AccessControl for Gate {
    async fn on_connect(&self, request: &ClientRequest) -> Access {
        // Native clients carry the credential in a header only.
        if self.admit(request.headers().get("authorization").map(|v| v.as_bytes())) {
            Access::Allow
        } else {
            Access::Deny { reason: None }
        }
    }
    fn on_disconnect(&self, _: PublicKey, _: ConnectionId) {
        self.release();
    }
}

pub fn tls(identity: &Identity) -> Result<rustls::ServerConfig> {
    let key = PrivatePkcs8KeyDer::from(identity.key()?);
    Ok(
        rustls::ServerConfig::builder_with_provider(iroh_relay::tls::default_provider())
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(vec![identity.certificate()?.into()], key.into())?,
    )
}

#[tokio::main(worker_threads = 2)]
pub async fn serve(dir: &Path, bind: IpAddr, mbps: u32, slots: usize) -> Result<()> {
    ensure!(
        (1..=1000).contains(&mbps) && (1..=512).contains(&slots),
        "Use 1..1000 Mbit/s and 1..512 connections"
    );
    let locked = Locked::open(dir)?;
    let gate = Arc::new(Gate::new(locked.access(dir)?, slots));
    let identity = &locked.identity;
    let mut relay = RelayConfig::new((Ipv4Addr::LOCALHOST, 0));
    relay.tls = Some(TlsConfig::new(
        (bind, identity.port),
        CertConfig::Manual {
            server_config: tls(identity)?,
        },
    ));
    relay.relay_urls = Some(RelayUrls::new([identity.url.parse()?])?);
    relay.access = gate.clone();
    relay.limits.client_rx = NonZeroU32::new(mbps * 125_000).map(ClientRateLimit::new);
    let mut config = ServerConfig::default();
    config.relay = Some(relay);
    config.quic = Some(QuicConfig::new((bind, 7842)));
    let mut server = Server::spawn(config).await?;
    println!(
        "Ready {} on {bind} with UDP discovery on 7842\nNetwork ID {}\nIngress per connection {mbps} Mbit/s, up to {slots} connections.",
        identity.url,
        gate.credential.id()
    );
    let mut ticker = tokio::time::interval(Duration::from_secs(60));
    let shutdown = termination();
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            result=server.join()=>{ result??; break; }
            result=&mut shutdown=>{ result?; server.shutdown().await?; break; }
            _=ticker.tick()=>gate.report(),
        }
    }
    gate.report();
    drop(locked);
    Ok(())
}
#[cfg(unix)]
async fn termination() -> std::io::Result<()> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate())?;
    tokio::select! {
        ctrl=tokio::signal::ctrl_c()=>ctrl,
        _=term.recv()=>Ok(()),
    }
}
#[cfg(not(unix))]
async fn termination() -> std::io::Result<()> {
    tokio::signal::ctrl_c().await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deny_wrong_tokens_and_overflow_without_consuming_a_slot() -> Result<()> {
        let cert = rcgen::generate_simple_self_signed(["127.0.0.1".to_owned()])?;
        let credential =
            RelayCredential::new("https://127.0.0.1:8443/", cert.cert.der(), &[0; 32])?;
        let gate = Gate::new(credential, 1);
        let token = b"Bearer AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
        assert!(!gate.admit(None));
        assert!(!gate.admit(Some(b"Bearer expired")));
        assert!(!gate.admit(Some(&token[7..])));
        assert!(gate.admit(Some(token)));
        assert!(!gate.admit(Some(token)));
        gate.release();
        assert!(gate.admit(Some(token)));
        assert_eq!(gate.denied.load(Ordering::Relaxed), 4);
        assert_eq!(gate.accepted.load(Ordering::Relaxed), 2);
        assert_eq!(format!("{gate:?}"), "Private relay");
        Ok(())
    }
}
