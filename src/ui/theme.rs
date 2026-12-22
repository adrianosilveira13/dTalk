//! UI components drawn directly into the window framebuffer.
use eframe::egui::{self, *};
use egui_phosphor::regular as ic;
pub const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
mod palette;
pub use palette::{glass, tones};
pub const GREEN: Color32 = rgb(0x26ecab);
pub const CORAL: Color32 = rgb(0xff91a1);
pub const RED: Color32 = rgb(0xc63655);
pub const RED_HOVER: Color32 = rgb(0xb32646);
pub const GOLD: Color32 = rgb(0xffc460);
pub const PALETTES: [Color32; 8] = [
    rgb(0x9266ff),
    rgb(0x4898ff),
    rgb(0x30ccf0),
    rgb(0x37d4a0),
    rgb(0xff913c),
    rgb(0xef5472),
    rgb(0xf579ca),
    rgb(0xb0b0b0),
];

// Saturated swatches on dark glass need a darker variant under white labels.
pub(in crate::ui) const PRIMARY: [Color32; 8] = [
    rgb(0x7446db),
    rgb(0x225fc8),
    rgb(0x006e86),
    rgb(0x006e52),
    rgb(0xa84509),
    rgb(0xbd2247),
    rgb(0xa82c7b),
    rgb(0x5a5a5a),
];
thread_local! {
    static PALETTE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
pub fn set_palette(ctx: &Context, index: u8) {
    let index = if usize::from(index) < PALETTES.len() {
        usize::from(index)
    } else {
        0
    };
    if PALETTE.replace(index) != index {
        ctx.global_style_mut(|s| palette::apply(&mut s.visuals));
        ctx.request_repaint();
    }
}
pub fn accent() -> Color32 {
    PALETTES[PALETTE.get()]
}
pub fn accent_fill() -> Color32 {
    PRIMARY[PALETTE.get()]
}
pub fn accent_hover() -> Color32 {
    accent_fill().lerp_to_gamma(accent(), 0.10)
}
pub fn accent_ink() -> Color32 {
    accent().lerp_to_gamma(tones().fg, 0.52)
}
pub fn accent_surface() -> Color32 {
    tones().panel.lerp_to_gamma(accent(), 0.26)
}
pub fn rim() -> Color32 {
    glass(tones().sub, 59)
}
pub fn frost(radius: u8) -> Color32 {
    // The title bar has no rounded corners and shows a little more of the
    // artwork. Even an entirely white background must keep labels readable.
    glass(tones().body, if radius == 0 { 212 } else { 220 })
}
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
    #[cfg(target_os = "macos")]
    let emoji = Some("/System/Library/Fonts/Apple Color Emoji.ttc");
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
    // Keep conversation text and the language picker readable even on a
    // fresh Windows install without optional East Asian language packs.
    f.font_data.insert(
        "Droid CJK".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/droid-fallback.ttf"
        ))),
    );
    f.families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .push("Droid CJK".into());
    let fallback = f.families[&FontFamily::Proportional].clone();
    // Code keeps its monospace ASCII face and uses the same fallback chain
    // as regular chat for non-Latin identifiers and emoji.
    let mono = f.families.entry(FontFamily::Monospace).or_default();
    for name in &fallback {
        if !mono.contains(name) {
            mono.push(name.clone());
        }
    }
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
    // Use locally installed macOS text faces for controls and chat. Keep the
    // Manga headings, symbols and multilingual fallback chain on every OS.
    #[cfg(target_os = "macos")]
    if let Ok(data) = std::fs::read("/System/Library/Fonts/SFNS.ttf") {
        f.font_data
            .insert("System Text".into(), Arc::new(FontData::from_owned(data)));
        f.families
            .get_mut(&FontFamily::Name(NORMAL.into()))
            .unwrap()
            .insert(0, "System Text".into());
    }
    let first = f.families[&FontFamily::Name(NORMAL.into())][0].clone();
    f.families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, first);
    ctx.set_fonts(f);
    // All eight palettes use dark glass. A subsequent light OS theme event
    // must not replace the editor hints, selection or contrast settings.
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.global_style_mut(|s| {
        s.visuals = Visuals::dark();
        palette::apply(&mut s.visuals);
        s.spacing.item_spacing = vec2(0., 0.);
        s.spacing.scroll.bar_width = 5.;
        s.spacing.scroll.floating_allocated_width = 0.;
        s.interaction.tooltip_delay = 0.42;
        s.text_styles.insert(TextStyle::Body, font(NORMAL, 14.));
    });
}
use std::sync::Arc;
// Upload the linework once and tint its background with the active palette.
pub fn logo_texture(ctx: &Context) -> TextureHandle {
    let mark = crate::platform::brand::mark();
    let size = [mark.width as usize, mark.height as usize];
    ctx.load_texture(
        "Manga",
        ColorImage::from_rgba_unmultiplied(size, &mark.rgba),
        TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear)),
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

pub fn frosted_frame(radius: u8) -> egui::Frame {
    egui::Frame::NONE
        .fill(glass(tones().side, 249))
        .stroke(Stroke::new(1., rim()))
        .corner_radius(radius)
        .shadow(epaint::Shadow {
            offset: [0, 12],
            blur: 36,
            spread: 1,
            color: Color32::from_black_alpha(100),
        })
}
pub fn border(ui: &Ui, r: Rect, radius: u8, color: Color32) {
    ui.painter()
        .rect_stroke(r, radius, Stroke::new(1., color), StrokeKind::Inside);
}
pub fn line(ui: &Ui, p1: Pos2, p2: Pos2, c: Color32) {
    ui.painter().line_segment([p1, p2], Stroke::new(1., c));
}
// Painted paragraphs otherwise have no semantic counterpart. Do not
// manufacture interactive targets or send these strings to the console.
pub fn spoken_text(ui: &Ui, r: Rect, value: &str) {
    if value.is_empty()
        || !ui.is_rect_visible(r)
        || !ui.ctx().has_accesskit_node(egui::accesskit_root_id())
    {
        return;
    }
    let key = ui
        .scope_id()
        .with(("paragraph", r.min.x.to_bits(), r.min.y.to_bits()));
    ui.interact(r, key, Sense::hover())
        .widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), value));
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
    let r = ui.painter().text(p, align, t, font(face, size), color);
    if face != ICON
        && face != SOLID
        && (align == Align2::LEFT_CENTER || (face == HEAVY && size >= 18.))
    {
        spoken_text(ui, r, t);
    }
    r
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
        .layout_no_wrap(t.into(), font(face, size), tones().fg)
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
    spoken_text(ui, Rect::from_min_size(r.min, g.size()), t);
    ui.painter().galley(r.min, g, c);
    h
}
pub fn art(ui: &Ui, img: &TextureHandle, r: Rect, radius: u8, uv: Rect) {
    egui::Image::new((img.id(), img.resolution_vec2()))
        .uv(uv)
        .corner_radius(radius)
        .paint_at(ui, r);
}
pub fn logo_fill() -> Color32 {
    // Keep a white mark readable, even in the lightest swatches.
    if PALETTE.get() == 0 {
        accent()
    } else {
        accent_fill().lerp_to_gamma(accent(), 0.30)
    }
}
pub fn app_logo(ui: &Ui, logo: &TextureHandle, r: Rect) {
    bg(ui, r, (r.width() * 0.25).round() as u8, logo_fill());
    art(ui, logo, r, 0, full_uv());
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
    let dusk = tones().base;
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
    #[cfg(debug_assertions)]
    if ui.is_rect_visible(r) {
        super::qa::target(&id, r.intersect(ui.clip_rect()).center());
    }
    ui.interact(r, ui.scope_id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}
/// Tab selection is a separate property in AccessKit. Toggled is for switches.
pub fn tab_state(response: &Response, name: &str, selected: bool) {
    response.widget_info(|| WidgetInfo::labeled(Role::Tab, response.enabled(), name));
    response
        .ctx
        .accesskit_node_builder(response.id, |node| node.set_selected(selected));
}

pub fn tip(resp: Response, line: &str) -> Response {
    if line.is_empty() {
        resp
    } else {
        if resp.sense.senses_click()
            && resp.ctx.has_accesskit_node(egui::accesskit_root_id())
            && !resp.ctx.has_accesskit_node(resp.id)
        {
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, resp.enabled(), line));
        }
        resp.on_hover_text(RichText::new(line).font(font(BOLD, 12.)).color(tones().fg))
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
    a.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), title));
    let hover = transition(
        ui.ctx(),
        a.id.with("hover"),
        a.hovered() || a.has_focus(),
        0.14,
    );
    if hover > 0. {
        bg(ui, r, 7, tones().over.gamma_multiply(hover));
    }
    glyph(
        ui,
        r.center(),
        ico,
        (r.height() * 0.62).clamp(15., 23.),
        color.lerp_to_gamma(tones().fg, hover),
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
    a.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), title));
    let hover = transition(
        ui.ctx(),
        a.id.with("hover"),
        a.hovered() || a.has_focus(),
        0.14,
    );
    let (idle, active) = match kind {
        Btn::Main => (accent_fill(), accent_hover()),
        Btn::Danger => (RED, RED_HOVER),
        Btn::Sub => (glass(tones().field, 205), tones().over),
        Btn::Soft => (accent_surface().gamma_multiply(0.65), accent_surface()),
        Btn::Ghost => (CLEAR, tones().over),
    };
    let fill = idle.lerp_to_gamma(active, hover);
    let color = match kind {
        Btn::Soft => accent_ink(),
        Btn::Ghost => tones().sub.lerp_to_gamma(tones().fg, hover),
        _ => tones().fg,
    };
    let mut sz = if r.height() >= 40. { 14. } else { 13. };
    let offset = if ico.is_empty() { 0. } else { sz + 12. };
    let max = (r.width() - offset - 10.).max(1.);
    if width(ui, title, BOLD, sz) > max {
        sz = (max / width(ui, title, BOLD, sz) * sz).max(11.);
    }
    let caption = fit(ui, title, max, BOLD, sz);
    let a = if caption != title { tip(a, title) } else { a };
    let title = caption.as_str();
    bg(ui, r, 10, fill);
    if kind != Btn::Ghost || a.has_focus() {
        border(ui, r, 10, if a.has_focus() { accent_ink() } else { rim() });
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
    a.widget_info(|| {
        let label = match id {
            "find-private" => "Incluir mensagens privadas deste dispositivo",
            "local-metrics" | "toggle-metrics" => "Salvar métricas deste servidor",
            "automatic" => "Atualizações automáticas",
            "peer-relay-only" => "Somente relay",
            "speaker-wind" => "Reduzir vento",
            "share-photo" => "Compartilhar foto",
            "mute-effects" => "Silenciar efeitos sonoros",
            "edit-sounds" => "Editar sons",
            "broadcast-sounds" => "Reproduzir na chamada",
            "quality-auto" => "Testar a internet ao abrir o Manga",
            "photo-downloads" => "Baixar fotos de perfil",
            "photo-redistribution" => "Compartilhar fotos em cache",
            "sound-downloads" => "Baixar sons ao conectar",
            "sound-redistribution" => "Compartilhar sons em cache",
            "locale-auto" => "Usar idioma do sistema",
            "reduce-motion" => "Reduzir movimento",
            "keep-drafts" => "Guardar rascunhos desta conversa",
            "chat-compact" => "Modo compacto, sem avatares",
            "chat-small-emoji" => "Manter emojis no tamanho do texto",
            "chat-multiline" => "Usar Enter para criar uma nova linha",
            "chat-hide-typing" => "Ocultar quando estou digitando",
            "chat-ignore-broadcast" => "Ignorar menções @everyone e @here",
            "chat-desktop-alerts" => "Avisos discretos no computador",
            _ => id,
        };
        WidgetInfo::selected(Role::Switch, ui.is_enabled(), *on, moxim::i18n::tr(label))
    });
    let rr = Rect::from_center_size(r.center(), vec2(38., 22.));
    let position = transition(ui.ctx(), a.id.with("switch"), *on, 0.15);
    let off = if a.hovered() {
        tones().dim
    } else {
        tones().line
    };
    bg(ui, rr, 11, off.lerp_to_gamma(accent(), position));
    if a.has_focus() {
        border(ui, rr.expand(3.), 14, tones().fg);
    }
    ui.painter()
        .circle_filled(rr.center() + vec2(16. * position - 8., 0.), 8., tones().fg);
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
    #[cfg(debug_assertions)]
    if ui.is_rect_visible(field) {
        super::qa::target(id, field.center());
    }
    bg(ui, field, 8, tones().base);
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
            .text_color(tones().fg),
    );
    border(
        ui,
        field,
        8,
        if response.has_focus() {
            accent_ink()
        } else {
            tones().line
        },
    );
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(hint));
    if *focus {
        response.request_focus();
        *focus = false;
    }
    if button(
        ui,
        rect(r.right() - 90., r.top(), 90., r.height()),
        "paste-code",
        ic::CLIPBOARD_TEXT,
        moxim::i18n::tr("Colar"),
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
    #[cfg(debug_assertions)]
    if ui.is_rect_visible(r) {
        super::qa::target(id, r.center());
    }
    bg(ui, r, 8, tones().base);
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
            .text_color(tones().fg),
    );
    ui.ctx()
        .accesskit_node_builder(result.id, |node| node.set_label(hint));
    border(
        ui,
        r,
        8,
        if result.has_focus() {
            accent_ink()
        } else {
            tones().line
        },
    );
    result
}
pub fn avatar_colors(id: u8) -> (Color32, Color32) {
    let table = [
        (0xa582ff, 0x473c94),
        (0x5adfc2, 0x23766f),
        (0xffa776, 0xa14168),
        (0x70c8ff, 0x3c4ca6),
        (0xff9fc4, 0x913889),
        (0xf2ce7d, 0x995924),
        (0xb4ea77, 0x357054),
        (0x99a3c0, 0x41465d),
    ];
    let (a, b) = table[usize::from(id) % table.len()];
    (rgb(a), rgb(b))
}
pub fn avatar(ui: &Ui, c: Pos2, size: f32, id: u8) {
    super::onboarding::demo_avatar(ui, c, size, id);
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
        Offline => ("Offline", tones().muted),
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
/// Center visible glyphs independently of the font's baseline and side
/// bearings. Native color emoji and icon fonts have very different metrics.
pub fn centered_ink(ui: &Ui, c: Pos2, value: &str, face: &'static str, size: f32, color: Color32) {
    let glyphs = ui
        .painter()
        .layout_no_wrap(value.to_owned(), font(face, size), color);
    let bounds = glyphs.mesh_bounds;
    if bounds.is_positive() && bounds.is_finite() {
        ui.painter()
            .galley(c - bounds.center().to_vec2(), glyphs, color);
    }
}

fn reaction_glyph(icon: u8) -> (&'static str, &'static str, Color32) {
    if moxim::core::emoji::extra_icon(icon) {
        (
            moxim::core::emoji::EMOJI[icon as usize].0,
            NORMAL,
            tones().fg,
        )
    } else {
        (reaction_symbol(icon), SOLID, reaction_color(icon))
    }
}

pub fn draw_reaction(ui: &Ui, c: Pos2, icon: u8, size: f32) {
    let (value, face, color) = reaction_glyph(icon);
    centered_ink(ui, c, value, face, size, color);
}

// The actual color glyph and number can be narrower or wider than their
// nominal font sizes. Align their painted areas with a shared vertical center.
fn reaction_origins(center: Pos2, icon: Rect, count: Rect) -> [Pos2; 2] {
    let gap = 6.;
    [
        center - vec2((gap + count.width()) * 0.5, 0.) - icon.center().to_vec2(),
        center + vec2((gap + icon.width()) * 0.5, 0.) - count.center().to_vec2(),
    ]
}

pub fn draw_counted_reaction(ui: &Ui, center: Pos2, icon: u8, n: usize, color: Color32) {
    let (value, face, tint) = reaction_glyph(icon);
    let symbol = ui
        .painter()
        .layout_no_wrap(value.into(), font(face, 16.), tint);
    let count = ui
        .painter()
        .layout_no_wrap(n.to_string(), font(BOLD, 11.5), color);
    let ink = |text: &Galley| {
        if text.mesh_bounds.is_positive() && text.mesh_bounds.is_finite() {
            text.mesh_bounds
        } else {
            text.rect
        }
    };
    let [at, label] = reaction_origins(center, ink(&symbol), ink(&count));
    ui.painter().galley(at, symbol, tint);
    ui.painter().galley(label, count, color);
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
    [CORAL, accent_ink(), GOLD, rgb(0xff9658), GOLD, GREEN][i as usize % 6]
}

/// Emit the normalized key with source offsets so that a result can
/// highlight the original accented text without guessing byte positions.
pub(super) fn search_chars(s: &str, mut emit: impl FnMut(usize, char)) {
    let mut gap = None;
    let mut started = false;
    for (at, original) in s.char_indices() {
        for c in original.to_lowercase() {
            let ch = match c {
                'á' | 'à' | 'ã' | 'â' | 'ä' => 'a',
                'é' | 'ê' | 'è' | 'ë' => 'e',
                'í' | 'ì' | 'î' | 'ï' => 'i',
                'õ' | 'ó' | 'ô' | 'ò' | 'ö' => 'o',
                'ú' | 'ü' | 'ù' | 'û' => 'u',
                'ç' => 'c',
                'ñ' => 'n',
                '\u{300}'..='\u{36f}' => continue,
                c if c.is_alphanumeric() => c,
                _ => {
                    if started {
                        gap.get_or_insert(at);
                    }
                    continue;
                }
            };
            if let Some(space) = gap.take() {
                emit(space, ' ');
            }
            emit(at, ch);
            started = true;
        }
    }
}

pub(super) fn search_key(s: &str) -> String {
    let mut key = String::with_capacity(s.len());
    search_chars(s, |_, c| key.push(c));
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaction_and_count_share_a_center_at_different_zoom_levels() {
        let ctx = Context::default();
        fonts(&ctx);
        for zoom in [1., 1.25, 1.5, 2.] {
            ctx.set_pixels_per_point(zoom);
            let mut output = ctx.run_ui(Default::default(), |ui| {
                for icon in [0, 2, 48] {
                    let (value, face, tint) = reaction_glyph(icon);
                    let symbol = ui
                        .painter()
                        .layout_no_wrap(value.into(), font(face, 16.), tint);
                    for n in ["1", "10", "88"] {
                        let count = ui
                            .painter()
                            .layout_no_wrap(n.into(), font(BOLD, 11.5), tint);
                        let (left, right) = (symbol.mesh_bounds, count.mesh_bounds);
                        let center = pos2(97.5, 65.);
                        let [a, b] = reaction_origins(center, left, right);
                        let left = left.translate(a.to_vec2());
                        let right = right.translate(b.to_vec2());
                        assert!((left.union(right).center() - center).length() < 0.01);
                        assert!((left.center().y - right.center().y).abs() < 0.01);
                        assert!((right.left() - left.right() - 6.).abs() < 0.01);
                    }
                }
            });
            output.textures_delta.clear();
        }
    }

    #[test]
    fn light_os_appearance_keeps_legible_placeholders_on_glass() {
        let ctx = Context::default();
        ctx.set_theme(egui::ThemePreference::Light);
        fonts(&ctx);
        let input = egui::RawInput {
            system_theme: Some(egui::Theme::Light),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let style = ui.ctx().global_style();
            assert!(style.visuals.dark_mode);
            assert_eq!(style.visuals.weak_text_color(), tones().muted);
            assert_eq!(style.visuals.extreme_bg_color, tones().base);
        });
        output.textures_delta.clear();
    }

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
