//! Only the native picker produces a grant. A grab of a different display or
//! window always needs a new selection, including after a cancelled request.
use super::Target;
use anyhow::{Result, ensure};
use std::{
    ffi::c_void,
    io::Write,
    process::ChildStdin,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

unsafe extern "C" {
    fn mg_select(window: bool, cursor: bool) -> *mut c_void;
    fn mg_poll(selection: *mut c_void, w: *mut i32, h: *mut i32) -> i32;
    fn mg_selection_release(selection: *mut c_void);
    fn mg_preview(selection: *mut c_void, pixels: *mut u8, w: i32, h: i32) -> bool;
    fn mg_capture(selection: *mut c_void, w: i32, h: i32, fps: i32, audio: bool) -> *mut c_void;
    fn mg_capture_release(stream: *mut c_void);
    fn mg_frame(stream: *mut c_void, pixels: *mut u8, w: i32, h: i32) -> i32;
    fn mg_sound(stream: *mut c_void, pcm: *mut u8) -> i32;
}

struct Filter(*mut c_void);
// SAFETY: the native picker is presented and polled on the UI thread. Once
// delivered, its filter is immutable. Removal from the picker runs on main.
unsafe impl Send for Filter {}
unsafe impl Sync for Filter {}
impl Drop for Filter {
    fn drop(&mut self) {
        unsafe { mg_selection_release(self.0) }
    }
}

#[derive(Clone)]
pub struct Grant {
    pub(crate) target: Target,
    pub size: Option<(i32, i32)>,
    filter: Arc<Filter>,
    closed: Arc<AtomicBool>,
}
impl Grant {
    pub fn closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }
}

pub struct Selection(Grant);
impl Selection {
    pub fn start(target: Target, cursor: bool) -> Result<Self> {
        let window = matches!(target, Target::Window { .. });
        let ptr = unsafe { mg_select(window, cursor) };
        ensure!(!ptr.is_null(), "Não foi possível abrir o seletor do macOS.");
        Ok(Self(Grant {
            target,
            size: None,
            filter: Arc::new(Filter(ptr)),
            closed: Arc::default(),
        }))
    }
    pub fn poll(&mut self) -> Option<Result<Grant>> {
        let (mut w, mut h) = (0, 0);
        match unsafe { mg_poll(self.0.filter.0, &mut w, &mut h) } {
            0 => None,
            1 => {
                self.0.size = (w > 0 && h > 0).then_some((w, h));
                Some(Ok(self.0.clone()))
            }
            _ => Some(Err(anyhow::anyhow!("Seleção cancelada ou indisponível."))),
        }
    }
}

pub struct Preview(crossbeam_channel::Receiver<Result<Vec<u8>>>);
impl Preview {
    pub const SIZE: [usize; 2] = [512, 288];
    pub fn request(grant: &Grant) -> Result<Self> {
        let (tx, rx) = crossbeam_channel::bounded(1);
        let grant = grant.clone();
        thread::Builder::new()
            .name("manga-preview".into())
            .spawn(move || {
                let [w, h] = Self::SIZE;
                let mut pixels = vec![0u8; w * h * 4];
                // SAFETY: the worker owns a full RGBA image until the call returns.
                let ok =
                    unsafe { mg_preview(grant.filter.0, pixels.as_mut_ptr(), w as i32, h as i32) };
                if !ok {
                    grant.closed.store(true, Ordering::Release);
                }
                let _ = tx.send(if ok {
                    Ok(pixels)
                } else {
                    Err(anyhow::anyhow!("Prévia indisponível."))
                });
            })?;
        Ok(Self(rx))
    }
    pub fn poll(&self) -> Option<Result<Vec<u8>>> {
        self.0.try_recv().ok()
    }
}

struct Native(*mut c_void);
// SAFETY: ScreenCaptureKit maintains the latest frame atomically and guards
// the PCM queue with a separate lock. Arc keeps both valid during each read.
unsafe impl Send for Native {}
unsafe impl Sync for Native {}
impl Drop for Native {
    fn drop(&mut self) {
        unsafe { mg_capture_release(self.0) }
    }
}

#[derive(Clone)]
pub struct Sound(Weak<Native>);
impl Sound {
    pub(crate) fn record(
        self,
        active: impl Fn() -> bool,
        mut emit: impl FnMut(&[f32], &[f32]),
    ) -> Result<()> {
        let mut pcm = [0u8; 480 * 8];
        while active() {
            let Some(stream) = self.0.upgrade() else {
                break;
            };
            // SAFETY: the capture returns one block of 480 stereo floats.
            match unsafe { mg_sound(stream.0, pcm.as_mut_ptr()) } {
                1 => {
                    let block: [f32; 960] = std::array::from_fn(|i| {
                        let value = f32::from_le_bytes(pcm.as_chunks::<4>().0[i]);
                        if value.is_finite() {
                            value.clamp(-1., 1.)
                        } else {
                            0.
                        }
                    });
                    if active() {
                        emit(&block, &block);
                    }
                }
                0 => thread::sleep(Duration::from_millis(4)),
                _ => break,
            }
        }
        Ok(())
    }
}

// No unbounded frame queue. The pipe closing or the encoder being dropped
// ends the worker, even on a display that stopped producing updates.
pub(crate) struct Pump {
    stop: Arc<AtomicBool>,
    pub(crate) sound: Sound,
}
impl Pump {
    pub fn start(
        grant: Grant,
        width: i32,
        height: i32,
        fps: i32,
        audio: bool,
        mut pipe: ChildStdin,
    ) -> Result<Self> {
        ensure!(
            !audio || matches!(grant.target, Target::Monitor { .. }),
            "Janela sem áudio."
        );
        let ptr = unsafe { mg_capture(grant.filter.0, width, height, fps, audio) };
        ensure!(!ptr.is_null(), "Não foi possível iniciar a captura.");
        let stream = Arc::new(Native(ptr));
        let sound = Sound(Arc::downgrade(&stream));
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        thread::Builder::new()
            .name("manga-screen".into())
            .spawn(move || {
                let mut frame = vec![0u8; (width * height * 4) as usize];
                let period = Duration::from_secs_f64(1. / fps as f64);
                let mut deadline = Instant::now();
                let mut last = deadline;
                while !done.load(Ordering::Acquire) {
                    // SAFETY: the native reader validates the dimensions and row stride.
                    match unsafe { mg_frame(stream.0, frame.as_mut_ptr(), width, height) } {
                        1 => {
                            last = Instant::now();
                            if pipe.write_all(&frame).is_err() {
                                break;
                            }
                        }
                        0 if last.elapsed() < Duration::from_secs(6) => {}
                        _ => {
                            if !done.load(Ordering::Acquire) {
                                grant.closed.store(true, Ordering::Release);
                            }
                            break;
                        }
                    }
                    deadline = (deadline + period).max(Instant::now());
                    thread::sleep(deadline.saturating_duration_since(Instant::now()));
                }
            })?;
        Ok(Self { stop, sound })
    }
}
impl Drop for Pump {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
