//! SHA-256 binary Merkle tree. RFC 6962 leaf and inner-node prefixes.
//! An unpaired last node is promoted unchanged. Levels live on disk, so a
//! multi-terabyte source needs the same transfer buffers as a small file.
use super::{INVALID, PIECE, disk, length, pieces};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

type Hash = [u8; 32];
pub(super) const MAX_PROOF: usize = 32 * (64 - PIECE.trailing_zeros() as usize);
fn leaf(data: &[u8]) -> Hash {
    Sha256::new()
        .chain_update([0])
        .chain_update(data)
        .finalize()
        .into()
}
fn parent(left: Hash, right: Hash) -> Hash {
    Sha256::new()
        .chain_update([1])
        .chain_update(left)
        .chain_update(right)
        .finalize()
        .into()
}
pub(super) fn build(
    mut source: File,
    path: &Path,
    size: u64,
    read: &AtomicU64,
    stop: &AtomicBool,
) -> Result<Hash> {
    let mut count = pieces(size);
    let mut index = BufWriter::with_capacity(128 * 1024, disk::create(path)?);
    let mut data = vec![0; PIECE as usize];
    let mut last = [0; 32];
    for i in 0..count {
        ensure!(!stop.load(Ordering::Relaxed), "Operação cancelada.");
        let piece = &mut data[..length(size, i)];
        source.read_exact(piece)?;
        last = leaf(piece);
        index.write_all(&last)?;
        read.fetch_add(piece.len() as u64, Ordering::Relaxed);
    }
    ensure!(source.read(&mut [0])? == 0, INVALID);
    let mut previous = BufReader::with_capacity(128 * 1024, disk::open(path, false)?);
    while count > 1 {
        index.flush()?;
        for i in (0..count).step_by(2) {
            ensure!(!stop.load(Ordering::Relaxed), "Operação cancelada.");
            previous.read_exact(&mut last)?;
            if i + 1 < count {
                let mut right = [0; 32];
                previous.read_exact(&mut right)?;
                last = parent(last, right);
            }
            index.write_all(&last)?;
        }
        count = count.div_ceil(2);
    }
    index.flush()?;
    index.get_ref().sync_all()?;
    Ok(last)
}

pub(super) fn proof(index: &mut File, size: u64, mut piece: u64) -> Result<Vec<u8>> {
    let mut count = pieces(size);
    ensure!(piece < count, INVALID);
    let mut offset = 0;
    let mut out = Vec::with_capacity(MAX_PROOF);
    while count > 1 {
        let sibling = piece ^ 1;
        if sibling < count {
            index.seek(SeekFrom::Start(32 * (offset + sibling)))?;
            let mut hash = [0; 32];
            index.read_exact(&mut hash)?;
            out.extend(hash);
        }
        piece /= 2;
        offset += count;
        count = count.div_ceil(2);
    }
    Ok(out)
}

/// Never commit a received path into the local index before verifying
/// the full path to the author's signed root, including the piece index.
pub(super) fn check(
    root: Hash,
    size: u64,
    piece: u64,
    data: &[u8],
    proof: &[u8],
    write: Option<&mut File>,
) -> Result<()> {
    let mut count = pieces(size);
    ensure!(
        piece < count
            && data.len() == length(size, piece)
            && proof.len() <= MAX_PROOF
            && proof.len().is_multiple_of(32),
        INVALID
    );
    let mut witnesses = proof.as_chunks::<32>().0.iter();
    let mut hash = leaf(data);
    let mut idx = piece;
    let mut offset = 0;
    let mut updates = Vec::new();
    while count > 1 {
        if write.is_some() {
            updates.push((offset + idx, hash));
        }
        let sibling = idx ^ 1;
        if sibling < count {
            let other = *witnesses.next().ok_or_else(|| anyhow::anyhow!(INVALID))?;
            if write.is_some() {
                updates.push((offset + sibling, other));
            }
            hash = if idx & 1 == 0 {
                parent(hash, other)
            } else {
                parent(other, hash)
            };
        }
        idx /= 2;
        offset += count;
        count = count.div_ceil(2);
    }
    ensure!(witnesses.next().is_none() && hash == root, INVALID);
    if let Some(index) = write {
        for (at, value) in updates {
            index.seek(SeekFrom::Start(at * 32))?;
            index.write_all(&value)?;
        }
    }
    Ok(())
}

/// Re-read from the actual destination before the final rename. Only
/// logarithmically many intermediate digests are retained.
pub(super) fn verify(mut source: File, size: u64, root: Hash, stop: &AtomicBool) -> Result<()> {
    ensure!(source.metadata()?.len() == size, INVALID);
    let mut buf = vec![0; PIECE as usize];
    let mut stack = Vec::new();
    for i in 0..pieces(size) {
        ensure!(!stop.load(Ordering::Relaxed), "Operação cancelada.");
        let data = &mut buf[..length(size, i)];
        source.read_exact(data)?;
        let mut h = leaf(data);
        for _ in 0..i.trailing_ones() {
            h = parent(stack.pop().unwrap(), h);
        }
        stack.push(h);
    }
    let result = stack
        .into_iter()
        .rev()
        .reduce(|right, left| parent(left, right));
    ensure!(result == Some(root) && source.read(&mut [0])? == 0, INVALID);
    Ok(())
}
