use moxim::media::session::Stats;
use peer_rooms::metrics::ProcessSample;
use std::time::{Duration, Instant};
#[cfg(windows)]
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
#[cfg(windows)]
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
        let (cpu, memory_mib) = process()?;
        let (last, old) = self.previous.replace((at, cpu))?;
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let elapsed = at.duration_since(last).as_secs_f64();
        let load = cpu.saturating_sub(old) as f64 / (elapsed * cores * 10000.);
        Some(ProcessSample {
            cpu_permille: load.round().min(1000.) as u32,
            memory_mib,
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

#[cfg(windows)]
fn process() -> Option<(u64, u32)> {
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
    Some((cpu, (data.WorkingSetSize / 1048576) as u32))
}

#[cfg(target_os = "linux")]
fn process() -> Option<(u64, u32)> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let rss = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?
        .split_whitespace()
        .next()?
        .parse::<u32>()
        .ok()?;
    let mut time = std::mem::MaybeUninit::uninit();
    // SAFETY: clock_gettime initializes the timespec on success.
    let t = unsafe {
        if libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, time.as_mut_ptr()) != 0 {
            return None;
        }
        time.assume_init()
    };
    // Normalize to the same 100 ns ticks as GetProcessTimes.
    Some((
        t.tv_sec as u64 * 10_000_000 + t.tv_nsec as u64 / 100,
        rss / 1024,
    ))
}

#[cfg(target_os = "macos")]
fn process() -> Option<(u64, u32)> {
    unsafe extern "C" {
        fn mg_resources(cpu: *mut u64, memory: *mut u32) -> bool;
    }
    let (mut cpu, mut rss) = (0, 0);
    unsafe { mg_resources(&mut cpu, &mut rss) }.then_some((cpu, rss))
}
