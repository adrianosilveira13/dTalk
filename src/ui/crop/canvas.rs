use super::*;
use ::epaint::Vertex;
use std::f32::consts::TAU;

fn vertex(mesh: &mut Mesh, pos: Pos2, uv: Pos2) {
    mesh.vertices.push(Vertex {
        pos,
        uv,
        color: Color32::WHITE,
    });
}

// Use the original texture and the inverse crop transform for the live
// preview. Nothing is re-encoded during a drag or zoom gesture.
fn thumbnail(ui: &Ui, r: Rect, circle: bool, id: TextureId, t: Transform, size: Vec2) {
    let mut mesh = Mesh::with_texture(id);
    let radius = if circle { 0.5 } else { 0.24 };
    let corner = 0.5 - radius;
    vertex(&mut mesh, r.center(), t.uv(size, Vec2::ZERO));
    for i in 0..4 {
        let center = [vec2(1., 1.), vec2(-1., 1.), vec2(-1., -1.), vec2(1., -1.)][i] * corner;
        for j in 0..=16 {
            let angle = TAU * (i * 16 + j) as f32 / 64.;
            let v = center + Vec2::angled(angle) * radius;
            vertex(&mut mesh, r.center() + v * r.size(), t.uv(size, v));
        }
    }
    let n = mesh.vertices.len() as u32 - 1;
    for i in 1..=n {
        mesh.add_triangle(0, i, i % n + 1);
    }
    ui.painter().add(mesh);
}

fn shade(p: &Painter, area: Rect, cut: Rect, round: bool) {
    let dim = Color32::from_black_alpha(151);
    let (x, y, w, h) = (cut.left(), cut.top(), cut.width(), cut.height());
    for r in [
        rect(area.left(), area.top(), area.width(), y - area.top()),
        rect(
            area.left(),
            cut.bottom(),
            area.width(),
            area.bottom() - cut.bottom(),
        ),
        rect(area.left(), y, x - area.left(), h),
        rect(cut.right(), y, area.right() - cut.right(), h),
    ] {
        p.rect_filled(r, 0, dim);
    }
    let c = cut.center();
    let radius = w / 2.;
    if round {
        let mut mesh = Mesh::default();
        for (i, corner) in [
            cut.right_bottom(),
            cut.left_bottom(),
            cut.left_top(),
            cut.right_top(),
        ]
        .into_iter()
        .enumerate()
        {
            let start = mesh.vertices.len() as u32;
            mesh.colored_vertex(corner, dim);
            for j in 0..=48 {
                let a = TAU * (i * 48 + j) as f32 / 192.;
                mesh.colored_vertex(c + Vec2::angled(a) * radius, dim);
                if j > 0 {
                    let n = mesh.vertices.len() as u32;
                    mesh.add_triangle(start, n - 2, n - 1);
                }
            }
        }
        p.add(mesh);
        p.circle_stroke(c, radius, Stroke::new(1.7, Color32::WHITE));
    } else {
        p.rect_stroke(cut, 1, Stroke::new(1.3, Color32::WHITE), StrokeKind::Inside);
        for (dx, dy) in [(-1., -1.), (-1., 1.), (1., -1.), (1., 1.)] {
            let corner = c + vec2(dx, dy) * radius;
            p.add(Shape::line(
                vec![
                    corner - vec2(16. * dx, 0.),
                    corner,
                    corner - vec2(0., 16. * dy),
                ],
                Stroke::new(3., Color32::WHITE),
            ));
        }
    }
    for f in [-1. / 3., 1. / 3.] {
        let d = radius * f;
        let reach = if round {
            (radius * radius - d * d).sqrt()
        } else {
            radius
        };
        let stroke = Stroke::new(1., Color32::from_white_alpha(130));
        p.line_segment([c + vec2(d, -reach), c + vec2(d, reach)], stroke);
        p.line_segment([c + vec2(-reach, d), c + vec2(reach, d)], stroke);
    }
}

fn gestures(ui: &Ui, r: Rect, side: f32, t: &mut Transform, size: Vec2) {
    let drag = ui
        .interact(r, ui.scope_id().with("pan-crop"), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::Grab)
        .on_hover_and_drag_cursor(CursorIcon::Grabbing);
    t.bound(size);
    if drag.dragged() {
        t.pan(size, drag.drag_delta() / side);
    }
    if drag.hovered()
        && let Some(at) = drag.hover_pos()
    {
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        if wheel.abs() > 0.1 {
            let delta = (wheel * 0.38).round() as i32;
            t.scale(size, (at - r.center()) / side, delta);
        }
    }
    ui.input(|i| {
        let d = if i.modifiers.shift { 10. } else { 2. };
        for (key, v) in [
            (Key::ArrowRight, Vec2::X),
            (Key::ArrowLeft, -Vec2::X),
            (Key::ArrowDown, Vec2::Y),
            (Key::ArrowUp, -Vec2::Y),
        ] {
            if i.key_pressed(key) {
                t.pan(size, v * d / side);
            }
        }
        if i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals) {
            t.scale(size, Vec2::ZERO, 10);
        }
        if i.key_pressed(Key::Minus) {
            t.scale(size, Vec2::ZERO, -10);
        }
    });
}

impl Editor {
    pub(super) fn canvas(&mut self, ui: &Ui, area: Rect, preview: Rect) {
        bg(ui, area, 12, tones().base);
        let Some(draft) = self.draft.as_mut() else {
            middle(
                ui,
                area.center(),
                if self.job.is_some() {
                    tr("Carregando foto…")
                } else {
                    tr("Escolha uma foto do PC")
                },
                BOLD,
                14.,
                tones().sub,
            );
            return;
        };
        let t = &mut draft.transform;
        let size = draft.source.size();
        let side = (area.height().min(area.width()) * 0.84).round();
        if self.job.is_none() {
            gestures(ui, area, side, t, size);
        }
        if self
            .texture
            .as_ref()
            .is_none_or(|(tone, _)| *tone != t.tone)
        {
            let data = t.tone.preview(&draft.source.preview);
            self.texture = Some((
                t.tone,
                ui.ctx()
                    .load_texture(tr("Recorte"), data, TextureOptions::LINEAR),
            ));
        }
        let id = self.texture.as_ref().unwrap().1.id();
        let p = ui.painter().with_clip_rect(area);
        let mut mesh = Mesh::with_texture(id);
        for uv in [Vec2::ZERO, Vec2::X, Vec2::splat(1.), Vec2::Y] {
            vertex(
                &mut mesh,
                area.center() + t.project(size, uv) * side,
                uv.to_pos2(),
            );
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(2, 3, 0);
        p.add(mesh);
        let round = self.destination.round();
        shade(&p, area, square(area.center(), side), round);
        thumbnail(ui, preview, round, id, *t, size);
        if self.job.is_some() {
            bg(ui, area, 12, Color32::from_black_alpha(128));
            middle(
                ui,
                area.center(),
                if matches!(self.job, Some(Job::Save(_))) {
                    tr("Aplicando recorte…")
                } else {
                    tr("Carregando foto…")
                },
                BOLD,
                14.,
                tones().fg,
            );
        }
    }
}
