use super::*;

fn marker_pair(marker: &str) -> (&str, &str) {
    match marker {
        "```" => ("```\n", "\n```"),
        "> " | "# " | "- " => (marker, ""),
        _ => (marker, marker),
    }
}

/// Keep the selected characters selected when wrapping or unwrapping.
/// Editing a style inside a longer run of asterisks should preserve the
/// other style (italic on bold and vice versa).
fn toggle(draft: &mut String, selection: Range<usize>, marker: &str) -> Option<Range<usize>> {
    let (left, right) = marker_pair(marker);
    let a = byte(draft, selection.start);
    let b = byte(draft, selection.end);
    if a > b {
        return None;
    }
    let before = &draft[..a];
    let after = &draft[b..];
    let selected = &draft[a..b];
    let remove = |prefix: &str, suffix: &str| {
        if !prefix.ends_with(left) || !suffix.starts_with(right) {
            return false;
        }
        if marker == "*" {
            let n = prefix.chars().rev().take_while(|&c| c == '*').count();
            let m = suffix.chars().take_while(|&c| c == '*').count();
            return n.min(m) % 2 == 1;
        }
        true
    };
    if remove(before, after) {
        let start = draft[..a - left.len()].chars().count();
        let end = start + selected.chars().count();
        draft.replace_range(b..b + right.len(), "");
        draft.replace_range(a - left.len()..a, "");
        return Some(start..end);
    }
    if let Some(raw) = selected
        .strip_prefix(left)
        .and_then(|s| s.strip_suffix(right))
        && (marker != "*" || !(raw.starts_with('*') && raw.ends_with('*')))
    {
        let range = selection.start..selection.start + raw.chars().count();
        draft.replace_range(b - right.len()..b, "");
        draft.replace_range(a..a + left.len(), "");
        return Some(range);
    }
    replace(draft, selection, left, right, true)
}

impl App {
    pub(super) fn apply_format(&mut self, ctx: &Context, marker: &str) {
        let range = self.selected_text(ctx);
        let slot = self.draft_key();
        let draft = self.drafts.entry(slot).or_default();
        if let Some(next) = toggle(draft, range, marker) {
            self.chat_ui.input_range = Some(next);
            self.chat_ui.focus = true;
            self.chat_ui.dismissed = true;
        } else {
            self.notify(tr("O texto ultrapassa o limite desta mensagem."));
        }
    }

    pub(super) fn formatting(&mut self, ui: &Ui, r: Rect) {
        let formats = [
            (ic::TEXT_B, tr("Negrito"), "**"),
            (ic::TEXT_ITALIC, tr("Itálico"), "*"),
            (ic::TEXT_UNDERLINE, tr("Sublinhado"), "__"),
            (ic::TEXT_STRIKETHROUGH, tr("Texto riscado"), "~~"),
            (ic::CODE, tr("Código"), "`"),
            (ic::EYE_SLASH, tr("Spoiler"), "||"),
            (ic::QUOTES, tr("Citação"), "> "),
            (ic::CODE_BLOCK, tr("Bloco de código"), "```"),
            (ic::TEXT_H, tr("Título"), "# "),
            (ic::LIST_BULLETS, tr("Lista"), "- "),
        ];
        let n = if r.width() < 325. { 8 } else { formats.len() };
        let step = (r.width() / (n + 2) as f32).min(36.);
        let b = r.with_max_x(r.left() + step * (n + 2) as f32);
        let target = |i: usize| {
            square(
                b.left_center() + vec2((i as f32 + 0.5) * step, 0.),
                step.min(29.),
            )
        };
        bg(ui, b, 9, tones().field);
        for (i, (symbol, hint, marker)) in formats.into_iter().take(n).enumerate() {
            if icon_btn(
                ui,
                target(i),
                &format!("format-{i}"),
                symbol,
                hint,
                tones().sub,
            ) {
                self.apply_format(ui.ctx(), marker);
            }
        }
        if self.chat_ui.preview_text {
            bg(ui, target(n), 7, accent_surface());
        }
        if icon_btn(
            ui,
            target(n),
            "toggle-chat-preview",
            ic::EYE,
            tr("Prévia da mensagem"),
            accent_ink(),
        ) {
            self.chat_ui.preview_text = !self.chat_ui.preview_text;
            self.chat_ui.focus = true;
        }
        if icon_btn(
            ui,
            target(n + 1),
            "hide-format",
            ic::X,
            tr("Fechar"),
            tones().muted,
        ) {
            self.chat_ui.format = false;
            self.chat_ui.focus = true;
        }
    }

    pub(super) fn draft_preview(&self, ui: &mut Ui, r: Rect) -> f32 {
        if !self.chat_ui.format || !self.chat_ui.preview_text || r.height() < 52. {
            return 0.;
        }
        let Some(draft) = self
            .drafts
            .get(&self.draft_key())
            .filter(|s| !s.trim().is_empty())
        else {
            return 0.;
        };
        let names = markup::Names::new(self);
        let doc = markup::Document::new(draft.trim(), 14., r.width() - 44., &names, false, false);
        let galley = ui.painter().layout_job(doc.job);
        let h = (galley.size().y + 38.).min(r.height().min(142.));
        let area = r.with_min_y(r.bottom() - h);
        bg(ui, area, 9, tones().base);
        border(ui, area, 9, tones().line);
        strong(
            ui,
            area.left_top() + vec2(12., 14.),
            tr("Prévia"),
            11.,
            accent_ink(),
        );
        let inner = area.shrink2(vec2(12., 6.)).with_min_y(area.top() + 27.);
        let mut child = ui.new_child(UiBuilder::new().id_salt("preview-text").max_rect(inner));
        child.shrink_clip_rect(inner);
        ScrollArea::vertical()
            .stick_to_bottom(true)
            .show(&mut child, |ui| {
                ui.add(egui::Label::new(galley).selectable(false));
            });
        h + 6.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_apply_remove_and_combine_across_unicode_selections() {
        let mut text = "🦜世界".to_string();
        let range = toggle(&mut text, 1..3, "**").unwrap();
        assert_eq!(text, "🦜**世界**");
        let range = toggle(&mut text, range, "*").unwrap();
        assert_eq!(text, "🦜***世界***");
        let range = toggle(&mut text, range, "*").unwrap();
        let range = toggle(&mut text, range, "**").unwrap();
        assert_eq!(range, 1..3);
        assert_eq!(text, "🦜世界");
        let mut s = "x\ny".to_owned();
        let r = toggle(&mut s, 0..3, "```").unwrap();
        assert_eq!(s, "```\nx\ny\n```");
        assert_eq!(toggle(&mut s, r, "```"), Some(0..3));
        assert_eq!(s, "x\ny");
        let mut q = "> Hi".to_owned();
        assert_eq!(toggle(&mut q, 0..4, "> "), Some(0..2));
        assert_eq!(q, "Hi");
    }
}
