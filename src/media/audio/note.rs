//! Explicit, bounded recording for a chat draft. Capture is independent
//! of the voice transport and takes the same exclusive lock as a mic test.
use super::*;
use ogg::writing::{PacketWriteEndInfo::*, PacketWriter};
use opus1::{Application, Bitrate, Channels, OpusEncoder, SampleRate};
use std::{
    num::NonZeroU32,
    sync::atomic::{AtomicU32, AtomicUsize},
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const LIMIT: usize = 60 * RATE;
const SHORT: &str = "Amostra curta demais. Tente falar por alguns segundos.";
const INPUT: &str = "Confira a entrada e as permissões do sistema.";
const BUSY: &str = "Silencie o microfone da chamada antes de gravar.";
const FAILED: &str = "Não foi possível preparar o áudio.";
type Output = Result<Vec<u8>, &'static str>;

#[derive(Default)]
struct Control {
    stop: AtomicBool,
    discard: AtomicBool,
    frames: AtomicUsize,
    peak: AtomicU32,
}

pub struct VoiceNote {
    control: Arc<Control>,
    result: Receiver<Output>,
}
impl VoiceNote {
    pub fn start(device: String, volume: f32, settings: Processing, reference: Reference) -> Self {
        let (tx, result) = bounded(1);
        let control = Arc::new(Control::default());
        let state = control.clone();
        let _ = thread::Builder::new()
            .name("voice-note".into())
            .spawn(move || {
                let result = capture(&state, device, bounded_gain(volume), settings, reference);
                let _ = tx.send(result);
            });
        Self { control, result }
    }
    pub fn finish(&self) {
        self.control.stop.store(true, Ordering::Release);
    }
    pub fn progress(&self) -> (f32, f32) {
        let seconds = self.control.frames.load(Ordering::Relaxed) as f32 / RATE as f32;
        let peak = f32::from_bits(self.control.peak.swap(0, Ordering::Relaxed));
        (seconds, peak)
    }
    pub fn poll(&self) -> Option<Output> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(crossbeam_channel::TryRecvError::Empty) => None,
            Err(crossbeam_channel::TryRecvError::Disconnected) => Some(Err(FAILED)),
        }
    }
    #[cfg(debug_assertions)]
    pub fn example() -> Vec<u8> {
        let samples: Vec<_> = (0..RATE * 6)
            .map(|n| {
                let phase = n as f32 * std::f32::consts::TAU;
                (4000. * (phase / 120.).sin() * (phase / 44000.).sin()) as i16
            })
            .collect();
        encode(&samples).unwrap()
    }
}

impl Drop for VoiceNote {
    fn drop(&mut self) {
        self.control.discard.store(true, Ordering::Release);
        self.finish();
    }
}

fn capture(
    state: &Control,
    device: String,
    gain: f32,
    settings: Processing,
    reference: Reference,
) -> Output {
    let mut pcm = Zeroizing::new(Vec::<i16>::with_capacity(LIMIT));
    {
        let _access = MIC_ACCESS
            .try_write_for(Duration::from_millis(200))
            .ok_or(BUSY)?;
        let until = Instant::now() + Duration::from_secs(60);
        let active = || {
            !state.stop.load(Ordering::Acquire)
                && state.frames.load(Ordering::Relaxed) < LIMIT
                && Instant::now() < until
        };
        let source = Input::Mic(device, VoiceControl::new(settings, reference));
        record(source, active, |block, _| {
            let mut peak = 0f32;
            for &sample in block.iter().take(LIMIT - pcm.len()) {
                let v = (sample * gain).clamp(-1., 1.);
                peak = peak.max(v.abs());
                pcm.push((v * 32767.).round() as i16);
            }
            state.peak.fetch_max(peak.to_bits(), Ordering::Relaxed);
            state.frames.store(pcm.len(), Ordering::Relaxed);
        })
        .map_err(|_| INPUT)?;
    }
    if state.discard.load(Ordering::Acquire) || pcm.len() < RATE / 4 {
        return Err(SHORT);
    }
    encode(&pcm).map_err(|_| FAILED)
}

// A standard mono Ogg Opus file with no path, machine or user tags.
// Account for encoder delay, and trim the final page to the exact input.
fn encode(pcm: &[i16]) -> Result<Vec<u8>> {
    ensure!((RATE / 4..=LIMIT).contains(&pcm.len()), SHORT);
    const FRAME: usize = 960;
    let mut encoder = OpusEncoder::new(SampleRate::Hz48000, Channels::Mono, Application::Audio)?;
    encoder.set_bitrate(Bitrate::BitsPerSecond(NonZeroU32::new(48000).unwrap()));
    encoder.set_complexity(5)?;
    let skip = encoder.lookahead();
    let mut head = b"OpusHead\x01\x01".to_vec();
    head.extend_from_slice(&u16::try_from(skip)?.to_le_bytes());
    head.extend_from_slice(&(RATE as u32).to_le_bytes());
    head.extend_from_slice(&[0, 0, 0]);
    let mut stream = PacketWriter::new(Vec::new());
    let serial = crate::core::random_id() as u32;
    stream.write_packet(head, serial, EndPage, 0)?;
    stream.write_packet(&b"OpusTags\x05\0\0\0Manga\0\0\0\0"[..], serial, EndPage, 0)?;
    let total = pcm.len() + skip;
    for start in (0..total).step_by(FRAME) {
        let mut samples = [0; FRAME];
        let len = pcm.len().saturating_sub(start).min(FRAME);
        if len > 0 {
            samples[..len].copy_from_slice(&pcm[start..start + len]);
        }
        let mut bytes = vec![0; 1275];
        let size = encoder.encode_i16(&samples, FRAME, &mut bytes)?;
        bytes.truncate(size);
        let end = (start + FRAME).min(total);
        let flag = if end == total {
            EndStream
        } else if end.is_multiple_of(RATE) {
            EndPage
        } else {
            NormalPacket
        };
        stream.write_packet(bytes, serial, flag, end as u64)?;
    }
    Ok(stream.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn standard_voice_notes_account_for_pre_skip_and_trim() -> Result<()> {
        use ogg::reading::PacketReader;
        for frames in [RATE / 4, RATE + 317, RATE * 2] {
            let pcm = vec![1000i16; frames];
            let bytes = encode(&pcm)?;
            let mut reader = PacketReader::new(std::io::Cursor::new(bytes));
            let head = reader.read_packet()?.unwrap();
            assert!(head.data.starts_with(b"OpusHead\x01\x01"));
            let skip = u16::from_le_bytes(head.data[10..12].try_into()?) as u64;
            assert_eq!(
                reader.read_packet()?.unwrap().data,
                &b"OpusTags\x05\0\0\0Manga\0\0\0\0"[..]
            );
            let mut n = 0;
            while let Some(packet) = reader.read_packet()? {
                n += 1;
                if packet.last_in_stream() {
                    assert_eq!(packet.absgp_page() - skip, frames as u64);
                    assert_eq!(n, (frames + skip as usize).div_ceil(960));
                }
            }
            assert!(n > 0);
        }
        assert!(encode(&[0; 400]).is_err());
        assert!(encode(&vec![0; LIMIT + 1]).is_err());
        Ok(())
    }
    #[test]
    fn cancelled_voice_note_does_not_prepare_a_draft() {
        let state = Control::default();
        state.stop.store(true, Ordering::Relaxed);
        state.discard.store(true, Ordering::Relaxed);
        let _exclusive = TEST_CALLS.write();
        let output = capture(
            &state,
            "moxim-test-tone".into(),
            1.,
            Processing::DIRECT,
            Reference::default(),
        );
        assert_eq!(output, Err(SHORT));
    }
}
