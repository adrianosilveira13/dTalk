//! Compositors may give a window fewer logical pixels than requested, e.g.
//! after a fractional scaling change or when moving to a smaller monitor.
//! Keep controls reachable, then restore the user's zoom when space returns.
use super::*;

#[derive(Default)]
pub(super) struct WindowScale {
    constrained: Option<(f32, f32)>,
}

impl WindowScale {
    pub fn new(initial: f32) -> Self {
        Self {
            constrained: (initial < 1.).then_some((initial, 1.)),
        }
    }

    pub fn update(&mut self, ctx: &Context) {
        let current = ctx.zoom_factor();
        if let Some(target) = self.fit(ctx.viewport_rect().size(), current) {
            ctx.set_zoom_factor(target);
        }
    }

    fn fit(&mut self, points: Vec2, current: f32) -> Option<f32> {
        let size = points * current;
        if !size.is_finite() || size.x < 320. || size.y < 210. {
            return None;
        }
        // A keyboard zoom change while constrained establishes a new preference.
        let requested = self
            .constrained
            .filter(|(last, _)| (current - last).abs() < 0.001)
            .map_or(current, |(_, user)| user);
        let available = (size.x / 930.).min(size.y / 610.).max(0.5);
        let target = requested.min(available);
        // Avoid a resize/repaint loop caused by tiny round-off differences.
        if (target - current).abs() < 0.001 {
            return None;
        }
        self.constrained = (target < requested).then_some((target, requested));
        Some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scaled_window_keeps_both_axes_and_restores_user_zoom() {
        let mut scale = WindowScale::default();
        let window = vec2(840., 525.);
        let small = scale.fit(window, 1.).unwrap();
        assert!((window / small).x >= 930. && (window / small).y >= 609.99);
        assert_eq!(scale.fit(window / small, small), None);
        assert_eq!(scale.fit(Vec2::ZERO, small), None);
        assert_eq!(scale.fit(vec2(1250., 780.) / small, small), Some(1.));
        assert_eq!(scale.fit(window / 0.75, 0.75), None);
        assert_eq!(scale.fit(vec2(1400., 800.) / 1.2, 1.2), None);
    }
    #[test]
    fn restores_after_app_start_on_a_small_monitor() {
        let mut scale = WindowScale::new(0.8);
        assert_eq!(scale.fit(vec2(930., 610.), 0.8), None);
        assert_eq!(scale.fit(vec2(1200., 780.), 0.8), Some(1.));
    }
}
