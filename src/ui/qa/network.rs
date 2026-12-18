//! The first saved server belongs to this device. The second was joined
//! through a loopback invitation. Use the same gear and shortcuts as users.
use super::*;

pub(super) fn upload(test: &str) -> Vec<(f32, Step)> {
    let mut steps = vec![(0.5, Click(36., 826.)), (0.9, Click(301., 666.))];
    match test {
        "p2p-upload" => steps.extend([
            (1.25, Shot("upload-default")),
            (1.52, Click(983., 285.)),
            (1.75, Click(983., 285.)),
            (1.98, Click(983., 285.)),
            (2.21, Click(983., 285.)),
            (2.44, Click(983., 285.)),
            (2.76, Shot("upload-raised")),
            (3.0, Close),
        ]),
        "p2p-upload-saved" => steps.extend([
            (1.25, Shot("upload-saved")),
            (1.55, Click(1080., 285.)),
            (1.94, Shot("upload-unlimited")),
            (2.17, Close),
        ]),
        _ => steps.extend([
            (1.28, Shot("upload-reopened")),
            (1.55, Click(1080., 285.)),
            (1.92, Shot("upload-reset")),
            (2.18, Click(1080., 520.)),
            (2.49, Shot("upload-manual")),
            (2.75, Click(1080., 520.)),
            (3.07, Shot("upload-follow")),
            (3.28, Click(1080., 620.)),
            (3.57, Shot("quota-limited")),
            (3.76, Click(865., 620.)),
            (3.99, Click(1080., 620.)),
            (4.30, Shot("quota-unlimited")),
            (4.52, Click(1080., 620.)),
            (4.86, Shot("quota-restored")),
            (5.08, Resize(930., 610.)),
            (5.66, Shot("upload-compact")),
            (5.89, Click(806., 468.)),
            (6.20, Shot("quota-compact")),
            (6.47, Click(699., 134.)),
            (6.84, Shot("diagnostics-compact")),
            (7.12, Close),
        ]),
    }
    steps
}

pub(super) fn personal() -> Vec<(f32, Step)> {
    vec![
        (0.6, Click(36., 826.)),
        (0.95, Click(301., 666.)),
        (1.34, Shot("network-home")),
        (1.65, Click(1080., 520.)),
        (1.82, Click(1080., 620.)),
        (1.99, Click(865., 620.)),
        (2.15, Click(570., 393.)),
        (2.52, Shot("network-off")),
        (2.85, Hit(Key::Escape)),
        (3.15, Click(36., 129.)),
        (3.85, Await(Await::Ready)),
        (4.1, Click(292., 825.)),
        (4.48, Click(772., 506.)),
        (4.77, Type(" Lima")),
        (5.1, Click(764., 635.)),
        (5.56, Shot("network-alias")),
        (5.83, Click(301., 666.)),
        (6.2, Shot("network-isolated")),
        (6.48, Hit(Key::Escape)),
        (6.74, Click(153., 760.)),
        (7.1, Shot("network-owner")),
        (7.43, Hit(Key::Escape)),
        (7.68, Click(36., 183.)),
        (8.38, Await(Await::Ready)),
        (8.62, Shot("network-member")),
        (8.87, Click(153., 760.)),
        (9.21, Shot("network-personal")),
        (9.5, Click(1058., 522.)),
        (9.84, Shot("network-recovery")),
        (10.12, Click(434., 654.)),
        (10.48, Click(1128., 329.)),
        (10.85, Shot("network-recording")),
        (11.18, Click(1058., 423.)),
        (11.55, Shot("network-reports")),
        (11.85, Click(957., 328.)),
        (12.21, Shot("network-discard")),
        (12.53, Hit(Key::Escape)),
        (12.92, Modified(Key::P, Modifiers::CTRL | Modifiers::SHIFT)),
        (13.34, Shot("network-shortcut")),
        (13.74, Close),
    ]
}

pub(super) fn restored() -> Vec<(f32, Step)> {
    vec![
        (0.61, Shot("network-defaults")),
        (0.92, Click(36., 129.)),
        (1.58, Await(Await::Ready)),
        (1.87, Modified(Key::P, Modifiers::CTRL | Modifiers::SHIFT)),
        (2.27, Shot("network-role")),
        (2.57, Hit(Key::Escape)),
        (2.88, Click(36., 183.)),
        (3.55, Await(Await::Ready)),
        (3.81, Modified(Key::P, Modifiers::CTRL | Modifiers::SHIFT)),
        (4.14, Shot("network-guest")),
        (4.42, Hit(Key::Escape)),
        (4.75, Click(36., 64.)),
        (5.06, Click(36., 826.)),
        (5.38, Modified(Key::F, Modifiers::CTRL)),
        (5.66, Type("limite de upload")),
        (6.13, Shot("network-search")),
        (6.39, Hit(Key::Escape)),
        (6.72, Click(976., 393.)),
        (7.02, Resize(930., 610.)),
        (7.77, Shot("network-small")),
        (8.13, Close),
    ]
}

pub(super) fn quality() -> Vec<(f32, Step)> {
    vec![
        (0.6, Shot("quality-home")),
        (0.9, Click(628., 708.)),
        (1.25, Shot("quality-local")),
        (1.62, Click(980., 539.)),
        (1.9, Click(912., 628.)),
        (2.3, Shot("quality-off")),
        (2.6, Hit(Key::Escape)),
        (2.93, Click(36., 826.)),
        (3.25, Click(301., 666.)),
        (3.74, Shot("quality-network")),
        (4.11, Click(995., 141.)),
        (4.59, Shot("quality-settings")),
        (4.97, Resize(930., 610.)),
        (5.65, Shot("quality-small")),
        (6., Hit(Key::Escape)),
        (6.48, Shot("quality-small-home")),
        (6.8, Close),
    ]
}
