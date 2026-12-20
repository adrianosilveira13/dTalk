//! Core Audio streams stay on the worker that opened them. The callback only
//! transfers ownership of AudioQueue buffers, never runs the voice pipeline.
use super::*;
use anyhow::Context;
use std::ffi::{CStr, CString, c_char, c_void};

unsafe extern "C" {
    fn mg_devices(input: bool) -> *mut c_char;
    fn mg_audio_open(input: bool, uid: *const c_char) -> *mut c_void;
    fn mg_audio_close(stream: *mut c_void);
    fn mg_audio_transfer(stream: *mut c_void, pcm: *mut u8, input: bool) -> i32;
}

pub(super) enum Direction {
    Capture,
    Render,
}

impl Devices {
    pub(super) fn scan(direction: Direction) -> Result<Self> {
        // SAFETY: mg_devices returns owned, NUL-terminated JSON or NULL.
        let records = unsafe {
            let ptr = mg_devices(matches!(direction, Direction::Capture));
            ensure!(
                !ptr.is_null(),
                "Não foi possível listar os dispositivos de áudio."
            );
            let data = serde_json::from_slice::<Vec<(String, String, bool)>>(
                CStr::from_ptr(ptr).to_bytes(),
            );
            libc::free(ptr.cast());
            data?
        };
        let default = records.iter().find(|d| d.2).map(|d| d.0.clone());
        Ok(Self::from_list(
            records
                .into_iter()
                .map(|(id, name, _)| Device { id, name })
                .collect(),
            default,
        ))
    }
}

struct Queue(*mut c_void);
impl Queue {
    fn open(input: bool, id: &str) -> Result<Self> {
        let uid = CString::new(id)?;
        // SAFETY: uid stays live until AudioQueue has copied the device ID.
        let ptr = unsafe { mg_audio_open(input, uid.as_ptr()) };
        ensure!(
            !ptr.is_null(),
            "Verifique o dispositivo de áudio e o acesso ao microfone nos Ajustes do Sistema."
        );
        Ok(Self(ptr))
    }
}
impl Drop for Queue {
    fn drop(&mut self) {
        // SAFETY: disposal waits for callbacks before freeing the worker's queue.
        unsafe { mg_audio_close(self.0) };
    }
}

pub(super) fn record_device(
    input: Input,
    active: impl Fn() -> bool,
    mut emit: impl FnMut(&[f32], &[f32]),
) -> Result<()> {
    let (id, control) = match input {
        Input::Mic(id, control) => (id, control),
        Input::Game(Target::Demo) => return Ok(()),
        Input::Game(_) => anyhow::bail!("Selecione a tela de novo para compartilhar o áudio."),
        Input::Screen(audio) => return audio.record(active, emit),
    };
    let devices = Devices::scan(Direction::Capture)?;
    let mic = devices.get(&id).context("Microfone indisponível.")?;
    let mut blocks = Blocks::new(Some(control));
    if !active() {
        return Ok(());
    }
    let stream = Queue::open(true, &mic.id)?;
    let mut data = [0u8; FRAMES * 4];
    while active() {
        // SAFETY: one mono buffer is at most 480 floats.
        let n = unsafe { mg_audio_transfer(stream.0, data.as_mut_ptr(), true) };
        ensure!(n >= 0, "A entrada de áudio foi desconectada.");
        if active() {
            blocks.feed(&data[..n as usize], BufferFlags::default(), &mut emit);
        }
    }
    Ok(())
}

pub(super) fn render(
    id: &str,
    ready: impl FnOnce(),
    mut fill: impl FnMut(&mut [[f32; 2]]) -> bool,
) -> Result<()> {
    let stream = Queue::open(false, id)?;
    let mut mix = [[0f32; 2]; FRAMES];
    ready();
    loop {
        mix.fill([0.; 2]);
        if !fill(&mut mix) {
            break;
        }
        for sample in mix.as_flattened_mut() {
            *sample = sample.clamp(-1., 1.);
        }
        // SAFETY: exactly one interleaved stereo block, copied before return.
        let n = unsafe { mg_audio_transfer(stream.0, mix.as_mut_ptr().cast(), false) };
        ensure!(n >= 0, "A saída de áudio foi desconectada.");
    }
    Ok(())
}

#[test]
#[ignore = "Requires an audio output on this Mac"]
fn silent_playback() -> Result<()> {
    let _ = Devices::scan(Direction::Capture)?;
    let outputs = Devices::scan(Direction::Render)?;
    let device = outputs.get("").context("Sem saída de áudio")?;
    let mut count = 0;
    render(
        &device.id,
        || {},
        |mix| {
            assert!(mix.iter().all(|s| *s == [0.; 2]));
            count += 1;
            count < 24
        },
    )?;
    assert_eq!(count, 24);
    Ok(())
}
