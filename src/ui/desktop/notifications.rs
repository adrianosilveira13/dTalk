//! Desktop alerts aggregate activity into two bits. No profile, server,
//! identifier, count, draft or message content reaches a native notification.
use super::*;

#[derive(Default)]
pub(super) struct Alerts {
    pub unread: bool,
    #[cfg(debug_assertions)]
    pub candidates: usize,
    last: Option<Instant>,
}

impl Alerts {
    fn update(
        &mut self,
        enabled: bool,
        focused: bool,
        unread: bool,
        new: bool,
        now: Instant,
    ) -> Option<UserAttentionType> {
        self.unread = enabled && unread;
        #[cfg(debug_assertions)]
        if self.unread && new {
            self.candidates += 1;
        }
        if !self.unread || focused {
            return self.last.take().map(|_| UserAttentionType::Reset);
        }
        if !new
            || self
                .last
                .is_some_and(|at| now.saturating_duration_since(at) < Duration::from_secs(10))
        {
            return None;
        }
        self.last = Some(now);
        Some(UserAttentionType::Informational)
    }
}

impl Desktop {
    pub(super) fn update_chat_alerts(&mut self, ctx: &Context) {
        let enabled = self.home.prefs.appearance.reading.desktop_alerts;
        let mut unread = false;
        let mut new = false;
        for page in self.open.values_mut() {
            let pending = std::mem::take(&mut page.chat_ui.alert_pending);
            if enabled && (!page.unread.is_empty() || page.direct_unread() > 0) {
                unread = true;
                new |= pending;
            }
        }
        let focused = ctx.input(|i| i.focused && i.viewport().minimized != Some(true));
        let Some(request) =
            self.notifications
                .update(enabled, focused, unread, new, Instant::now())
        else {
            return;
        };
        if self.home.qa {
            return;
        }
        #[cfg(any(windows, target_os = "linux"))]
        if matches!(request, UserAttentionType::Informational)
            && let Some(tray) = self.tray.as_ref()
        {
            tray.announce_chat();
        }
        ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(request));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_alerts_are_opt_in_coalesced_and_never_replay_history() {
        let mut alerts = Alerts::default();
        let now = Instant::now();
        assert!(alerts.update(false, false, true, true, now).is_none());
        assert!(!alerts.unread);
        assert!(alerts.update(true, false, true, false, now).is_none());
        assert!(alerts.unread);
        assert!(alerts.update(true, true, true, true, now).is_none());
        assert!(alerts.update(true, false, true, false, now).is_none());
        assert!(matches!(
            alerts.update(true, false, true, true, now),
            Some(UserAttentionType::Informational)
        ));
        assert!(
            alerts
                .update(true, false, true, true, now + Duration::from_secs(9))
                .is_none()
        );
        assert!(matches!(
            alerts.update(true, false, true, true, now + Duration::from_secs(10)),
            Some(UserAttentionType::Informational)
        ));
        assert!(matches!(
            alerts.update(true, true, true, false, now),
            Some(UserAttentionType::Reset)
        ));
        assert!(alerts.unread);
        assert!(alerts.update(true, false, false, true, now).is_none());
        assert!(!alerts.unread);
    }
}
