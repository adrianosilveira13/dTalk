//! QUIC audio is unordered and lossy. Follow Noise section 11.4: send the
//! explicit message number and remember *authenticated* numbers in a bounded
//! window. A forged or damaged datagram cannot move the window.
use super::{Ciphers, MAX_AUDIO, RANGE, TAG, VOICE};
use anyhow::{Result, ensure};

pub(in crate::transport) struct Datagrams {
    keys: Ciphers,
    next: u64,
    newest: u64,
    seen: u128,
}

#[cfg(test)]
#[tokio::test]
async fn last_sequence_number_cannot_cross_into_video_or_wrap() -> Result<()> {
    let (a, b) = super::tests::sessions().await?;
    let mut tx = Datagrams::new(a.0);
    let mut rx = Datagrams::new(b.0);
    tx.next = RANGE - 1;
    assert_eq!(rx.open(&tx.seal(&[1, 1])?)?.unwrap(), [1, 1]);
    assert!(tx.seal(&[1, 1]).is_err());
    Ok(())
}

impl Datagrams {
    pub(super) fn new(keys: Ciphers) -> Self {
        Self {
            keys,
            next: 0,
            newest: 0,
            seen: 0,
        }
    }

    pub fn seal(&mut self, plain: &[u8]) -> Result<Vec<u8>> {
        ensure!(
            (2..=MAX_AUDIO).contains(&plain.len()) && plain[0] == 1,
            "Invalid voice frame"
        );
        ensure!(self.next < RANGE, "End of protected datagram stream");
        let seq = self.next;
        self.next += 1;
        let mut sealed = vec![0; 8 + plain.len() + TAG];
        sealed[..8].copy_from_slice(&seq.to_be_bytes());
        let n = self
            .keys
            .write_message(VOICE + seq, plain, &mut sealed[8..])?;
        ensure!(n + 8 == sealed.len(), "Invalid protected datagram");
        Ok(sealed)
    }

    pub fn open(&mut self, sealed: &[u8]) -> Result<Option<Vec<u8>>> {
        ensure!(
            (8 + 2 + TAG..=8 + MAX_AUDIO + TAG).contains(&sealed.len()),
            "Invalid datagram length"
        );
        let seq = u64::from_be_bytes(sealed[..8].try_into()?);
        ensure!(seq < RANGE, "Invalid voice number");
        let age = self.newest.saturating_sub(seq);
        if age >= 128 || (seq <= self.newest && self.seen & (1 << age) != 0) {
            return Ok(None);
        }
        let mut plain = vec![0; sealed.len() - 8 - TAG];
        let n = self
            .keys
            .read_message(VOICE + seq, &sealed[8..], &mut plain)?;
        ensure!(n == plain.len() && plain[0] == 1, "Wrong datagram type");
        if seq > self.newest {
            self.seen = self
                .seen
                .checked_shl((seq - self.newest).min(128) as u32)
                .unwrap_or(0);
            self.newest = seq;
        }
        self.seen |= 1 << age;
        Ok(Some(plain))
    }
}
