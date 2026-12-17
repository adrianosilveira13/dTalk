//! Private subprocesses for the isolated Linux network lab.
mod client;
use anyhow::{Result, bail, ensure};
use std::net::Ipv4Addr;

const RELAY: &str = "https://192.0.2.1:8443/";
const ADDRESS: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 1);

fn main() -> Result<()> {
    ensure!(
        std::env::var("ROOM_LAB").as_deref() == Ok("isolated"),
        "Start with lab.py"
    );
    match std::env::args().nth(1).as_deref() {
        Some("relay") => serve(),
        Some("peer") => client::run(),
        _ => bail!("Unknown lab role"),
    }
}

/// Trust exactly one ephemeral certificate. No system certificate changes.
#[tokio::main(worker_threads = 2)]
async fn serve() -> Result<()> {
    use iroh_relay::server::{
        CertConfig, QuicConfig, RelayConfig, RelayUrls, Server, ServerConfig, TlsConfig,
    };
    use rustls::pki_types::PrivatePkcs8KeyDer;
    let pair = rcgen::generate_simple_self_signed([ADDRESS.to_string()])?;
    let certificate = pair.cert.der().clone();
    let key = PrivatePkcs8KeyDer::from(pair.signing_key.serialize_der());
    let server_config =
        rustls::ServerConfig::builder_with_provider(iroh_relay::tls::default_provider())
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(vec![certificate.clone()], key.into())?;
    let mut service = RelayConfig::new((ADDRESS, 8080));
    service.tls = Some(TlsConfig::new(
        (ADDRESS, 8443),
        CertConfig::Manual { server_config },
    ));
    service.relay_urls = Some(RelayUrls::new([RELAY.parse()?])?);
    let mut config = ServerConfig::default();
    config.relay = Some(service);
    config.quic = Some(QuicConfig::new((ADDRESS, 7842)));
    let _server = Server::spawn(config).await?;
    println!("{}", serde_json::to_string(certificate.as_ref())?);
    let mut shutdown = String::new();
    std::io::stdin().read_line(&mut shutdown)?;
    Ok(())
}
