//! Private IPv4 only. The selected adapter is bound before dialing. Device
//! authentication and record protection are shared with the internet layer.
use super::protected::{self, Carrier, Identity};
use anyhow::Result;
use iroh::PublicKey;
use std::net::{Ipv4Addr, SocketAddrV4};
use tokio::net::{
    TcpSocket, TcpStream,
    tcp::{OwnedReadHalf, OwnedWriteHalf},
};

pub(super) type Reader = protected::Reader<OwnedReadHalf>;
pub(super) type Writer = protected::Writer<OwnedWriteHalf>;

pub(super) async fn dial(ip: Ipv4Addr, addr: SocketAddrV4) -> Result<TcpStream> {
    let socket = TcpSocket::new_v4()?;
    socket.bind(SocketAddrV4::new(ip, 0).into())?;
    Ok(socket.connect(addr.into()).await?)
}

pub(super) async fn establish(
    stream: TcpStream,
    identity: &Identity,
    target: Option<PublicKey>,
) -> Result<(PublicKey, Reader, Writer)> {
    stream.set_nodelay(true)?;
    let (mut reader, mut writer) = stream.into_split();
    let (peer, session) = identity
        .authenticate(
            &mut reader,
            &mut writer,
            Carrier::Tcp,
            target.is_some(),
            target,
        )
        .await?;
    let (rx, tx) = session.ordered(reader, writer);
    Ok((peer, rx, tx))
}

#[cfg(test)]
mod tests {
    use super::super::MAX_FRAME;
    use super::*;
    use iroh::SecretKey;
    const CHUNK: usize = 60_000;
    use tokio::net::TcpListener;
    #[tokio::test]
    async fn pinned_identity_then_fragmented_records() -> Result<()> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let addr = listener.local_addr()?;
        let host = SecretKey::generate();
        let guest = SecretKey::generate();
        let a = Identity::new(host.clone(), host.public());
        let b = Identity::new(guest.clone(), host.public());
        for correct in [false, true] {
            let want = if correct {
                host.public()
            } else {
                SecretKey::generate().public()
            };
            let (a, b) = tokio::join!(
                async { establish(listener.accept().await?.0, &a, None).await },
                async { establish(TcpStream::connect(addr).await?, &b, Some(want)).await }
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
