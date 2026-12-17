use moxim::media::session::Stats;
use peer_rooms::metrics::ProcessSample;
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::FILETIME,
    System::{
        ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::{GetCurrentProcess, GetProcessTimes},
    },
};

/// Counts this window's process, excluding the separate FFmpeg encoder.
#[derive(Default)]
pub struct Sampler {
    previous: Option<(Instant, u64)>,
}
fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}
impl Sampler {
    pub fn sample(&mut self, stats: &Stats, sending: bool) -> Option<ProcessSample> {
        let at = Instant::now();
        if self
            .previous
            .is_some_and(|(last, _)| at.duration_since(last) < Duration::from_secs(1))
        {
            return None;
        }
        let mut data = PROCESS_MEMORY_COUNTERS::default();
        let size = std::mem::size_of_val(&data) as u32;
        data.cb = size;
        let mut times = [FILETIME::default(); 4];
        // SAFETY: queries the current process pseudo-handle only. All output
        // buffers have the required type and remain on this stack.
        unsafe {
            let p = GetCurrentProcess();
            if K32GetProcessMemoryInfo(p, &mut data, size) == 0
                || GetProcessTimes(
                    p,
                    &mut times[0],
                    &mut times[1],
                    &mut times[2],
                    &mut times[3],
                ) == 0
            {
                return None;
            }
        }
        let cpu = ticks(times[2]) + ticks(times[3]);
        let (last, old) = self.previous.replace((at, cpu))?;
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let elapsed = at.duration_since(last).as_secs_f64();
        let load = cpu.saturating_sub(old) as f64 / (elapsed * cores * 10000.);
        Some(ProcessSample {
            cpu_permille: load.round().min(1000.) as u32,
            memory_mib: (data.WorkingSetSize / 1048576) as u32,
            fps_in: if sending {
                0
            } else {
                stats.decoded.round() as u32
            },
            fps_out: if sending { stats.fps.round() as u32 } else { 0 },
            displayed_delta: 0, // The decoder reports completions directly.
        })
    }
}
