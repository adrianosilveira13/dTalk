//! Public speed-test endpoints. Use a fresh client without cookies,
//! redirects, client identifiers or application payloads on every run.
use super::stats::{Pings, Sample, median, throughput};
use reqwest::{Client, Response, StatusCode};
#[cfg(windows)]
use std::ptr::null;
use std::time::{Duration, Instant};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{GetLastError, INVALID_HANDLE_VALUE},
    NetworkManagement::IpHelper::*,
};

const SIZES: [usize; 3] = [64 * 1024, 384 * 1024, 1536 * 1024];
const WARM_COUNT: usize = 5;
const MAX_REPLY: usize = 1024;
const _: () = assert!(
    SIZES[0] * 2 + SIZES[1] * 2 + SIZES[2] * 2 + WARM_COUNT + SIZES.len() * MAX_REPLY
        <= 4 * 1024 * 1024
);

#[cfg(windows)]
fn ping() -> Result<Option<u32>, ()> {
    let payload = [0u8; 16];
    // A naturally aligned buffer for the echo reply, payload and ICMP error.
    let mut reply = [0u64; 32];
    // SAFETY: all inputs are fixed-size, all pointers are valid for this
    // synchronous call and each successful handle is closed exactly once.
    unsafe {
        let socket = IcmpCreateFile();
        if socket == INVALID_HANDLE_VALUE || socket.is_null() {
            return Err(());
        }
        let count = IcmpSendEcho(
            socket,
            u32::from_ne_bytes([1; 4]),
            payload.as_ptr().cast(),
            payload.len() as u16,
            null(),
            reply.as_mut_ptr().cast(),
            size_of_val(&reply) as u32,
            400,
        );
        let err = GetLastError();
        IcmpCloseHandle(socket);
        let first = &*reply.as_ptr().cast::<ICMP_ECHO_REPLY>();
        let status = if count == 0 { err } else { first.Status };
        match status {
            0 if count > 0 && first.Address == u32::from_ne_bytes([1; 4]) => {
                Ok(Some(first.RoundTripTime))
            }
            IP_REQ_TIMED_OUT => Ok(None),
            _ => Err(()),
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn ping() -> Result<Option<u32>, ()> {
    let output = std::process::Command::new(if cfg!(target_os = "macos") {
        "/sbin/ping"
    } else {
        "ping"
    })
    .env("LC_ALL", "C")
    .args([
        "-n",
        "-c",
        "1",
        "-W",
        if cfg!(target_os = "macos") {
            "400"
        } else {
            "0.4"
        },
        "1.1.1.1",
    ])
    .output()
    .map_err(|_| ())?;
    if output.status.code() == Some(1) {
        return Ok(None);
    }
    if !output.status.success() {
        return Err(());
    }
    let data = std::str::from_utf8(&output.stdout).map_err(|_| ())?;
    let ms = data
        .split_once("time=")
        .ok_or(())?
        .1
        .split_whitespace()
        .next()
        .ok_or(())?
        .parse::<f64>()
        .map_err(|_| ())?;
    Ok(Some(ms.round() as u32))
}

async fn echoes(samples: &mut Pings, count: usize) {
    for _ in 0..count {
        let Ok(Ok(value)) = tokio::task::spawn_blocking(ping).await else {
            break;
        };
        samples.record(value);
        if samples.received.is_empty() && samples.missed >= 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(35)).await;
    }
}

async fn read(mut response: Response, limit: usize) -> Option<usize> {
    if response.status() != StatusCode::OK
        || response.content_length().is_some_and(|n| n > limit as u64)
    {
        return None;
    }
    let mut total = 0;
    while let Some(bytes) = response.chunk().await.ok()? {
        total += bytes.len();
        if total > limit {
            return None;
        }
    }
    Some(total)
}

async fn transfer(client: &Client, upload: bool, size: usize) -> Option<Duration> {
    let request = if upload {
        client
            .post("https://speed.cloudflare.com/__up")
            .header("Content-Type", "application/octet-stream")
            .body(vec![0u8; size])
    } else {
        client
            .get(format!("https://speed.cloudflare.com/__down?bytes={size}"))
            .header("Cache-Control", "no-cache")
    };
    let start = Instant::now();
    let response = request.send().await.ok()?;
    let actual = read(response, if upload { MAX_REPLY } else { size }).await?;
    (upload || actual == size).then(|| start.elapsed())
}

async fn direction(client: &Client, upload: bool, warm_ms: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    for bytes in SIZES {
        let Some(elapsed) = transfer(client, upload, bytes).await else {
            break;
        };
        if let Some(speed) = throughput(bytes, elapsed, warm_ms) {
            best = Some(best.unwrap_or_default().max(speed));
        }
        if elapsed > Duration::from_millis(480) {
            break;
        }
    }
    best
}

pub(super) async fn run(progress: impl Fn(&'static str)) -> Option<Sample> {
    progress(moxim::i18n::tr("Medindo latência e variação…"));
    let _ = iroh::tls::default_provider()
        .as_ref()
        .clone()
        .install_default();
    let client = Client::builder()
        .https_only(true)
        .referer(false)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(4))
        .build()
        .ok()?;
    // Resolve, negotiate TLS, then measure a few warm HTTPS round trips.
    transfer(&client, false, 1).await?;
    let mut warm = Vec::new();
    let mut idle = Pings::default();
    tokio::join!(echoes(&mut idle, 12), async {
        for _ in 1..WARM_COUNT {
            if let Some(d) = transfer(&client, false, 1).await {
                warm.push(d.as_secs_f64() * 1000.);
            } else {
                break;
            }
        }
    });
    let warm_ms = median(&warm).unwrap_or_default();
    let mut result = Sample::default();
    let mut busy = Pings::default();
    let test = async {
        progress(moxim::i18n::tr("Medindo download…"));
        result.down = direction(&client, false, warm_ms).await;
        progress(moxim::i18n::tr("Medindo upload…"));
        result.up = direction(&client, true, warm_ms).await;
    };
    if idle.received.len() >= 3 {
        // Stop the latency loop as soon as the last transfer returns.
        let pressure = async {
            echoes(&mut busy, 80).await;
            std::future::pending::<()>().await;
        };
        tokio::select! { _ = test => (), _ = pressure => unreachable!() }
    } else {
        test.await;
    }
    result.summarize(&idle, &busy, &warm);
    (result.latency.is_some() || result.down.is_some() || result.up.is_some()).then_some(result)
}
