//! Local FFmpeg processes use pipes for capture and encoding.
//! Capture returns compressed AVC frames. The room distributes the same
//! frame to each viewer. The receiving GPU converts YUV to RGB.
pub mod preview;
use super::{flv, sources::Target};
use crate::core::{Quality, Video};
use anyhow::{Context, Result, ensure};
use crossbeam_channel::{Receiver, Sender, bounded};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{
    env,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::Instant,
};
#[cfg(windows)]
use std::{
    mem::size_of,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
};
#[cfg(windows)]
use windows_sys::Win32::System::{JobObjects::*, Threading::CREATE_NO_WINDOW};

#[derive(PartialEq, Eq, Default, Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Codec {
    #[default]
    Auto,
    Amd,
    Nvidia,
    Intel,
    Cpu,
}
impl Codec {
    #[cfg(target_os = "macos")]
    pub const ALL: [Codec; 1] = [Self::Auto];
    #[cfg(not(target_os = "macos"))]
    pub const ALL: [Codec; 5] = [Self::Auto, Self::Amd, Self::Nvidia, Self::Intel, Self::Cpu];
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto if cfg!(target_os = "macos") => "Apple VideoToolbox",
            Self::Auto => crate::i18n::tr("Automático"),
            Self::Amd => "AMD AMF",
            Self::Nvidia => "NVIDIA NVENC",
            Self::Intel => "Intel QSV",
            Self::Cpu => crate::i18n::tr("CPU · x264"),
        }
    }
    #[cfg(target_os = "macos")]
    pub fn resolve(self) -> Self {
        Self::Auto
    }

    #[cfg(target_os = "linux")]
    pub fn resolve(self) -> Self {
        if self == Self::Auto { Self::Cpu } else { self }
    }

    #[cfg(windows)]
    pub fn resolve(self) -> Self {
        if self != Self::Auto {
            return self;
        }
        use windows_sys::Win32::Graphics::Gdi::{
            DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW, EnumDisplayDevicesW,
        };
        let mut device = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        for i in 0..32 {
            // SAFETY: the address points to a structure with its size initialized.
            if unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut device, 0) } == 0 {
                break;
            }
            if device.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE == 0 {
                continue;
            }
            let name = String::from_utf16_lossy(&device.DeviceString).to_ascii_lowercase();
            if name.contains("nvidia") {
                return Self::Nvidia;
            }
            if name.contains("amd") || name.contains("radeon") {
                return Self::Amd;
            }
            if name.contains("intel") {
                return Self::Intel;
            }
        }
        Self::Cpu
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rate {
    Economy,
    Balanced,
    High,
    /// Zero starts at the balanced target. Other values are reduced kbps.
    Adaptive(u32),
}
impl Rate {
    pub const ALL: [Self; 4] = [Self::Economy, Self::Balanced, Self::High, Self::Adaptive(0)];
    pub fn choice(self) -> usize {
        match self {
            Self::Economy => 0,
            Self::Balanced => 1,
            Self::High => 2,
            Self::Adaptive(_) => 3,
        }
    }
    pub fn kbps(self, quality: Quality) -> u32 {
        let (low, medium) = match quality.height {
            720 => (2, 4),
            1440 => (5, 14),
            _ => (3, 8),
        };
        let mbps = match self {
            Self::Economy => low,
            Self::Adaptive(rate) if rate > 0 => return rate.clamp(750, quality.max_mbps() * 1000),
            Self::Balanced | Self::Adaptive(_) => {
                if quality.fps == 60 {
                    medium
                } else {
                    (medium * 3) / 4
                }
            }
            Self::High => quality.max_mbps(),
        };
        mbps * 1000
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Economy => crate::i18n::tr("Economizar dados"),
            Self::Balanced => crate::i18n::tr("Equilibrado"),
            Self::High => crate::i18n::tr("Mais detalhes"),
            Self::Adaptive(_) => crate::i18n::tr("Automático"),
        }
    }
    pub fn title(self, quality: Quality) -> String {
        let label = self.label();
        let kbps = self.kbps(quality);
        if kbps.is_multiple_of(1000) {
            format!("{label}  ·  {} Mbps", kbps / 1000)
        } else {
            crate::i18n::interpolate("{label}  ·  {kbps} kbps", &[&label, &kbps])
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Capture {
    pub source: Target,
    pub rate: Rate,
    pub quality: Quality,
    pub audio: bool,
    pub cursor: bool,
    pub codec: Codec,
}

pub fn ffmpeg() -> Option<PathBuf> {
    let mut paths = vec![];
    if let Ok(path) = env::current_exe()
        && let Some(parent) = path.parent()
    {
        paths.push(parent.to_owned());
    }
    #[cfg(windows)]
    if let Some(app) = env::var_os("LOCALAPPDATA") {
        paths.push(PathBuf::from(app).join("Microsoft/WinGet/Links"));
    }
    if let Some(path) = env::var_os("PATH") {
        paths.extend(env::split_paths(&path).filter(|p| p.is_absolute()));
    }
    paths
        .into_iter()
        .map(|d| {
            d.join(if cfg!(windows) {
                "ffmpeg.exe"
            } else {
                "ffmpeg"
            })
        })
        .find(|p| p.is_file())
}

/// The Job Object closes this session's codec processes if Windows
/// terminates the application unexpectedly.
struct ChildGuard {
    process: Child,
    #[cfg(windows)]
    _job: Option<OwnedHandle>,
    log: Arc<Mutex<String>>,
}
impl ChildGuard {
    fn spawn(mut command: Command, input: bool) -> Result<Self> {
        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW);
        if input {
            command.stdin(Stdio::piped());
        }
        let mut process = command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Não foi possível iniciar o FFmpeg.")?;
        #[cfg(windows)]
        let _job = kill_job(&process);
        let log = Arc::new(Mutex::new(String::new()));
        let target = log.clone();
        let mut err = process.stderr.take().unwrap();
        thread::spawn(move || {
            let mut buf = [0u8; 1024];
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let mut msg = target.lock();
                if msg.len() > 4096 {
                    msg.clear();
                }
                msg.push_str(&String::from_utf8_lossy(&buf[..n]));
            }
        });
        Ok(Self {
            process,
            #[cfg(windows)]
            _job,
            log,
        })
    }
    fn details(&self) -> String {
        self.log.lock().trim().to_string()
    }
}
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
#[cfg(windows)]
fn kill_job(process: &Child) -> Option<OwnedHandle> {
    // SAFETY: OwnedHandle takes ownership of a fresh handle. The process handle
    // is borrowed and all structures outlive the calls.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        let handle = OwnedHandle::from_raw_handle(job);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) == 0
            || AssignProcessToJobObject(job, process.as_raw_handle()) == 0
        {
            return None;
        }
        Some(handle)
    }
}

fn command(path: &Path) -> Command {
    let mut cmd = Command::new(path);
    cmd.stdin(Stdio::null());
    cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-nostats"]);
    cmd
}

#[cfg(target_os = "linux")]
mod pipewire;
#[cfg(target_os = "linux")]
pub use pipewire::Preview;

#[cfg(target_os = "macos")]
pub use super::sources::screen::Preview;

pub struct Encoder {
    #[cfg(target_os = "macos")]
    pub(super) pump: Option<super::sources::screen::Pump>,
    child: ChildGuard,
    #[cfg(target_os = "linux")]
    _source: Option<ChildGuard>,
    pub frames: Receiver<Video>,
    pub codec: Codec,
    pub started: Instant,
}

impl Encoder {
    pub fn new(path: &Path, c: Capture, stream: u64) -> Result<Self> {
        Self::prepare(
            path,
            c,
            stream,
            &std::sync::atomic::AtomicBool::new(false),
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            None,
        )
    }
    pub(super) fn prepare(
        path: &Path,
        c: Capture,
        stream: u64,
        cancelled: &std::sync::atomic::AtomicBool,
        #[cfg(any(target_os = "linux", target_os = "macos"))] grant: Option<super::sources::Grant>,
    ) -> Result<Self> {
        ensure!(c.source.available(), "A fonte selecionada foi fechada.");
        ensure!(c.quality.valid(), "Perfil de vídeo inválido.");
        let (w, h, fps) = (c.quality.width(), c.quality.height, c.quality.fps);
        let kbps = c.rate.kbps(c.quality);
        let rate = format!("{kbps}k");
        let codec = c.codec.resolve();
        let mut cmd = command(path);
        #[cfg(target_os = "linux")]
        let mut source_process = None;
        match c.source {
            Target::Demo => {
                cmd.args([
                    "-re",
                    "-readrate_initial_burst",
                    "0.001",
                    "-f",
                    "lavfi",
                    "-i",
                    &format!("testsrc2=size={w}x{h}:rate={fps}"),
                    "-pix_fmt",
                    if codec == Codec::Cpu {
                        "yuv420p"
                    } else {
                        "nv12"
                    },
                ]);
            }
            #[cfg(target_os = "linux")]
            source => {
                let grant = grant.context("Escolha a fonte de vídeo no portal do sistema.")?;
                ensure!(grant.target == source, "O tipo de captura mudou.");
                source_process = Some(pipewire::connect(&grant, c.quality, &mut cmd)?);
            }
            #[cfg(target_os = "macos")]
            source => {
                ensure!(
                    grant
                        .as_ref()
                        .is_some_and(|g| g.target == source && !g.closed()),
                    "Escolha uma fonte no seletor do macOS."
                );
                cmd.args([
                    "-f",
                    "rawvideo",
                    "-pixel_format",
                    "bgra",
                    "-video_size",
                    &format!("{w}x{h}"),
                    "-framerate",
                    &fps.to_string(),
                    "-i",
                    "pipe:0",
                    "-pix_fmt",
                    "nv12",
                ]);
            }
            #[cfg(windows)]
            source => {
                let key = match source {
                    Target::Monitor { handle } => format!("hmonitor={handle}"),
                    Target::Window { handle, .. } => format!("hwnd={handle}"),
                    Target::Demo => unreachable!(),
                };
                // Use the numeric ID to avoid interpolating window titles.
                let mut graph = format!(
                    "gfxcapture={key}:width={w}:height={h}:max_framerate={fps}:resize_mode=scale_aspect:capture_cursor={}:display_border=1:output_fmt=bgra",
                    u8::from(c.cursor)
                );
                // Convert the BGRA surfaces from GfxCapture to NV12 for the GPU.
                // Some AMF versions cannot consume BGRA directly.
                graph.push_str(
                    ",hwdownload,format=bgra,scale=out_color_matrix=bt709:out_range=tv,format=",
                );
                graph.push_str(if codec == Codec::Cpu {
                    "yuv420p"
                } else {
                    "nv12"
                });
                cmd.args(["-filter_complex", &graph]);
            }
        }
        cmd.args([
            "-an",
            "-sn",
            "-dn",
            "-fps_mode",
            "passthrough",
            "-colorspace",
            "bt709",
        ]);
        #[cfg(target_os = "macos")]
        cmd.args([
            "-c:v",
            "h264_videotoolbox",
            "-realtime",
            "1",
            "-allow_sw",
            "1",
        ]);
        #[cfg(not(target_os = "macos"))]
        match codec {
            Codec::Amd => cmd.args([
                "-c:v",
                "h264_amf",
                "-usage",
                "ultralowlatency",
                "-quality",
                "balanced",
                "-rc",
                "cbr",
                "-async_depth",
                "1",
                "-forced_idr",
                "1",
            ]),
            Codec::Nvidia => cmd.args([
                "-c:v",
                "h264_nvenc",
                "-preset",
                "p3",
                "-tune",
                "ull",
                "-rc",
                "cbr",
                "-zerolatency",
                "1",
                "-forced-idr",
                "1",
            ]),
            Codec::Intel => cmd.args([
                "-c:v",
                "h264_qsv",
                "-preset",
                "veryfast",
                "-async_depth",
                "1",
                "-look_ahead",
                "0",
                "-forced_idr",
                "1",
            ]),
            _ => cmd.args([
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-tune",
                "zerolatency",
                "-threads",
                "6",
                "-x264-params",
                "scenecut=0:force-cfr=0",
            ]),
        };
        cmd.args([
            "-b:v",
            &rate,
            "-maxrate",
            &rate,
            "-bufsize",
            &format!("{}k", kbps / 4),
            "-g",
            &fps.to_string(),
            "-bf",
            "0",
            "-force_key_frames",
            "expr:gte(t,n_forced*1)",
            "-f",
            "flv",
            "-flvflags",
            "no_duration_filesize",
            "-flush_packets",
            "1",
            "pipe:1",
        ]);
        ensure!(
            !cancelled.load(Ordering::Acquire) && c.source.available(),
            "A captura foi cancelada ou a fonte foi fechada."
        );
        let mut child =
            ChildGuard::spawn(cmd, cfg!(target_os = "macos") && c.source != Target::Demo)?;
        #[cfg(target_os = "macos")]
        let pump = if c.source == Target::Demo {
            None
        } else {
            Some(super::sources::screen::Pump::start(
                grant.context("Selecione a fonte.")?,
                w as i32,
                h as i32,
                fps as i32,
                c.audio,
                child
                    .process
                    .stdin
                    .take()
                    .context("Entrada de vídeo indisponível.")?,
            )?)
        };
        ensure!(!cancelled.load(Ordering::Acquire), "Captura cancelada.");
        let output = child.process.stdout.take().unwrap();
        let (tx, frames) = bounded(10);
        thread::spawn(move || {
            let Ok(mut reader) = flv::Reader::open(output, stream) else {
                return;
            };
            while let Ok(f) = reader.read_frame() {
                if tx.send(f).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            #[cfg(target_os = "linux")]
            _source: source_process,
            #[cfg(target_os = "macos")]
            pump,
            frames,
            codec,
            started: Instant::now(),
        })
    }
    pub fn details(&self) -> String {
        self.child.details()
    }
}

#[derive(Clone)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
    pub serial: u64,
}

pub type Latest = Arc<Mutex<Option<Arc<Frame>>>>;
pub type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Decoder {
    child: ChildGuard,
    input: Sender<Video>,
    pub count: Arc<AtomicU64>,
    pub width: usize,
    pub height: usize,
    pub start: Instant,
    enabled: Arc<std::sync::atomic::AtomicBool>,
}
impl Decoder {
    pub fn new(path: &Path, q: Quality, preview: bool, latest: Latest, wake: Wake) -> Result<Self> {
        ensure!(q.valid(), "Resolução fora do intervalo.");
        let (width, height) = if preview {
            (768, 432)
        } else {
            (q.width() as usize, q.height as usize)
        };
        let mut cmd = command(path);
        cmd.args([
            "-protocol_whitelist",
            "pipe",
            // Bound untrusted AVC dimensions before scaling. Allow padding
            // around the largest supported picture (2560 x 1440).
            "-max_pixels",
            "4194304",
            "-max_alloc",
            "67108864",
            "-probesize",
            "32",
            "-analyzeduration",
            "0",
            "-f",
            "flv",
            "-threads",
            "4",
            "-thread_type",
            "slice",
            "-flags",
            "low_delay",
            "-c:v",
            "h264",
            "-i",
            "pipe:0",
            "-map",
            "0:v:0",
            "-an",
            "-sn",
            "-dn",
            "-fps_mode",
            "passthrough",
            "-vf",
            &format!(
                "scale={width}:{height}:flags=fast_bilinear:out_range=tv:out_color_matrix=bt709"
            ),
            "-threads",
            "1",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "rawvideo",
            "-flush_packets",
            "1",
            "pipe:1",
        ]);
        let mut child = ChildGuard::spawn(cmd, true)?;
        let mut output = child.process.stdout.take().unwrap();
        let mut stdin = child.process.stdin.take().unwrap();
        let (input, rx) = bounded::<Video>(12);
        thread::spawn(move || {
            let mut initialized = false;
            for v in rx {
                if !initialized {
                    if !v.key {
                        continue;
                    }
                    if stdin.write_all(&v.init).is_err() {
                        break;
                    }
                    initialized = true;
                }
                if stdin.write_all(&v.frame).is_err() {
                    break;
                }
            }
        });
        let count = Arc::new(AtomicU64::new(0));
        let n = count.clone();
        let enabled = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let active = enabled.clone();
        thread::spawn(move || {
            static SERIAL: AtomicU64 = AtomicU64::new(1);
            let frame_size = width * height * 3 / 2;
            let mut pixels = vec![0; frame_size];
            while output.read_exact(&mut pixels).is_ok() {
                let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
                let prev = {
                    let mut slot = latest.lock();
                    if !active.load(Ordering::Acquire) {
                        break;
                    }
                    slot.replace(Arc::new(Frame {
                        width,
                        height,
                        pixels,
                        serial,
                    }))
                };
                n.fetch_add(1, Ordering::Relaxed);
                wake();
                pixels = prev
                    .and_then(Arc::into_inner)
                    .filter(|p| p.pixels.len() == frame_size)
                    .map(|p| p.pixels)
                    .unwrap_or_else(|| vec![0; frame_size]);
            }
        });
        Ok(Self {
            child,
            input,
            count,
            width,
            height,
            start: Instant::now(),
            enabled,
        })
    }
    pub fn push(&self, frame: Video) -> bool {
        self.input.try_send(frame).is_ok()
    }
    pub fn details(&self) -> String {
        self.child.details()
    }
    pub fn exited(&mut self) -> bool {
        matches!(self.child.process.try_wait(), Ok(Some(_)))
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        self.enabled.store(false, Ordering::Release);
    }
}
