//! One bounded representation for local storage and requested previews.
//! Never pass an uploaded container, metadata, or a path to another participant.
use crate::identity::digest;
use anyhow::{Result, ensure};
use opus1::{Application, Bitrate, Channels, OpusDecoder, OpusEncoder, SampleRate, packet};
use std::{num::NonZeroU32, sync::Arc};

pub const RATE: usize = 48_000;
pub const MAX_FRAMES: usize = RATE * 60;
const FRAME: usize = 960;
const SKIP: usize = 312;
const PACKET: usize = 240;
const HZ: SampleRate = SampleRate::Hz48000;

#[derive(Clone)]
pub struct Clip {
    bytes: Arc<[u8]>,
    frames: u32,
    sha256: [u8; 32],
}

pub(crate) fn size(frames: u32) -> Result<usize> {
    ensure!(
        (1..=MAX_FRAMES).contains(&(frames as usize)),
        "O som deve ter até 1 minuto."
    );
    Ok(4 + (frames as usize + SKIP).div_ceil(FRAME) * PACKET)
}

impl Clip {
    /// Encode 48 kHz interleaved stereo. The final packet includes the
    /// encoder's lookahead so trimming never loses the end of the clip.
    pub fn encode(samples: &[[i16; 2]]) -> Result<Self> {
        let frames = u32::try_from(samples.len())?;
        let len = size(frames)?;
        let mut enc = OpusEncoder::new(HZ, Channels::Stereo, Application::Audio)?;
        enc.set_vbr(false);
        enc.set_bitrate(Bitrate::BitsPerSecond(NonZeroU32::new(96_000).unwrap()));
        enc.set_complexity(6)?;
        ensure!(enc.lookahead() == SKIP, "Atraso de áudio incompatível.");
        let mut data = vec![0; len];
        data[..4].copy_from_slice(&frames.to_le_bytes());
        for (n, block) in data[4..].as_chunks_mut::<PACKET>().0.iter_mut().enumerate() {
            let start = (n * FRAME).min(samples.len());
            let end = (start + FRAME).min(samples.len());
            let mut tail = [[0; 2]; FRAME];
            let input = if end - start == FRAME {
                &samples[start..end]
            } else {
                tail[..end - start].copy_from_slice(&samples[start..end]);
                &tail
            };
            ensure!(
                enc.encode_i16(input.as_flattened(), FRAME, block)? == PACKET,
                "Falha ao preparar o som."
            );
        }
        Self::from_bytes(data)
    }

    /// Validate framing before opening a decoder. Check the digest against
    /// the current signed catalog entry before exposing a received clip.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self> {
        ensure!(bytes.len() >= 4, "Áudio incompleto.");
        let frames = u32::from_le_bytes(bytes[..4].try_into()?);
        ensure!(size(frames)? == bytes.len(), "Tamanho de áudio inválido.");
        for block in bytes[4..].as_chunks::<PACKET>().0 {
            ensure!(
                packet::nb_samples(block, HZ)? == FRAME,
                "Duração de pacote inválida."
            );
        }
        Ok(Self {
            frames,
            sha256: digest(&bytes),
            bytes: bytes.into(),
        })
    }

    /// Decode off the audio thread. A caller may render these samples locally
    /// only in response to its own user's explicit request.
    pub fn decode(&self) -> Result<Vec<[i16; 2]>> {
        let mut decoder = OpusDecoder::new(HZ, Channels::Stereo)?;
        let mut samples = Vec::with_capacity(self.frames as usize);
        for (index, data) in self.bytes[4..].as_chunks::<PACKET>().0.iter().enumerate() {
            let mut pcm = [[0; 2]; FRAME];
            ensure!(
                decoder.decode_i16(data, FRAME, pcm.as_flattened_mut())? == FRAME,
                "Erro ao ler o som."
            );
            let from = if index == 0 { SKIP } else { 0 };
            let n = (self.frames as usize - samples.len()).min(FRAME - from);
            samples.extend_from_slice(&pcm[from..from + n]);
        }
        Ok(samples)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn frames(&self) -> u32 {
        self.frames
    }
    pub fn sha256(&self) -> [u8; 32] {
        self.sha256
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_minute_and_partial_packet_preserve_length_and_both_channels() -> Result<()> {
        assert_eq!(size(MAX_FRAMES as u32)?, 720_244);
        assert!(size(MAX_FRAMES as u32 + 1).is_err());
        assert!(Clip::encode(&[]).is_err());
        for count in [1, 648, 649, 960, 961, 48111] {
            let source: Vec<_> = (0..count)
                .map(|i| {
                    [
                        ((i as f32 * 0.042).sin() * 12000.) as i16,
                        ((i as f32 * 0.11).sin() * 8000.) as i16,
                    ]
                })
                .collect();
            let clip = Clip::encode(&source)?;
            let decoded = clip.decode()?;
            assert_eq!(decoded.len(), count);
            if count > 960 {
                for ch in 0..2 {
                    let cross: f64 = source
                        .iter()
                        .zip(&decoded)
                        .map(|(a, b)| f64::from(a[ch]) * f64::from(b[ch]))
                        .sum();
                    assert!(cross > 1e6 * count as f64);
                }
            }
            let mut raw = clip.bytes().to_vec();
            raw.pop();
            assert!(Clip::from_bytes(raw).is_err());
        }
        Ok(())
    }
}
