//! The portal passes one PipeWire connection to GStreamer over stdin.
//! Only the selected node reaches FFmpeg. No screen pixels are saved to disk.
use super::*;
use crate::media::sources::Grant;
use std::time::Duration;
use tokio::sync::oneshot;

fn source(grant: &Grant) -> Result<Command> {
    let mut pipe = Command::new("gst-launch-1.0");
    pipe.stdin(Stdio::from(grant.remote()?));
    pipe.args([
        "-q",
        "pipewiresrc",
        "fd=0",
        "do-timestamp=true",
        "keepalive-time=100",
    ]);
    if let Some(serial) = grant.serial {
        pipe.arg(format!("target-object={serial}"));
    } else {
        pipe.arg(format!("path={}", grant.node));
    }
    Ok(pipe)
}

pub(super) fn connect(grant: &Grant, quality: Quality, ffmpeg: &mut Command) -> Result<ChildGuard> {
    convert(source(grant)?, quality, ffmpeg)
}

/// Exactly one local frame, on a separate portal connection from the encoder.
/// Dropping the receiver cancels the read even on a stalled source.
pub struct Preview(oneshot::Receiver<Result<Vec<u8>>>);

impl Preview {
    pub const SIZE: [usize; 2] = [512, 288];

    pub fn request(grant: &Grant) -> Result<Self> {
        let grant = grant.clone();
        let (tx, rx) = oneshot::channel();
        thread::Builder::new()
            .name("manga-preview".into())
            .spawn(move || {
                let result = source(&grant)
                    .and_then(|pipe| snapshot(pipe, || tx.is_closed() || grant.closed()));
                let _ = tx.send(result);
            })?;
        Ok(Self(rx))
    }

    pub fn poll(&mut self) -> Option<Result<Vec<u8>>> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(oneshot::error::TryRecvError::Empty) => None,
            Err(_) => Some(Err(anyhow::anyhow!("A prévia foi interrompida."))),
        }
    }
}

fn snapshot(mut pipe: Command, cancelled: impl Fn() -> bool) -> Result<Vec<u8>> {
    let [w, h] = Preview::SIZE;
    pipe.args([
        "num-buffers=1",
        "!",
        "videoconvertscale",
        "add-borders=true",
        "!",
        &format!("video/x-raw,format=RGBA,width={w},height={h},pixel-aspect-ratio=1/1"),
        "!",
        "fdsink",
        "fd=1",
        "sync=false",
    ]);
    ensure!(!cancelled(), "Prévia cancelada.");
    let mut child =
        ChildGuard::spawn(pipe, false).context("Prévia indisponível. Verifique o GStreamer.")?;
    let mut pixels = child
        .process
        .stdout
        .take()
        .context("Prévia indisponível.")?;
    let (tx, rx) = bounded(1);
    thread::Builder::new()
        .name("manga-frame".into())
        .spawn(move || {
            let mut frame = vec![0; w * h * 4];
            let result = pixels.read_exact(&mut frame).map(|_| frame);
            let _ = tx.send(result);
        })?;
    let start = Instant::now();
    loop {
        ensure!(!cancelled(), "Prévia cancelada.");
        ensure!(
            start.elapsed() < Duration::from_secs(5),
            "O vídeo não respondeu."
        );
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(result) => return result.context("Sem imagem disponível para prévia."),
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(_) => anyhow::bail!("A prévia foi interrompida."),
        }
    }
}

fn convert(mut pipe: Command, q: Quality, ffmpeg: &mut Command) -> Result<ChildGuard> {
    let (w, h, fps) = (q.width(), q.height, q.fps);
    pipe.args([
        "!",
        "videoconvertscale",
        "add-borders=true",
        "!",
        "videorate",
        "!",
        &format!(
            "video/x-raw,format=I420,width={w},height={h},framerate={fps}/1,pixel-aspect-ratio=1/1"
        ),
        "!",
        "fdsink",
        "fd=1",
        "sync=false",
    ]);
    let mut child = ChildGuard::spawn(pipe, false)
        .context("Não foi possível iniciar a captura pelo GStreamer.")?;
    ffmpeg
        .stdin(Stdio::from(
            child
                .process
                .stdout
                .take()
                .context("Canal de vídeo indisponível.")?,
        ))
        .args([
            "-f",
            "rawvideo",
            "-pixel_format",
            "yuv420p",
            "-video_size",
            &format!("{w}x{h}"),
            "-framerate",
            &fps.to_string(),
            "-i",
            "pipe:0",
        ]);
    Ok(child)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Needs GStreamer, uses only synthetic frames"]
    fn previews_use_the_selected_source_and_end_before_broadcast() -> Result<()> {
        for (pattern, pixel) in [("red", [255, 0, 0, 255]), ("blue", [0, 0, 255, 255])] {
            let mut source = Command::new("gst-launch-1.0");
            source
                .stdin(Stdio::null())
                .args(["-q", "videotestsrc", &format!("pattern={pattern}")]);
            let pixels = snapshot(source, || false)?;
            let [w, h] = Preview::SIZE;
            assert_eq!(pixels.len(), w * h * 4);
            let center = (h / 2 * w + w / 2) * 4;
            assert_eq!(pixels[center..center + 4], pixel);
        }
        Ok(())
    }
    #[test]
    #[ignore = "Needs GStreamer and FFmpeg, uses generated color bars only"]
    fn synthetic_frame_reaches_ffmpeg_without_a_display() -> Result<()> {
        let quality = Quality {
            height: 720,
            fps: 30,
        };
        let mut source = Command::new("gst-launch-1.0");
        source
            .stdin(Stdio::null())
            .args(["-q", "videotestsrc", "num-buffers=6", "pattern=smpte"]);
        let mut ffmpeg = command(&super::super::ffmpeg().context("FFmpeg missing")?);
        let mut pipe = convert(source, quality, &mut ffmpeg)?;
        let result = ffmpeg
            .args([
                "-frames:v",
                "1",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "yuv420p",
                "pipe:1",
            ])
            .output()?;
        assert!(
            result.status.success(),
            "{} {}",
            pipe.details(),
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(result.stdout.len(), 1280 * 720 * 3 / 2);
        assert!(result.stdout.iter().any(|&v| v > 200));
        assert!(result.stdout.iter().any(|&v| v < 40));
        let _ = pipe.process.try_wait();
        Ok(())
    }
}
