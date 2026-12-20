//! Apply video edits to the current capture only. A replacement stream gets
//! a new decoder, but keeps the source, bandwidth policy and voice session.
use super::*;

impl Worker {
    pub(super) fn edit_video(
        &mut self,
        stream: u64,
        quality: Option<Quality>,
        codec: Option<Codec>,
        cursor: Option<bool>,
    ) {
        let Some(current) = self.capture else { return };
        if !self
            .live
            .as_ref()
            .is_some_and(|l| l.user == self.me && l.stream == stream)
            || self.pending.is_some()
        {
            return;
        }
        // Combine several quick clicks into one restart of the encoder.
        let mut cfg = self.video_edit.map_or(current, |(_, c)| c);
        if let Some(quality) = quality.filter(|q| q.valid()) {
            cfg.quality = quality;
        }
        if let Some(codec) = codec {
            cfg.codec = codec;
        }
        if let Some(cursor) = cursor {
            cfg.cursor = cursor;
        }
        self.video_edit = (cfg.quality != current.quality
            || cfg.codec != current.codec
            || (cfg.cursor != current.cursor && current.source != Target::Demo))
            .then_some((Instant::now(), cfg));
    }

    pub(super) fn apply_video_edit(&mut self) {
        let Some((since, mut cfg)) = self.video_edit else {
            return;
        };
        if since.elapsed() < Duration::from_millis(300)
            || self.preparing.is_some()
            || self.encoder.is_none()
        {
            return;
        }
        self.video_edit = None;
        let Some(live) = self.live.as_ref().filter(|l| l.user == self.me) else {
            return;
        };
        // Losing game audio during a broadcast must not silently turn it back on.
        cfg.audio &= self.game.is_some() && live.audio;
        self.act(Action::Go {
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            grant: self.grant.clone(),
            room: self.voice,
            capture: cfg,
            replace: Some(live.stream),
        });
        if let Some(pending) = &mut self.pending {
            pending.keep_preview = true;
        }
    }
}
