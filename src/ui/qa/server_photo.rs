//! Only the synthetic image in the test vault enters this editor.
use super::*;

pub(super) fn edit() -> Vec<(f32, Step)> {
    vec![
        (0.45, Await(Await::Ready)),
        (0.72, Tap("active-server")),
        (0.86, Tap("active-options")),
        (1.04, Tap("server-action-2")),
        (1.44, Shot("server-photo-picker")),
        (1.67, Tap("guild-photo-file")),
        (1.92, Await(Await::CropReady)),
        (2.11, Tap("zoom-in")),
        (2.40, Tap(r#"("orientation", 1)"#)),
        (2.83, Shot("server-photo-crop")),
        (3.04, Tap("apply-crop")),
        (3.32, Await(Await::ServerDraft)),
        (3.58, Shot("server-photo-preview")),
        (3.81, Tap("guild-photo-edit")),
        (4.03, Await(Await::CropReady)),
        (4.33, Tap("zoom-out")),
        (4.65, Tap("cancel-crop")),
        (5.05, Shot("server-photo-kept")),
        (5.24, Tap("cancel")),
        (5.62, Shot("server-photo-cancelled")),
        (5.84, Tap("active-server")),
        (5.98, Tap("active-options")),
        (6.16, Tap("server-action-2")),
        (6.47, Tap("guild-photo-file")),
        (6.72, Await(Await::CropReady)),
        (6.95, Tap("apply-crop")),
        (7.22, Await(Await::ServerDraft)),
        (7.51, Tap("submit")),
        (8.22, Shot("server-photo-shared")),
        (8.42, Tap("active-server")),
        (8.56, Tap("active-options")),
        (8.74, Tap("server-action-2")),
        (9.05, Tap("channel-name")),
        (9.37, Modified(Key::A, Modifiers::COMMAND)),
        (9.60, Type("Orbit QA")),
        (9.91, Tap("submit")),
        (10.72, Shot("server-photo-renamed")),
        (10.95, Tap("desktop-home")),
        (11.30, Tap("all-servers")),
        (11.72, Shot("server-photo-list")),
        (12., Close),
    ]
}

pub(super) fn reopen() -> Vec<(f32, Step)> {
    let mut steps = vec![
        (0.58, Tap("all-servers")),
        (1.04, Shot("server-photo-closed")),
        (1.33, Hit(Key::Escape)),
        (1.66, Secondary("server-1")),
        (2.05, Shot("server-photo-options")),
        (2.22, Hit(Key::Escape)),
        (2.52, Tap("server-1")),
        (2.83, Await(Await::Ready)),
        (3.20, Shot("server-photo-reopened")),
        (3.42, Tap("active-server")),
        (3.56, Tap("active-options")),
        (3.72, Tap("server-action-2")),
        (4.04, Tap("guild-photo-edit")),
        (4.32, Await(Await::CropReady)),
        (4.58, Shot("server-photo-adjust")),
        (4.81, Tap("cancel-crop")),
        // The driver replaces the local source with invalid bytes. The
        // published thumbnail must still be editable and survive the error.
        (5.10, Tap("guild-photo-file")),
        (5.38, Await(Await::CropError)),
        (5.61, Shot("server-photo-invalid")),
        (5.85, Tap("cancel-crop")),
        (6.12, Tap("guild-photo-remove")),
        (6.52, Shot("server-photo-removed")),
        (6.75, Tap("cancel")),
        (7.10, Shot("server-photo-unchanged")),
        (7.40, Tap("active-server")),
        (7.54, Tap("active-options")),
        (7.69, Tap("server-action-2")),
        (8.01, Tap(r#"("guild-icon", 4)"#)),
        (8.40, Shot("server-photo-switch")),
        (8.64, Tap("guild-photo")),
        (9.01, Shot("server-photo-reselected")),
    ];
    let mut time = 9.24;
    for (index, (button, tag)) in [
        (r#"("guild-icon", 0)"#, "server-symbol-0"),
        (r#"("guild-icon", 1)"#, "server-symbol-1"),
        (r#"("guild-icon", 2)"#, "server-symbol-2"),
        (r#"("guild-icon", 3)"#, "server-symbol-3"),
        (r#"("guild-icon", 4)"#, "server-symbol-4"),
        (r#"("guild-icon", 5)"#, "server-symbol-5"),
        (r#"("guild-icon", 6)"#, "server-symbol-6"),
        (r#"("guild-icon", 7)"#, "server-symbol-7"),
    ]
    .into_iter()
    .enumerate()
    {
        if index != 0 {
            steps.extend([
                (time, Tap("active-server")),
                (time + 0.14, Tap("active-options")),
                (time + 0.3, Tap("server-action-2")),
            ]);
            time += 0.6;
        }
        steps.extend([
            (time, Tap(button)),
            (time + 0.31, Tap("submit")),
            (time + 1.02, Shot(tag)),
        ]);
        time += 1.26;
    }
    steps.push((time, Close));
    steps
}
