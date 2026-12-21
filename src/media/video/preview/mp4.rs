//! Put a trailing movie index before its media for non-seekable input.
//! Only change a private, in-memory copy of a simple, unfragmented file.
//! A malformed box or unfamiliar layout leaves the original input intact.
use std::ops::Range;

struct Atom {
    tag: [u8; 4],
    header: usize,
    size: usize,
}

fn atom(bytes: &[u8]) -> Option<Atom> {
    let tag = bytes.get(4..8)?.try_into().ok()?;
    let size = u32::from_be_bytes(bytes[..4].try_into().ok()?);
    let (header, size) = match size {
        0 => return None,
        1 => (
            16,
            usize::try_from(u64::from_be_bytes(bytes.get(8..16)?.try_into().ok()?)).ok()?,
        ),
        _ => (8, size as usize),
    };
    (header <= size && size <= bytes.len()).then_some(Atom { tag, header, size })
}

fn adjust(table: &mut [u8], width: usize, media: &Range<usize>, shift: usize) -> Option<()> {
    let count = u32::from_be_bytes(table.get(4..8)?.try_into().ok()?) as usize;
    let entries = table.get_mut(8..)?;
    if count.checked_mul(width)? != entries.len() {
        return None;
    }
    for slot in entries.chunks_exact_mut(width) {
        let mut bytes = [0u8; 8];
        bytes[8 - width..].copy_from_slice(slot);
        let old = usize::try_from(u64::from_be_bytes(bytes)).ok()?;
        if !media.contains(&old) {
            return None;
        }
        let new = old.checked_add(shift)?;
        if width == 4 && new > u32::MAX as usize {
            return None;
        }
        slot.copy_from_slice(&(new as u64).to_be_bytes()[8 - width..]);
    }
    Some(())
}

fn tables(mut bytes: &mut [u8], depth: usize, media: &Range<usize>, shift: usize) -> Option<bool> {
    // Only descend into the four containers in the ISO BMFF sample table path.
    let path = [b"trak", b"mdia", b"minf", b"stbl"];
    let mut found = false;
    while !bytes.is_empty() {
        let item = atom(bytes)?;
        let (block, rest) = bytes.split_at_mut(item.size);
        let content = &mut block[item.header..];
        if path.get(depth) == Some(&&item.tag) {
            found |= tables(content, depth + 1, media, shift)?;
        } else if depth == path.len() && matches!(&item.tag, b"stco" | b"co64") {
            adjust(
                content,
                if &item.tag == b"stco" { 4 } else { 8 },
                media,
                shift,
            )?;
            found = true;
        } else if matches!(&item.tag, b"cmov" | b"mvex") {
            return None;
        }
        bytes = rest;
    }
    Some(found)
}

pub(super) fn front_index(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut at = 0;
    let mut media = None;
    let mut index = None;
    while at < bytes.len() {
        let item = atom(&bytes[at..])?;
        match &item.tag {
            b"mdat" if media.is_none() => media = Some((at, at + item.header..at + item.size)),
            b"moov" if index.is_none() && media.is_some() => {
                index = Some((at, item.header, item.size))
            }
            b"moov" | b"mdat" | b"moof" | b"sidx" => return None,
            _ => (),
        }
        at += item.size;
    }
    let (start, range) = media?;
    let (offset, header, size) = index?;
    let mut result = Vec::with_capacity(bytes.len());
    result.extend_from_slice(&bytes[..start]);
    result.extend_from_slice(&bytes[offset..offset + size]);
    if !tables(&mut result[start + header..], 0, &range, size)? {
        return None;
    }
    result.extend_from_slice(&bytes[start..offset]);
    result.extend_from_slice(&bytes[offset + size..]);
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wrap(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let n = body.len() + 8;
        [&(n as u32).to_be_bytes()[..], tag, body].concat()
    }
    #[test]
    fn move_only_valid_indexes_without_rewriting_payloads() {
        let content = wrap(b"mdat", b"audio and video");
        let table = wrap(b"stco", &[0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 8, 0, 0, 0, 11]);
        let wide = wrap(b"co64", &[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 12]);
        let mut index = [table, wide].concat();
        for tag in [b"stbl", b"minf", b"mdia", b"trak", b"moov"] {
            index = wrap(tag, &index);
        }
        let input = [&content[..], &index[..]].concat();
        let changed = front_index(&input).unwrap();
        assert_eq!(changed.len(), input.len());
        assert_eq!(&changed[index.len()..], content);
        assert_eq!(changed[59], 8 + index.len() as u8);
        assert_eq!(changed[63], 11 + index.len() as u8);
        assert_eq!(changed[87], 12 + index.len() as u8);
        assert!(front_index(&changed).is_none());
        for n in 0..input.len() {
            assert!(front_index(&input[..n]).is_none());
        }
        for pos in [
            0,
            content.len(),
            content.len() + 8,
            content.len() + 55,
            content.len() + 59,
        ] {
            let mut invalid = input.clone();
            invalid[pos] = 255;
            assert!(front_index(&invalid).is_none());
        }
    }
}
