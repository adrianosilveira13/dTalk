//! H.264-in-FLV bounds checked before decoding or forwarding.
use anyhow::{Result, ensure};
use room_model::Video;
use std::{io::Read, sync::Arc};
pub const MAX_INIT: usize = 65536;
pub const MAX_PACKET: usize = 2 * 1024 * 1024;
pub fn u24(v: &[u8]) -> usize {
    usize::from(v[0]) << 16 | usize::from(v[1]) << 8 | usize::from(v[2])
}

pub fn valid(v: &Video) -> bool {
    let t = &v.frame;
    if t.len() < 20
        || t.len() + v.init.len() + 17 > MAX_PACKET
        || t[0] != 9
        || t[12] != 1
        || t[11] & 0xf != 7
        || (t[11] >> 4 == 1) != v.key
        || u24(&t[1..4]) + 15 != t.len()
        || t[t.len() - 4..] != ((t.len() - 4) as u32).to_be_bytes()
    {
        return false;
    }
    if !v.key {
        return v.init.is_empty();
    }
    if v.init.len() < 33
        || v.init.len() > MAX_INIT
        || !v.init.starts_with(b"FLV\x01\x01\0\0\0\x09\0\0\0\0")
    {
        return false;
    }
    let mut tags = &v.init[13..];
    let mut avc = false;
    while tags.len() >= 15 {
        let size = u24(&tags[1..4]) + 15;
        if size > tags.len() || tags[size - 4..size] != ((size - 4) as u32).to_be_bytes() {
            return false;
        }
        match tags[0] {
            18 => {}
            9 if size >= 20 && tags[11] & 15 == 7 && tags[12] == 0 => avc = true,
            _ => return false,
        }
        tags = &tags[size..];
    }
    avc && tags.is_empty()
}

/// Streaming AVC demultiplexer. Repeats the configuration on every keyframe.
pub struct Reader<R> {
    input: R,
    stream: u64,
    header: Vec<u8>,
    config: Arc<[u8]>,
}
impl<R: Read> Reader<R> {
    pub fn open(mut input: R, stream: u64) -> Result<Self> {
        let mut header = vec![0u8; 13];
        input.read_exact(&mut header)?;
        ensure!(
            &header == b"FLV\x01\x01\0\0\0\x09\0\0\0\0",
            "Formato de vídeo inesperado"
        );
        Ok(Self {
            input,
            stream,
            header,
            config: Arc::from([]),
        })
    }

    pub fn read_frame(&mut self) -> Result<Video> {
        loop {
            let mut head = [0u8; 11];
            self.input.read_exact(&mut head)?;
            let n = u24(&head[1..4]);
            ensure!(n > 1 && n + 15 < MAX_PACKET, "Tamanho de quadro inválido");
            let mut tag = vec![0u8; n + 15];
            tag[..11].copy_from_slice(&head);
            self.input.read_exact(&mut tag[11..])?;
            match tag[0] {
                18 => {
                    ensure!(
                        self.header.len() + tag.len() < MAX_INIT,
                        "Metadados inválidos"
                    );
                    self.header.extend(tag);
                }
                9 if tag[12] == 0 => {
                    ensure!(
                        self.header.len() + tag.len() < MAX_INIT,
                        "Configuração AVC inválida"
                    );
                    self.config = Arc::from([&self.header[..], &tag[..]].concat());
                }
                9 if tag[12] == 1 => {
                    let key = tag[11] >> 4 == 1;
                    let frame = Video {
                        stream: self.stream,
                        key,
                        init: if key {
                            self.config.clone()
                        } else {
                            Arc::from([])
                        },
                        frame: Arc::from(tag),
                    };
                    ensure!(valid(&frame), "Formato AVC inválido");
                    return Ok(frame);
                }
                _ => continue,
            }
        }
    }
}
