//! Small local and opt-out Internet diagnostics. No room, device, identity,
//! media or telemetry data enters a probe. A dropped task cancels its I/O.
use eframe::egui::Context;
use std::{
    sync::mpsc::{self, Receiver},
    time::Duration,
};
#[cfg(windows)]
use windows_sys::Win32::{NetworkManagement::IpHelper::*, Networking::WinSock::*};

mod internet;
mod stats;
mod uplink;
pub use stats::{Congestion, Sample};
pub use uplink::Monitor;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Access {
    #[default]
    Unknown,
    Offline,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Metered,
    Online,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Local {
    pub access: Access,
    pub down: Option<f64>,
    pub up: Option<f64>,
}

#[cfg(windows)]
fn cost(hint: NL_NETWORK_CONNECTIVITY_HINT) -> Access {
    if hint.ConnectivityLevel == NetworkConnectivityLevelHintUnknown {
        Access::Unknown
    } else if hint.ConnectivityLevel != NetworkConnectivityLevelHintInternetAccess {
        Access::Offline
    } else if hint.ApproachingDataLimit || hint.OverDataLimit || hint.Roaming {
        Access::Metered
    } else if hint.ConnectivityCost == NetworkConnectivityCostHintUnknown {
        Access::Unknown
    } else if hint.ConnectivityCost != NetworkConnectivityCostHintUnrestricted {
        Access::Metered
    } else {
        Access::Online
    }
}

#[cfg(windows)]
fn mbps(bits: u64) -> Option<f64> {
    (bits != 0 && bits != u64::MAX).then_some(bits as f64 / 1_000_000.)
}

#[cfg(windows)]
fn local_estimates_supported() -> bool {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

    // Wine can export the IP Helper functions as aborting stubs. Resolving
    // those names alone therefore cannot establish support. Keep the cost
    // unknown there, so an automatic Internet test cannot start.
    // SAFETY: ntdll is a borrowed process module. Both names are static and
    // NUL-terminated, and no code at the returned address is executed.
    unsafe {
        let module = GetModuleHandleW(windows_sys::core::w!("ntdll.dll"));
        !module.is_null() && GetProcAddress(module, c"wine_get_version".as_ptr().cast()).is_none()
    }
}

#[cfg(windows)]
fn inspect() -> (Local, u32) {
    // Exercise desktop QA with a deterministic unavailable route without
    // consulting the host's network cost or historical bandwidth.
    #[cfg(debug_assertions)]
    if std::env::args_os().any(|arg| arg == "--qa")
        && std::env::args_os().any(|arg| arg == "--qa-no-route")
    {
        return (Local::default(), 0);
    }
    if !local_estimates_supported() {
        return (Local::default(), 0);
    }
    let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
    let mut index = 0;
    let mut estimates = MIB_IP_NETWORK_CONNECTION_BANDWIDTH_ESTIMATES::default();
    // SAFETY: these are synchronous queries into the OS routing table and
    // historical TCP estimates. GetBestInterface does not send any packets.
    unsafe {
        let interface = GetBestInterface(u32::from_ne_bytes([1; 4]), &mut index) == 0 && index != 0;
        let mut report = Local::default();
        if (interface && GetNetworkConnectivityHintForInterface(index, &mut hint) == 0)
            || GetNetworkConnectivityHint(&mut hint) == 0
        {
            report.access = cost(hint);
        }
        if interface
            && report.access != Access::Offline
            && GetIpNetworkConnectionBandwidthEstimates(index, AF_INET, &mut estimates) == 0
        {
            report.down = mbps(estimates.InboundBandwidthInformation.Bandwidth);
            report.up = mbps(estimates.OutboundBandwidthInformation.Bandwidth);
        }
        (report, index)
    }
}

#[cfg(target_os = "linux")]
fn route() -> Option<(String, u32, u32)> {
    let routes = std::fs::read_to_string("/proc/net/route").ok()?;
    let (iface, gateway, _) = routes
        .lines()
        .skip(1)
        .filter_map(|row| {
            let fields: Vec<_> = row.split_whitespace().collect();
            let name = *fields.first()?;
            if *fields.get(1)? != "00000000"
                || *fields.get(7)? != "00000000"
                || u32::from_str_radix(fields.get(3)?, 16).ok()? & 1 == 0
                || name.contains('/')
                || name == ".."
            {
                return None;
            }
            Some((
                name,
                u32::from_str_radix(fields.get(2)?, 16).ok()?,
                fields.get(6)?.parse::<u32>().ok()?,
            ))
        })
        .min_by_key(|item| item.2)?;
    let index = std::fs::read_to_string(format!("/sys/class/net/{iface}/ifindex"))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    Some((iface.to_owned(), index, gateway))
}

#[cfg(target_os = "linux")]
fn inspect() -> (Local, u32) {
    let Some((iface, index, _)) = route() else {
        return (Local::default(), 0);
    };
    // Unknown cost requires an explicit click. Never use link speed as Internet bandwidth.
    let cost = std::process::Command::new("nmcli")
        .env("LC_ALL", "C")
        .args([
            "--wait",
            "2",
            "-g",
            "GENERAL.METERED",
            "device",
            "show",
            &iface,
        ])
        .output();
    let access = match cost
        .as_ref()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| std::str::from_utf8(&o.stdout).ok())
        .map(str::trim)
    {
        Some("yes" | "yes (guessed)") => Access::Metered,
        Some("no") => Access::Online,
        _ => Access::Unknown,
    };
    (
        Local {
            access,
            ..Local::default()
        },
        index,
    )
}

pub enum Event {
    Local(Local),
    Progress(&'static str),
    Result(Option<Sample>),
}

pub struct Task {
    pub events: Receiver<Event>,
    // Dropping the sender also resolves the other end of the channel.
    _stop: tokio::sync::oneshot::Sender<()>,
}

impl Task {
    #[cfg(test)]
    pub fn pending() -> (
        Self,
        mpsc::Sender<Event>,
        tokio::sync::oneshot::Receiver<()>,
    ) {
        let (send, events) = mpsc::channel();
        let (stop, cancelled) = tokio::sync::oneshot::channel();
        (
            Self {
                events,
                _stop: stop,
            },
            send,
            cancelled,
        )
    }

    /// None reads local estimates only. Some(false) requires an unmetered
    /// route. Only an explicit button click may use a metered connection.
    pub fn start(ctx: &Context, internet: Option<bool>) -> std::io::Result<Self> {
        let (send, events) = mpsc::channel();
        let (stop, mut cancelled) = tokio::sync::oneshot::channel();
        let ctx = ctx.clone();
        std::thread::Builder::new().name("network-quality".into()).spawn(move || {
            let emit = |value| {
                let sent = send.send(value).is_ok();
                ctx.request_repaint();
                sent
            };
            let (local, _) = inspect();
            if !emit(Event::Local(local)) { return; }
            let Some(manual) = internet else { return; };
            if !allowed(local.access, manual) {
                emit(Event::Result(None));
                return;
            }
            let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
                emit(Event::Result(None));
                return;
            };
            let sample = rt.block_on(async {
                tokio::select! {
                    biased;
                    _ = &mut cancelled => None,
                    result = tokio::time::timeout(Duration::from_secs(15),
                        internet::run(|step| { emit(Event::Progress(step)); })) => result.ok().flatten(),
                }
            });
            emit(Event::Result(sample));
            rt.shutdown_timeout(Duration::from_millis(450));
        })?;
        Ok(Self {
            events,
            _stop: stop,
        })
    }
}

fn allowed(access: Access, manual: bool) -> bool {
    access == Access::Online || (manual && access != Access::Offline)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(windows)]
    fn data_saver_unknown_cost_and_offline_never_start_automatic_traffic() {
        let mut hint = NL_NETWORK_CONNECTIVITY_HINT {
            ConnectivityCost: NetworkConnectivityCostHintUnrestricted,
            ConnectivityLevel: NetworkConnectivityLevelHintInternetAccess,
            ..Default::default()
        };
        assert!(allowed(cost(hint), false));
        hint.Roaming = true;
        assert!(!allowed(cost(hint), false));
        hint.Roaming = false;
        hint.ConnectivityCost = NetworkConnectivityCostHintUnknown;
        assert!(!allowed(cost(hint), false));
        hint.ConnectivityCost = NetworkConnectivityCostHintVariable;
        assert!(!allowed(cost(hint), false));
        assert!(allowed(cost(hint), true));
        hint.ConnectivityLevel = NetworkConnectivityLevelHintLocalAccess;
        assert!(!allowed(cost(hint), true));
        assert!(!allowed(Access::Unknown, false));
        assert_eq!(mbps(0), None);
        assert_eq!(mbps(u64::MAX), None);
        assert_eq!(mbps(8_000_000), Some(8.));
    }

    #[test]
    fn local_check_runs_off_thread_and_never_probes() {
        let task = Task::start(&Context::default(), None).unwrap();
        let Event::Local(local) = task.events.recv_timeout(Duration::from_secs(5)).unwrap() else {
            panic!()
        };
        #[cfg(windows)]
        if !local_estimates_supported() {
            assert_eq!(local.access, Access::Unknown);
            assert_eq!((local.down, local.up), (None, None));
            assert!(!allowed(local.access, false));
        }
        assert!(local.down.is_none_or(|rate| rate.is_finite()));
        assert!(local.up.is_none_or(|rate| rate.is_finite()));
        assert!(matches!(
            task.events.recv_timeout(Duration::from_secs(1)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
    }

    #[test]
    #[ignore = "Sends bounded synthetic test traffic to Cloudflare"]
    fn online_check() {
        let task = Task::start(&Context::default(), Some(true)).unwrap();
        loop {
            match task.events.recv_timeout(Duration::from_secs(18)).unwrap() {
                Event::Local(local) => eprintln!("Windows estimates {local:?}"),
                Event::Progress(step) => eprintln!("{step}"),
                Event::Result(sample) => {
                    let report = sample.expect("no successful Internet measurement");
                    eprintln!("Probe {report:?}");
                    assert!(
                        report.up.is_some() && report.down.is_some() && report.latency.is_some()
                    );
                    break;
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn route() -> (u32, u32, Option<u64>) {
    unsafe extern "C" {
        fn mg_route(gateway: *mut u32, sent: *mut u64) -> u32;
    }
    let (mut gateway, mut sent) = (0, u64::MAX);
    let index = unsafe { mg_route(&mut gateway, &mut sent) };
    (index, gateway, (sent != u64::MAX).then_some(sent))
}

#[cfg(target_os = "macos")]
fn inspect() -> (Local, u32) {
    // A default route alone does not establish unmetered Internet access.
    (Local::default(), route().0)
}
