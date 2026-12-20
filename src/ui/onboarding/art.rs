//! The mark uses the original 128-unit Bézier coordinates. No movie, web
//! view or repeated bitmap uploads are needed to draw a partial stroke.
use super::*;
use std::f32::consts::TAU;

#[derive(Clone, Copy)]
pub(super) struct Ink {
    pub accent: Color32,
    pub lit: Color32,
    pub deep: Color32,
    pub selected: Color32,
}

impl Ink {
    pub(super) fn new(tour: &Tour) -> Self {
        let accent = PALETTES[usize::from(tour.palette)];
        Self {
            accent,
            lit: accent.lerp_to_gamma(Color32::WHITE, 0.44),
            deep: PRIMARY[usize::from(tour.palette)],
            selected: accent.lerp_to_gamma(rgb(0x16132d), 0.76),
        }
    }
}

pub(super) fn progress(seconds: f32, delay: f32, duration: f32) -> f32 {
    let t = ((seconds - delay) / duration).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn gradient(ui: &Ui, r: Rect, horizontal: bool, stops: &[(f32, Color32)]) {
    let mut mesh = Mesh::default();
    for (i, &(t, color)) in stops.iter().enumerate() {
        for edge in [0., 1.] {
            let uv = if horizontal {
                vec2(t, edge)
            } else {
                vec2(edge, t)
            };
            mesh.colored_vertex(r.min + r.size() * uv, color);
        }
        if i != 0 {
            let base = (i * 2) as u32;
            mesh.add_triangle(base - 2, base - 1, base);
            mesh.add_triangle(base, base - 1, base + 1);
        }
    }
    ui.painter().add(mesh);
}

fn glow(ui: &Ui, c: Pos2, radius: Vec2, color: Color32, edge: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, color);
    let solid_edge = edge != Color32::TRANSPARENT;
    for i in 0..=80 {
        let dir = Vec2::angled(TAU * i as f32 / 80.) * radius;
        mesh.colored_vertex(c + dir, edge);
        if solid_edge {
            mesh.colored_vertex(c + dir * 2., edge);
        }
        if i > 0 && solid_edge {
            mesh.add_triangle(0, 2 * i - 1, 2 * i + 1);
            mesh.add_triangle(2 * i - 1, 2 * i, 2 * i + 1);
            mesh.add_triangle(2 * i, 2 * i + 1, 2 * i + 2);
        } else if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    ui.painter().add(mesh);
}

pub(super) fn sky(ui: &Ui, r: Rect, texture: TextureId, opening: bool) {
    let stretch = r.aspect_ratio() / (1630. / 965.);
    let uv = Rect::from_center_size(
        pos2(0.5, 0.5),
        vec2(stretch.min(1.), stretch.recip().min(1.)),
    );
    ui.painter().image(texture, r, uv, Color32::WHITE);
    let clear = Color32::TRANSPARENT;
    gradient(
        ui,
        r,
        false,
        &[
            (0., rgb(0x060a2a).gamma_multiply(0.19)),
            (0.24, clear),
            (0.69, clear),
            (1., rgb(0x061133).gamma_multiply(0.23)),
        ],
    );
    if opening {
        bg(ui, r, 0, rgb(0x161234).gamma_multiply(0.53));
        glow(
            ui,
            r.center(),
            r.size() * 0.53,
            rgb(0x332064).gamma_multiply(0.8),
            rgb(0x0c0b23).gamma_multiply(0.933),
        );
    } else {
        gradient(
            ui,
            r,
            false,
            &[(0., clear), (1., rgb(0x060722).gamma_multiply(0.75))],
        );
        let dark = rgb(0x0c0c23).gamma_multiply(0.98);
        gradient(
            ui,
            r,
            true,
            &[
                (0., dark),
                (0.02, dark),
                (0.37, rgb(0x111330).gamma_multiply(0.96)),
                (0.75, rgb(0x20184a).gamma_multiply(0.667)),
                (1., rgb(0x16163c).gamma_multiply(0.65)),
            ],
        );
    }
}

pub(super) fn shadow(ui: &Ui, r: Rect, radius: u8, scale: f32) {
    let shade = epaint::Shadow {
        offset: [0, (25. * scale).round() as i8],
        blur: (56. * scale).round() as u8,
        spread: 0,
        color: rgb(0x040322).gamma_multiply(0.33),
    };
    ui.painter().add(shade.as_shape(r, radius));
}

fn glass(ui: &Ui, r: Rect, radius: f32, scale: f32) {
    let round = radius.round() as u8;
    shadow(ui, r, round, scale);
    let mut path = Vec::new();
    epaint::tessellator::path::rounded_rectangle(&mut path, epaint::RoundedRect::new(r, radius));
    let mut mesh = Mesh::default();
    let a = rgb(0x403b54).gamma_multiply(0.88);
    let b = rgb(0x191335).gamma_multiply(0.95);
    for p in path {
        let uv = (p - r.min) / r.size();
        mesh.colored_vertex(p, a.lerp_to_gamma(b, 0.43 * uv.x + 0.57 * uv.y));
    }
    for i in 2..mesh.vertices.len() as u32 {
        mesh.add_triangle(0, i - 1, i);
    }
    ui.painter().add(mesh);
    border(ui, r, round, rgb(0xefebff).gamma_multiply(0.27));
}

fn curve(path: &mut Vec<Pos2>, b: Pos2, c: Pos2, d: Pos2) {
    let a = *path.last().unwrap();
    for i in 1..=16 {
        let t = i as f32 / 16.;
        let ab = a.lerp(b, t);
        let bc = b.lerp(c, t);
        let cd = c.lerp(d, t);
        path.push(ab.lerp(bc, t).lerp(bc.lerp(cd, t), t));
    }
}

/// Trim by travelled distance, otherwise the straight sections flash past.
fn trace(ui: &Ui, mut path: Vec<Pos2>, stroke: Stroke, fraction: f32) {
    if fraction <= 0. {
        return;
    }
    if fraction < 1. {
        let length: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
        let mut left = fraction * length;
        for i in 1..path.len() {
            let segment = path[i - 1].distance(path[i]);
            if left < segment {
                path[i] = path[i - 1].lerp(path[i], left / segment);
                path.truncate(i + 1);
                break;
            }
            left -= segment;
        }
    }
    for end in [path[0], path[path.len() - 1]] {
        ui.painter()
            .circle_filled(end, stroke.width / 2., stroke.color);
    }
    // A single miter join would turn the rounded chat tail into a spike.
    let mut first = 0;
    for (i, points) in path.windows(3).enumerate() {
        let a = (points[1] - points[0]).normalized();
        let b = (points[2] - points[1]).normalized();
        if a.dot(b) < 0.7 {
            ui.painter()
                .add(Shape::line(path[first..=i + 1].to_vec(), stroke));
            ui.painter()
                .circle_filled(points[1], stroke.width / 2., stroke.color);
            first = i + 1;
        }
    }
    path.drain(0..first);
    ui.painter().add(Shape::line(path, stroke));
}

pub(super) fn mark(ui: &Ui, center: Pos2, size: f32, seconds: f32) {
    let r = square(center, size);
    let k = size / 128.;
    bg(ui, r, (31. * k).round() as u8, rgb(0x9266ff));
    let p = |x, y| r.min + vec2(x, y) * k;
    let mut path = vec![p(73., 36.)];
    curve(&mut path, p(46., 29.), p(26., 47.), p(29., 70.));
    curve(&mut path, p(31., 85.), p(22., 92.), p(18., 99.));
    curve(&mut path, p(12., 111.), p(49., 115.), p(76., 96.));
    path.extend([p(90., 101.), p(88., 88.)]);
    curve(&mut path, p(113., 65.), p(98., 42.), p(73., 36.));
    trace(
        ui,
        path,
        Stroke::new(8. * k, Color32::WHITE),
        progress(seconds, 0., 0.78),
    );

    let leaf = progress(seconds, 0.45, 0.42);
    if leaf > 0. {
        let stem = p(72., 32.);
        let q = |x, y| stem.lerp(p(x, y), 0.82 + leaf * 0.18);
        let mut path = vec![stem];
        curve(&mut path, q(76., 12.), q(96., 21.), q(111., 13.));
        curve(&mut path, q(106., 34.), q(88., 29.), stem);
        path.pop();
        ui.painter().add(Shape::convex_polygon(
            path,
            Color32::WHITE.gamma_multiply(leaf),
            Stroke::NONE,
        ));
    }
}

fn pop(ui: &mut Ui, opacity: f32, draw: impl FnOnce(&mut Ui, f32)) {
    if opacity > 0. {
        let mut layer = ui.new_child(UiBuilder::new());
        layer.multiply_opacity(opacity);
        draw(&mut layer, 0.82 + 0.18 * opacity);
    }
}

fn badge_label(ui: &mut Ui, tour: &Tour, center: Pos2, scale: f32, seconds: f32, ink: Ink) {
    let key = tour.page == Some(1);
    let labels = tour.labels();
    let (icon, label) = if key {
        (ic::KEY, "••••  ••••  ••••")
    } else if tour.relay {
        (ic::BROADCAST, labels.relay)
    } else {
        (ic::LINK, labels.direct)
    };
    let t = progress(seconds, 0.25, 0.35);
    let mut child = ui.new_child(UiBuilder::new());
    child.multiply_opacity(t);
    let ui = &child;
    let icon_size = if key { 46. } else { 22. } * scale;
    let h = if key { 90. } else { 78. } * scale;
    let w = width(ui, label, BOLD, 24. * scale) + icon_size + 78. * scale;
    let r = Rect::from_center_size(
        center + vec2(0., (86. + 14. * (1. - t)) * scale + h / 2.),
        vec2(w, h),
    );
    glass(ui, r, 26. * scale, scale);
    glyph(
        ui,
        r.left_center() + vec2(31. * scale + icon_size / 2., 0.),
        icon,
        icon_size,
        ink.lit,
    );
    text(
        ui,
        r.right_center() - vec2(31. * scale, 0.),
        Align2::RIGHT_CENTER,
        label,
        BOLD,
        24. * scale,
        ink.lit,
    );
}

pub(super) fn illustration(
    ui: &mut Ui,
    region: Rect,
    tour: &Tour,
    seconds: f32,
    ink: Ink,
) -> Option<Press> {
    let c = region.center();
    let s = (region.width() / 668.).min(region.height() / 650.);
    let local = |x: f32, y: f32| c + vec2(x - 334., y - 325.) * s;
    let page = tour.page?;
    glow(
        ui,
        c,
        Vec2::splat(312. * s),
        ink.accent.gamma_multiply(0.63),
        Color32::TRANSPARENT,
    );
    for (radius, thickness, color) in [
        (256., 46. * s, rgb(0xafaaff).gamma_multiply(0.04)),
        (303., 1., rgb(0xe4dcff).gamma_multiply(0.1)),
        (256., 1., rgb(0xeee9ff).gamma_multiply(0.27)),
    ] {
        ui.painter()
            .circle_stroke(c, radius * s, Stroke::new(thickness, color));
    }

    if matches!(page, 2 | 3) {
        let [a, b, d] = [local(151., 185.), local(517., 187.), local(334., 524.)];
        let path = if page == 2 {
            vec![a, b, d, a]
        } else if tour.relay {
            vec![a, c, b]
        } else {
            vec![a, b]
        };
        trace(
            ui,
            path,
            Stroke::new(4. * s, ink.lit),
            progress(seconds, 0., 0.78),
        );
        let count = if page == 2 { 3 } else { 2 };
        for (i, p) in [a, b, d].into_iter().take(count).enumerate() {
            pop(ui, progress(seconds, i as f32 * 0.09, 0.35), |ui, t| {
                demo_avatar(ui, p, 94. * t * s, i as u8);
            });
        }
    }

    pop(ui, progress(seconds, 0., 0.54), |ui, t| {
        let size = if matches!(page, 2 | 3) { 140. } else { 230. } * s * t;
        let cell = square(c, size);
        if matches!(page, 1 | 3 | 4) {
            glass(ui, cell, size * 0.27, s * t);
        }
        match page {
            1 => glyph(ui, c, ic::SHIELD_CHECK, 144. * s * t, ink.lit),
            3 => glyph(
                ui,
                c,
                if tour.relay { ic::BROADCAST } else { ic::LINK },
                106. * s * t,
                ink.lit,
            ),
            4 => {
                let portrait = &tour.portrait;
                let w = 154. * s * t;
                if let Some(id) = portrait.photo {
                    egui::Image::new((id, Vec2::splat(w)))
                        .corner_radius((w / 2.).round() as u8)
                        .paint_at(ui, square(c, w));
                } else {
                    demo_avatar(ui, c, w, portrait.avatar);
                }
            }
            _ => mark(ui, c, size, seconds),
        }
    });
    if matches!(page, 1 | 3) {
        badge_label(ui, tour, c, s, seconds, ink);
    }
    if matches!(page, 0 | 4 | 5) {
        for (x, y, delay, icon) in [
            (133., 164., 0.2, ic::MICROPHONE),
            (583., 267., 0.32, ic::CHAT_CIRCLE_DOTS),
            (231., 558., 0.42, ic::MONITOR_PLAY),
        ] {
            let center = local(x, y);
            pop(ui, progress(seconds, delay, 0.5), |ui, t| {
                glass(ui, square(center, 90. * s * t), 28. * s * t, s * t);
                glyph(ui, center, icon, 38. * s * t, ink.lit);
            });
        }
    }
    if page == 4 {
        let label = tour.labels().profile;
        let name = &tour.portrait.name;
        let hint = if name.is_empty() {
            label.to_owned()
        } else {
            format!("{label} · {name}")
        };
        let target = square(c, 230. * s);
        let edit = action(ui, target, "tour-portrait");
        edit.widget_info(|| WidgetInfo::labeled(Role::Button, edit.enabled(), &hint));
        if edit.has_focus() || edit.hovered() {
            border(ui, target, (65. * s) as u8, ink.lit);
        }
        if tip(edit, &hint).clicked() {
            return Some(Press::Choose(Event::Profile));
        }
    }
    None
}
