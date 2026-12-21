//! A seekable private audio preview for attachments and the soundboard.
use super::*;

pub(super) fn paint(
    ui: &Ui,
    r: Rect,
    audio: Option<&audio::Audition>,
    frames: usize,
    id: impl std::hash::Hash + std::fmt::Debug,
    _target: &str,
) {
    let frames = frames.max(1);
    if let Some(audio) = audio {
        #[cfg(debug_assertions)]
        qa::target(_target, r.lerp_inside(vec2(0.7, 0.5)));
        let scrub = ui
            .interact(r, ui.scope_id().with(id), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::PointingHand);
        if (scrub.clicked() || scrub.is_pointer_button_down_on())
            && let Some(p) = scrub.interact_pointer_pos()
        {
            audio.seek((p.x - r.left()) / r.width());
        }
        if scrub.has_focus() {
            border(ui, r.expand(2.), 5, accent_ink());
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    scrub.id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        ..Default::default()
                    },
                );
            });
            ui.input_mut(|input| {
                let at = audio.position() as f32 / frames as f32;
                let step = (peer_rooms::soundboard::RATE as f32 / frames as f32).min(0.1);
                if input.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                    audio.seek(at - step);
                } else if input.consume_key(Modifiers::NONE, Key::ArrowRight) {
                    audio.seek(at + step);
                } else if input.consume_key(Modifiers::NONE, Key::Home) {
                    audio.seek(0.);
                } else if input.consume_key(Modifiers::NONE, Key::End) {
                    audio.seek(1.);
                }
            });
        }
    }
    let n = (r.width() / 6.).max(1.) as usize;
    let step = r.width() / n as f32;
    let played = audio.map_or(0, audio::Audition::position) as f32 / frames as f32;
    for k in 0..n {
        let pct = (k as f32 + 0.5) / n as f32;
        let height = audio.map_or(0., |a| a.envelope[k * a.envelope.len() / n]);
        let h = (2. + height * 15.).min(r.height());
        let color = if pct < played {
            accent_ink()
        } else if audio.is_some() {
            tones().dim.lerp_to_gamma(tones().line, 0.28)
        } else {
            tones().dim
        };
        bg(
            ui,
            rect(
                r.left() + pct * r.width() - 2.,
                r.center().y - h / 2.,
                (step - 2.).max(2.),
                h,
            ),
            2,
            color,
        );
    }
}
