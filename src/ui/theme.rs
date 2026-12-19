//! UI components drawn directly into the window framebuffer.
use eframe::egui::{self, *};
use egui_phosphor::regular as ic;
pub const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
pub const BASE: Color32 = rgb(0x111216);
pub const BODY: Color32 = rgb(0x17181e);
pub const SIDE: Color32 = rgb(0x1c1d24);
pub const PANEL: Color32 = rgb(0x202128);
pub const FIELD: Color32 = rgb(0x292a33);
pub const LINE: Color32 = rgb(0x30313a);
pub const OVER: Color32 = rgb(0x30313c);
pub const FG: Color32 = rgb(0xf5f5fb);
pub const SUB: Color32 = rgb(0xbec0cd);
pub const MUTED: Color32 = rgb(0x91939f);
pub const DIM: Color32 = rgb(0x747785);
pub const LILAC: Color32 = rgb(0xb8a4ff);
pub const VIOLET: Color32 = rgb(0x805bef);
pub const VIOLET_OVER: Color32 = rgb(0x9371ff);
pub const SELECT: Color32 = rgb(0x38304e);
pub const GREEN: Color32 = rgb(0x53dba1);
pub const CORAL: Color32 = rgb(0xff747f);
pub const RED: Color32 = rgb(0xd94152);
pub const GOLD: Color32 = rgb(0xffc76a);
pub const CLEAR: Color32 = Color32::TRANSPARENT;
pub const NORMAL: &str = "corpo";
pub const BOLD: &str = "forte";
pub const HEAVY: &str = "titulo";
pub const DISPLAY: &str = "marca";
pub const ICON: &str = "icones";
pub const SOLID: &str = "cheios";

pub fn fonts(ctx: &Context) {
    let mut f = FontDefinitions::default();
    // Use the operating system's emoji font without redistributing it.
    #[cfg(windows)]
    let emoji = std::env::var_os("WINDIR")
        .map(|root| std::path::PathBuf::from(root).join("Fonts/seguiemj.ttf"));
    #[cfg(target_os = "linux")]
    let emoji = std::process::Command::new("fc-match")
        .args(["-f", "%{file}", "Noto Color Emoji"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok());
    if let Some(path) = emoji
        && let Ok(data) = std::fs::read(path)
    {
        f.font_data
            .insert("Emoji".into(), Arc::new(FontData::from_owned(data)));
        f.families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(1, "Emoji".into());
    }
    let fallback = f.families[&FontFamily::Proportional].clone();
    let files: [(&str, &[u8]); 6] = [
        (NORMAL, include_bytes!("../../assets/manrope-500.ttf")),
        (BOLD, include_bytes!("../../assets/manrope-700.ttf")),
        (HEAVY, include_bytes!("../../assets/manrope-800.ttf")),
        (DISPLAY, include_bytes!("../../assets/space-700.ttf")),
        (ICON, egui_phosphor::bytes::regular::FONT),
        (SOLID, egui_phosphor::bytes::fill::FONT),
    ];
    for (name, bytes) in files {
        f.font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
        let mut keys = vec![name.to_string()];
        keys.extend(fallback.clone());
        f.families.insert(FontFamily::Name(name.into()), keys);
    }
    f.families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, NORMAL.into());
    ctx.set_fonts(f);
    ctx.global_style_mut(|s| {
        s.visuals = Visuals::dark();
        s.visuals.override_text_color = Some(FG);
        s.visuals.panel_fill = BODY;
        s.visuals.window_fill = PANEL;
        s.visuals.extreme_bg_color = BASE;
        s.visuals.selection.bg_fill = VIOLET;
        s.visuals.selection.stroke = Stroke::new(1.5, FG);
        s.visuals.widgets.inactive.fg_stroke = Stroke::new(1., SUB);
        s.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1., MUTED);
        s.visuals.widgets.hovered.bg_fill = OVER;
        s.visuals.widgets.active.bg_fill = SELECT;
        s.spacing.item_spacing = vec2(0., 0.);
        s.spacing.scroll.bar_width = 5.;
        s.spacing.scroll.floating_allocated_width = 0.;
        s.interaction.tooltip_delay = 0.42;
        s.text_styles.insert(TextStyle::Body, font(NORMAL, 14.));
    });
}
use std::sync::Arc;
pub fn texture(ctx: &Context, bytes: &[u8], name: &str) -> TextureHandle {
    let image = image::load_from_memory(bytes)
        .expect("imagem incorporada")
        .into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    ctx.load_texture(
        name,
        ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
        TextureOptions::LINEAR,
    )
}
pub fn font(name: &'static str, size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(name.into()))
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w.max(1.), h.max(1.)))
}
pub fn square(c: Pos2, size: f32) -> Rect {
    Rect::from_center_size(c, Vec2::splat(size))
}
pub fn bg(ui: &Ui, r: Rect, radius: u8, color: Color32) {
    ui.painter().rect_filled(r, radius, color);
}
pub fn border(ui: &Ui, r: Rect, radius: u8, color: Color32) {
    ui.painter()
        .rect_stroke(r, radius, Stroke::new(1., color), StrokeKind::Inside);
}
pub fn line(ui: &Ui, p1: Pos2, p2: Pos2, c: Color32) {
    ui.painter().line_segment([p1, p2], Stroke::new(1., c));
}
pub fn text(
    ui: &Ui,
    p: Pos2,
    align: Align2,
    t: &str,
    face: &'static str,
    size: f32,
    color: Color32,
) -> Rect {
    ui.painter().text(p, align, t, font(face, size), color)
}
pub fn label(ui: &Ui, p: Pos2, t: &str, size: f32, c: Color32) -> Rect {
    text(ui, p, Align2::LEFT_CENTER, t, NORMAL, size, c)
}
pub fn strong(ui: &Ui, p: Pos2, t: &str, size: f32, c: Color32) -> Rect {
    text(ui, p, Align2::LEFT_CENTER, t, BOLD, size, c)
}
pub fn middle(ui: &Ui, p: Pos2, t: &str, face: &'static str, size: f32, c: Color32) {
    text(ui, p, Align2::CENTER_CENTER, t, face, size, c);
}
pub fn glyph(ui: &Ui, p: Pos2, t: &str, size: f32, c: Color32) {
    middle(ui, p, t, ICON, size, c);
}
pub fn solid(ui: &Ui, p: Pos2, t: &str, size: f32, c: Color32) {
    middle(ui, p, t, SOLID, size, c);
}
pub fn width(ui: &Ui, t: &str, face: &'static str, size: f32) -> f32 {
    ui.painter()
        .layout_no_wrap(t.into(), font(face, size), FG)
        .size()
        .x
}
pub fn fit(ui: &Ui, t: &str, max: f32, face: &'static str, size: f32) -> String {
    if width(ui, t, face, size) <= max {
        return t.into();
    }
    let mut ends: Vec<_> = t.char_indices().map(|(idx, _)| idx).collect();
    ends.push(t.len());
    let cut = ends
        .partition_point(|n| width(ui, &t[..*n], face, size) + width(ui, "…", face, size) < max);
    format!("{}…", &t[..ends[cut.saturating_sub(1)]])
}
pub fn paragraph(ui: &Ui, r: Rect, t: &str, size: f32, c: Color32) -> f32 {
    let g = ui
        .painter()
        .layout(t.into(), font(NORMAL, size), c, r.width());
    let h = g.size().y;
    ui.painter().galley(r.min, g, c);
    h
}
pub fn art(ui: &Ui, img: &TextureHandle, r: Rect, radius: u8, uv: Rect) {
    egui::Image::new((img.id(), img.resolution_vec2()))
        .uv(uv)
        .corner_radius(radius)
        .paint_at(ui, r);
}
pub fn app_logo(ui: &Ui, logo: &TextureHandle, r: Rect) {
    art(ui, logo, r, (r.width() * 0.25).round() as u8, full_uv());
}
pub fn full_uv() -> Rect {
    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.))
}
// Frame the mango and the hill together. In a shallow banner, extend
// the dark text area instead of cutting through the fruit or stretching it.
fn landscape_frame(r: Rect, aspect: f32, radius: u8) -> (Rect, Rect) {
    let width = r.height() * aspect / 0.74;
    let mut scene = r;
    if r.width() - width >= f32::from(radius) {
        scene.min.x = r.right() - width;
    }
    let scale = scene.aspect_ratio() / aspect;
    let visible = vec2(scale.min(1.), scale.recip().min(1.));
    let origin = pos2((1. - visible.x) * 0.83, (1. - visible.y) * 0.26);
    (scene, Rect::from_min_size(origin, visible))
}

pub fn landscape(ui: &Ui, img: &TextureHandle, r: Rect, radius: u8) {
    let (scene, uv) = landscape_frame(r, img.aspect_ratio(), radius);
    let dusk = rgb(0x101339);
    if scene != r {
        bg(ui, r, radius, dusk);
    }
    art(ui, img, scene, radius, uv);
    if scene != r {
        let blend = Rect::from_min_size(scene.min, vec2(scene.width() * 0.33, scene.height()));
        gradient(ui, blend, dusk, CLEAR, false);
    }
}

pub fn cover_uv(img: &TextureHandle, r: Rect) -> Rect {
    let a = img.aspect_ratio();
    let b = r.aspect_ratio();
    let size = if b < a {
        vec2(b / a, 1.)
    } else {
        vec2(1., a / b)
    };
    Rect::from_center_size(pos2(0.5, 0.5), size)
}
pub fn gradient(ui: &Ui, r: Rect, left: Color32, right: Color32, vertical: bool) {
    let mut m = Mesh::default();
    for (i, p) in [
        r.left_top(),
        r.right_top(),
        r.left_bottom(),
        r.right_bottom(),
    ]
    .into_iter()
    .enumerate()
    {
        m.colored_vertex(
            p,
            if (vertical && i < 2) || (!vertical && i % 2 == 0) {
                left
            } else {
                right
            },
        );
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(2, 1, 3);
    ui.painter().add(m);
}
pub fn action(ui: &Ui, r: Rect, id: impl std::hash::Hash + std::fmt::Debug) -> Response {
    ui.interact(r, ui.scope_id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}
pub fn tip(resp: Response, line: &str) -> Response {
    if line.is_empty() {
        resp
    } else {
        resp.on_hover_text(RichText::new(line).font(font(BOLD, 12.)).color(FG))
    }
}
/// Easing after linear interpolation keeps the panel in place when the user
/// reverses direction. The first frame uses the saved state immediately.
pub(super) fn transition(ctx: &Context, id: Id, on: bool, seconds: f32) -> f32 {
    let duration = if ctx.global_style().animation_time == 0. {
        0.
    } else {
        seconds
    };
    let t = ctx.animate_value_with_time(id, u8::from(on) as f32, duration);
    t * t * (3. - 2. * t)
}

pub fn icon_btn(ui: &Ui, r: Rect, id: &str, ico: &str, title: &str, color: Color32) -> bool {
    let a = action(ui, r, id);
    let hover = transition(ui.ctx(), a.id.with("hover"), a.hovered(), 0.11);
    if hover > 0. {
        bg(ui, r, 7, OVER.gamma_multiply(hover));
    }
    glyph(
        ui,
        r.center(),
        ico,
        (r.height() * 0.62).clamp(15., 23.),
        color.lerp_to_gamma(FG, hover),
    );
    tip(a, title).clicked()
}
#[derive(PartialEq, Clone, Copy)]
pub enum Btn {
    Main,
    Sub,
    Soft,
    Danger,
    Ghost,
}
pub fn button(ui: &Ui, r: Rect, id: &str, ico: &str, title: &str, kind: Btn) -> bool {
    let a = action(ui, r, id);
    let hover = transition(ui.ctx(), a.id.with("hover"), a.hovered(), 0.11);
    let (idle, active) = match kind {
        Btn::Main => (VIOLET, VIOLET_OVER),
        Btn::Danger => (RED, rgb(0xf05c6c)),
        Btn::Sub => (FIELD, rgb(0x40414e)),
        Btn::Soft => (SELECT, rgb(0x483962)),
        Btn::Ghost => (CLEAR, OVER),
    };
    let fill = idle.lerp_to_gamma(active, hover);
    let color = match kind {
        Btn::Soft => LILAC,
        Btn::Ghost => SUB.lerp_to_gamma(FG, hover),
        _ => FG,
    };
    let sz = if r.height() >= 40. { 14. } else { 13. };
    let offset = if ico.is_empty() { 0. } else { sz + 12. };
    bg(ui, r, 9, fill);
    if kind == Btn::Sub {
        border(ui, r, 9, rgb(0x3b3c47));
    }
    let y = r.center().y
        + if a.is_pointer_button_down_on() {
            1.
        } else {
            0.
        };
    let w = width(ui, title, BOLD, sz);
    if !ico.is_empty() {
        glyph(ui, pos2(r.center().x - w / 2. - 4., y), ico, sz + 5., color);
    }
    middle(
        ui,
        pos2(r.center().x + offset / 2., y),
        title,
        BOLD,
        sz,
        color,
    );
    a.clicked()
}
pub fn switch(ui: &Ui, r: Rect, id: &str, on: &mut bool) -> bool {
    let a = action(ui, r, id);
    if a.clicked() {
        *on = !*on;
    }
    let rr = Rect::from_center_size(r.center(), vec2(38., 22.));
    let position = transition(ui.ctx(), a.id.with("switch"), *on, 0.15);
    let off = if a.hovered() { DIM } else { rgb(0x50515f) };
    bg(ui, rr, 11, off.lerp_to_gamma(VIOLET, position));
    ui.painter()
        .circle_filled(rr.center() + vec2(16. * position - 8., 0.), 8., FG);
    a.clicked()
}
pub fn masked_code(
    ui: &mut Ui,
    r: Rect,
    id: &str,
    code: &mut String,
    hint: &str,
    focus: &mut bool,
) -> Response {
    masked_field(ui, r, id, code, hint, focus, 2048)
}

pub fn masked_field(
    ui: &mut Ui,
    r: Rect,
    id: &str,
    code: &mut String,
    hint: &str,
    focus: &mut bool,
    limit: usize,
) -> Response {
    let field = rect(r.left(), r.top(), r.width() - 99., r.height());
    bg(ui, field, 8, BASE);
    let response = ui.place(
        field.shrink2(vec2(12., 1.)),
        TextEdit::singleline(code)
            .id_salt(id)
            .password(true)
            .font(font(NORMAL, 14.))
            .frame(egui::Frame::NONE)
            .align(Align2::LEFT_CENTER)
            .desired_width(field.width() - 24.)
            .char_limit(limit)
            .hint_text(hint.to_owned())
            .text_color(FG),
    );
    border(
        ui,
        field,
        8,
        if response.has_focus() { VIOLET } else { LINE },
    );
    if *focus {
        response.request_focus();
        *focus = false;
    }
    if button(
        ui,
        rect(r.right() - 90., r.top(), 90., r.height()),
        "paste-code",
        ic::CLIPBOARD_TEXT,
        "Colar",
        Btn::Sub,
    ) {
        code.clear();
        response.request_focus();
        ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste);
    }
    response
}

pub fn input(
    ui: &mut Ui,
    r: Rect,
    id: &str,
    value: &mut String,
    hint: &str,
    limit: usize,
) -> Response {
    bg(ui, r, 8, BASE);
    let result = ui.place(
        r.shrink2(vec2(12., 1.)),
        TextEdit::singleline(value)
            .id_salt(id)
            .font(font(NORMAL, 14.))
            .frame(egui::Frame::NONE)
            .align(Align2::LEFT_CENTER)
            .desired_width(r.width() - 24.)
            .char_limit(limit)
            .hint_text(hint.to_owned())
            .text_color(FG),
    );
    border(ui, r, 8, if result.has_focus() { VIOLET } else { LINE });
    result
}
pub fn avatar_colors(id: u8) -> (Color32, Color32) {
    let table = [
        (0xa582ff, 0x473c94),
        (0x5adfc2, 0x23766f),
        (0xffa776, 0xa14168),
        (0x70c8ff, 0x3c4ca6),
        (0xf283b5, 0x913889),
        (0xf2ce7d, 0x995924),
        (0xb4ea77, 0x357054),
        (0x99a3c0, 0x41465d),
    ];
    let (a, b) = table[usize::from(id) % table.len()];
    (rgb(a), rgb(b))
}
/// Original avatars for the crew of space travelers.
pub fn avatar(ui: &Ui, c: Pos2, size: f32, id: u8) {
    let (light, dark) = avatar_colors(id);
    let painter = ui.painter();
    painter.circle_filled(c, size / 2., dark);
    let s = size / 32.;
    let dot = |x: f32, y: f32, r: f32, t: Color32| {
        painter.circle_filled(c + vec2(x, y) * s, r * s, t);
    };
    let boxx = |x: f32, y: f32, w: f32, h: f32, r: f32, col: Color32| {
        painter.rect_filled(
            Rect::from_center_size(c + vec2(x, y) * s, vec2(w, h) * s),
            (r * s).round() as u8,
            col,
        );
    };
    let ink = rgb(0x191936);
    dot(-8.5, -7., 1.2, light);
    dot(9., 7., 0.9, light);
    boxx(0., 8.5, 15., 8., 4., ink);
    boxx(0., 8.5, 12., 7., 4., light);
    boxx(0., 1., 22.5, 20., 9., ink);
    boxx(0., 0.2, 20., 18., 8., light);
    boxx(-1., -1., 17., 15., 7., rgb(0xf9f5ff));
    if id.is_multiple_of(2) {
        for sign in [-1., 1.] {
            boxx(10. * sign, 1., 5.2, 9., 2.5, ink);
            boxx(10. * sign, 0.5, 3.1, 6.8, 1.5, light);
        }
    } else {
        dot(0., -11., 2.5, ink);
        dot(0., -11., 1.6, light);
    }
    boxx(0., 1.2, 16., 10., 4.5, ink);
    boxx(0., 0.3, 14.4, 7.5, 3.5, rgb(0x38355c));
    let eyes = if id.is_multiple_of(3) {
        rgb(0x8ff5ff)
    } else {
        rgb(0xffefa3)
    };
    for side in [-1., 1.] {
        let h = if side > 0. && id % 4 == 1 { 1.4 } else { 4. };
        boxx(side * 3.5, 1., 2.1, h, 1., eyes);
    }
    if size > 34. {
        dot(-6., -2., 0.65, FG);
        dot(0., 10., 1.4, ink);
        dot(0., 10., 0.7, FG);
    }
}
pub fn status_dot(
    ui: &Ui,
    c: Pos2,
    outer: Color32,
    status: peer_rooms::Availability,
) -> &'static str {
    use peer_rooms::Availability::*;
    let (label, color) = match status {
        Online => ("Online", GREEN),
        Away => ("Ausente", GOLD),
        Offline => ("Offline", MUTED),
    };
    ui.painter().circle_filled(c, 6., outer);
    ui.painter().circle_filled(c, 4., color);
    if status == Offline {
        ui.painter().circle_filled(c, 2., outer);
    }
    label
}
pub fn signal(ui: &Ui, p: Pos2, color: Color32) {
    for i in 0..4 {
        let h = 4. + 3. * i as f32;
        bg(
            ui,
            rect(p.x + 4. * i as f32, p.y + 6.5 - h, 2.8, h),
            1,
            color,
        );
    }
}
pub fn room_symbol(i: u8) -> &'static str {
    [
        ic::GAME_CONTROLLER,
        ic::TROPHY,
        ic::HEADPHONES,
        ic::COFFEE,
        ic::ROCKET_LAUNCH,
        ic::PUZZLE_PIECE,
        ic::MUSIC_NOTES,
        ic::GHOST,
    ][i as usize % 8]
}
pub fn reaction_symbol(i: u8) -> &'static str {
    [
        ic::HEART,
        ic::THUMBS_UP,
        ic::SMILEY,
        ic::FIRE,
        ic::STAR,
        ic::LIGHTNING,
    ][i as usize % 6]
}
pub fn reaction_color(i: u8) -> Color32 {
    [CORAL, LILAC, GOLD, rgb(0xff9658), GOLD, GREEN][i as usize % 6]
}

pub(super) fn search_key(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            'á' | 'à' | 'ã' | 'â' | 'ä' => Some('a'),
            'é' | 'ê' | 'è' | 'ë' => Some('e'),
            'í' | 'ì' | 'î' | 'ï' => Some('i'),
            'õ' | 'ó' | 'ô' | 'ò' | 'ö' => Some('o'),
            'ú' | 'ü' | 'ù' | 'û' => Some('u'),
            'ç' => Some('c'),
            '\u{300}'..='\u{36f}' => None,
            c if c.is_alphanumeric() => Some(c),
            _ => Some(' '),
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduced_motion_and_reversal_preserve_panel_position() {
        let ctx = Context::default();
        let id = Id::unique("rail");
        let sample = |time: f64, open: bool| {
            let mut result = 0.;
            let mut frame = ctx.run_ui(
                RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    result = transition(ui.ctx(), id, open, 0.22);
                },
            );
            frame.textures_delta.clear();
            result
        };
        assert_eq!(sample(0., true), 1.);
        sample(0.1, false);
        let halfway = sample(0.2, false);
        assert!((0.3..0.7).contains(&halfway));
        let reversed = sample(0.21, true);
        assert!((reversed - halfway).abs() < 0.12);
        assert_eq!(sample(0.5, true), 1.);
        ctx.global_style_mut(|s| s.animation_time = 0.);
        assert_eq!(sample(0.51, false), 0.);
        assert_eq!(sample(0.52, true), 1.);
    }

    #[test]
    fn landscape_keeps_the_fruit_and_the_hill_in_view_without_distortion() {
        let aspect = 1672. / 941.;
        for (width, height) in [
            (1851., 1020.),
            (721., 494.),
            (353., 301.),
            (1030., 217.),
            (1030., 304.),
            (580., 159.),
            (630., 199.),
        ] {
            let region = rect(200., 120., width, height);
            let (scene, uv) = landscape_frame(region, aspect, 18);
            assert!(region.contains_rect(scene));
            assert!(full_uv().contains_rect(uv));
            assert!(uv.contains(pos2(0.596, 0.112)) && uv.contains(pos2(0.917, 0.717)));
            assert!((scene.aspect_ratio() - aspect * uv.aspect_ratio()).abs() < 0.0001);
        }
    }
}
