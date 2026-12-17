//! Completion times come from the decoder, independent of repaint frequency.
//! No clock reading or stream identity enters a report.
use super::Meter;
use room_model::Id;
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};

type Source = (Id, Id, u64);

#[derive(Default)]
struct State {
    count: u64,
    source: Option<Source>,
    recording: bool,
    since: Option<Instant>,
    previous: Option<Instant>,
    first: Option<u32>,
    interval: Option<u32>,
}

/// Local completion observer. Pass a scoped clone to each remote decoder.
#[derive(Clone, Default)]
pub struct DecodedFrames {
    shared: Arc<Mutex<State>>,
    source: Option<Source>,
}

impl DecodedFrames {
    fn state(&self) -> MutexGuard<'_, State> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Late callbacks from this decoder will be ignored after a source change.
    pub fn for_stream(&self, room: Id, publisher: Id, stream: u64) -> Self {
        Self {
            shared: self.shared.clone(),
            source: Some((room, publisher, stream)),
        }
    }

    pub fn completed(&self) {
        self.complete_at(Instant::now());
    }

    fn complete_at(&self, at: Instant) {
        let mut s = self.state();
        if self.source.is_some() && self.source != s.source {
            return;
        }
        s.count += 1;
        if !s.recording || s.source.is_none() {
            return;
        }
        let ms = |old| {
            at.saturating_duration_since(old)
                .as_millis()
                .min(u32::MAX as u128) as u32
        };
        if let Some(since) = s.since.take() {
            s.first = s.first.max(Some(ms(since)));
        }
        if let Some(last) = s.previous.replace(at) {
            s.interval = s.interval.max(Some(ms(last)));
        }
    }

    pub(crate) fn watch(&self, source: Option<Source>, recording: bool, at: Instant) {
        let mut s = self.state();
        let switched = source != s.source;
        if switched || recording != s.recording {
            // Opting in halfway through a broadcast is not a fresh start.
            s.since = (switched && recording && source.is_some()).then_some(at);
            s.previous = None;
            s.source = source;
            s.recording = recording;
        }
        if !recording {
            s.first = None;
            s.interval = None;
        }
    }

    pub(crate) fn collect(&self, meter: &mut Meter) {
        let mut s = self.state();
        meter.totals.video_displayed += std::mem::take(&mut s.count);
        if meter.recording.is_some() {
            meter.first_frame = meter.first_frame.max(s.first.take());
            meter.decode_interval = meter.decode_interval.max(s.interval.take());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Policy;
    use std::time::Duration;

    #[test]
    fn decoded_intervals_span_samples_but_never_sources_or_opt_out() {
        let mut meter = Meter::default();
        let frames = DecodedFrames::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let a = frames.for_stream(4, 8, 12);
        let b = frames.for_stream(4, 7, 12);
        frames.watch(a.source, false, at(0));
        a.complete_at(at(500));
        frames.collect(&mut meter);
        meter.start(Policy::Hybrid);
        frames.watch(a.source, true, at(700));
        a.complete_at(at(900));
        a.complete_at(at(917));
        frames.collect(&mut meter);
        assert!(meter.sample(true));
        frames.watch(a.source, true, at(1200));
        a.complete_at(at(1717));
        frames.collect(&mut meter);
        frames.watch(b.source, true, at(3000));
        a.complete_at(at(3010));
        b.complete_at(at(3420));
        b.complete_at(at(3437));
        frames.collect(&mut meter);
        assert!(meter.sample(true));
        frames.watch(None, true, at(3500));
        b.complete_at(at(3700));
        frames.collect(&mut meter);
        assert!(meter.sample(true));

        let samples = &meter.recording.as_ref().unwrap().samples;
        assert_eq!(samples[0].first_frame_max_ms, None);
        assert_eq!(samples[0].decode_interval_max_ms, Some(17));
        assert_eq!(samples[1].first_frame_max_ms, Some(420));
        assert_eq!(samples[1].decode_interval_max_ms, Some(800));
        assert_eq!(samples[2].first_frame_max_ms, None);
        assert_eq!(samples[2].decode_interval_max_ms, None);
        assert_eq!(samples[2].totals.video_displayed, 5);
        assert!(
            meter
                .recording
                .as_ref()
                .unwrap()
                .csv()
                .contains(",420,800,")
        );

        meter.stop();
        frames.watch(b.source, false, at(3800));
        b.complete_at(at(5000));
        frames.collect(&mut meter);
        assert_eq!(meter.first_frame, None);
        assert_eq!(meter.decode_interval, None);
    }
}
