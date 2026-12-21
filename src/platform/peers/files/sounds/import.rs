//! Local, bounded audio import. Count decoded frames at source rate before
//! resampling. Metadata, including a declared duration, is never authoritative.
use super::*;
use opus1::{Channels, OpusDecoder, SampleRate};
use peer_rooms::soundboard::RATE;
use std::{io::Cursor, ops::Range, sync::Arc};
use symphonia::core::{
    codecs::audio::well_known::{CODEC_ID_OPUS, CODEC_ID_VORBIS},
    common::Limit,
    formats::{TrackType, probe::Hint, well_known::*},
    io::MediaSourceStream,
    meta::MetadataOptions,
};

const MAX_FILE: u64 = 128 * 1024 * 1024;
const TOO_LARGE: &str = "Escolha um arquivo de até 128 MiB.";
const EMPTY: &str = "O arquivo de áudio está vazio. Escolha outro arquivo.";
const FORMAT: &str = "Escolha um áudio MP3, WAV ou OGG (Vorbis ou Opus).";
const DAMAGED: &str = "O áudio está incompleto ou danificado. Escolha outro arquivo.";
const LONG: &str = "Escolha um trecho de até 1:00.";

fn too_long(frames: u64, rate: usize) -> String {
    let ms =
        ((frames.saturating_mul(1000).saturating_add(rate as u64 / 2)) / rate as u64).max(60001);
    let time = format!("{}:{:02}", ms / 60_000, ms / 1000 % 60);
    if ms.is_multiple_of(1000) {
        time
    } else {
        format!("{time},{:03}", ms % 1000)
    }
}

/// Keep the original recording local. Cache short recordings at their native
/// sample rate. For long ones retain the bounded input instead of expanding
/// potentially hours of compressed audio into memory.
pub struct SoundSource {
    pub rate: usize,
    pub frames: usize,
    peaks: Peaks,
    data: Source,
}
enum Source {
    Pcm(Vec<[f32; 2]>),
    File(String, Arc<[u8]>),
}
enum ReadMode {
    Chat,
    Inspect,
    Extract(Range<usize>),
}

struct Decoded {
    rate: usize,
    frames: usize,
    samples: Vec<[f32; 2]>,
    peaks: Peaks,
}

// Retain at most 128 KiB of peaks. Fold adjacent buckets as the
// recording grows, without trusting the duration supplied by tags.
struct Peaks {
    bins: Vec<f32>,
    span: usize,
}
impl Peaks {
    fn add(&mut self, index: usize, stereo: [f32; 2]) {
        const CAPACITY: usize = 32768;
        if index / self.span == CAPACITY {
            for i in 0..CAPACITY / 2 {
                self.bins[i] = self.bins[2 * i].max(self.bins[2 * i + 1]);
            }
            self.bins.truncate(CAPACITY / 2);
            self.span *= 2;
        }
        if index / self.span == self.bins.len() {
            self.bins.push(0.);
        }
        let slot = &mut self.bins[index / self.span];
        *slot = slot.max(stereo[0].abs()).max(stereo[1].abs());
    }
}

impl SoundSource {
    pub fn envelope(&self, range: Range<usize>) -> [f32; 96] {
        let first = range.start / self.peaks.span;
        let last = range.end.div_ceil(self.peaks.span);
        let bins = &self.peaks.bins[first..last];
        let peak = bins.iter().copied().fold(f32::EPSILON, f32::max);
        std::array::from_fn(|n| {
            let start = n * bins.len() / 96;
            let end = ((n + 1) * bins.len()).div_ceil(96);
            let level = bins[start..end].iter().copied().fold(0., f32::max);
            (level / peak).sqrt()
        })
    }

    pub fn initial(&self) -> Range<usize> {
        0..self.frames.min(60 * self.rate)
    }

    /// Select before resampling so no samples outside the selection can
    /// contribute to the filter or the Opus encoder's lookahead.
    pub fn clip(&self, range: Range<usize>) -> Result<Clip> {
        ensure!(
            !range.is_empty() && range.end <= self.frames && range.len() <= 60 * self.rate,
            LONG
        );
        let extracted;
        let samples = match &self.data {
            Source::Pcm(samples) => &samples[range],
            Source::File(extension, bytes) => {
                let expected = range.len();
                extracted = decode(extension, bytes.clone(), ReadMode::Extract(range))?;
                ensure!(
                    extracted.rate == self.rate && extracted.samples.len() == expected,
                    DAMAGED
                );
                &extracted.samples[..]
            }
        };
        Clip::encode(&resample(samples, self.rate)).context("Não foi possível preparar o som.")
    }
}

pub fn import_sound(path: &Path) -> Result<SoundSource> {
    folder::ordinary(path, false)?;
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    ensure!(matches!(extension.as_str(), "mp3" | "ogg" | "wav"), FORMAT);
    let file = fs::File::open(path).context("Não foi possível abrir esse áudio.")?;
    // Reject oversized files before allocating. Bound the read as well in
    // case the file grows between the metadata query and the last frame.
    let len = file.metadata()?.len();
    ensure!(len <= MAX_FILE, TOO_LARGE);
    let mut bytes = Vec::with_capacity(len as usize + 1);
    file.take(MAX_FILE + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_FILE, TOO_LARGE);
    let bytes: Arc<[u8]> = bytes.into();
    let Decoded {
        rate,
        frames,
        samples,
        peaks,
    } = decode(&extension, bytes.clone(), ReadMode::Inspect)?;
    let data = if samples.is_empty() {
        Source::File(extension, bytes)
    } else {
        Source::Pcm(samples)
    };
    Ok(SoundSource {
        rate,
        frames,
        peaks,
        data,
    })
}

/// Decode an explicitly requested chat preview without exposing a path or
/// re-encoding it as a soundboard effect.
pub fn chat_audio(file: &peer_rooms::attachment::File) -> Result<Vec<[i16; 2]>> {
    let extension = file
        .info()
        .name
        .rsplit_once('.')
        .context(FORMAT)?
        .1
        .to_ascii_lowercase();
    let audio = decode(&extension, Arc::from(file.data()), ReadMode::Chat)?;
    Ok(resample(&audio.samples, audio.rate))
}

fn decode(extension: &str, bytes: Arc<[u8]>, mode: ReadMode) -> Result<Decoded> {
    let kind = match extension {
        "mp3" => FORMAT_ID_MP3,
        "ogg" => FORMAT_ID_OGG,
        "wav" => FORMAT_ID_WAVE,
        _ => anyhow::bail!(FORMAT),
    };
    ensure!(!bytes.is_empty(), EMPTY);
    if kind == FORMAT_ID_WAVE {
        ensure!(
            bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WAVE",
            FORMAT
        );
        ensure!(
            8 + u32::from_le_bytes(bytes[4..8].try_into()?) as usize <= bytes.len(),
            DAMAGED
        );
    } else if kind == FORMAT_ID_OGG {
        complete_ogg(&bytes)?;
    }
    let stream = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let meta = MetadataOptions::default()
        .limit_tag_bytes(Limit::Maximum(1024 * 1024))
        .limit_visual_bytes(Limit::Maximum(4 * 1024 * 1024));
    let mut input = symphonia::default::get_probe()
        .probe(
            Hint::new().with_extension(extension),
            stream,
            Default::default(),
            meta,
        )
        .context("Não foi possível ler o áudio. Confira o formato e a integridade do arquivo.")?;
    ensure!(input.format_info().format == kind, FORMAT);
    let track = input.default_track(TrackType::Audio).context(FORMAT)?;
    let id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .context(FORMAT)?;
    let rate = params.sample_rate.context(FORMAT)? as usize;
    let count = params.channels.as_ref().context(FORMAT)?.count();
    ensure!(
        (8000..=192000).contains(&rate) && matches!(count, 1 | 2),
        "Escolha um áudio mono ou estéreo de 8 a 192 kHz."
    );
    let expected = track
        .num_frames
        .filter(|_| kind == FORMAT_ID_WAVE || (kind == FORMAT_ID_MP3 && track.delay.is_some()));
    let mut skip = track.delay.unwrap_or(0) as usize;
    let mut decoder = None;
    let mut opus = None;
    if params.codec == CODEC_ID_OPUS {
        let header = params.extra_data.as_deref().context(DAMAGED)?;
        ensure!(rate == RATE && header.get(18) == Some(&0), FORMAT);
        let mut dec = OpusDecoder::new(
            SampleRate::Hz48000,
            if count == 1 {
                Channels::Mono
            } else {
                Channels::Stereo
            },
        )?;
        dec.set_gain(i16::from_le_bytes([header[16], header[17]]));
        opus = Some(dec);
    } else {
        ensure!(
            kind != FORMAT_ID_OGG || params.codec == CODEC_ID_VORBIS,
            FORMAT
        );
        decoder = Some(
            symphonia::default::get_codecs()
                .make_audio_decoder(params, &Default::default())
                .context(FORMAT)?,
        );
    }
    let mut source = Vec::new();
    let mut total_frames = 0usize;
    let mut peaks = Peaks {
        bins: Vec::new(),
        span: 1,
    };
    let mut samples = Vec::<f32>::new();
    while let Some(packet) = input.next_packet().context(DAMAGED)? {
        ensure!(
            packet.track_id == id && !packet.data.is_empty() && packet.data.len() <= 1024 * 1024,
            DAMAGED
        );
        let data = if let Some(dec) = &mut opus {
            const MAX_PACKET: usize = RATE * 120 / 1000;
            samples.resize(MAX_PACKET * count, 0.);
            let frames = dec
                .decode(&packet.data, MAX_PACKET, &mut samples)
                .context(DAMAGED)?;
            let start = frames.min(skip);
            skip -= start;
            let end = frames
                .checked_sub(packet.trim_end.get() as usize)
                .context(DAMAGED)?;
            samples.get(start * count..end * count).context(DAMAGED)?
        } else {
            let audio = decoder.as_mut().unwrap().decode(&packet).context(DAMAGED)?;
            ensure!(
                audio.spec().rate() as usize == rate && audio.spec().channels().count() == count,
                DAMAGED
            );
            samples.resize(audio.samples_interleaved(), 0.);
            audio.copy_to_slice_interleaved(&mut samples);
            &samples[..]
        };
        let frames = total_frames
            .checked_add(data.len() / count)
            .context(DAMAGED)?;
        if matches!(mode, ReadMode::Chat) && frames > 60 * rate {
            // Count the remaining packet durations without allocating or
            // decoding a second minute. This is only used for the error text.
            let mut total = frames as u64;
            while let Ok(Some(packet)) = input.next_packet() {
                if packet.track_id == id {
                    total = total.saturating_add(packet.dur.get());
                }
            }
            anyhow::bail!("Áudio de {}. {LONG}", too_long(total, rate));
        }
        ensure!(data.iter().all(|v| v.is_finite()), DAMAGED);
        let stereo = |p: &[f32]| [p[0], p[count - 1]];
        match &mode {
            ReadMode::Chat => source.extend(data.chunks_exact(count).map(stereo)),
            ReadMode::Inspect => {
                // 32 MiB of decoded PCM at most, regardless of source rate.
                const CACHE_FRAMES: usize = 4 * 1024 * 1024;
                for (i, p) in data.chunks_exact(count).enumerate() {
                    peaks.add(total_frames + i, stereo(p));
                }
                if frames <= CACHE_FRAMES {
                    source.extend(data.chunks_exact(count).map(stereo));
                } else if total_frames <= CACHE_FRAMES {
                    source = Vec::new();
                }
            }
            ReadMode::Extract(range) => {
                let start = range.start.max(total_frames);
                let end = range.end.min(frames);
                if start < end {
                    let slice = &data[(start - total_frames) * count..(end - total_frames) * count];
                    source.extend(slice.chunks_exact(count).map(stereo));
                }
                if frames >= range.end {
                    // The full immutable input was already validated by Inspect.
                    return Ok(Decoded {
                        rate,
                        frames,
                        samples: source,
                        peaks,
                    });
                }
            }
        }
        total_frames = frames;
    }
    ensure!(
        total_frames > 0 && expected.is_none_or(|n| n == total_frames as u64),
        DAMAGED
    );
    Ok(Decoded {
        rate,
        frames: total_frames,
        samples: source,
        peaks,
    })
}

// Require one complete logical stream. Ignore embedded cover art in tags.
// This also rejects an appended second stream evading the duration check.
fn complete_ogg(mut raw: &[u8]) -> Result<()> {
    let mut next = 0u32;
    let serial = raw.get(14..18).context(DAMAGED)?;
    loop {
        let head = raw.get(..27).context(DAMAGED)?;
        ensure!(
            head.starts_with(b"OggS\0")
                && &head[14..18] == serial
                && u32::from_le_bytes(head[18..22].try_into()?) == next,
            DAMAGED
        );
        next += 1;
        let table = raw.get(27..27 + head[26] as usize).context(DAMAGED)?;
        let len: usize = table.iter().map(|v| *v as usize).sum();
        raw = raw.get(27 + table.len() + len..).context(DAMAGED)?;
        if head[5] & 4 != 0 {
            ensure!(raw.is_empty(), DAMAGED);
            return Ok(());
        }
    }
}

// A phase table avoids per-sample trig. The low-pass cutoff follows the
// smaller Nyquist frequency when converting high-rate recordings.
fn resample(pcm: &[[f32; 2]], rate: usize) -> Vec<[i16; 2]> {
    use std::f32::consts::PI;
    let quantize = |v: f32| (v * 32768.).round() as i16;
    if rate == RATE {
        return pcm.iter().map(|p| p.map(quantize)).collect();
    }
    const TAPS: usize = 48;
    const PHASES: usize = 512;
    let cutoff = (RATE as f32 / rate as f32).min(1.) * 0.96;
    let table: Vec<[f32; TAPS]> = (0..=PHASES)
        .map(|p| {
            let mut k: [f32; TAPS] = std::array::from_fn(|i| {
                let x = i as f32 - (TAPS / 2 - 1) as f32 - p as f32 / PHASES as f32;
                let a = PI * cutoff * x;
                let w = 2. * PI * x / TAPS as f32;
                (if a == 0. { 1. } else { a.sin() / a })
                    * (0.42 + 0.5 * w.cos() + 0.08 * (2. * w).cos())
            });
            let sum: f32 = k.iter().sum();
            k.iter_mut().for_each(|v| *v /= sum);
            k
        })
        .collect();
    let n = ((pcm.len() * RATE + rate / 2) / rate).max(1);
    (0..n)
        .map(|i| {
            let base = i * rate / RATE;
            let phase = (i * rate % RATE * PHASES + RATE / 2) / RATE;
            let mut out = [0.; 2];
            for (j, &w) in table[phase].iter().enumerate() {
                let idx = (base + j).saturating_sub(TAPS / 2 - 1).min(pcm.len() - 1);
                out[0] += w * pcm[idx][0];
                out[1] += w * pcm[idx][1];
            }
            out.map(quantize)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(debug_assertions)]
    #[test]
    fn voice_note_decodes_without_a_path_and_checks_the_container() -> Result<()> {
        let mut bytes = moxim::media::audio::VoiceNote::example();
        let file = peer_rooms::attachment::File::new("note.OGG".into(), bytes.clone())?;
        let pcm = chat_audio(&file)?;
        assert_eq!(pcm.len(), RATE * 6);
        assert!(pcm.iter().any(|v| v[0].unsigned_abs() > 900));
        assert!(pcm.iter().all(|v| v[0] == v[1]));
        assert!(decode("wav", bytes.clone().into(), ReadMode::Chat).is_err());
        bytes.pop();
        assert!(decode("ogg", bytes.into(), ReadMode::Chat).is_err());
        Ok(())
    }

    #[test]
    fn conversion_preserves_both_channels_and_rejects_truncated_containers() {
        for rate in [8000, 22050, 44100, 48000, 96000] {
            let pcm = resample(&vec![[-0.5, 0.25]; rate / 10], rate);
            assert_eq!(pcm.len(), 4800);
            assert!(pcm.iter().all(|p| *p == [-16384, 8192]));
        }
        assert!(complete_ogg(b"OggS").is_err());
    }

    #[test]
    fn import_checks_content_and_allows_long_recordings_without_extending_chat() -> Result<()> {
        let path = std::env::temp_dir().join(format!("manga-sound-{}", moxim::core::random_id()));
        fs::create_dir(&path)?;
        let wav = path.join("teste.wav");
        let empty = fs::File::create(&wav)?;
        assert_eq!(import_sound(&wav).err().unwrap().to_string(), EMPTY);
        empty.set_len(MAX_FILE + 1)?;
        assert_eq!(import_sound(&wav).err().unwrap().to_string(), TOO_LARGE);
        drop(empty);
        let raw = |n: u32| {
            let mut bytes = Vec::from(*b"RIFF");
            bytes.extend((36 + 2 * n).to_le_bytes());
            bytes.extend(b"WAVEfmt ");
            bytes.extend(16u32.to_le_bytes());
            bytes.extend(1u16.to_le_bytes());
            bytes.extend(1u16.to_le_bytes());
            bytes.extend(8000u32.to_le_bytes());
            bytes.extend(16000u32.to_le_bytes());
            bytes.extend(2u16.to_le_bytes());
            bytes.extend(16u16.to_le_bytes());
            bytes.extend(b"data");
            bytes.extend((2 * n).to_le_bytes());
            bytes.resize(44 + 2 * n as usize, 0);
            bytes
        };
        fs::write(&wav, raw(68 * 8000))?;
        let recording = import_sound(&wav)?;
        assert_eq!(recording.frames, 68 * 8000);
        assert_eq!(recording.initial(), 0..60 * 8000);
        assert!(recording.clip(0..recording.frames).is_err());
        assert!(recording.clip(0..0).is_err());
        assert!(recording.clip(68 * 8000..68 * 8000 + 1).is_err());
        assert_eq!(recording.clip(67 * 8000..68 * 8000)?.frames(), RATE as u32);
        for (frames, duration) in [(68 * 8000, "1:08"), (60 * 8000 + 1, "1:00,001")] {
            let error = decode("wav", raw(frames).into(), ReadMode::Chat)
                .err()
                .unwrap();
            assert_eq!(error.to_string(), format!("Áudio de {duration}. {LONG}"));
        }
        fs::write(&wav, raw(2400))?;
        let sound = import_sound(&wav)?;
        assert_eq!(sound.clip(sound.initial())?.frames(), 14_400);
        let wrong = path.join("teste.mp3");
        fs::copy(&wav, &wrong)?;
        assert!(import_sound(&wrong).is_err());
        fs::write(&wav, &raw(3200)[..2000])?;
        assert_eq!(import_sound(&wav).err().unwrap().to_string(), DAMAGED);
        for name in ["bad.ogg", "bad.mp3", "bad.txt", "bad.wav"] {
            let file = path.join(name);
            fs::write(&file, b"bad")?;
            assert!(import_sound(&file).is_err());
        }
        fs::remove_dir_all(&path)?;
        Ok(())
    }

    #[test]
    fn trim_excludes_adjacent_samples_before_resampling() -> Result<()> {
        let rate = 44100;
        let mut samples = vec![[1., -1.]; rate * 2];
        let selection = 12_345..35_790;
        // Distinct, non-periodic boundaries on each channel expose off-by-one
        // errors as well as filtering in samples from outside the selection.
        for (i, frame) in samples[selection.clone()].iter_mut().enumerate() {
            *frame = [
                (i as f32 * 0.031).sin() * 0.5,
                (i as f32 * 0.095).cos() * 0.25,
            ];
        }
        let expected = Clip::encode(&resample(&samples[selection.clone()], rate))?;
        let recording = SoundSource {
            frames: samples.len(),
            rate,
            data: Source::Pcm(samples),
            peaks: Peaks {
                bins: vec![],
                span: 1,
            },
        };
        assert_eq!(recording.clip(selection)?.bytes(), expected.bytes());
        assert_eq!(recording.clip(0..1)?.frames(), 1);
        Ok(())
    }

    #[test]
    fn real_import_boundaries() -> Result<()> {
        let Some(dir) = std::env::var_os("MANGA_TEST_SOUNDS") else {
            return Ok(());
        };
        let dir = PathBuf::from(dir);
        for ext in ["wav", "mp3", "vorbis.ogg", "opus.ogg"] {
            for (seconds, frames) in [
                ("1.25", 60_000),
                ("60", 2_880_000),
                ("60.001", 0),
                ("105", 0),
            ] {
                let file = format!("{seconds}.{ext}");
                let recording = import_sound(&dir.join(&file)).context(file.clone())?;
                if seconds == "105" {
                    assert!(matches!(recording.data, Source::File(..)));
                    let from = recording.rate * 72 + recording.rate / 4;
                    let clip = recording.clip(from..from + recording.rate * 5 / 2)?;
                    assert_eq!(clip.frames(), 120_000);
                    let zoomed = recording.envelope(from..from + recording.rate * 5 / 2);
                    assert!(zoomed.iter().all(|v| (0.0..=1.0).contains(v)));
                    assert!(zoomed.iter().any(|v| *v > 0.9));
                }
                if frames == 0 {
                    ensure!(recording.frames > 60 * recording.rate, "{file} truncated");
                    ensure!(recording.clip(0..recording.frames).is_err());
                    let tail =
                        recording.clip(recording.frames - recording.rate..recording.frames)?;
                    assert_eq!(tail.frames(), RATE as u32);
                    assert!(tail.decode()?.iter().any(|p| p[0] > 1000));
                } else {
                    let clip = recording.clip(recording.initial())?;
                    ensure!(
                        clip.frames() == frames,
                        "{file}: got {} frames",
                        clip.frames()
                    );
                    let pcm = clip.decode()?;
                    assert!(pcm.iter().any(|p| p[0] > 1000));
                }
            }
        }
        Ok(())
    }
}
