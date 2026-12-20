//! A reduced operating point needs a fresh stream and decoder. Keep the
//! original source, user permissions and preview choice across the switch.
use super::*;
use crate::media::video::Rate;
use peer_rooms::VideoPressure;

fn reduced(
    mut cfg: Capture,
    stream: u64,
    pressure: VideoPressure,
    game_active: bool,
) -> Option<Capture> {
    if !matches!(cfg.rate, Rate::Adaptive(_)) {
        return None;
    }
    let (quality, kbps) = pressure.lower_target(stream, cfg.quality, cfg.rate.kbps(cfg.quality))?;
    cfg.rate = Rate::Adaptive(kbps);
    cfg.quality = quality;
    cfg.audio &= game_active;
    Some(cfg)
}

impl Worker {
    pub(super) fn adapt(&mut self) {
        if let Some(pressure) = self.link.control.video_pressure() {
            self.apply_pressure(pressure);
        }
    }

    pub(super) fn apply_pressure(&mut self, pressure: VideoPressure) {
        let (Some(cfg), Some(live), Some(enc)) =
            (self.capture, self.live.as_ref(), self.encoder.as_ref())
        else {
            return;
        };
        if self.pending.is_some()
            || self.video_edit.is_some()
            || self.preparing.is_some()
            || self.voice == 0
            || live.user != self.me
            || self.sent_frames == 0
            || enc.started.elapsed() < Duration::from_secs(3)
        {
            return;
        }
        let Some(target) = reduced(
            cfg,
            live.stream,
            pressure,
            self.game.is_some() && live.audio,
        ) else {
            return;
        };
        self.act(Action::Go {
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            grant: self.grant.clone(),
            room: self.voice,
            capture: target,
            replace: Some(live.stream),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reduction_never_changes_the_source_or_reenables_sound() {
        let pressure = VideoPressure {
            stream: 10,
            admitted_kbps: 2000,
        };
        let mut cfg = Capture {
            source: Target::Window { handle: 6, pid: 7 },
            quality: Quality::default(),
            rate: Rate::Adaptive(0),
            audio: true,
            cursor: false,
            codec: Codec::Auto,
        };
        let lower = reduced(cfg, 10, pressure, false).unwrap();
        assert_eq!(lower.rate, Rate::Adaptive(1300));
        assert_eq!(lower.source, cfg.source);
        assert_eq!(lower.codec, cfg.codec);
        assert!(!lower.audio && !lower.cursor);
        assert!(reduced(cfg, 10, pressure, true).unwrap().audio);
        assert!(reduced(cfg, 9, pressure, true).is_none());
        cfg.audio = false;
        assert!(!reduced(cfg, 10, pressure, true).unwrap().audio);
        for rate in [
            Rate::High,
            Rate::Balanced,
            Rate::Economy,
            Rate::Adaptive(750),
        ] {
            cfg.rate = rate;
            assert!(reduced(cfg, 10, pressure, true).is_none());
        }
    }
}
