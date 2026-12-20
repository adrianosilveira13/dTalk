//! Only disposable, explicitly identified fixture windows are eligible in QA.
//! Screen cards always use invalid handles. QA can only submit the test pattern.
use super::*;

pub(in crate::ui) fn fixtures() -> Vec<sources::Source> {
    let mut sources = vec![];
    let pids: Vec<u32> = std::env::args()
        .filter_map(|a| a.strip_prefix("--qa-gallery-process=")?.parse().ok())
        .collect();
    if !pids.is_empty() {
        sources.extend(sources::list().into_iter().filter(|s| {
            matches!(s.target,Target::Window {pid:p,..} if pids.contains(&p))
                && s.label.starts_with("Manga Gallery QA · ")
        }));
        for s in &mut sources {
            s.label = s.label.trim_start_matches("Manga Gallery QA · ").to_owned();
        }
    }
    for i in [1, 2] {
        sources.push(sources::Source {
            target: Target::Monitor { handle: i },
            label: format!("Tela {i}"),
            width: 1920,
            height: 1080,
        });
    }
    sources
}

pub(super) fn plan() -> Vec<(f32, Step)> {
    vec![
        (0.65, JoinVoice),
        (1.45, PickVideo),
        (2.45, Shot("gallery")),
        (3.0, Click(378., 313.)),
        (3.54, Shot("gallery-select")),
        (4., Click(1145., 469.)),
        (4.4, Click(710., 315.)),
        (4.78, Shot("gallery-other")),
        (5., Tap("source-filter")),
        (5.24, Type(if cfg!(windows) { "Fixture" } else { "Janela" })),
        (5.6, Shot("gallery-search")),
        (5.89, Type("xxxxx")),
        (6.21, Shot("gallery-empty")),
        (6.55, Tap("(\"source\", 1)")),
        (6.84, Click(371., 328.)),
        (7.2, Shot("gallery-screen")),
        (7.54, Click(1108., 198.)),
        (7.83, Click(977., 285.)),
        (8.14, Click(1034., 373.)),
        (8.51, Shot("gallery-rates")),
        (8.82, Click(1015., 420.)),
        (9.12, Shot("gallery-adaptive")),
        (9.43, Tap("(\"source\", 2)")),
        (9.76, Shot("gallery-test")),
        (10.13, Resize(930., 610.)),
        (10.68, Shot("gallery-small-test")),
        (11., Tap("(\"source\", 0)")),
        (11.55, Shot("gallery-small")),
        (11.9, Hover(171., 258.)),
        (12.1, Scroll(-13.)),
        (12.54, Shot("gallery-scroll")),
        (12.84, Click(170., 381.)),
        (13.16, Shot("gallery-before-close")),
        (13.91, Click(606., 118.)),
        (14.42, Shot("gallery-source-gone")),
        (14.74, Hit(Key::Escape)),
        (15.10, Shot("gallery-closed")),
        (15.4, Close),
    ]
}
