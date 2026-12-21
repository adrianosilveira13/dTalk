//! Explicit, local-only playback for small chat attachments. Give the child
//! the verified bytes on stdin. No file name, URL or output path comes from
//! chat. Keep a bounded set of compressed frames for pause and seeking.
mod mp4;
use super::*;
use image::{ImageFormat, ImageReader, Limits, RgbImage};
use peer_rooms::{attachment::File, soundboard::RATE};
use std::{io::Cursor, ops::Range, sync::atomic::AtomicBool, time::Duration};

pub const FPS: usize = 24;
const SECONDS: usize = 60;
const MAX_FRAMES: usize = SECONDS * FPS;
const MAX_VIDEO: usize = 48 * 1024 * 1024;
const MAX_AUDIO: usize = SECONDS * RATE * 4;
const UNAVAILABLE: &str = "Prévia de vídeo indisponível.";

pub fn supported(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        ["mp4", "m4v", "mov", "webm", "mkv"]
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    })
}

fn demuxer(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        return Some("matroska");
    }
    if matches!(bytes.get(4..8), Some(b"ftyp" | b"wide" | b"moov" | b"free")) {
        return Some("mov");
    }
    None
}

fn command(path: &Path, kind: &str, audio: bool) -> Command {
    let mut cmd = Command::new(path);
    cmd.env_remove("FFREPORT").args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-xerror",
        "-max_alloc",
        "67108864",
        "-filter_threads",
        "1",
        "-protocol_whitelist",
        "pipe",
        "-max_streams",
        "16",
        "-codec_whitelist",
        "h264,aac,vp8,vp9,opus,vorbis,hevc,mp3,mjpeg,mpeg4,pcm_s16le",
        "-analyzeduration",
        "3000000",
        "-threads",
        "2",
        "-max_pixels",
        "9437184",
        "-f",
        kind,
    ]);
    if kind == "mov" {
        cmd.args(["-enable_drefs", "0", "-use_absolute_path", "0"]);
    }
    cmd.args([
        "-i",
        "pipe:0",
        "-map_metadata",
        "-1",
        "-sn",
        "-dn",
        "-t",
        &SECONDS.to_string(),
    ]);
    if audio {
        cmd.args([
            "-map",
            "0:a:0",
            "-vn",
            "-c:a",
            "pcm_s16le",
            "-ar",
            &RATE.to_string(),
            "-ac",
            "2",
            "-f",
            "s16le",
        ]);
    } else {
        cmd.args(["-map","0:V:0","-an","-vf",
            &format!(r"fps={FPS},scale=w=min(768\,iw):h=min(432\,ih):force_original_aspect_ratio=decrease:force_divisible_by=2:reset_sar=1"),
            "-frames:v",&MAX_FRAMES.to_string(),"-c:v","mjpeg","-threads:v","1","-pix_fmt","yuvj420p","-q:v","5","-f","mjpeg"]);
    }
    cmd.arg("pipe:1");
    cmd
}

/// Both pipes may block. Drain stdout independently, and keep the child
/// guard in the supervisor so it can close both pipes on timeout or cancel.
fn run(command: Command, input: &[u8], limit: usize, cancel: &AtomicBool) -> Result<Vec<u8>> {
    ensure!(!cancel.load(Ordering::Acquire), UNAVAILABLE);
    let mut guard = ChildGuard::spawn(command, true)?;
    let mut stdin = guard.process.stdin.take().context(UNAVAILABLE)?;
    let mut stdout = guard.process.stdout.take().context(UNAVAILABLE)?;
    let at = Instant::now();
    thread::scope(|scope| {
        scope.spawn(move || {
            let _ = stdin.write_all(input);
        });
        let reader = scope.spawn(move || -> Result<Vec<u8>> {
            let mut out = Vec::new();
            let mut buf = [0; 64 * 1024];
            loop {
                let n = stdout.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                ensure!(out.len() + n <= limit, UNAVAILABLE);
                if out.len() + n > out.capacity() {
                    out.try_reserve_exact((1024 * 1024).min(limit - out.len()))?;
                }
                out.extend_from_slice(&buf[..n]);
            }
            Ok(out)
        });
        // Move ownership into the scope so early returns cannot wait for a
        // blocked pipe before killing the process.
        let mut child = guard;
        loop {
            ensure!(
                !cancel.load(Ordering::Acquire) && at.elapsed() < Duration::from_secs(18),
                UNAVAILABLE
            );
            if let Some(status) = child.process.try_wait()? {
                ensure!(status.success(), UNAVAILABLE);
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        reader.join().map_err(|_| anyhow::anyhow!(UNAVAILABLE))?
    })
}

struct Frames {
    encoded: Vec<u8>,
    spans: Vec<Range<usize>>,
}

impl Frames {
    fn parse(encoded: Vec<u8>) -> Result<Self> {
        // Each image was just encoded by our own fixed MJPEG output.
        let mut spans = vec![];
        let mut start = 0;
        while start < encoded.len() {
            let tail = &encoded[start..];
            ensure!(
                spans.len() < MAX_FRAMES && tail.starts_with(&[255, 216]),
                UNAVAILABLE
            );
            let len = tail
                .windows(2)
                .position(|pair| pair == [255, 217])
                .context(UNAVAILABLE)?
                + 2;
            ensure!(len <= 2 * 1024 * 1024, UNAVAILABLE);
            spans.push(start..start + len);
            start += len;
        }
        ensure!(!spans.is_empty(), UNAVAILABLE);
        Ok(Self { encoded, spans })
    }
    fn decode(&self, index: usize) -> Result<RgbImage> {
        let span = self.spans.get(index).context(UNAVAILABLE)?;
        let mut reader =
            ImageReader::with_format(Cursor::new(&self.encoded[span.clone()]), ImageFormat::Jpeg);
        let mut limits = Limits::default();
        limits.max_alloc = Some(8 * 1024 * 1024);
        limits.max_image_width = Some(768);
        limits.max_image_height = Some(432);
        reader.limits(limits);
        Ok(reader.decode()?.into_rgb8())
    }
}

pub struct Movie {
    pub frames: usize,
    pub samples: Vec<[i16; 2]>,
    requests: Sender<usize>,
    images: Receiver<(usize, RgbImage)>,
}
impl Movie {
    pub fn request(&self, index: usize) {
        let _ = self.requests.try_send(index.min(self.frames - 1));
    }
    pub fn image(&self) -> Option<(usize, RgbImage)> {
        self.images.try_recv().ok()
    }
    fn open(file: File, cancel: &AtomicBool) -> Result<Self> {
        ensure!(supported(&file.info().name), UNAVAILABLE);
        let kind = demuxer(file.data()).context(UNAVAILABLE)?;
        let path = ffmpeg().context(UNAVAILABLE)?;
        let moved = if kind == "mov" {
            mp4::front_index(file.data())
        } else {
            None
        };
        let input = moved.as_deref().unwrap_or(file.data());
        let frames = Frames::parse(run(command(&path, kind, false), input, MAX_VIDEO, cancel)?)?;
        let first = frames.decode(0)?;
        let audio = run(command(&path, kind, true), input, MAX_AUDIO, cancel).unwrap_or_default();
        ensure!(!cancel.load(Ordering::Acquire), UNAVAILABLE);
        let length = frames.spans.len();
        let samples = audio
            .as_chunks::<4>()
            .0
            .iter()
            .take(length * RATE / FPS)
            .map(|s| {
                [
                    i16::from_le_bytes([s[0], s[1]]),
                    i16::from_le_bytes([s[2], s[3]]),
                ]
            })
            .collect();
        let (requests, rx) = bounded(1);
        let (tx, images) = bounded(1);
        tx.send((0, first))
            .map_err(|_| anyhow::anyhow!(UNAVAILABLE))?;
        thread::Builder::new()
            .name("chat-frames".into())
            .spawn(move || {
                while let Ok(index) = rx.recv() {
                    let Ok(frame) = frames.decode(index) else {
                        break;
                    };
                    if tx.send((index, frame)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            frames: length,
            samples,
            requests,
            images,
        })
    }
}

pub struct Load {
    result: Receiver<Result<Movie>>,
    cancel: Arc<AtomicBool>,
}
impl Load {
    pub fn start(file: File) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, result) = bounded(1);
        let _ = thread::Builder::new()
            .name("chat-movie".into())
            .spawn(move || {
                let _ = tx.send(Movie::open(file, &stop));
            });
        Self { result, cancel }
    }
    pub fn poll(&self) -> Option<Result<Movie>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(crossbeam_channel::TryRecvError::Empty) => None,
            Err(crossbeam_channel::TryRecvError::Disconnected) => {
                Some(Err(anyhow::anyhow!(UNAVAILABLE)))
            }
        }
    }
}
impl Drop for Load {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn screen_input_and_bound_every_dimension() {
        assert!(demuxer(b"#EXTM3U\nhttps://example.org").is_none());
        assert!(demuxer(b"not an attachment").is_none());
        assert!(supported("short.WEBM"));
        assert!(!supported("short.mov.exe"));
        assert!(Frames::parse(Vec::new()).is_err());
        assert!(Frames::parse(vec![255, 216, 0, 1, 255]).is_err());
        assert!(Frames::parse([255, 216, 255, 217].repeat(MAX_FRAMES + 1)).is_err());
        let frames = Frames::parse(vec![255, 216, 255, 217]).unwrap();
        assert!(frames.decode(0).is_err());
        assert!(frames.decode(1).is_err());
    }
    #[test]
    #[ignore = "requires local FFmpeg with the chat preview formats"]
    fn video_can_be_cancelled_and_seeked_without_writing_a_file() -> Result<()> {
        let file = File::new(
            "clip.mp4".to_string(),
            include_bytes!("../../../tests/data/chat.mp4").to_vec(),
        )?;
        assert!(Movie::open(file.clone(), &AtomicBool::new(true)).is_err());
        let mut crop = Movie::open(file, &AtomicBool::new(false))?;
        assert_eq!(crop.frames, 5 * FPS);
        assert!((4 * RATE..=5 * RATE).contains(&crop.samples.len()));
        assert!(crop.samples.iter().any(|s| s[0] != 0));
        let (index, first) = crop.image().unwrap();
        assert_eq!(index, 0);
        assert_eq!(first.dimensions(), (240, 136));
        crop.samples.clear();
        for destination in [crop.frames - 1, 3, 61, 0] {
            crop.request(destination);
            let (which, frame) = crop.images.recv_timeout(Duration::from_secs(2))?;
            assert_eq!(which, destination);
            assert_eq!(frame == first, which == 0);
        }
        let bad = File::new("invalid.mov".into(), b"0000ftypcorrupt".to_vec())?;
        assert!(Movie::open(bad, &AtomicBool::new(false)).is_err());
        Ok(())
    }
}
