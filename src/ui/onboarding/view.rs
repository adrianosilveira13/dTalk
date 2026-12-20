use super::*;
use art::{Ink, progress};
use controls::{Button, Controls, Kind};

fn typeset(
    ui: &Ui,
    text: &str,
    face: &'static str,
    size: f32,
    space: f32,
    line: f32,
    wrap: f32,
) -> Arc<Galley> {
    let mut job =
        egui::text::LayoutJob::simple(text.to_owned(), font(face, size), Color32::WHITE, wrap);
    job.sections[0].format.extra_letter_spacing = space;
    job.sections[0].format.line_height = Some(line);
    ui.painter().layout_job(job)
}

fn heading(ui: &Ui, label: &str, width: f32, s: f32, east_asian: bool) -> Arc<Galley> {
    let size = if east_asian { 60. } else { 70. } * s;
    let measure = |w| typeset(ui, label, HEAVY, size, -2.7 * s, size * 1.09, w);
    let mut title = measure(width);
    if title.rows.len() == 2 {
        // Balance both lines without hard-coded breaks in individual languages.
        let (mut low, mut high) = (width / 2., width);
        for _ in 0..5 {
            let mid = (low + high) * 0.5;
            let candidate = measure(mid);
            if candidate.rows.len() == 2 {
                title = candidate;
                high = mid;
            } else {
                low = mid;
            }
        }
    }
    title
}

fn copy(ui: &Ui, at: Pos2, galley: Arc<Galley>, color: Color32) {
    spoken_text(ui, Rect::from_min_size(at, galley.size()), galley.text());
    ui.painter()
        .galley_with_override_text_color(at, galley, color);
}

fn opening(ui: &mut Ui, r: Rect, l: &Labels, controls: &mut Controls, seconds: f32) {
    let s = (r.height() / 965.).min(r.width() / 650.).min(1.6);
    let c = r.center();
    // Startup may finish after the very first frame. Keep the wordmark
    // readable even then, while the optional replay draws the full stroke.
    let t = 0.45 + 0.55 * progress(seconds, 0., 0.42);
    let mut logo = ui.new_child(UiBuilder::new());
    logo.multiply_opacity(t);
    art::mark(
        &logo,
        c - vec2(0., 89.5 * s),
        204. * s * (0.82 + 0.18 * t),
        seconds + 0.13,
    );
    for (label, face, size, tracking, offset, delay, color) in [
        ("Manga", HEAVY, 88., -4., 81., 0.56, rgb(0xfbfaff)),
        (
            env!("CARGO_PKG_VERSION"),
            NORMAL,
            22.,
            6.,
            165.,
            0.78,
            rgb(0xcfc4ff),
        ),
    ] {
        let opacity = progress(seconds, delay, 0.4);
        let line = typeset(
            ui,
            label,
            face,
            size * s,
            tracking * s,
            size * 1.15 * s,
            r.width(),
        );
        let pos = c + vec2(0., (offset + 14. * (1. - opacity)) * s) - line.size() * 0.5;
        copy(ui, pos, line, color.gamma_multiply(0.60 + 0.40 * opacity));
    }
    // Neither action waits for the decorative trace or the name to finish.
    let scale = controls.scale;
    let replay = Button::new(l.replay).before(ic::ARROW_COUNTER_CLOCKWISE);
    let begin = Button::new(l.start)
        .after(ic::ARROW_RIGHT)
        .kind(Kind::Primary);
    let a = replay.width(ui, scale);
    let b = begin.width(ui, scale) + 30. * scale;
    let gap = 16. * scale;
    let x = c.x - (a + b + gap) * 0.5;
    let y = r.bottom() - 97. * s;
    controls.hit(
        ui,
        rect(x, y - 30. * scale, a, 60. * scale),
        replay,
        Press::Replay,
    );
    controls.hit(
        ui,
        rect(x + a + gap, y - 33. * scale, b, 66. * scale),
        begin,
        Press::Next,
    );
}

struct Extra {
    items: Vec<(Rect, Button, Press)>,
    info: Option<Arc<Galley>>,
    height: f32,
}

impl Extra {
    fn new(ui: &Ui, tour: &Tour, page: usize, s: f32, available: f32) -> Self {
        let mut extra = Self {
            items: Vec::new(),
            info: None,
            height: 0.,
        };
        let l = tour.labels();
        let mut row = Vec::new();
        match page {
            0 => {
                let gap = 12. * s;
                let columns = if available >= 465. * s { 2 } else { 1 };
                let w = (available - gap * (columns - 1) as f32) / columns as f32;
                for (i, locale) in LABELS.iter().enumerate() {
                    let x = (i % columns) as f32 * (w + gap);
                    let y = (i / columns) as f32 * 72. * s;
                    let btn = Button::new(locale.name)
                        .kind(Kind::Language(usize::from(tour.language) == i));
                    extra.items.push((
                        rect(x, y, w, 60. * s),
                        btn,
                        Press::Choose(Event::Language(i as u8)),
                    ));
                    extra.height = y + 60. * s;
                }
            }
            1 => {
                let info = typeset(
                    ui,
                    l.privacy,
                    NORMAL,
                    22. * s,
                    -0.25 * s,
                    31.5 * s,
                    (available - 90. * s).max(1.),
                );
                extra.height = info.size().y + 48. * s;
                extra.info = Some(info);
            }
            2 => extra.height = 45. * s,
            3 => {
                for (label, relay) in [(l.direct, false), (l.relay, true)] {
                    row.push((
                        Button::new(label).kind(Kind::Toggle(tour.relay == relay)),
                        Press::Route(relay),
                    ));
                }
            }
            4 => {
                extra.height = 102. * s.min(available / 636.);
                for (label, icon, event) in [
                    (l.profile, ic::USER, Event::Profile),
                    (l.microphone, ic::MICROPHONE, Event::Microphone),
                    (l.headphones, ic::HEADPHONES, Event::Output),
                ] {
                    row.push((
                        Button::new(label).before(icon).kind(Kind::Outline),
                        Press::Choose(event),
                    ));
                }
            }
            _ => {
                row.extend([
                    (
                        Button::new(l.create).before(ic::PLUS).kind(Kind::Primary),
                        Press::Choose(Event::Create),
                    ),
                    (
                        Button::new(l.join).before(ic::SIGN_IN).kind(Kind::Outline),
                        Press::Choose(Event::Join),
                    ),
                    (Button::new(l.explore), Press::Choose(Event::Explore)),
                ]);
            }
        }
        let last = page == STEPS - 1;
        let gap = if last { 8. } else { 16. } * s;
        let h = if last { 66. } else { 60. } * s;
        let (mut x, mut y) = (0., extra.height);
        for (button, press) in row {
            let w = (button.width(ui, s) - if last { 8. * s } else { 0. }).min(available);
            if x > 0. && x + w > available {
                x = 0.;
                y += h + gap;
            }
            let inset = if last && press != Press::Choose(Event::Create) {
                3. * s
            } else {
                0.
            };
            extra
                .items
                .push((rect(x, y + inset, w, h - 2. * inset), button, press));
            extra.height = y + h;
            x += w + gap;
        }
        extra
    }

    fn render(self, ui: &Ui, controls: &mut Controls, r: Rect, tour: &Tour, page: usize) {
        let s = controls.scale;
        let lit = controls.ink.lit;
        match page {
            1 => {
                let round = (21. * s) as u8;
                bg(ui, r, round, rgb(0x9b89fa).gamma_multiply(0.082));
                border(ui, r, round, rgb(0xa28aff).gamma_multiply(0.23));
                glyph(
                    ui,
                    r.left_center() + vec2(38. * s, 0.),
                    ic::INFO,
                    28. * s,
                    lit,
                );
                if let Some(info) = self.info {
                    copy(ui, r.min + vec2(66., 24.) * s, info, rgb(0xd4cfee));
                }
            }
            2 => {
                let at = |x: f32| r.left_center() + vec2(x * s, 0.);
                glyph(ui, at(17.), ic::WAVEFORM, 34. * s, Color32::WHITE);
                glyph(ui, at(61.), ic::ARROW_RIGHT, 22. * s, Color32::WHITE);
                demo_avatar(ui, at(110.5), 45. * s, 1);
                glyph(ui, at(160.), ic::ARROW_RIGHT, 22. * s, Color32::WHITE);
                demo_avatar(ui, at(209.5), 45. * s, 2);
            }
            4 => controls.palette(ui, r, tour),
            _ => {}
        }
        for (item, button, press) in self.items {
            controls.hit(ui, item.translate(r.min.to_vec2()), button, press);
        }
    }
}

fn main_column(
    ui: &mut Ui,
    tour: &Tour,
    controls: &mut Controls,
    page: usize,
    region: Rect,
    seconds: f32,
) {
    let s = controls.scale;
    let w = region.width();
    let (name, description) = tour.labels().steps[page];
    let heading = heading(ui, name, w, s, tour.language >= 4);
    let paragraph = typeset(ui, description, NORMAL, 28. * s, -0.25 * s, 42.28 * s, w);
    let extra = Extra::new(ui, tour, page, s, w);
    let title_y = 50. * s;
    let text_y = title_y + heading.size().y + 24. * s;
    let extra_y = text_y + paragraph.size().y + 34. * s;
    let total = extra_y + extra.height;
    let mut column = ui.new_child(
        UiBuilder::new()
            .id_salt(("tour-step", page))
            .max_rect(region),
    );
    column.shrink_clip_rect(region.expand(7.));
    let reveal = progress(seconds, 0., 0.24);
    column.multiply_opacity(0.18 + 0.82 * reveal);
    let draw = |ui: &mut Ui, top: Pos2| {
        let origin = top + vec2(0., 14. * s * (1. - reveal));
        let counter = format!("{:02}   /   {STEPS:02}", page + 1);
        let step = typeset(ui, &counter, HEAVY, 21. * s, 3. * s, 30. * s, w);
        copy(ui, origin, step, controls.ink.lit);
        copy(ui, origin + vec2(0., title_y), heading, rgb(0xfbfaff));
        copy(ui, origin + vec2(0., text_y), paragraph, rgb(0xd1d1ec));
        let panel = Rect::from_min_size(origin + vec2(0., extra_y), vec2(w, extra.height));
        extra.render(ui, controls, panel, tour, page);
    };
    if total <= region.height() {
        draw(&mut column, region.left_center() - vec2(0., total * 0.5));
    } else {
        // If the user has enlarged the UI, keep the content readable and the
        // navigation fixed. Only this column needs to scroll.
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut column, |ui| {
                let (body, _) = ui.allocate_exact_size(vec2(w, total + 14.), Sense::hover());
                draw(ui, body.min + vec2(0., 7.));
            });
    }
}

pub(super) fn paint(
    tour: &Tour,
    ui: &mut Ui,
    r: Rect,
    texture: TextureId,
    seconds: f32,
    animate: bool,
) -> Option<Press> {
    art::sky(ui, r, texture, tour.page.is_none());
    let scale = (r.width() / 1630.).min(r.height() / 965.).clamp(0.64, 1.6);
    let mut controls = Controls {
        scale,
        ink: Ink::new(tour),
        animate,
        press: None,
    };
    let Some(page) = tour.page else {
        opening(ui, r, tour.labels(), &mut controls, seconds);
        return controls.press;
    };
    let s = scale;
    let margin = (90. * s).min(r.width() * 0.055);
    let width = (r.width() - 2. * margin).min(1450. * s);
    let x = r.center().x - width / 2.;
    let pad = (54. * s).min(r.height() * 0.056);
    let header = rect(x, r.top() + pad, width, 78. * s);
    let footer = rect(x, r.bottom() - pad - 101. * s, width, 72. * s);
    controls.header(ui, header, tour, seconds);
    let main = Rect::from_min_max(
        header.left_bottom() + vec2(0., 12. * s),
        footer.right_top() - vec2(0., 12. * s),
    );
    let gap = 28. * s;
    let art_width = (main.width() - 610. * s - gap).min(668. * s);
    let wide = art_width >= 400. * s;
    let column_width = if wide {
        main.width() - art_width - gap
    } else {
        main.width()
    };
    let column = Rect::from_min_size(main.min, vec2(column_width, main.height()));
    main_column(ui, tour, &mut controls, page, column, seconds);
    if wide {
        let region = Rect::from_min_max(pos2(main.right() - art_width, main.top()), main.max);
        if let Some(press) = art::illustration(ui, region, tour, seconds, controls.ink) {
            controls.press = Some(press);
        }
    }
    controls.footer(ui, footer, tour, page);
    controls.press
}
