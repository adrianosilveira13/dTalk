use super::*;

const DESKTOP: Vec2 = Vec2::new(1630., 965.);

/// Render the same native controls as Desktop, with a dummy sky and no
/// application, storage, connection or audio device behind them.
struct Harness {
    ctx: Context,
    tour: Tour,
    size: Vec2,
    now: f64,
    disabled: bool,
}

impl Harness {
    fn new(tour: Tour) -> Self {
        let ctx = Context::default();
        fonts(&ctx);
        Self {
            ctx,
            tour,
            size: DESKTOP,
            now: 0.,
            disabled: false,
        }
    }

    fn render(&mut self, events: Vec<egui::Event>) -> (Option<Event>, FullOutput) {
        let root = Rect::from_min_size(Pos2::ZERO, self.size);
        let mut action = None;
        let mut frame = self.ctx.run_ui(
            RawInput {
                screen_rect: Some(root),
                time: Some(self.now),
                events,
                ..Default::default()
            },
            |ui| {
                if self.disabled {
                    ui.disable();
                }
                if let Some(event) = self.tour.show(ui, root, TextureId::User(1)) {
                    action = Some(event);
                }
            },
        );
        frame.textures_delta.clear();
        self.now += 1. / 60.;
        (action, frame)
    }

    fn key(&mut self, key: Key) -> Option<Event> {
        let events = [true, false]
            .into_iter()
            .map(|pressed| egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
            .collect();
        self.render(events).0
    }

    fn click(&mut self, label: &str) -> Option<Event> {
        self.now += 1.5;
        let frame = self.render(vec![]).1;
        let pos = frame
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("No control with label {label}"));
        let mut events = vec![egui::Event::PointerMoved(pos)];
        for pressed in [true, false] {
            events.push(egui::Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        self.render(events).0
    }
}

#[test]
fn splash_yields_immediately_and_replay_preserves_the_profile() {
    let mut tour = Tour::opening(5, 7, false);
    tour.set_profile("彦", 6, Some(TextureId::User(12)));
    tour.start();
    assert_eq!(tour.page, Some(0));
    assert_eq!(tour.apply(Press::Back), None);
    assert_eq!(tour.page, None);
    assert_eq!(tour.apply(Press::Replay), None);
    assert_eq!(tour.apply(Press::Next), None);
    assert_eq!(tour.page, Some(0));
    assert_eq!((tour.language, tour.palette), (5, 7));
    assert_eq!(tour.portrait.name, "彦");
    assert_eq!(tour.portrait.avatar, 6);
    assert_eq!(tour.portrait.photo, Some(TextureId::User(12)));
    let mut fresh = Harness::new(Tour::opening(0, 0, false));
    assert!(fresh.render(vec![]).1.shapes.iter().any(|s| matches!(
        &s.shape, Shape::Text(t) if t.galley.text() == "Manga"
    )));
    assert_eq!(fresh.key(Key::Enter), None);
    assert_eq!(fresh.tour.page, Some(0));
}

#[test]
fn escape_closes_language_menu_before_leaving_the_guide() {
    let mut h = Harness::new(Tour::new(0, 0, true));
    h.key(Key::PageDown);
    assert_eq!(h.click(LABELS[0].name), None);
    h.render(vec![]);
    assert!(Popup::is_any_open(&h.ctx));
    assert_eq!(h.key(Key::Escape), None);
    assert_eq!(h.tour.page, Some(1));
    assert!(!Popup::is_any_open(&h.ctx));
    assert_eq!(h.key(Key::Escape), Some(Event::Explore));
}

#[test]
fn personalization_is_opt_in_and_demo_routes_are_local() {
    let mut h = Harness::new(Tour::new(0, 0, true));
    let l = &LABELS[0];
    for step in 1..=3 {
        assert_eq!(h.click(l.next), None);
        assert_eq!(h.tour.page, Some(step));
    }
    assert_eq!(h.click(l.relay), None);
    assert!(h.tour.relay);
    assert_eq!(h.click(l.direct), None);
    assert!(!h.tour.relay);
    assert_eq!(h.key(Key::PageDown), None);
    for (label, event) in [
        (l.profile, Event::Profile),
        (l.microphone, Event::Microphone),
        (l.headphones, Event::Output),
    ] {
        assert_eq!(h.click(label), Some(event));
        assert_eq!(h.tour.page, Some(4));
    }
    h.disabled = true;
    assert_eq!(h.key(Key::Escape), None);
    assert_eq!(h.click(l.microphone), None);
    h.disabled = false;
    assert_eq!(h.key(Key::End), None);
    assert_eq!(h.tour.page, Some(5));
    for (label, event) in [
        (l.create, Event::Create),
        (l.join, Event::Join),
        (l.explore, Event::Explore),
    ] {
        assert_eq!(h.click(label), Some(event));
    }
    assert_eq!(h.key(Key::Home), None);
    assert_eq!(h.click(l.skip), Some(Event::Explore));
}

#[test]
fn unsupported_preferences_fall_back_and_choices_are_explicit() {
    let mut tour = Tour::new(255, 255, false);
    assert_eq!((tour.language, tour.palette), (0, 0));
    assert_eq!(tour.apply(Press::Page(47)), None);
    assert_eq!(tour.page, Some(0));
    for id in 1..LABELS.len() as u8 {
        let event = Event::Language(id);
        assert_eq!(tour.apply(Press::Choose(event)), Some(event));
        assert_eq!(tour.labels().name, LABELS[usize::from(id)].name);
        assert_eq!(tour.apply(Press::Choose(event)), None);
    }
    for id in 1..PALETTES.len() as u8 {
        let event = Event::Palette(id);
        assert_eq!(tour.apply(Press::Choose(event)), Some(event));
        assert_eq!(tour.palette, id);
        assert_eq!(tour.apply(Press::Choose(event)), None);
    }
}

#[test]
fn applying_host_preferences_preserves_animation_step_route_and_profile() {
    let mut tour = Tour::new(0, 0, false);
    tour.apply(Press::Page(3));
    tour.apply(Press::Route(true));
    tour.set_profile("Sam", 2, Some(TextureId::User(42)));
    tour.started = Some(21.);
    tour.sync_options(4, 5, true);
    assert_eq!((tour.language, tour.palette, tour.reduced), (4, 5, true));
    assert_eq!(
        (tour.page, tour.relay, tour.started),
        (Some(3), true, Some(21.))
    );
    assert_eq!(tour.portrait.name, "Sam");
    assert_eq!(tour.portrait.photo, Some(TextureId::User(42)));
}

#[test]
fn every_step_fits_standard_and_compact_windows_in_all_six_languages() {
    let mut h = Harness::new(Tour::new(0, 0, true));
    assert_eq!(LABELS.len(), 6);
    assert_eq!(STEPS, 6);
    for size in [vec2(930., 576.), vec2(1380., 826.), DESKTOP] {
        h.size = size;
        for (lang, labels) in LABELS.iter().enumerate() {
            h.tour.language = lang as u8;
            for (page, (title, body)) in labels.steps.iter().enumerate() {
                h.tour.page = Some(page);
                let frame = h.render(vec![]).1;
                let mut labels_drawn = Vec::new();
                for entry in &frame.shapes {
                    if let Shape::Text(t) = &entry.shape {
                        let bounds = t.visual_bounding_rect();
                        assert!(
                            entry.clip_rect.expand(2.).contains_rect(bounds),
                            "clipped at {size:?}, {lang}/{page}: {:?} in {:?}, {}",
                            bounds,
                            entry.clip_rect,
                            t.galley.text()
                        );
                        labels_drawn.push(t.galley.text());
                    }
                }
                assert!(labels_drawn.contains(title) && labels_drawn.contains(body));
                if page == 0 {
                    for l in &LABELS {
                        assert!(labels_drawn.contains(&l.name));
                    }
                }
                let mesh = h.ctx.tessellate(frame.shapes, frame.pixels_per_point);
                assert!(!mesh.is_empty());
            }
        }
    }
    h.ctx.fonts_mut(|fonts| {
        for l in &LABELS {
            assert!(fonts.has_glyphs(&font(BOLD, 16.), l.name));
            for (title, body) in l.steps {
                assert!(fonts.has_glyphs(&font(HEAVY, 30.), title), "{title}");
                assert!(fonts.has_glyphs(&font(NORMAL, 18.), body), "{body}");
            }
        }
    });
}

#[test]
fn motion_settles_and_the_system_setting_takes_precedence() {
    let mut h = Harness::new(Tour::new(0, 0, false));
    h.render(vec![]);
    h.now = 0.15;
    let moving = h.render(vec![]).1;
    assert!(moving.viewport_output[&ViewportId::ROOT].repaint_delay <= Duration::from_millis(17));
    h.now = 2.;
    for _ in 0..3 {
        h.render(vec![]);
    }
    let idle = h.render(vec![]).1;
    assert!(idle.viewport_output[&ViewportId::ROOT].repaint_delay > Duration::from_millis(100));
    h.ctx.global_style_mut(|s| s.animation_time = 0.);
    h.tour.apply(Press::Replay);
    h.render(vec![]);
    assert!(h.now - h.tour.started.unwrap() > 0.9);
    h.ctx.global_style_mut(|s| s.animation_time = 0.15);
    assert_eq!(h.click(LABELS[0].reduce), Some(Event::Reduced(true)));
    h.tour.apply(Press::Replay);
    h.render(vec![]);
    assert!(h.now - h.tour.started.unwrap() > 0.9);
}

#[test]
fn every_built_in_portrait_has_a_transparent_edge_and_opaque_center() {
    let image = ::image::load_from_memory(include_bytes!("avatars.png"))
        .unwrap()
        .into_rgba8();
    assert_eq!(image.dimensions(), (1024, 512));
    for i in 0..u32::from(AVATARS) {
        let (x, y) = ((i % 4) * 256, (i / 4) * 256);
        assert_eq!(image.get_pixel(x, y)[3], 0);
        assert_eq!(image.get_pixel(x + 128, y + 128)[3], 255);
    }
}

#[test]
fn primary_label_keeps_its_contrast_while_hovered() {
    let luminance = |color: Color32| {
        let [r, g, b, _] = egui::Rgba::from(color).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let ctx = Context::default();
    for (palette, base) in PRIMARY.iter().enumerate() {
        set_palette(&ctx, palette as u8);
        for hover in [0., 0.5, 1.] {
            let fill = base.blend(controls::Kind::Primary.hover_overlay(hover));
            let ratio = (luminance(tones().fg) + 0.05) / (luminance(fill) + 0.05);
            assert!(
                ratio >= 4.5,
                "palette {palette} with hover {hover}: {ratio}"
            );
        }
    }
    set_palette(&ctx, 0);
}
