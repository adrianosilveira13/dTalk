//! Mandatory per-device Noise XX, on both TCP and authenticated QUIC.
//! Only this handshake may construct transport ciphers. A transport must
//! finish it before publishing Event::Opened, including during admission.
//! See docs/network-privacy.md and docs/protocol/transports.md.
mod datagrams;
mod records;
pub(super) use datagrams::Datagrams;
pub(super) use records::{Reader, Writer};

use super::MAX_AUDIO;
use crate::identity::{sign, verify};
use anyhow::{Context, Result, ensure};
use iroh::{PublicKey, SecretKey};
use snow::{Builder, StatelessTransportState};
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

#[cfg(test)]
mod tests;

const PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
#[derive(Debug)]
pub(super) struct Rejected;
impl Rejected {
    /// A peer may shut down as a reconnect opens. Discard the connection
    /// either way. Only report a protection warning for protocol failures.
    pub(super) fn is_failure(error: &anyhow::Error) -> bool {
        use std::io::{Error, ErrorKind};
        error.is::<Self>()
            && !error.downcast_ref::<Error>().is_some_and(|e| {
                matches!(
                    e.kind(),
                    ErrorKind::UnexpectedEof
                        | ErrorKind::ConnectionReset
                        | ErrorKind::ConnectionAborted
                        | ErrorKind::BrokenPipe
                        | ErrorKind::NotConnected
                        | ErrorKind::TimedOut
                )
            })
    }
}
impl std::fmt::Display for Rejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Device protection handshake failed")
    }
}
const PROOF: usize = 32 + 64;
const TAG: usize = 16;
// No extensions or application data until both static keys are authenticated.
const XX_SIZES: [usize; 3] = [32, 32 + 48 + PROOF + TAG, 48 + PROOF + TAG];

// Snow's stateless mode handles ordered records and unordered voice. In each
// direction the top two bits of the nonce belong to a single channel. The
// fourth domain, including the all-ones nonce reserved by Noise, is unused.
const RANGE: u64 = 1 << 62;
const VOICE: u64 = RANGE;
const VIDEO: u64 = RANGE * 2;

#[derive(Clone)]
pub(super) struct Identity {
    pub key: Arc<SecretKey>,
    pub server: PublicKey,
}

#[derive(Clone, Copy)]
pub(super) enum Carrier {
    Tcp,
    Quic,
}

impl Carrier {
    fn prologue(self, server: PublicKey) -> Vec<u8> {
        let label = match self {
            Self::Tcp => b"p2p-room/2/tcp\0".as_slice(),
            Self::Quic => b"p2p-room/2/quic\0",
        };
        [label, server.as_bytes()].concat()
    }
}

/// Keep the device signing key separate from Noise DH keys. As in the libp2p
/// Noise profile, a freshly generated static key is authenticated by the
/// identity key inside each encrypted XX payload. The server and transport
/// are also bound into the Noise transcript before either payload is read.
impl Identity {
    pub fn new(key: SecretKey, server: PublicKey) -> Self {
        Self {
            key: Arc::new(key),
            server,
        }
    }

    fn sign_static(&self, public: &[u8]) -> [u8; PROOF] {
        let mut proof = [0u8; PROOF];
        proof[..32].copy_from_slice(self.key.public().as_bytes());
        proof[32..].copy_from_slice(&sign(&self.key, "noise-xx", public));
        proof
    }

    fn check_static(
        &self,
        expected: Option<PublicKey>,
        remote_static: &[u8],
        payload: &[u8],
    ) -> Result<PublicKey> {
        ensure!(
            payload.len() == PROOF && remote_static.len() == 32,
            "Invalid device proof"
        );
        let peer = PublicKey::from_bytes(payload[..32].try_into()?)?;
        ensure!(
            peer != self.key.public() && expected.is_none_or(|k| k == peer),
            "Unexpected device identity"
        );
        verify(peer, "noise-xx", remote_static, payload[32..].try_into()?)?;
        Ok(peer)
    }

    pub async fn authenticate(
        &self,
        reader: &mut (impl AsyncRead + Unpin),
        writer: &mut (impl AsyncWrite + Unpin),
        carrier: Carrier,
        outgoing: bool,
        expected: Option<PublicKey>,
    ) -> Result<(PublicKey, Session)> {
        ensure!(!outgoing || expected.is_some(), "Missing target identity");
        let prologue = carrier.prologue(self.server);
        let builder = Builder::new(PATTERN.parse()?).prologue(&prologue)?;
        let pair = builder.generate_keypair()?;
        let local = Zeroizing::new(pair.private);
        let proof = self.sign_static(&pair.public);
        let builder = builder.local_private_key(&local)?;
        let mut state = if outgoing {
            builder.build_initiator()?
        } else {
            builder.build_responder()?
        };
        drop(local);
        let mut peer = None;
        let mut buf = [0u8; 256];
        for (i, size) in XX_SIZES.into_iter().enumerate() {
            if state.is_my_turn() {
                let data = if i == 0 { &[][..] } else { &proof };
                let n = state.write_message(data, &mut buf[2..])?;
                ensure!(n == size, "Unexpected XX message length");
                buf[..2].copy_from_slice(&(n as u16).to_be_bytes());
                writer.write_all(&buf[..2 + n]).await?;
            } else {
                let n = usize::from(reader.read_u16().await?);
                ensure!(n == size, "Expected a Manga 2 Noise XX handshake");
                reader.read_exact(&mut buf[..n]).await?;
                let mut payload = [0u8; PROOF];
                let used = state.read_message(&buf[..n], &mut payload)?;
                if i == 0 {
                    ensure!(used == 0, "Unexpected early data");
                } else {
                    peer = Some(self.check_static(
                        expected,
                        state.get_remote_static().context("No remote static key")?,
                        &payload[..used],
                    )?);
                }
            }
        }
        ensure!(state.is_handshake_finished(), "Incomplete XX handshake");
        let peer = peer.context("Missing device proof")?;
        Ok((
            peer,
            Session(Arc::new(state.into_stateless_transport_mode()?)),
        ))
    }
}

type Ciphers = Arc<StatelessTransportState>;

/// These splits consume the session. No channel sender or sequence counter can
/// be cloned or initialized a second time with the same directional key.
pub(super) struct Session(Ciphers);
pub(super) type Stream<R, W> = (Reader<R>, Writer<W>);
pub(super) struct Multiplex<R, W> {
    pub control: Stream<R, W>,
    pub video: Stream<R, W>,
    pub sound: Datagrams,
}
impl Session {
    pub fn ordered<R, W>(self, rx: R, tx: W) -> Stream<R, W> {
        records::stream(self.0, rx, tx, None)
    }

    pub fn multiplex<R, W>(self, control: (W, R), video: (W, R)) -> Multiplex<R, W> {
        Multiplex {
            control: records::stream(self.0.clone(), control.1, control.0, Some(0)),
            video: records::stream(self.0.clone(), video.1, video.0, Some(2)),
            sound: Datagrams::new(self.0),
        }
    }
}
