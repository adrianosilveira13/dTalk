use super::*;

const HANDLE: f32 = 18.;
const MIN_PANE: f32 = 84.;

struct Split {
    bounds: Rect,
    usable: f32,
    minimum: u8,
}

impl Split {
    fn new(bounds: Rect) -> Self {
        let usable = (bounds.height() - HANDLE).max(0.);
        // Use the effective percentage for this window without overwriting
        // the preference when a call starts or the window shrinks.
        let minimum = (100. * MIN_PANE / usable).ceil().clamp(10., 50.) as u8;
        Self {
            bounds,
            usable,
            minimum,
        }
    }

    fn clamp(&self, percent: u8) -> u8 {
        percent.clamp(self.minimum, 100 - self.minimum)
    }

    fn percent_at(&self, y: f32) -> u8 {
        let position = y - self.bounds.top() - HANDLE / 2.;
        self.clamp((100. * position / self.usable).round() as u8)
    }

    fn panes(&self, percent: u8) -> (Rect, Rect, Rect) {
        let r = self.bounds;
        let height = (self.usable * f32::from(self.clamp(percent)) / 100.).round();
        let channels = rect(r.left(), r.top(), r.width(), height);
        let handle = rect(
            r.left(),
            channels.bottom(),
            r.width(),
            r.height().min(HANDLE),
        );
        let members = Rect::from_min_max(handle.left_bottom(), r.right_bottom());
        (channels, handle, members)
    }
}

impl App {
    pub(super) fn split_sidebar(&mut self, ui: &Ui, r: Rect) -> (Rect, Rect) {
        let split = Split::new(r);
        let current = split.clamp(self.overrides.channel_percent.unwrap_or(50));
        let mut percent = current;
        let (_, handle, _) = split.panes(current);
        let id = ui.scope_id().with("split-sidebar");
        let a = ui
            .interact(handle, id, Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::ResizeVertical);
        if a.clicked() || a.drag_started() || a.drag_stopped() {
            a.request_focus();
        }
        if a.double_clicked() {
            percent = 50;
        } else if a.dragged_by(PointerButton::Primary)
            && let Some(pos) = a.interact_pointer_pos()
        {
            percent = split.percent_at(pos.y);
        } else if ui.memory(|m| m.has_focus(id)) && ui.is_enabled() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    EventFilter {
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
            ui.input_mut(|input| {
                if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    percent = split.clamp(current - 5);
                } else if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    percent = split.clamp(current + 5);
                } else if input.consume_key(Modifiers::NONE, Key::Home) {
                    percent = 50;
                }
            });
        }
        if percent != current {
            self.overrides.channel_percent = (percent != 50).then_some(percent);
            self.save_pending = true;
        }
        if a.drag_stopped() || (percent != current && !a.dragged()) {
            self.flush_prefs();
        }

        let (channels, grip, members) = split.panes(percent);
        let hover = transition(
            ui.ctx(),
            id.with("hover"),
            a.hovered() || a.dragged() || a.has_focus(),
            0.12,
        );
        line(
            ui,
            grip.left_center(),
            grip.right_center(),
            LINE.lerp_to_gamma(VIOLET, hover),
        );
        let handle = Rect::from_center_size(grip.center(), vec2(34. + 10. * hover, 4.));
        bg(ui, handle.expand2(vec2(5., 0.)), 2, SIDE);
        bg(ui, handle, 2, DIM.lerp_to_gamma(LILAC, hover));
        tip(
            a,
            "Arraste ou use ↑ e ↓ para ajustar. Clique duas vezes para dividir ao meio.",
        );
        (channels, members)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divider_keeps_both_panes_usable_at_all_supported_sizes() {
        for height in [290., 385., 533., 628., 1100.] {
            let r = rect(82., 106., 218., height);
            let split = Split::new(r);
            for percent in [0, 10, 40, 50, 60, 90, 100, u8::MAX] {
                let (above, grip, below) = split.panes(percent);
                assert!(above.height() >= MIN_PANE && below.height() >= MIN_PANE);
                assert_eq!(above.top(), r.top());
                assert_eq!(above.bottom(), grip.top());
                assert_eq!(below.top(), grip.bottom());
                assert_eq!(below.bottom(), r.bottom());
                assert_eq!(split.percent_at(grip.center().y), split.clamp(percent));
            }
            let (top, _, bottom) = split.panes(50);
            assert!((top.height() - bottom.height()).abs() <= 1.);
        }
    }
}
