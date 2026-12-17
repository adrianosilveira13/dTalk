//! Opt-in diagnostics. No endpoint, server or device identifiers, free-form
//! strings, message bodies, wall clock start times or media enter the schema.
use crate::{
    Policy,
    identity::{encode, random},
};
use serde::{Deserialize, Serialize};
use std::{
    fmt::Write,
    time::{Duration, Instant},
};
mod decoder;
pub use decoder::DecodedFrames;

// One field list keeps wire-independent CSV, JSON, and opt-in baselines aligned.
macro_rules! counters {
    ($($name:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Default, Serialize, Deserialize, Debug)]
        #[serde(default, deny_unknown_fields)]
        pub struct Counters {
            $(pub $name: u64,)+
        }
        impl Counters {
            fn since(self, before: Self) -> Self {
                Self { $($name: self.$name.saturating_sub(before.$name),)+ }
            }
            fn append_header(csv:&mut String) {
                $(csv.push_str(concat!(",", stringify!($name)));)+
            }
            fn append_values(self, csv:&mut String) {
                $(let _ = write!(csv, ",{}", self.$name);)+
            }
        }
    }
}

counters!(
    up_bytes,
    down_bytes,
    forwarded_bytes,
    opens,
    reconnects,
    departures,
    handovers,
    quic_sent,
    quic_lost,
    voice_in,
    voice_gap,
    game_in,
    video_encoded,
    video_received,
    video_displayed,
    video_dropped,
    queue_dropped,
    rekeys,
    video_source_bytes,
    video_avoided_bytes,
    video_fallbacks,
    video_gaps,
    voice_reordered,
    voice_late,
    voice_concealed,
    path_to_relay,
    path_to_direct,
);

/// Bounded, anonymous delivery context. Never record a title, stream ID or key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoRole {
    Source,
    Viewer,
    Helper,
}
impl VideoRole {
    fn label(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Viewer => "viewer",
            Self::Helper => "helper",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoContext {
    pub role: VideoRole,
    pub height: u16,
    pub target_fps: u8,
    /// Only the source knows its complete delivery tree.
    pub viewers: Option<u8>,
    pub helpers: Option<u8>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Gauges {
    #[serde(default)]
    pub video: Option<VideoContext>,
    pub peers: u32,
    pub voice: u32,
    pub direct: u32,
    pub relay: u32,
    pub fps_in: u32,
    pub fps_out: u32,
    pub cpu_permille: u32,
    pub memory_mib: u32,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub elapsed_ms: u64,
    #[serde(default)]
    pub issue: Option<Issue>,
    pub gauges: Gauges,
    pub totals: Counters,
    pub rtt_p50_ms: Option<u32>,
    pub rtt_p95_ms: Option<u32>,
    pub jitter_p95_ms: Option<u32>,
    pub video_transit_p95_ms: Option<u32>,
    pub handover_max_ms: Option<u32>,
    #[serde(default)]
    pub first_frame_max_ms: Option<u32>,
    #[serde(default)]
    pub decode_interval_max_ms: Option<u32>,
    #[serde(default)]
    pub voice_interval_max_ms: Option<u32>,
}

/// Manual annotations deliberately carry no text, channel, or peer identity.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Issue {
    Voice,
    Video,
    Connection,
}
impl Issue {
    fn label(self) -> &'static str {
        match self {
            Self::Voice => "voice",
            Self::Video => "video",
            Self::Connection => "connection",
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub schema: u8,
    pub draft: u8,
    /// Random per recording, used only to de-duplicate manual exports.
    pub run: String,
    pub policy: Policy,
    pub samples: Vec<Sample>,
}

fn optional(value: Option<u32>) -> String {
    value.map(|v| v.to_string()).unwrap_or_default()
}
impl Report {
    pub fn csv(&self) -> String {
        let mut out = concat!(
            "schema,draft,run,policy,elapsed_ms,peers,voice,direct,relay,",
            "fps_in,fps_out,cpu_permille,memory_mib,rtt_p50_ms,rtt_p95_ms,",
            "jitter_p95_ms,video_transit_p95_ms,handover_max_ms",
        )
        .to_owned();
        Counters::append_header(&mut out);
        out.push_str(",first_frame_max_ms,decode_interval_max_ms,voice_interval_max_ms");
        out.push_str(",video_role,video_height,video_target_fps,viewers,helpers,issue\r\n");
        for row in &self.samples {
            let g = row.gauges;
            let t = row.totals;
            let _ = write!(
                out,
                "{},{},{},{:?},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                self.schema,
                self.draft,
                self.run,
                self.policy,
                row.elapsed_ms,
                g.peers,
                g.voice,
                g.direct,
                g.relay,
                g.fps_in,
                g.fps_out,
                g.cpu_permille,
                g.memory_mib,
                optional(row.rtt_p50_ms),
                optional(row.rtt_p95_ms),
                optional(row.jitter_p95_ms),
                optional(row.video_transit_p95_ms),
                optional(row.handover_max_ms)
            );
            t.append_values(&mut out);
            let _ = write!(
                out,
                ",{},{},{}",
                optional(row.first_frame_max_ms),
                optional(row.decode_interval_max_ms),
                optional(row.voice_interval_max_ms)
            );
            if let Some(v) = g.video {
                let _ = write!(
                    out,
                    ",{},{},{},{},{}",
                    v.role.label(),
                    v.height,
                    v.target_fps,
                    optional(v.viewers.map(u32::from)),
                    optional(v.helpers.map(u32::from))
                );
            } else {
                out.push_str(",,,,,");
            }
            out.push(',');
            out.push_str(row.issue.map_or("", Issue::label));
            out.push_str("\r\n");
        }
        out
    }
}

/// Values supplied by the embedding client. No caller-provided text is accepted.
#[derive(Clone, Copy, Default, Debug)]
pub struct ProcessSample {
    pub fps_in: u32,
    pub fps_out: u32,
    /// Leave zero when using Controller::decoded_frames().
    pub displayed_delta: u32,
    pub cpu_permille: u32,
    pub memory_mib: u32,
}

#[derive(Default)]
struct Histogram {
    /// 1 ms buckets through 2 s. Slower samples saturate the last bucket.
    buckets: Vec<u32>,
    count: u32,
}

impl Histogram {
    fn add(&mut self, value: u32) {
        if self.buckets.is_empty() {
            self.buckets.resize(2001, 0);
        }
        self.buckets[value.min(2000) as usize] += 1;
        self.count += 1;
    }
    fn percentile(&self, p: u32) -> Option<u32> {
        if self.count == 0 {
            return None;
        }
        let mut n = (self.count * p).div_ceil(100);
        for (value, count) in self.buckets.iter().enumerate() {
            if *count >= n {
                return Some(value as u32);
            }
            n -= count;
        }
        None
    }
}

/// Ephemeral upload rate of the protected video packets queued on this device.
/// This includes each source copy and volunteer forward, excluding estimates
/// of avoided traffic, headers and transport-level retransmissions.
#[derive(Default)]
pub(crate) struct UploadRate {
    last: Option<(Instant, (room_model::Id, u64), u64)>,
    kbps: Option<u32>,
}
impl UploadRate {
    pub fn update(
        &mut self,
        now: Instant,
        stream: Option<(room_model::Id, u64)>,
        totals: &Counters,
    ) -> Option<u32> {
        let Some(current) = stream else {
            *self = Self::default();
            return None;
        };
        let bytes = totals
            .video_source_bytes
            .saturating_add(totals.forwarded_bytes);
        if let Some((at, previous, before)) = self.last
            && previous == current
            && bytes >= before
        {
            let dt = now.saturating_duration_since(at);
            if dt < Duration::from_secs(1) {
                return self.kbps;
            }
            self.kbps = Some(((bytes - before) as f64 * 0.008 / dt.as_secs_f64()).round() as u32);
        } else {
            self.kbps = None;
        }
        self.last = Some((now, current, bytes));
        self.kbps
    }
}

#[derive(Default)]
pub(crate) struct Meter {
    pub totals: Counters,
    pub gauges: Gauges,
    pub recording: Option<Report>,
    start: Option<Instant>,
    baseline: Counters,
    last_ms: u64,
    rtt: Histogram,
    jitter: Histogram,
    transit: Histogram,
    handover: Option<u32>,
    first_frame: Option<u32>,
    decode_interval: Option<u32>,
    voice_interval: Option<u32>,
    issue: Option<Issue>,
    last_mark: Option<Instant>,
}
impl Meter {
    pub fn stop(&mut self) -> Option<String> {
        let old = self.recording.take().map(|report| report.run);
        *self = Self {
            totals: self.totals,
            ..Self::default()
        };
        old
    }
    pub fn start(&mut self, mode: Policy) {
        self.stop();
        self.baseline = self.totals;
        self.recording = Some(Report {
            schema: 1,
            draft: 1,
            run: format!("r{}", encode(random::<12>())),
            policy: mode,
            samples: vec![],
        });
        self.start = Some(Instant::now());
    }
    pub fn rtt(&mut self, ms: u32) {
        if self.start.is_some() {
            self.rtt.add(ms);
        }
    }
    pub fn path(&mut self, before: Option<bool>, relay: bool) {
        match (before, relay) {
            (Some(false), true) => self.totals.path_to_relay += 1,
            (Some(true), false) => self.totals.path_to_direct += 1,
            _ => {}
        }
    }
    pub fn voice_delivery(&mut self, previous: Option<Instant>, at: Instant) {
        // Require two decoded originals on a single unmuted track since
        // consent. A long pause can be invisible to the bounded gap estimate.
        if let (Some(start), Some(before)) = (self.start, previous)
            && before >= start
            && let Some(dt) = at.checked_duration_since(before)
        {
            let ms = dt.as_millis().min(u32::MAX as u128) as u32;
            self.voice_interval = Some(self.voice_interval.unwrap_or_default().max(ms));
        }
    }
    pub fn jitter(&mut self, ms: u32) {
        if self.start.is_some() {
            self.jitter.add(ms);
        }
    }
    pub fn transit(&mut self, ms: u32) {
        if self.start.is_some() {
            self.transit.add(ms);
        }
    }
    pub fn handover(&mut self, time: Duration) {
        self.totals.handovers += 1;
        self.handover = Some(
            self.handover
                .unwrap_or(0)
                .max(time.as_millis().min(u32::MAX as u128) as u32),
        );
    }
    pub fn process(&mut self, s: ProcessSample) {
        self.gauges.fps_in = s.fps_in;
        self.gauges.fps_out = s.fps_out;
        self.gauges.cpu_permille = s.cpu_permille;
        self.gauges.memory_mib = s.memory_mib;
        self.totals.video_displayed += u64::from(s.displayed_delta);
    }
    pub fn mark(&mut self, issue: Issue) -> anyhow::Result<()> {
        anyhow::ensure!(self.recording.is_some(), "A coleta está desativada.");
        anyhow::ensure!(
            self.last_mark
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(1)),
            "Aguarde um segundo antes de marcar outra falha."
        );
        self.issue = Some(issue);
        self.last_mark = Some(Instant::now());
        Ok(())
    }
    pub fn sample(&mut self, flush: bool) -> bool {
        let Some(start) = self.start else {
            return false;
        };
        let ms = start.elapsed().as_millis() as u64;
        if !flush && ms - self.last_ms < 10_000 {
            return false;
        }
        let report = self.recording.as_mut().unwrap();
        if report.samples.len() >= 8640 {
            report.samples.remove(0);
        }
        report.samples.push(Sample {
            elapsed_ms: ms,
            issue: self.issue.take(),
            gauges: self.gauges,
            totals: self.totals.since(self.baseline),
            rtt_p50_ms: self.rtt.percentile(50),
            rtt_p95_ms: self.rtt.percentile(95),
            jitter_p95_ms: self.jitter.percentile(95),
            video_transit_p95_ms: self.transit.percentile(95),
            handover_max_ms: self.handover.take(),
            first_frame_max_ms: self.first_frame.take(),
            decode_interval_max_ms: self.decode_interval.take(),
            voice_interval_max_ms: self.voice_interval.take(),
        });
        self.last_ms = ms;
        self.rtt = Histogram::default();
        self.jitter = Histogram::default();
        self.transit = Histogram::default();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn route_changes_ignore_first_samples_repeated_reports_and_prior_usage() {
        let mut m = Meter::default();
        m.path(Some(false), true);
        m.start(Policy::Hybrid);
        let mut last = None;
        for relay in [true, true, false, false, true, false] {
            m.path(last.replace(relay), relay);
        }
        m.path(None, true);
        assert!(m.sample(true));
        let sample = m.recording.unwrap().samples[0];
        assert_eq!(sample.totals.path_to_relay, 1);
        assert_eq!(sample.totals.path_to_direct, 2);
    }

    #[test]
    fn voice_intervals_ignore_prior_consent_and_reset_between_samples() {
        let mut m = Meter::default();
        m.start(Policy::Hybrid);
        let start = m.start.unwrap();
        let at = |ms| start + Duration::from_millis(ms);
        m.voice_delivery(Some(start - Duration::from_secs(1)), at(500));
        m.voice_delivery(None, at(500));
        assert!(m.sample(true));
        m.voice_delivery(Some(at(500)), at(1567));
        m.voice_delivery(Some(at(1567)), at(1577));
        assert!(m.sample(true));
        m.voice_delivery(None, at(9000));
        assert!(m.sample(true));
        let report = m.recording.as_ref().unwrap();
        let times: Vec<_> = report
            .samples
            .iter()
            .map(|s| s.voice_interval_max_ms)
            .collect();
        assert_eq!(times, [None, Some(1067), None]);
        assert!(report.csv().contains(",1067,"));
        m.stop();
        m.voice_delivery(Some(at(9000)), at(9100));
        assert!(m.voice_interval.is_none());
    }

    #[test]
    fn live_upload_counts_queued_copies_and_resets_between_publishers() {
        let mut rate = UploadRate::default();
        let now = Instant::now();
        let mut totals = Counters {
            video_source_bytes: 4500,
            ..Default::default()
        };
        let stream = Some((1, 7));
        assert_eq!(rate.update(now, stream, &totals), None);
        totals.video_source_bytes += 2 * 750_000;
        totals.video_avoided_bytes += 1_500_000;
        assert_eq!(
            rate.update(now + Duration::from_millis(500), stream, &totals),
            None
        );
        let now = now + Duration::from_millis(1200);
        assert_eq!(rate.update(now, stream, &totals), Some(10000));
        let next = Some((2, 7));
        assert_eq!(rate.update(now, next, &totals), None);
        totals.forwarded_bytes = 250_000;
        assert_eq!(
            rate.update(now + Duration::from_secs(1), next, &totals),
            Some(2000)
        );
        assert_eq!(
            rate.update(now + Duration::from_secs(2), None, &totals),
            None
        );
        assert_eq!(
            rate.update(now + Duration::from_secs(3), next, &totals),
            None
        );
    }

    #[test]
    fn completed_frames_use_the_collection_boundary_and_survive_decoder_restarts() {
        let frames = DecodedFrames::default();
        let mut meter = Meter::default();
        frames.completed();
        frames.collect(&mut meter);
        meter.start(Policy::Hybrid);
        for n in [90, 30, 0] {
            let current = frames.clone();
            std::thread::spawn(move || {
                for _ in 0..n {
                    current.completed();
                }
            })
            .join()
            .unwrap();
            frames.collect(&mut meter);
            assert!(meter.sample(true));
        }
        let actual: Vec<_> = meter
            .recording
            .take()
            .unwrap()
            .samples
            .iter()
            .map(|s| s.totals.video_displayed)
            .collect();
        assert_eq!(actual, [90, 120, 120]);
        assert_eq!(meter.totals.video_displayed, 121);
    }

    #[test]
    fn format_and_fanout_survive_export_without_stream_identifiers() -> anyhow::Result<()> {
        let mut m = Meter::default();
        m.start(Policy::Hybrid);
        let context = VideoContext {
            role: VideoRole::Source,
            height: 1080,
            target_fps: 60,
            viewers: Some(4),
            helpers: Some(1),
        };
        m.gauges.video = Some(context);
        assert!(m.sample(true));
        m.gauges.video = Some(VideoContext {
            role: VideoRole::Viewer,
            viewers: None,
            helpers: None,
            ..context
        });
        assert!(m.sample(true));
        m.gauges.video = None;
        assert!(m.sample(true));
        let report = m.recording.unwrap();
        let csv = report.csv();
        let rows: Vec<_> = csv.lines().collect();
        assert!(rows.iter().all(|r| r.split(',').count() == 54));
        assert!(rows[1].ends_with(",source,1080,60,4,1,"));
        assert!(rows[2].ends_with(",viewer,1080,60,,,"));
        assert!(rows[3].ends_with(",,,,,,"));
        let mut old = serde_json::to_value(report)?;
        assert!(!old.to_string().contains("stream"));
        old["samples"][2]["gauges"]
            .as_object_mut()
            .unwrap()
            .remove("video");
        let restored: Report = serde_json::from_value(old)?;
        assert_eq!(restored.samples[0].gauges.video, Some(context));
        assert!(restored.samples[2].gauges.video.is_none());
        Ok(())
    }

    #[test]
    fn annotations_are_opt_in_and_only_apply_to_one_window() -> anyhow::Result<()> {
        let mut m = Meter::default();
        assert!(m.mark(Issue::Voice).is_err());
        m.start(Policy::Hybrid);
        m.mark(Issue::Video)?;
        assert!(m.sample(true));
        assert!(m.mark(Issue::Connection).is_err());
        assert!(m.sample(true));
        let r = m.recording.as_ref().unwrap();
        assert_eq!(r.samples[0].issue, Some(Issue::Video));
        assert_eq!(r.samples[1].issue, None);
        assert!(r.csv().lines().nth(1).unwrap().ends_with(",video"));
        m.stop();
        assert!(m.mark(Issue::Voice).is_err());
        Ok(())
    }
    #[test]
    fn opt_in_resets_private_period_and_csv_matches_json() -> anyhow::Result<()> {
        let mut m = Meter::default();
        m.totals.up_bytes = 444;
        m.rtt(1000);
        assert!(!m.sample(true));
        assert!(m.recording.is_none());
        m.start(Policy::Hybrid);
        for i in 1..=100 {
            m.rtt(i);
        }
        m.jitter(12);
        m.totals.up_bytes += 77;
        assert!(m.sample(true));
        assert_eq!(m.totals.up_bytes, 521);
        let r = m.recording.as_ref().unwrap();
        let s = r.samples[0];
        assert_eq!(
            (
                s.rtt_p50_ms,
                s.rtt_p95_ms,
                s.jitter_p95_ms,
                s.video_transit_p95_ms
            ),
            (Some(50), Some(95), Some(12), None)
        );
        let csv = r.csv();
        assert!(csv.contains(",77,"));
        assert_eq!(
            csv.lines().next().unwrap().split(',').count(),
            csv.lines().nth(1).unwrap().split(',').count()
        );
        assert_eq!(csv.lines().nth(1).unwrap().split(',').nth(18), Some("77"));
        let data = serde_json::to_string(r)?;
        let id = r.run.clone();
        assert_eq!(m.stop(), Some(id));
        assert_eq!(m.totals.up_bytes, 521);
        assert!(!m.sample(true));
        let _: Report = serde_json::from_str(&data)?;
        for disallowed in [
            "name",
            "profile",
            "address",
            "server",
            "channel",
            "invite",
            "secret",
            "avatar",
            "message",
            "device",
            "timestamp",
        ] {
            assert!(!data.contains(&format!("\"{disallowed}\"")));
        }
        Ok(())
    }
}
