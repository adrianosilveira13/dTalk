//! Optional native test. Both guests minimize while real codec workers continue.
use super::*;

#[derive(Default)]
pub(super) struct Background {
    pub(super) seconds: u32,
    hidden: Option<Instant>,
    pub(super) restored: bool,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    remapped: bool,
    elapsed: Duration,
    baseline: Option<(Instant, u64)>,
    frames: u64,
}

impl Background {
    pub(super) fn extend(test: &str, plan: &mut Vec<(f32, Step)>) -> Self {
        if !matches!(test, "p2p-source" | "p2p-sink") {
            return Self::default();
        }
        let Some(seconds) = std::env::var("MOXIM_QA_MINIMIZED")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|s| (10..=3600).contains(s))
        else {
            return Self::default();
        };
        let (end, _) = plan.pop().unwrap();
        if test == "p2p-sink" {
            plan.push((15.92, Hit(Key::Escape)));
        }
        plan.extend([
            (16.4, Log("foreground")),
            (17., Minimize),
            (18., Log("restored")),
            (18.35, Await(Await::BothRestored)),
            (end, Close),
        ]);
        Self {
            seconds,
            ..Self::default()
        }
    }

    pub(super) fn sample(&mut self, ctx: &Context, mesh: &peer_rooms::Controller, source: bool) {
        if self.seconds == 0 || self.restored {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        let minimized = ctx.input(|input| input.viewport().minimized.unwrap_or_default());
        if minimized {
            let view = mesh.view();
            if view.sampled_at >= *self.hidden.get_or_insert_with(Instant::now) {
                let frames = if source {
                    view.totals.video_encoded
                } else {
                    view.totals.video_displayed
                };
                let (start, count) = *self.baseline.get_or_insert((view.sampled_at, frames));
                self.elapsed = view.sampled_at.saturating_duration_since(start);
                self.frames = frames.saturating_sub(count);
            }
        }
        // A slow minimize event or a stale sample cannot shorten the trial.
        // Only count one continuous interval observed as minimized.
        if self.elapsed >= Duration::from_secs(u64::from(self.seconds)) {
            self.restored = !minimized;
            // X11 activation can be denied when both QA clients deiconify.
            // Remap this test window once, then still require a visible frame.
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            if minimized
                && !self.remapped
                && self.elapsed >= Duration::from_secs(u64::from(self.seconds) + 1)
            {
                self.remapped = true;
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            }
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        } else if !minimized && self.hidden.is_some() {
            self.hidden = None;
            self.baseline = None;
            self.elapsed = Duration::ZERO;
            self.frames = 0;
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
    }

    pub(super) fn log(&self, f: &mut std::fs::File) {
        if self.seconds > 0 {
            let _ = writeln!(
                f,
                "minimized_ms={} frames={} restored={}",
                self.elapsed.as_millis(),
                self.frames,
                self.restored
            );
        }
    }
}
