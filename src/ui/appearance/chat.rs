//! Device-wide reading, composition and privacy choices. This section contains
//! no user names, draft contents, server IDs or message metadata.
use super::*;

const FONTS: [u8; 5] = [13, 15, 17, 20, 23];
const GAPS: [u8; 4] = [4, 11, 16, 24];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::ui) struct Reading {
    pub font_size: u8,
    pub gap: u8,
    pub compact: bool,
    pub small_emoji: bool,
    pub multiline: bool,
    pub hide_typing: bool,
    pub ignore_broadcast: bool,
    pub desktop_alerts: bool,
}

impl Default for Reading {
    fn default() -> Self {
        Self {
            font_size: 15,
            gap: 11,
            compact: false,
            small_emoji: false,
            multiline: false,
            hide_typing: false,
            ignore_broadcast: false,
            desktop_alerts: false,
        }
    }
}

impl Reading {
    pub(super) fn normalize(&mut self) {
        if !FONTS.contains(&self.font_size) {
            self.font_size = Self::default().font_size;
        }
        if !GAPS.contains(&self.gap) {
            self.gap = Self::default().gap;
        }
    }
    pub(in crate::ui) fn size(self, side: bool) -> f32 {
        if side {
            (f32::from(self.font_size) - 1.5).max(12.5)
        } else {
            f32::from(self.font_size)
        }
    }
    pub(in crate::ui) fn editor(self, side: bool) -> f32 {
        self.size(side) - if side { 0. } else { 0.5 }
    }
    pub(in crate::ui) fn send_key(self) -> &'static str {
        if !self.multiline {
            "Enter"
        } else if cfg!(target_os = "macos") {
            "⌘ + Enter"
        } else {
            "Ctrl + Enter"
        }
    }
    pub(in crate::ui) fn show(&mut self, ui: &mut Ui, r: Rect) {
        if r.height() >= 325. {
            self.controls(ui, r);
        } else {
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id_salt("chat-reading-preferences")
                    .max_rect(r),
            );
            child.shrink_clip_rect(r);
            ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(&mut child, |ui| {
                    let (b, _) =
                        ui.allocate_exact_size(vec2(r.width() - 12., 410.), Sense::hover());
                    self.controls(ui, b);
                });
        }
    }
    fn controls(&mut self, ui: &mut Ui, r: Rect) {
        let x = r.left();
        let w = r.width();
        let top = r.top();
        let scale = (r.height() / 444.).clamp(0.73, 1.1);
        let sample = rect(x, top, w, 72. * scale);
        bg(ui, sample, 11, tones().field);
        let content = tr("A partida começa às 20h");
        let at = sample.left_center();
        let label_size = self.size(false);
        let title = "Alex";
        let start = if self.compact {
            label(ui, at + vec2(12., 0.), "19:45", 11., tones().muted);
            let title = strong(ui, at + vec2(53., 0.), title, 14., accent_ink());
            title.right_center() + vec2(9., 0.)
        } else {
            ui.painter()
                .circle_filled(at + vec2(31., 0.), 17., accent_surface());
            glyph(
                ui,
                at + vec2(31., 0.),
                ic::GAME_CONTROLLER,
                19.,
                accent_ink(),
            );
            strong(ui, at + vec2(62., -13.), title, 14., accent_ink());
            label(ui, at + vec2(103., -13.), "19:45", 11., tones().muted);
            at + vec2(62., 10.)
        };
        label(
            ui,
            start,
            &fit(
                ui,
                content,
                sample.right() - start.x - 12.,
                NORMAL,
                label_size,
            ),
            label_size,
            tones().fg,
        );
        let right = w.min(570.) * 0.55;
        for (row, key, title, values, selected) in [
            (
                0.,
                "chat-size",
                tr("Tamanho do texto"),
                FONTS.as_slice(),
                &mut self.font_size,
            ),
            (
                1.,
                "chat-gap",
                tr("Espaço entre mensagens"),
                GAPS.as_slice(),
                &mut self.gap,
            ),
        ] {
            let y = top + (102. + row * 43.) * scale;
            let space = w - right - 11.;
            strong(
                ui,
                pos2(x, y),
                &fit(ui, title, space, BOLD, 13.5),
                13.5,
                tones().fg,
            );
            let mut active = values.iter().position(|n| n == selected).unwrap_or(1);
            let labels = values.iter().map(u8::to_string).collect::<Vec<_>>();
            let choices = labels.iter().map(String::as_str).collect::<Vec<_>>();
            let b = rect(r.right() - right, y - 17., right, 34.);
            crate::ui::dialogs::tabs(ui, b, key, &choices, &mut active);
            *selected = values[active];
        }
        for (i, (key, title, value)) in [
            (
                "chat-compact",
                tr("Modo compacto, sem avatares"),
                &mut self.compact,
            ),
            (
                "chat-small-emoji",
                tr("Manter emojis no tamanho do texto"),
                &mut self.small_emoji,
            ),
            (
                "chat-multiline",
                tr("Usar Enter para criar uma nova linha"),
                &mut self.multiline,
            ),
            (
                "chat-hide-typing",
                tr("Ocultar quando estou digitando"),
                &mut self.hide_typing,
            ),
            (
                "chat-ignore-broadcast",
                tr("Ignorar menções @everyone e @here"),
                &mut self.ignore_broadcast,
            ),
            (
                "chat-desktop-alerts",
                tr("Avisos discretos no computador"),
                &mut self.desktop_alerts,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = top + (190. + i as f32 * 37.) * scale;
            let toggle = rect(r.right() - 48., y - 14., 48., 28.);
            strong(
                ui,
                pos2(x, y),
                &fit(ui, title, w - 62., BOLD, 13.5),
                13.5,
                tones().fg,
            );
            let hint = if key == "chat-desktop-alerts" {
                tr(
                    "Mostra um ponto no ícone. Em segundo plano, avisa sobre privados e menções sem exibir nomes ou mensagens.",
                )
            } else {
                title
            };
            if tip(
                action(ui, rect(x, y - 13., w - 55., 26.), ("reading", i)),
                hint,
            )
            .clicked()
            {
                *value = !*value;
            }
            switch(ui, toggle, key, value);
        }
        let y = top + 418. * scale;
        let hint = format!("{}    {}", tr("Enviar"), self.send_key());
        label(ui, pos2(x, y), &hint, 13., tones().sub);
        if button(
            ui,
            rect(r.right() - 191., y - 17., 191., 34.),
            "reset-chat",
            ic::ARROW_COUNTER_CLOCKWISE,
            tr("Restaurar padrão"),
            Btn::Sub,
        ) {
            *self = Self::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_devices_keep_readable_defaults_and_accept_only_known_scale_choices() {
        let old: Appearance = serde_json::from_str(r#"{"palette":3}"#).unwrap();
        assert_eq!(old.reading, Reading::default());
        let mut updated: Appearance =
            serde_json::from_str(r#"{"reading":{"font_size":250,"gap":0,"hide_typing":true}}"#)
                .unwrap();
        updated.normalize();
        assert_eq!(
            updated.reading,
            Reading {
                hide_typing: true,
                ..Reading::default()
            }
        );
        assert_eq!(updated.reading.editor(true), 13.5);
    }
}
