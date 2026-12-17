//! Private IPv4 transport. The socket is always bound to the selected adapter.
//! Noise provides fresh traffic keys. Both sides sign this session's handshake
//! hash before any application data, including the enrollment token, is sent.
use super::{MAX_FRAME, check_size};
use crate::identity::{sign, verify};
use anyhow::{Result, ensure};
use iroh::{PublicKey, SecretKey};
use snow::{Builder, StatelessTransportState};
use std::{
    net::{Ipv4Addr, SocketAddrV4},
    sync::Arc,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{
        TcpSocket, TcpStream,
        tcp::{OwnedReadHalf, OwnedWriteHalf},
    },
};

const CHUNK: usize = 60_000;
const PATTERN: &str = "Noise_NN_25519_ChaChaPoly_BLAKE2s";
const PROLOGUE: &[u8] = b"p2p-room/1";

pub(super) struct Reader {
    rx: OwnedReadHalf,
    state: Arc<StatelessTransportState>,
    sequence: u64,
    encrypted: Vec<u8>,
    plain: Vec<u8>,
}
pub(super) struct Writer {
    tx: OwnedWriteHalf,
    state: Arc<StatelessTransportState>,
    sequence: u64,
    buf: Vec<u8>,
}

impl Writer {
    async fn record(&mut self, raw: &[u8]) -> Result<()> {
        let n = self
            .state
            .write_message(self.sequence, raw, &mut self.buf[2..])?;
        self.sequence += 1;
        self.buf[..2].copy_from_slice(&(n as u16).to_be_bytes());
        self.tx.write_all(&self.buf[..n + 2]).await?;
        Ok(())
    }
    pub async fn packet(&mut self, raw: &[u8]) -> Result<()> {
        check_size(raw.len(), raw.first().copied())?;
        let n = raw.len().min(CHUNK - 4);
        self.record(&[&(raw.len() as u32).to_be_bytes()[..], &raw[..n]].concat())
            .await?;
        for chunk in raw[n..].chunks(CHUNK) {
            self.record(chunk).await?;
        }
        Ok(())
    }
}

impl Reader {
    async fn record(&mut self) -> Result<&[u8]> {
        let n = self.rx.read_u16().await? as usize;
        ensure!((17..=CHUNK + 16).contains(&n), "Invalid protected record");
        self.rx.read_exact(&mut self.encrypted[..n]).await?;
        let size = self
            .state
            .read_message(self.sequence, &self.encrypted[..n], &mut self.plain)?;
        self.sequence += 1;
        Ok(&self.plain[..size])
    }
    pub async fn packet(&mut self) -> Result<Vec<u8>> {
        let first = self.record().await?;
        ensure!(first.len() >= 5, "Missing frame header");
        let n = u32::from_be_bytes(first[..4].try_into()?) as usize;
        check_size(n, Some(first[4]))?;
        ensure!(
            n <= MAX_FRAME && first.len() == (n + 4).min(CHUNK),
            "Bad leading fragment"
        );
        let mut frame = Vec::with_capacity(n);
        frame.extend_from_slice(&first[4..]);
        while frame.len() < n {
            let chunk = self.record().await?;
            ensure!(
                chunk.len() == (n - frame.len()).min(CHUNK),
                "Bad continuation"
            );
            frame.extend_from_slice(chunk);
        }
        Ok(frame)
    }
}

pub(super) async fn dial(ip: Ipv4Addr, addr: SocketAddrV4) -> Result<TcpStream> {
    let socket = TcpSocket::new_v4()?;
    socket.bind(SocketAddrV4::new(ip, 0).into())?;
    Ok(socket.connect(addr.into()).await?)
}

pub(super) async fn establish(
    mut stream: TcpStream,
    key: &SecretKey,
    target: Option<PublicKey>,
) -> Result<(PublicKey, Reader, Writer)> {
    stream.set_nodelay(true)?;
    let client = target.is_some();
    let builder = Builder::new(PATTERN.parse()?).prologue(PROLOGUE)?;
    let mut hs = if client {
        builder.build_initiator()?
    } else {
        builder.build_responder()?
    };
    let mut buf = [0; 64];
    for step in 0..2 {
        if hs.is_my_turn() {
            let n = hs.write_message(&[], &mut buf[2..])?;
            buf[..2].copy_from_slice(&(n as u16).to_be_bytes());
            stream.write_all(&buf[..n + 2]).await?;
        } else {
            let n = stream.read_u16().await? as usize;
            ensure!(n == 32 + step * 16, "Bad handshake length");
            stream.read_exact(&mut buf[..n]).await?;
            ensure!(
                hs.read_message(&buf[..n], &mut [0; 64])? == 0,
                "Unexpected handshake data"
            );
        }
    }
    let hash = hs.get_handshake_hash().to_vec();
    let state = Arc::new(hs.into_stateless_transport_mode()?);
    let (rx, tx) = stream.into_split();
    let mut reader = Reader {
        rx,
        state: state.clone(),
        sequence: 0,
        encrypted: vec![0; CHUNK + 16],
        plain: vec![0; CHUNK + 16],
    };
    let mut writer = Writer {
        tx,
        state,
        sequence: 0,
        buf: vec![0; CHUNK + 18],
    };
    let mut peer = None;
    for (initiator, role) in [(false, "lan-responder"), (true, "lan-initiator")] {
        if client == initiator {
            let proof = sign(key, role, &hash);
            writer
                .record(&[key.public().as_bytes().as_slice(), &proof].concat())
                .await?;
        } else {
            let body = reader.record().await?;
            ensure!(body.len() == 96, "Invalid identity");
            let id = PublicKey::from_bytes(body[..32].try_into()?)?;
            ensure!(
                id != key.public() && target.is_none_or(|expected| expected == id),
                "Unexpected device"
            );
            verify(id, role, &hash, body[32..].try_into()?)?;
            peer = Some(id);
        }
    }
    Ok((peer.unwrap(), reader, writer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;
    #[tokio::test]
    async fn pinned_identity_then_fragmented_records() -> Result<()> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let addr = listener.local_addr()?;
        let host = SecretKey::generate();
        let guest = SecretKey::generate();
        for correct in [false, true] {
            let want = if correct {
                host.public()
            } else {
                SecretKey::generate().public()
            };
            let (a, b) = tokio::join!(
                async { establish(listener.accept().await?.0, &host, None).await },
                async { establish(TcpStream::connect(addr).await?, &guest, Some(want)).await }
            );
            if !correct {
                assert!(a.is_err() && b.is_err());
                continue;
            }
            let (peer, mut rx, _) = a?;
            let (other, _, mut tx) = b?;
            assert_eq!((peer, other), (guest.public(), host.public()));
            for size in [12, CHUNK - 4, CHUNK, 2 * CHUNK + 7, MAX_FRAME] {
                let frame = vec![2; size];
                let (a, b) = tokio::join!(tx.packet(&frame), rx.packet());
                a?;
                assert_eq!(b?, frame);
            }
            assert!(tx.packet(&[]).await.is_err());
            assert!(tx.packet(&[10]).await.is_err());
        }
        Ok(())
    }
}
