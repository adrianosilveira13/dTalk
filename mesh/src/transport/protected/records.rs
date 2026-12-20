//! Ordered streams. Packet lengths and type tags are authenticated along
//! with the content, including when a large frame spans multiple records.
use super::{Ciphers, RANGE, Stream, TAG, VIDEO};
use crate::transport::{DEADLINE, check_size};
use anyhow::{Result, ensure};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    time::timeout,
};
use zeroize::Zeroizing;

const CHUNK: usize = 60_000;

#[cfg(test)]
#[test]
fn lane_counters_cannot_overlap_or_wrap() -> Result<()> {
    for (lane, base) in [(Some(0), 0), (None, 0), (Some(2), VIDEO)] {
        let mut counter = Counter {
            lane,
            next: RANGE - 1,
        };
        assert_eq!(counter.take()?, base + RANGE - 1);
        assert!(counter.take().is_err());
    }
    Ok(())
}

struct Counter {
    lane: Option<u8>,
    next: u64,
}
impl Counter {
    fn take(&mut self) -> Result<u64> {
        ensure!(self.next < RANGE, "End of protected stream");
        let base = if self.lane == Some(2) { VIDEO } else { 0 };
        let nonce = base + self.next;
        self.next += 1;
        Ok(nonce)
    }
    fn check(&self, tag: u8) -> Result<()> {
        ensure!(
            self.lane.is_none_or(|expected| expected == tag),
            "Wrong protected stream"
        );
        Ok(())
    }
}

pub(in crate::transport) struct Reader<R> {
    rx: R,
    keys: Ciphers,
    counter: Counter,
    sealed: Vec<u8>,
    plain: Zeroizing<Vec<u8>>,
}
pub(in crate::transport) struct Writer<W> {
    tx: W,
    keys: Ciphers,
    counter: Counter,
    sealed: Vec<u8>,
    first: Zeroizing<Vec<u8>>,
}

pub(super) fn stream<R, W>(keys: Ciphers, rx: R, tx: W, lane: Option<u8>) -> Stream<R, W> {
    let counter = || Counter { lane, next: 0 };
    (
        Reader {
            rx,
            keys: keys.clone(),
            counter: counter(),
            sealed: vec![0; CHUNK + TAG],
            plain: Zeroizing::new(vec![0; CHUNK]),
        },
        Writer {
            tx,
            keys,
            counter: counter(),
            sealed: vec![0; CHUNK + TAG + 2],
            first: Zeroizing::new(vec![0; CHUNK]),
        },
    )
}

impl<W: AsyncWrite + Unpin> Writer<W> {
    pub async fn packet(&mut self, raw: &[u8]) -> Result<()> {
        check_size(raw.len(), raw.first().copied())?;
        self.counter.check(raw[0])?;
        let prefix = (raw.len() as u32).to_be_bytes();
        let n = raw.len().min(CHUNK - prefix.len());
        self.first[..4].copy_from_slice(&prefix);
        self.first[4..4 + n].copy_from_slice(&raw[..n]);
        for chunk in std::iter::once(&self.first[..4 + n]).chain(raw[n..].chunks(CHUNK)) {
            let written =
                self.keys
                    .write_message(self.counter.take()?, chunk, &mut self.sealed[2..])?;
            self.sealed[..2].copy_from_slice(&(written as u16).to_be_bytes());
            self.tx.write_all(&self.sealed[..written + 2]).await?;
        }
        Ok(())
    }
}

impl<R: AsyncRead + Unpin> Reader<R> {
    async fn record(&mut self) -> Result<usize> {
        let n = usize::from(self.rx.read_u16().await?);
        ensure!(
            (TAG + 1..=CHUNK + TAG).contains(&n),
            "Invalid protected record length"
        );
        timeout(DEADLINE, self.rx.read_exact(&mut self.sealed[..n])).await??;
        Ok(self
            .keys
            .read_message(self.counter.take()?, &self.sealed[..n], &mut self.plain)?)
    }
    pub async fn packet(&mut self) -> Result<Vec<u8>> {
        let count = self.record().await?;
        ensure!(count >= 6, "Missing protected packet header");
        let size = u32::from_be_bytes(self.plain[..4].try_into()?) as usize;
        let tag = self.plain[4];
        self.counter.check(tag)?;
        check_size(size, Some(tag))?;
        ensure!(count == CHUNK.min(size + 4), "Invalid leading record");
        let mut packet = Vec::with_capacity(size);
        packet.extend_from_slice(&self.plain[4..count]);
        while packet.len() < size {
            let count = timeout(DEADLINE, self.record()).await??;
            ensure!(
                count == CHUNK.min(size - packet.len()),
                "Invalid continuation"
            );
            packet.extend_from_slice(&self.plain[..count]);
        }
        Ok(packet)
    }
}
