//! Opaque design colors for one desktop palette. Shared UI uses these colors
//! directly. Alpha is only applied when painting a translucent layer.
use super::*;

pub struct Tones {
    pub base: Color32,
    pub body: Color32,
    pub side: Color32,
    pub panel: Color32,
    pub field: Color32,
    pub line: Color32,
    pub over: Color32,
    pub fg: Color32,
    pub sub: Color32,
    pub muted: Color32,
    pub dim: Color32,
}

impl Tones {
    const fn new(
        [base, body, side, panel, field, over, line]: [u32; 7],
        [fg, sub, muted, dim]: [u32; 4],
    ) -> Self {
        Self {
            base: rgb(base),
            body: rgb(body),
            side: rgb(side),
            panel: rgb(panel),
            field: rgb(field),
            line: rgb(line),
            over: rgb(over),
            fg: rgb(fg),
            sub: rgb(sub),
            muted: rgb(muted),
            dim: rgb(dim),
        }
    }
}

// Stable indices are stored in the profile, and also drive the welcome tour.
// Each ramp is independently tuned for light text on dark surfaces. In
// particular, Graphite has no chroma, including in fields and hover states.
const THEMES: [Tones; PALETTES.len()] = [
    // Violet
    Tones::new(
        [
            0x101333, 0x171a41, 0x1d2049, 0x23234c, 0x30305a, 0x3f3d6e, 0x52537b,
        ],
        [0xf9f8ff, 0xdad9f3, 0xbfc0df, 0xabadd3],
    ),
    // Ocean
    Tones::new(
        [
            0x051631, 0x091f3e, 0x0d2749, 0x102e51, 0x183b60, 0x20496f, 0x345e85,
        ],
        [0xf6fbff, 0xd3e7fc, 0xb0cfea, 0x9dbfe1],
    ),
    // Glacial
    Tones::new(
        [
            0x041b24, 0x082531, 0x0b2d3b, 0x103442, 0x16404f, 0x204e60, 0x326475,
        ],
        [0xf5feff, 0xd1f1f6, 0xb0d9e2, 0x99c6d2],
    ),
    // Emerald
    Tones::new(
        [
            0x061b16, 0x0a251e, 0x102d24, 0x13332a, 0x194034, 0x235040, 0x356651,
        ],
        [0xf5fff8, 0xd1f3e0, 0xb4dfce, 0x9acbb5],
    ),
    // Solar
    Tones::new(
        [
            0x201007, 0x2c190e, 0x362013, 0x402616, 0x51321e, 0x624027, 0x835739,
        ],
        [0xfffaf5, 0xf9e3cc, 0xdec4a9, 0xd3af90],
    ),
    // Ruby
    Tones::new(
        [
            0x230711, 0x330c19, 0x401022, 0x4b1528, 0x602036, 0x762b44, 0x93405a,
        ],
        [0xfff8fa, 0xffdce5, 0xe9b7c6, 0xe4a3b6],
    ),
    // Sakura
    Tones::new(
        [
            0x200e20, 0x30152d, 0x3a1a37, 0x43203e, 0x55294d, 0x66355e, 0x884d7c,
        ],
        [0xfff8fe, 0xffdcf1, 0xe8bcda, 0xd9a7cb],
    ),
    // Graphite
    Tones::new(
        [
            0x101010, 0x1a1a1a, 0x222222, 0x2b2b2b, 0x393939, 0x494949, 0x606060,
        ],
        [0xfafafa, 0xe1e1e1, 0xcacaca, 0xb8b8b8],
    ),
];

#[inline]
pub fn tones() -> &'static Tones {
    &THEMES[PALETTE.get()]
}

pub fn glass(color: Color32, opacity: u8) -> Color32 {
    color.gamma_multiply_u8(opacity)
}

pub(super) fn apply(v: &mut Visuals) {
    let t = tones();
    v.override_text_color = Some(t.fg);
    v.weak_text_color = Some(t.muted);
    v.panel_fill = t.body;
    v.window_fill = t.panel;
    v.window_stroke = Stroke::new(1., rim());
    v.faint_bg_color = t.side;
    v.extreme_bg_color = t.base;
    v.text_edit_bg_color = Some(t.base);
    v.selection.bg_fill = accent_fill();
    v.selection.stroke = Stroke::new(1.5, t.fg);
    v.text_cursor.stroke.color = accent_ink();
    v.hyperlink_color = accent_ink();
    v.warn_fg_color = GOLD;
    v.error_fg_color = CORAL;
    let widgets = &mut v.widgets;
    for (state, fill, edge, ink) in [
        (&mut widgets.noninteractive, t.body, t.line, t.muted),
        (&mut widgets.inactive, t.field, t.line, t.sub),
        (&mut widgets.hovered, t.over, accent_ink(), t.fg),
        (&mut widgets.active, accent_surface(), accent_ink(), t.fg),
        (&mut widgets.open, t.side, accent(), t.fg),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke.color = edge;
        state.fg_stroke = Stroke::new(1., ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(light: Color32, dark: Color32) -> f32 {
        let luminance = |color: Color32| {
            let [r, g, b, _] = egui::Rgba::from(color).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        (luminance(light) + 0.05) / (luminance(dark) + 0.05)
    }

    #[test]
    fn surfaces_controls_and_ink_follow_the_palette_without_restarting_motion() {
        let ctx = Context::default();
        ctx.global_style_mut(|s| s.animation_time = 0.);
        for index in (0..THEMES.len()).rev() {
            set_palette(&ctx, index as u8);
            let t = tones();
            let style = ctx.global_style();
            let v = &style.visuals;
            assert_eq!(style.animation_time, 0.);
            assert_eq!(v.panel_fill, t.body);
            assert_eq!(v.window_fill, t.panel);
            assert_eq!(v.window_stroke.color, rim());
            assert_eq!(v.weak_text_color(), t.muted);
            assert_eq!(v.text_edit_bg_color, Some(t.base));
            assert_eq!(v.widgets.inactive.bg_fill, t.field);
            assert_eq!(v.widgets.hovered.bg_fill, t.over);
            assert_eq!(v.widgets.active.bg_fill, accent_surface());
            assert_eq!(v.text_cursor.stroke.color, accent_ink());
            assert_eq!(v.selection.bg_fill, PRIMARY[index]);
            for other in &THEMES[..index] {
                assert_ne!(t.body, other.body);
                assert_ne!(t.panel, other.panel);
                assert_ne!(t.field, other.field);
                assert_ne!(t.sub, other.sub);
            }
        }
    }

    #[test]
    fn small_text_keeps_contrast_on_every_surface_even_over_white_photos() {
        let ctx = Context::default();
        for i in 0..THEMES.len() {
            set_palette(&ctx, i as u8);
            let t = tones();
            for background in [
                t.base,
                t.body,
                t.side,
                t.panel,
                t.field,
                t.over,
                accent_surface(),
                Color32::WHITE.blend(frost(0)),
                Color32::WHITE.blend(frost(20)),
            ] {
                for ink in [t.fg, t.sub, t.muted, accent_ink()] {
                    assert!(
                        contrast(ink, background) >= 4.5,
                        "theme {i}, {ink:?} on {background:?}"
                    );
                }
                assert!(contrast(t.dim, background) >= 3.);
            }
            assert!(contrast(Color32::WHITE, logo_fill()) >= 3.);
            assert!(contrast(accent(), t.base) >= 3.);
        }
        set_palette(&ctx, 0);
    }

    #[test]
    fn each_server_symbol_has_contrast_on_its_tile() {
        for i in 1..8 {
            let (ink, background) = avatar_colors(i);
            assert!(contrast(ink, background) >= 3., "symbol {i}");
        }
    }

    #[test]
    fn ruby_uses_wine_surfaces_and_graphite_has_no_residual_hue() {
        let ctx = Context::default();
        set_palette(&ctx, 5);
        let t = tones();
        for surface in [t.base, t.body, t.side, t.panel, t.field, t.over, frost(20)] {
            assert!(surface.r() > surface.b() && surface.b() > surface.g());
        }
        set_palette(&ctx, 7);
        let t = tones();
        for color in [
            t.base,
            t.body,
            t.side,
            t.panel,
            t.field,
            t.line,
            t.over,
            t.fg,
            t.sub,
            t.muted,
            t.dim,
            accent(),
            accent_fill(),
            accent_hover(),
            accent_surface(),
            accent_ink(),
            rim(),
            frost(0),
            frost(20),
            logo_fill(),
        ] {
            assert_eq!(color.r(), color.g());
            assert_eq!(color.g(), color.b());
        }
        set_palette(&ctx, u8::MAX);
        assert_eq!(accent(), PALETTES[0]);
    }
}
