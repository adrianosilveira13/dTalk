//! Low delay 10 ms Opus frames for mono speech and stereo program sound.
use anyhow::{Result, ensure};
use opus1::{Application, Bitrate, Channels, OpusDecoder, OpusEncoder, SampleRate, packet};
use room_model::{Audio, Id, MAX_PEOPLE};
use std::{collections::VecDeque, num::NonZeroU32, sync::Arc};

const RATE: SampleRate = SampleRate::Hz48000;
const SAMPLES: usize = 480;
const MAX_BYTES: usize = 400;
fn channels(game: bool) -> Channels {
    if game {
        Channels::Stereo
    } else {
        Channels::Mono
    }
}
fn count(game: bool) -> usize {
    if game { SAMPLES * 2 } else { SAMPLES }
}

struct Tracks<T>(VecDeque<((Id, u64), T)>);
impl<T> Default for Tracks<T> {
    fn default() -> Self {
        Self(VecDeque::new())
    }
}
impl<T> Tracks<T> {
    fn track(
        &mut self,
        user: Id,
        stream: u64,
        create: impl FnOnce() -> Result<T>,
    ) -> Result<&mut T> {
        let key = (user, stream);
        if let Some(i) = self.0.iter().position(|(k, _)| *k == key) {
            self.0.swap(0, i);
        } else {
            self.0.truncate(MAX_PEOPLE);
            self.0.push_front((key, create()?));
        }
        Ok(&mut self.0[0].1)
    }
}

#[derive(Default)]
pub struct Codec {
    enc: Tracks<OpusEncoder>,
    dec: Tracks<OpusDecoder>,
}
impl Codec {
    pub fn encode(&mut self, packet: Audio, out: &mut Vec<u8>) -> Result<()> {
        if let Some(data) = packet.opus {
            out.extend_from_slice(&data);
            return Ok(());
        }
        let game = packet.stream != 0;
        let len = count(game);
        ensure!(packet.data.len() == len * 2, "Número de amostras inválido.");
        let encoder = self.enc.track(packet.user, packet.stream, || {
            let mut enc = OpusEncoder::new(RATE, channels(game), Application::RestrictedLowDelay)?;
            enc.set_bitrate(Bitrate::BitsPerSecond(
                NonZeroU32::new(if game { 144_000 } else { 48_000 }).unwrap(),
            ));
            enc.set_vbr(false);
            enc.set_complexity(5)?;
            Ok(enc)
        })?;
        let mut samples = [0i16; SAMPLES * 2];
        for (slot, p) in samples.iter_mut().zip(packet.data.as_chunks::<2>().0) {
            *slot = i16::from_le_bytes(*p);
        }
        let mut buf = [0u8; MAX_BYTES];
        let size = encoder.encode_i16(&samples[..len], SAMPLES, &mut buf)?;
        out.extend_from_slice(&buf[..size]);
        Ok(())
    }
    /// Ask the existing decoder to conceal one missing 10 ms block.
    pub fn conceal(&mut self, user: Id, stream: u64) -> Result<Audio> {
        self.synthesize(user, stream, &[])
    }
    pub(crate) fn validate(body: &[u8]) -> Result<()> {
        ensure!(
            (1..=MAX_BYTES).contains(&body.len()) && packet::nb_samples(body, RATE)? == SAMPLES,
            "Bloco de áudio de internet inválido."
        );
        Ok(())
    }
    pub fn decode(&mut self, user: Id, stream: u64, body: &[u8]) -> Result<Audio> {
        Self::validate(body)?;
        self.synthesize(user, stream, body)
    }

    fn synthesize(&mut self, user: Id, stream: u64, body: &[u8]) -> Result<Audio> {
        let game = stream != 0;
        let decoder = self
            .dec
            .track(user, stream, || Ok(OpusDecoder::new(RATE, channels(game))?))?;
        let mut samples = [0i16; SAMPLES * 2];
        let n = count(game);
        ensure!(
            decoder.decode_i16(body, SAMPLES, &mut samples[..n])? == SAMPLES,
            "Duração de áudio inválida."
        );
        let data = samples[..n]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect::<Vec<_>>()
            .into();
        Ok(Audio {
            user,
            stream,
            data,
            opus: (!body.is_empty()).then(|| Arc::from(body)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opus_voz_jogo_e_encaminhamento() -> Result<()> {
        let mut tx = Codec::default();
        let mut rx = Codec::default();
        for i in 0..65 {
            for stream in [0, 15] {
                let channels = if stream == 0 { 1 } else { 2 };
                let mut pcm = Vec::new();
                for j in 0..SAMPLES {
                    let angle = (i * SAMPLES + j) as f32 * 0.052;
                    pcm.extend(((angle.sin() * 13000.) as i16).to_le_bytes());
                    if channels == 2 {
                        pcm.extend(((angle.cos() * 12000.) as i16).to_le_bytes());
                    }
                }
                let mut coded = Vec::new();
                tx.encode(Audio::pcm(1, stream, pcm.into()), &mut coded)?;
                assert_eq!(coded.len(), if stream == 0 { 60 } else { 180 });
                let audio = rx.decode(1, stream, &coded)?;
                assert_eq!(audio.data.len(), channels * SAMPLES * 2);
                if i > 10 {
                    for ch in 0..channels {
                        let peak = audio
                            .data
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .skip(ch)
                            .step_by(channels)
                            .map(|p| i16::from_le_bytes(*p).unsigned_abs())
                            .max()
                            .unwrap();
                        assert!((3000..26000).contains(&peak), "nível de áudio {peak}");
                    }
                }
                let mut forwarded = Vec::new();
                tx.encode(audio, &mut forwarded)?;
                assert_eq!(coded, forwarded);
            }
        }
        let concealed = rx.conceal(1, 0)?;
        assert_eq!(concealed.data.len(), 960);
        assert!(concealed.opus.is_none());
        assert!(rx.decode(7, 0, &[]).is_err());
        assert!(rx.decode(7, 0, &[0; 600]).is_err());
        Ok(())
    }
}
