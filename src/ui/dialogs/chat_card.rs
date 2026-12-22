//! Composer tools are foreground areas clipped to the active conversation.
//! No window-wide backdrop, focus trap or response to input in another draft.
use super::*;

impl Dialog {
    pub(in crate::ui) fn in_chat(&self) -> bool {
        matches!(self, Self::Emoji(_))
            || matches!(self, Self::Conversation {panel,..}
            if matches!(panel.as_ref(),chat::Panel::Create(_)))
    }
}

fn bounds(room: Rect, editor: Rect, size: Vec2, right: bool) -> Rect {
    let pad = 8.;
    let bottom = editor.top() - pad;
    let width = editor.width().min(size.x);
    let top = (bottom - size.y).max(room.top() + pad);
    let x = if right {
        editor.right() - width
    } else {
        editor.left()
    };
    rect(x, top, width, (bottom - top).max(0.))
}

impl App {
    pub(super) fn show_chat_card(&mut self, ctx: &Context, mut dialog: Dialog) {
        let Some((slot, room, editor)) = self.chat_ui.anchor else {
            return;
        };
        if !self.chat_visible() || slot != self.draft_key() || self.recording_note() {
            return;
        }
        let (kind, title, w, h) = dialog.frame();
        let identity = (slot, kind);
        let id = self.scope.with(("chat-card", identity));
        let opening = self.chat_ui.card != Some(identity);
        if opening {
            ctx.animate_value_with_time(id.with("slide"), 0., 0.);
            self.chat_ui.card = Some(identity);
        }
        let progress = transition(ctx, id.with("slide"), true, 0.16);
        let right = matches!(&dialog, Dialog::Emoji(_));
        let target = bounds(room, editor, vec2(w + 24., h + 20.), right);
        if target.height() < 108. || target.width() < 142. {
            return;
        }
        let outside = ctx.input(|i| {
            !opening
                && i.pointer.any_click()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|pos| !target.contains(pos))
        });
        if outside || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.chat_ui.focus = !outside;
            self.chat_ui.card = None;
            return;
        }
        let frame = target.translate(vec2(0., (1. - progress) * 8.));
        #[cfg(debug_assertions)]
        {
            self.chat_ui.card_bounds = Some(frame);
        }
        let mut close = false;
        egui::Area::new(id)
            .order(Order::Foreground)
            .movable(false)
            .constrain(false)
            .fade_in(false)
            .fixed_pos(frame.min)
            .show(ctx, |ui| {
                ui.set_opacity(progress);
                ui.set_min_size(frame.size());
                ui.set_max_size(frame.size());
                ui.shrink_clip_rect(room);
                bg(
                    ui,
                    frame.translate(vec2(0., 3.)).expand(1.),
                    14,
                    Color32::from_black_alpha(48),
                );
                bg(ui, frame, 14, tones().panel);
                border(ui, frame, 14, rim());
                let r = frame.shrink2(vec2(12., 10.));
                let title = fit(ui, title, r.width() - 42., HEAVY, 15.);
                text(
                    ui,
                    r.left_top() + vec2(3., 14.),
                    Align2::LEFT_CENTER,
                    &title,
                    HEAVY,
                    15.,
                    tones().fg,
                );
                if icon_btn(
                    ui,
                    square(r.right_top() + vec2(-13., 14.), 27.),
                    "close-modal",
                    ic::X,
                    tr("Fechar   Esc"),
                    tones().sub,
                ) {
                    close = true;
                    return;
                }
                close = match &mut dialog {
                    Dialog::Emoji(picker) => {
                        // On short windows scroll even the category strip
                        // instead of letting it displace the entire grid.
                        if r.height() >= 215. {
                            picker.show(self, ui, r)
                        } else {
                            scroll_card(ui, r, 245., |ui, r| picker.show(self, ui, r))
                        }
                    }
                    Dialog::Conversation { thread, panel } if *thread == self.thread() => {
                        scroll_card(ui, r, h, |ui, r| panel.show(self, ui, r))
                    }
                    _ => true,
                };
            });
        if !close && self.dialog.is_none() {
            self.dialog = Some(dialog);
        } else {
            self.chat_ui.card = None;
            if self.dialog.is_none() && !self.hub.open && !self.recording_note() {
                self.chat_ui.focus = true;
            }
        }
    }
}

fn scroll_card(
    ui: &mut Ui,
    r: Rect,
    height: f32,
    show: impl FnOnce(&mut Ui, Rect) -> bool,
) -> bool {
    let viewport = r.with_min_y(r.top() + 36.);
    let mut list = ui.new_child(
        UiBuilder::new()
            .id_salt("composer-tools")
            .max_rect(viewport),
    );
    list.shrink_clip_rect(viewport);
    ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(&mut list, |ui| {
            let start = ui.max_rect().min;
            ui.set_min_height(height - 46.);
            show(ui, rect(start.x, start.y - 46., r.width() - 5., height))
        })
        .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn card_stays_in_its_own_pane_above_the_editor() {
        for w in [270., 328., 430., 1250.] {
            for h in [305., 552., 935.] {
                let room = rect(534., 77., w, h);
                let editor = room.shrink(12.).with_min_y(room.bottom() - 67.);
                for right in [false, true] {
                    let card = bounds(room, editor, vec2(410., 421.), right);
                    assert!(room.contains_rect(card));
                    assert!(card.bottom() + 8. <= editor.top());
                    assert_eq!(
                        if right { card.right() } else { card.left() },
                        if right { editor.right() } else { editor.left() }
                    );
                }
            }
        }
    }
}
