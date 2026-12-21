//! These choices belong to the computer. Membership preferences never
//! override the language, the colour scheme or the motion preference.
use super::*;
mod chat;
use moxim::i18n::{self, tr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Appearance {
    pub(super) language: Option<u8>,
    pub(super) palette: u8,
    pub(super) reduced: bool,
    pub(super) welcomed: bool,
    pub(super) reading: chat::Reading,
}

impl Appearance {
    /// The pre-2.0 profile has no appearance field. An empty, existing
    /// server list must not cause an upgrade to replay the tour.
    pub(super) fn migrated() -> Self {
        Self {
            welcomed: true,
            ..Self::default()
        }
    }
    pub fn normalize(&mut self) {
        self.reading.normalize();
        self.language = self
            .language
            .filter(|n| usize::from(*n) < i18n::CODES.len());
        if self.palette as usize >= PALETTES.len() {
            self.palette = 0;
        }
    }
    pub fn activate(&self, ctx: &Context) {
        set_palette(ctx, self.palette);
        i18n::activate(self.language);
    }
    #[cfg(debug_assertions)]
    pub fn fixture(&mut self) {
        // Snapshots use a deterministic language independently of the host.
        if !std::env::args().any(|a| a == "--qa-keep-language") {
            self.language = Some(0);
        }
        for arg in std::env::args() {
            if let Some(code) = arg.strip_prefix("--qa-lang=") {
                self.language = i18n::parse(code);
            }
            if let Some(code) = arg.strip_prefix("--qa-palette=")
                && let Ok(n) = code.parse()
            {
                self.palette = n;
            }
            if arg == "--qa-still" {
                self.reduced = true;
            }
        }
        self.normalize();
    }
}

pub(super) fn colors(ui: &Ui, r: Rect, next: &mut Appearance) {
    let (x, y) = (r.left(), r.top());
    let w = (r.width() - 36.) / 4.;
    let names = [
        "Violeta",
        "Oceano",
        "Glacial",
        "Esmeralda",
        "Solar",
        "Rubi",
        "Sakura",
        "Grafite",
    ];
    for (idx, (tone, name)) in PALETTES.iter().zip(names).enumerate() {
        let name = tr(name);
        let row = rect(
            x + (idx % 4) as f32 * (w + 12.),
            y + (idx / 4) as f32 * 87.,
            w,
            75.,
        );
        let a = action(ui, row, ("palette", idx));
        let on = idx == usize::from(next.palette);
        a.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), on, name));
        bg(
            ui,
            row,
            12,
            if on {
                tones().panel.lerp_to_gamma(*tone, 0.20)
            } else if a.hovered() {
                tones().over
            } else {
                tones().field
            },
        );
        border(ui, row, 12, if on || a.has_focus() { *tone } else { rim() });
        let center = row.center() - vec2(0., 10.);
        ui.painter().circle_filled(center, 16., *tone);
        if on {
            glyph(ui, center, ic::CHECK, 20., tones().base);
        }
        middle(
            ui,
            row.center_bottom() - vec2(0., 17.),
            name,
            BOLD,
            13.,
            tones().fg,
        );
        if a.clicked() {
            next.palette = idx as u8;
            set_palette(ui.ctx(), next.palette);
        }
    }
    let top = y + 188.;
    line(ui, pos2(x, top), pos2(r.right(), top), tones().line);
    strong(
        ui,
        pos2(x, top + 29.),
        tr("Reduzir movimento"),
        15.,
        tones().fg,
    );
    label(
        ui,
        pos2(x, top + 51.),
        tr("A preferência do sistema também é respeitada."),
        13.,
        tones().sub,
    );
    switch(
        ui,
        rect(r.right() - 48., top + 16., 48., 36.),
        "reduce-motion",
        &mut next.reduced,
    );
    if button(
        ui,
        rect(x, top + 83., 198., 38.),
        "reset-theme",
        ic::ARROW_COUNTER_CLOCKWISE,
        tr("Restaurar padrão"),
        Btn::Sub,
    ) {
        next.palette = 0;
        next.reduced = false;
        set_palette(ui.ctx(), 0);
    }
}

pub(super) fn languages(ui: &Ui, r: Rect, next: &mut Appearance) {
    let width = (r.width() - 14.) / 2.;
    for (i, name) in i18n::NAMES.iter().enumerate() {
        let row = rect(
            r.left() + (i % 2) as f32 * (width + 14.),
            r.top() + (i / 2) as f32 * 66.,
            width,
            54.,
        );
        let a = action(ui, row, ("language", i));
        let on = usize::from(next.language.unwrap_or_else(i18n::system)) == i;
        a.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), on, *name));
        bg(
            ui,
            row,
            11,
            if on {
                accent_surface()
            } else if a.hovered() {
                tones().over
            } else {
                tones().field
            },
        );
        border(
            ui,
            row,
            11,
            if on || a.has_focus() {
                accent_ink()
            } else {
                rim()
            },
        );
        glyph(
            ui,
            row.left_center() + vec2(26., 0.),
            if on { ic::CHECK_CIRCLE } else { ic::CIRCLE },
            19.,
            if on { tones().fg } else { tones().muted },
        );
        strong(ui, row.left_center() + vec2(47., 0.), name, 15., tones().fg);
        if a.clicked() {
            next.language = Some(i as u8);
        }
    }
    let y = r.top() + 215.;
    let mut automatic = next.language.is_none();
    strong(
        ui,
        pos2(r.left(), y + 12.),
        tr("Usar idioma do sistema"),
        14.,
        tones().fg,
    );
    label(
        ui,
        pos2(r.left(), y + 34.),
        i18n::NAMES[usize::from(i18n::system())],
        13.,
        tones().sub,
    );
    if switch(
        ui,
        rect(r.right() - 48., y, 48., 36.),
        "locale-auto",
        &mut automatic,
    ) {
        next.language = (!automatic).then(i18n::system);
    }
    paragraph(
        ui,
        rect(r.left(), y + 68., r.width(), 50.),
        tr("Nome, mensagens e arquivos mantêm o idioma original."),
        13.,
        tones().sub,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_profiles_start_on_home_and_new_profiles_may_finish_the_tour() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(old.appearance.welcomed);
        assert!(!Settings::default().appearance.welcomed);
        let mut prefs = Settings::default();
        prefs.appearance.language = Some(4);
        prefs.appearance.palette = 6;
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert_eq!(restored.appearance, prefs.appearance);
    }
    #[test]
    fn invalid_local_preferences_are_repaired_without_resetting_the_profile() {
        let mut prefs = Appearance {
            language: Some(250),
            palette: u8::MAX,
            reduced: true,
            welcomed: true,
            reading: Default::default(),
        };
        prefs.normalize();
        assert_eq!(prefs.language, None);
        assert_eq!(prefs.palette, 0);
        assert!(prefs.reduced && prefs.welcomed);
    }
    #[test]
    fn palette_and_danger_buttons_keep_contrast_during_focus_and_hover() {
        let luminance = |color: Color32| {
            let [r, g, b, _] = color.to_array();
            let component = |v: u8| {
                let x = f32::from(v) / 255.;
                if x <= 0.04045 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * component(r) + 0.7152 * component(g) + 0.0722 * component(b)
        };
        let ctx = Context::default();
        for i in 0..PALETTES.len() {
            set_palette(&ctx, i as u8);
            for step in 0..=16 {
                let t = step as f32 / 16.;
                for fill in [
                    accent_fill().lerp_to_gamma(accent_hover(), t),
                    RED.lerp_to_gamma(RED_HOVER, t),
                ] {
                    assert!(
                        (luminance(tones().fg) + 0.05) / (luminance(fill) + 0.05) >= 4.5,
                        "palette {i}, state {step}"
                    );
                }
            }
            assert!((luminance(accent_ink()) + 0.05) / (luminance(tones().panel) + 0.05) >= 4.5);
        }
        set_palette(&ctx, 0);
    }
}
