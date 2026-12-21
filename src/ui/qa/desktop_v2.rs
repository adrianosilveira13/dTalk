//! All peer scenarios run against disposable loopback servers.
use super::*;

pub(super) fn room() -> Vec<(f32, Step)> {
    vec![
        (0.45, Await(Await::Ready)),
        (0.7, Shot("glass-first")),
        (0.85, Tap("channel-Voice-0")),
        (1.55, Shot("glass-call")),
        (1.8, EnrollPair),
        (2., Await(Await::Invite)),
        (2.3, OpenGroup(2, 0)),
        (2.6, Await(Await::Three)),
        (2.97, Shot("glass-group")),
        (3.1, Tap("members-tab")),
        (3.5, Shot("glass-members")),
        (3.75, Secondary("active-guest")),
        (4.1, Shot("glass-person")),
        (4.25, Hit(Key::Escape)),
        (4.43, Tap("channels-tab")),
        (4.8, Tap("channel-Text-0")),
        (5.22, Shot("glass-text")),
        (5.55, Tap("channel-Voice-0")),
        (6.05, ClickSoundboard),
        (6.45, Shot("glass-board")),
        (6.6, Hit(Key::Escape)),
        (6.77, Tap("chat-close")),
        (7.11, Resize(930., 610.)),
        (7.55, Shot("glass-compact")),
        (7.7, Tap("toggle-chat")),
        (8.1, Shot("glass-small-chat")),
        (8.33, Tap("desktop-home")),
        (8.7, Shot("glass-home-call")),
        (8.97, Tap("back-to-call")),
        (9.4, Shot("glass-return")),
        (9.62, Tap("soundboard-sidebar")),
        (9.96, Shot("glass-side-board")),
        (10.18, Tap("add-sound")),
        (10.47, Shot("glass-side-add")),
        (10.62, Hit(Key::Escape)),
        (10.91, Shot("glass-side-back")),
        (11.07, Hit(Key::Escape)),
        (11.3, Tap("members-tab")),
        (11.6, Tap("soundboard-sidebar")),
        (11.92, Shot("glass-side-members")),
        (12.09, Resize(1380., 860.)),
        (12.62, Shot("glass-side-resized")),
        (12.81, Hit(Key::Escape)),
        (13.03, Tap("channels-tab")),
        (13.31, Tap("channel-Text-0")),
        (13.53, Tap("soundboard-sidebar")),
        (13.93, Shot("glass-side-text")),
        (14.12, Hit(Key::Escape)),
        (14.33, Tap("channel-Voice-0")),
        (14.58, Tap(r#"("quick-audio", CallMic)"#)),
        (14.89, Shot("glass-input")),
        (15.12, Tap(r#"("quick-audio", CallHeadphones)"#)),
        (15.41, Shot("glass-output")),
        (15.66, Hit(Key::Escape)),
        (15.9, Hit(Key::Enter)),
        (16.2, Shot("glass-output-enter")),
        (16.43, Close),
    ]
}

pub(super) fn home() -> Vec<(f32, Step)> {
    vec![
        (0.55, Shot("glass-home")),
        (0.88, Resize(930., 610.)),
        (1.4, Shot("glass-home-small")),
        (1.7, Close),
    ]
}

pub(super) fn privacy() -> Vec<(f32, Step)> {
    vec![
        (0.65, Tap("privacy-hub")),
        (1.14, Shot("privacy-center")),
        (1.39, Tap("privacy-protection")),
        (1.8, Shot("privacy-protection")),
        (2.0, Tap("privacy-back")),
        (2.2, Tap("privacy-route")),
        (2.49, PointAt("privacy-body")),
        (2.61, Scroll(-18.)),
        (3.22, Tap("route-relay")),
        (3.64, Shot("privacy-relay")),
        (3.88, Tap("privacy-back")),
        (4.11, Tap("privacy-local")),
        (4.52, Shot("privacy-local")),
        (4.65, PointAt("privacy-body")),
        (4.76, Scroll(-18.)),
        (5.36, Tap("local-recovery")),
        (5.65, Shot("privacy-recovery")),
        (5.74, PointAt("privacy-body")),
        (5.85, Scroll(-18.)),
        (6.49, Tap("new-backup")),
        (6.82, PointAt("privacy-body")),
        (6.96, Scroll(-18.)),
        (7.55, Tap("choose-archive")),
        (7.93, Shot("privacy-backup")),
        (8.24, Tap("privacy-back")),
        (8.60, Tap("import-backup")),
        (8.99, Shot("privacy-restore")),
        (9.21, Tap("prefs-Appearance")),
        (9.62, Shot("themes")),
        (9.83, Tap("(\"palette\", 3)")),
        (10.05, Tap("reduce-motion")),
        (10.39, Shot("themes-green")),
        (10.7, Tap("prefs-Language")),
        (11.04, Shot("languages")),
        (11.25, Tap("(\"language\", 5)")),
        (11.62, Shot("languages-ja")),
        (11.85, Tap("(\"language\", 1)")),
        (12.24, Shot("languages-en")),
        (12.52, Tap("prefs-close")),
        (12.93, Shot("home-green")),
        (13.18, Close),
    ]
}

pub(super) fn trust() -> Vec<(f32, Step)> {
    vec![
        (0.55, Await(Await::Ready)),
        (0.84, Tap("channel-Voice-0")),
        (1.31, EnrollPair),
        (1.54, Await(Await::Invite)),
        (1.77, OpenGroup(2, 0)),
        (2.15, Await(Await::Three)),
        (2.72, Tap("privacy-hub")),
        (3.25, Tap("privacy-devices")),
        (3.67, Shot("device-list")),
        (4., Tap("device-1")),
        (4.38, Shot("device-code")),
        (4.77, Tap("trust-confirm")),
        (5., Tap("verify")),
        (5.4, Shot("device-trusted")),
        (5.68, Tap("device-1")),
        (6.01, Tap("block-device")),
        (6.44, Shot("device-blocked")),
        (6.74, Tap("privacy-back")),
        (7.03, Tap("privacy-route")),
        (7.41, Shot("privacy-isolated")),
        (7.66, Close),
    ]
}

pub(super) fn welcome() -> Vec<(f32, Step)> {
    vec![
        (1.3, Shot("welcome-1")),
        (1.5, Hit(Key::ArrowRight)),
        (2.55, Shot("welcome-2")),
        (2.78, Hit(Key::ArrowRight)),
        (3.9, Shot("welcome-3")),
        (4.1, Hit(Key::ArrowRight)),
        (5.22, Shot("welcome-4")),
        (5.44, Hit(Key::ArrowRight)),
        (6.51, Shot("welcome-5")),
        (6.71, Hit(Key::ArrowRight)),
        (7.84, Shot("welcome-6")),
        (8., Hit(Key::Escape)),
        (8.49, Shot("welcome-after")),
        (8.85, Close),
    ]
}

// Exercise both cancel and submit using the actual message ids and only
// synthetic messages in this isolated server.
pub(super) fn actions() -> Vec<(f32, Step)> {
    vec![
        (0.45, Await(Await::Ready)),
        (0.8, Tap("channel-Text-0")),
        (1., Tap("composer")),
        (1.21, Type("All set for the next round?")),
        (1.43, Hit(Key::Enter)),
        (1.88, Shot("actions-thread")),
        (2.08, Modified(Key::F, Modifiers::CTRL)),
        (2.36, Type("next round")),
        (2.75, Shot("actions-search")),
        (2.94, Hit(Key::Escape)),
        (3.13, Tap("visible-message")),
        (3.5, Shot("actions-message")),
        (3.67, Tap("message-action-2")),
        (4., Shot("actions-edit")),
        (4.25, Tap("emoji")),
        (4.61, Shot("actions-emoji")),
        (4.89, Tap("(\"emoji\", \"💯\")")),
        (5.21, Tap("send")),
        (5.59, Shot("actions-edited")),
        (5.81, Secondary("visible-message")),
        (6.03, Tap("message-action-3")),
        (6.44, Shot("actions-delete-message")),
        (6.72, Tap("back")),
        (7., Shot("actions-kept")),
        (7.22, Secondary("visible-message")),
        (7.53, Tap("message-action-3")),
        (7.78, Tap("confirm")),
        (8.22, Shot("actions-erased")),
        (8.47, Tap("active-server")),
        (8.61, Tap("active-options")),
        (8.81, Shot("actions-server-menu")),
        (9., Tap("server-action-2")),
        (9.34, Shot("actions-edit-server")),
        (9.5, Hit(Key::Escape)),
        (9.78, Tap("add-text")),
        (10.08, Type("off-topic")),
        (10.52, Shot("actions-create")),
        (10.74, Tap("submit")),
        (11.33, Secondary("channel-Text-1")),
        (11.81, Shot("actions-channel")),
        (12., Tap("delete")),
        (12.33, Shot("actions-delete-channel")),
        (12.58, Tap("confirm")),
        (13., Shot("actions-removed")),
        (13.35, Tap("active-server")),
        (13.49, Tap("active-options")),
        (13.59, Tap("server-action-4")),
        (14., Shot("actions-clear-chat")),
        (14.28, Hit(Key::Escape)),
        (14.57, Tap("members-tab")),
        (14.97, Shot("actions-text-members")),
        (15.22, Close),
    ]
}

pub(super) fn guide() -> Vec<(f32, Step)> {
    vec![
        (0.58, Resize(930., 610.)),
        (1.13, Hit(Key::F1)),
        (1.53, Shot("guide-help")),
        (1.8, Tap("tutorial")),
        (2.32, Shot("guide-topics")),
        (2.53, Tap("guide-packages")),
        (2.82, Shot("guide-packages")),
        (3.12, Tap("packages-back")),
        (3.45, Tap("guide-back")),
        (3.76, Tap("configure-keys")),
        (4.02, Shot("guide-keys")),
        (4.34, Hit(Key::Escape)),
        (4.68, Hit(Key::F1)),
        (5., Tap("replay-welcome")),
        (5.84, Shot("guide-replay")),
        (6.12, Hit(Key::ArrowRight)),
        (6.64, Hit(Key::ArrowLeft)),
        (7.28, Shot("guide-return")),
        (7.6, Hit(Key::Escape)),
        (8., Shot("guide-skip")),
        (8.2, Close),
    ]
}

pub(super) fn tray() -> Vec<(f32, Step)> {
    use platform::TrayRequest::{Headphones, Leave, Microphone};
    vec![
        (0.45, Await(Await::Ready)),
        (0.76, Shot("before-voice")),
        (0.91, Tap("channel-Voice-0")),
        (1.51, EnrollPair),
        (1.76, Await(Await::Invite)),
        (1.95, OpenGroup(2, 0)),
        (2.18, Await(Await::Three)),
        (2.54, Tap("members-tab")),
        (2.77, Secondary("active-guest")),
        (3.15, Tap("kick")),
        (3.55, Shot("revoke-guest")),
        (3.73, Tap("back")),
        (4.1, DropGuests),
        (4.36, TrayAction(Microphone)),
        (4.82, Shot("tray-mic")),
        (5.04, Hit(Key::Escape)),
        (5.26, TrayAction(Headphones)),
        (5.62, Shot("tray-headphones")),
        (5.88, Hit(Key::Escape)),
        (6.08, TrayAction(Leave)),
        (6.48, Shot("tray-leave")),
        (6.71, Tap("back")),
        (7., Tap("members-tab")),
        (7.56, Shot("offline-guest")),
        (7.78, TrayAction(Leave)),
        (8.1, Tap("confirm")),
        (8.56, Shot("after-leave")),
        (8.8, EndServer),
        (10.4, Shot("offline-server")),
        (10.64, Tap("retry-connection")),
        (11.65, Shot("after-retry")),
        (11.95, Close),
    ]
}

/// Two different, correctly signed cards from synthetic members of a real room.
pub(super) fn change() -> Vec<(f32, Step)> {
    vec![
        (0.4, Await(Await::Ready)),
        (0.7, JoinVoice),
        (1.2, EnrollPair),
        (1.54, Await(Await::Invite)),
        (1.74, OpenGroup(2, 0)),
        (2.1, Await(Await::Three)),
        (2.75, MismatchedContact),
        (3.15, Await(Await::ChangedContact)),
        (3.65, Shot("contact-paused")),
        (3.86, Tap("privacy-hub")),
        (4.28, Shot("contact-alert")),
        (4.45, Tap("keep-paused")),
        (4.86, Shot("contact-rejected")),
        (5.03, Tap("privacy-devices")),
        (5.39, Tap("device-1")),
        (5.78, Tap("review-change")),
        (6.13, Shot("contact-check")),
        (6.35, Tap("trust-confirm")),
        (6.6, Tap("verify")),
        (7.18, Shot("contact-accepted")),
        (7.49, Close),
    ]
}
/// Run only with an isolated network namespace and relay-only choices.
pub(super) fn outage() -> Vec<(f32, Step)> {
    vec![
        (0.9, Shot("relay-wait")),
        (1.1, Await(Await::RelayUnavailable)),
        (6.2, Shot("relay-outage")),
        (6.5, Tap("privacy-hub")),
        (7.1, Shot("relay-notice")),
        (8.15, Tap("route-hybrid")),
        (8.64, Shot("relay-explicit")),
        (9., Tap("cancel-reroute")),
        (9.32, Shot("relay-no-direct")),
        (9.6, Tap("relay-retry")),
        (10.7, Shot("relay-closed")),
        (11., Close),
    ]
}

pub(super) fn themes() -> Vec<(f32, Step)> {
    let mut steps = vec![
        (0.4, Await(Await::Ready)),
        (0.68, Tap("channel-Voice-0")),
        (1.14, Tap("privacy-hub")),
        (1.57, Tap("prefs-Appearance")),
    ];
    for (idx, (id, shot)) in [
        (r#"("palette", 0)"#, "theme-violet"),
        (r#"("palette", 1)"#, "theme-ocean"),
        (r#"("palette", 2)"#, "theme-ice"),
        (r#"("palette", 3)"#, "theme-emerald"),
        (r#"("palette", 4)"#, "theme-sun"),
        (r#"("palette", 5)"#, "theme-ruby"),
        (r#"("palette", 6)"#, "theme-sakura"),
        (r#"("palette", 7)"#, "theme-graphite"),
    ]
    .into_iter()
    .enumerate()
    {
        let start = 2.08 + idx as f32 * 0.64;
        steps.extend([(start, Tap(id)), (start + 0.39, Shot(shot))]);
    }
    steps.extend([
        (7.4, Tap("reduce-motion")),
        (7.69, Tap("prefs-close")),
        (8.11, Shot("call-graphite")),
        (8.39, Tap("desktop-home")),
        (8.72, Shot("home-graphite")),
        (9.08, Close),
    ]);
    steps
}

pub(super) fn reset_theme() -> Vec<(f32, Step)> {
    vec![
        (0.54, Shot("theme-restored")),
        (0.86, Tap("privacy-hub")),
        (1.27, Tap("prefs-Appearance")),
        (1.64, Shot("before-reset")),
        (2.02, Tap("reset-theme")),
        (2.47, Tap("prefs-close")),
        (2.92, Shot("theme-reset")),
        (3.17, Close),
    ]
}
