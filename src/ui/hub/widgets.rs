use super::*;
use moxim::i18n::{decimal, known_message};

pub(super) const BLUE: Color32 = rgb(0x8acaff);

pub(super) fn error(text: &str) -> &'static str {
    known_message(text).unwrap_or_else(|| {
        tr("Não foi possível concluir a ação no hub. Confira o arquivo e a pasta.")
    })
}
pub(super) fn size(bytes: u64) -> String {
    let mut v = bytes as f64;
    let mut unit = "B";
    for next in ["kB", "MB", "GB", "TB", "PB", "EB"] {
        if v < 1000. {
            break;
        }
        v /= 1000.;
        unit = next;
    }
    let value = if v >= 100. || v.fract() < 0.05 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    };
    format!("{} {unit}", decimal(value))
}
pub(super) fn ratio(n: u64, total: u64) -> f32 {
    if total == 0 {
        1.
    } else {
        (n as f64 / total as f64).clamp(0., 1.) as f32
    }
}
pub(super) fn meter(ui: &Ui, r: Rect, p: f32, color: Color32) {
    bg(ui, r, 6, glass(tones().base, 210));
    if p > 0. {
        bg(
            ui,
            r.with_max_x(r.left() + r.width() * p.clamp(0., 1.)),
            6,
            color,
        );
    }
}
pub(super) fn caption(ui: &Ui, r: Rect, title: &str, size: f32, color: Color32) {
    let fitted = fit(ui, title, r.width(), NORMAL, size);
    if fitted == title {
        label(ui, r.left_center(), &fitted, size, color);
    } else {
        // Keep full relative paths available to screen readers even when
        // their common prefix uses all the visible space.
        ui.painter().text(
            r.left_center(),
            Align2::LEFT_CENTER,
            &fitted,
            font(NORMAL, size),
            color,
        );
        spoken_text(ui, r, title);
        let id = ui
            .scope_id()
            .with(("hub-caption", r.left().to_bits(), r.top().to_bits()));
        tip(ui.interact(r, id, Sense::hover()), title);
    }
}
pub(super) fn tag(ui: &Ui, r: Rect, s: &str, c: Color32) {
    let font = if width(ui, s, BOLD, 12.) + 14. > r.width() {
        11.
    } else {
        12.
    };
    let w = (width(ui, s, BOLD, font) + 18.).min(r.width());
    let area = Rect::from_center_size(r.center(), vec2(w, 26.));
    bg(ui, area, 8, c.gamma_multiply(0.10));
    spoken_text(ui, area, s);
    middle(
        ui,
        area.center(),
        &fit(ui, s, w - 10., BOLD, font),
        BOLD,
        font,
        c,
    );
}
pub(super) fn status(state: Status) -> (&'static str, Color32) {
    match state {
        Status::Downloading => (tr("Baixando"), BLUE),
        Status::Waiting => (tr("Aguardando fonte"), GOLD),
        Status::Paused => (tr("Pausado"), GOLD),
        Status::Complete => (tr("Concluído"), GREEN),
        Status::Failed => (tr("Interrompido"), CORAL),
        Status::Verifying => (tr("Verificando"), accent_ink()),
    }
}

pub(super) fn file_icon(ui: &Ui, box_r: Rect, name: &str) {
    let (symbol, color) = match name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("zip" | "rar" | "gz" | "tar" | "7z" | "xz" | "zst" | "bz2") => (ic::FILE_ZIP, GOLD),
        Some("pdf") => (ic::FILE_PDF, CORAL),
        Some("mp3" | "ogg" | "m4a" | "wav" | "flac" | "opus") => (ic::FILE_AUDIO, GREEN),
        Some("mp4" | "mkv" | "webm" | "avi" | "mov" | "m4v") => (ic::FILE_VIDEO, BLUE),
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp") => (ic::FILE_IMAGE, CORAL),
        _ => (ic::FILE, accent_ink()),
    };
    bg(ui, box_r, 10, color.gamma_multiply(0.115));
    glyph(ui, box_r.center(), symbol, box_r.width() * 0.66, color);
}

pub(super) fn file_row(ui: &Ui, r: Rect, name: &str, subtitle: &str) {
    let y = r.center().y;
    let h = r.height().min(42.);
    file_icon(ui, square(pos2(r.left() + h / 2., y), h), name);
    let x = r.left() + h + 12.;
    let w = r.right() - x;
    strong(
        ui,
        pos2(x, y - 10.),
        &fit(ui, name, w, BOLD, 14.5),
        14.5,
        tones().fg,
    );
    caption(ui, rect(x, y + 2., w, 20.), subtitle, 12.5, tones().sub);
}
pub(super) fn source_name(v: &View, key: PublicKey) -> Option<&str> {
    if key == v.device {
        return Some(&v.info.profile.name);
    }
    v.roster
        .iter()
        .find(|m| m.device == key)
        .map(|m| m.profile.name.as_str())
}
pub(super) fn author<'a>(v: &'a View, f: &'a File) -> &'a str {
    if v.device == f.id.author {
        tr("Você")
    } else {
        source_name(v, f.id.author).unwrap_or(&f.author_name)
    }
}
pub(super) fn display_path(path: &std::path::Path) -> String {
    let name = path.to_string_lossy();
    #[cfg(windows)]
    {
        if let Some(share) = name.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{share}");
        }
        if let Some(local) = name.strip_prefix(r"\\?\") {
            return local.to_owned();
        }
    }
    name.into_owned()
}

pub(super) fn totals(f: &File) -> (String, String) {
    source_counts(f.seeds(), f.peers())
}

pub(super) fn source_counts(seeds: usize, peers: usize) -> (String, String) {
    (
        interpolate(if seeds == 1 { "{} seed" } else { "{} seeds" }, &[&seeds]),
        interpolate(if peers == 1 { "{} peer" } else { "{} peers" }, &[&peers]),
    )
}
pub(super) fn counts(ui: &Ui, r: Rect, f: &File, key: &str) -> bool {
    let y = r.center().y;
    let (s, p) = totals(f);
    let x = r.left();
    let next = x + width(ui, &s, BOLD, 13.) + 40.;
    let a = action(ui, r.with_max_x(next + width(ui, &p, BOLD, 13.) + 24.), key);
    a.widget_info(|| WidgetInfo::labeled(Role::Button, true, tr("Detalhes do arquivo")));
    if a.hovered() || a.has_focus() {
        bg(ui, a.rect.expand(3.), 9, tones().over);
    }
    glyph(ui, pos2(x + 8., y), ic::ARROW_UP, 17., GREEN);
    strong(ui, pos2(x + 21., y), &s, 13., GREEN);
    glyph(ui, pos2(next + 8., y), ic::ARROW_DOWN, 17., BLUE);
    strong(ui, pos2(next + 21., y), &p, 13., BLUE);
    tip(a, tr("Detalhes do arquivo")).clicked()
}

pub(super) fn hint(ui: &Ui, r: Rect, symbol: &str, line: &str, color: Color32) {
    bg(ui, r, 11, color.gamma_multiply(0.085));
    glyph(ui, pos2(r.left() + 23., r.center().y), symbol, 22., color);
    let text_r = rect(
        r.left() + 44.,
        r.top() + 6.,
        r.width() - 57.,
        r.height() - 12.,
    );
    let layout = ui.painter().layout(
        line.to_owned(),
        font(NORMAL, 13.),
        tones().fg,
        text_r.width(),
    );
    let y = (text_r.center().y - layout.size().y / 2.).max(text_r.top());
    spoken_text(ui, text_r, line);
    ui.painter()
        .with_clip_rect(ui.clip_rect().intersect(r))
        .galley(pos2(text_r.left(), y), layout, tones().fg);
}

pub(super) fn empty(
    ui: &Ui,
    r: Rect,
    icon: &str,
    title: &str,
    explanation: &str,
    cta: &str,
) -> bool {
    let y = r.center().y;
    let x = r.center().x;
    let top = y - (r.height() * 0.4).min(124.);
    let badge = square(pos2(x, top + 38.), 72.);
    bg(ui, badge, 22, accent_surface());
    border(ui, badge, 22, rim());
    glyph(ui, badge.center(), icon, 42., accent_ink());
    middle(ui, pos2(x, top + 104.), title, HEAVY, 20., tones().fg);
    let mut job = egui::text::LayoutJob::simple(
        explanation.into(),
        font(NORMAL, 14.),
        tones().sub,
        470_f32.min(r.width() - 10.),
    );
    job.halign = Align::Center;
    let galley = ui.painter().layout_job(job);
    let height = galley.size().y;
    spoken_text(
        ui,
        rect(r.left(), top + 128., r.width(), height),
        explanation,
    );
    ui.painter()
        .galley(pos2(x, top + 128.), galley, tones().sub);
    let w = (width(ui, cta, BOLD, 14.) + 68.).clamp(175., 360.);
    button(
        ui,
        rect(
            x - w * 0.5,
            (top + 148. + height).min(r.bottom() - 43.),
            w,
            42.,
        ),
        "hub-empty-action",
        ic::PLUS,
        cta,
        Btn::Main,
    )
}

pub(super) fn seed_notice() -> &'static str {
    tr(
        "O Manga envia partes verificadas e vira seed ao concluir. Use Stop em Meus envios para parar um arquivo sem apagar sua cópia.",
    )
}

pub(super) fn category_name(category: Category) -> &'static str {
    match category {
        Category::Games => tr("Jogos"),
        Category::Video => tr("Vídeo"),
        Category::Audio => tr("Áudio"),
        Category::Documents => tr("Documentos"),
        Category::Other => tr("Outros"),
    }
}
pub(super) const CATEGORIES: [Category; 5] = [
    Category::Games,
    Category::Video,
    Category::Audio,
    Category::Documents,
    Category::Other,
];

pub(super) fn file_count(n: usize) -> String {
    moxim::i18n::count(n, "{} arquivo", "{} arquivos")
}
pub(super) fn publication_author<'a>(v: &'a View, p: &'a Publication) -> &'a str {
    if v.device == p.id.author {
        tr("Você")
    } else {
        source_name(v, p.id.author).unwrap_or(&p.author_name)
    }
}

pub(super) fn combo<T: Copy + PartialEq>(
    ui: &mut Ui,
    r: Rect,
    key: &str,
    current: &mut T,
    values: impl IntoIterator<Item = T>,
    name: impl Fn(T) -> &'static str,
) {
    let title = name(*current);
    let display = fit(ui, title, r.width() - 33., NORMAL, 13.);
    let mut child = ui.new_child(UiBuilder::new().id_salt(key).max_rect(r));
    child.spacing_mut().interact_size.y = r.height();
    child.spacing_mut().combo_width = r.width();
    #[cfg(debug_assertions)]
    qa::target(key, r.center());
    let response = ComboBox::from_id_salt("value")
        .width(r.width())
        .selected_text(RichText::new(display).font(font(NORMAL, 13.)))
        .show_ui(&mut child, |ui| {
            for option in values {
                ui.selectable_value(current, option, name(option));
            }
        })
        .response;
    ui.ctx()
        .accesskit_node_builder(response.id, |n| n.set_label(title));
    tip(response, title);
}

/// Give repeated controls a file name and make the effects of a
/// confirmation available when a reader goes straight to the button.
pub(super) fn describe_action(ui: &Ui, key: &str, detail: &str) {
    let id = ui.scope_id().with(key);
    if !detail.is_empty() && ui.ctx().has_accesskit_node(id) {
        ui.ctx()
            .accesskit_node_builder(id, |node| node.set_description(detail));
    }
}

/// Some rows omit a control depending on ownership or progress. Only
/// describe controls already rendered by this row.
pub(super) fn describe_row(ui: &Ui, row: usize, keys: &[&str], detail: &str) {
    if ui.ctx().has_accesskit_node(egui::accesskit_root_id()) {
        for key in keys {
            describe_action(ui, &format!("{key}-{row}"), detail);
        }
    }
}

pub(super) fn proceed(
    ui: &mut Ui,
    r: Rect,
    key: &str,
    symbol: &str,
    text: &str,
    ready: bool,
    detail: &str,
) -> bool {
    let mut child = ui.new_child(UiBuilder::new().id_salt((key, "enabled")));
    if !ready {
        child.disable();
        child.set_opacity(0.45);
    }
    let clicked = button(&child, r, key, symbol, text, Btn::Main);
    describe_action(&child, key, detail);
    clicked && ready
}

/// Reuse the row geometry in a scroll area without laying out thousands
/// of off-screen controls on each transfer update.
pub(super) fn rows(
    ui: &mut Ui,
    r: Rect,
    key: impl std::hash::Hash + std::fmt::Debug,
    height: f32,
    len: usize,
    mut draw: impl FnMut(&mut Ui, Rect, usize),
) {
    if !r.is_positive() {
        return;
    }
    let mut list = ui.new_child(UiBuilder::new().id_salt(key).max_rect(r));
    list.shrink_clip_rect(r);
    list.spacing_mut().item_spacing.y = 0.;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .id_salt("list")
        .show_rows(&mut list, height, len, |ui, range| {
            for i in range {
                let (row, _) = ui.allocate_exact_size(
                    vec2((ui.available_width() - 5.).max(0.), height),
                    Sense::hover(),
                );
                draw(ui, row, i);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reader_can_find_seed_notice_and_distinguish_file_controls() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        crate::ui::theme::fonts(&ctx);
        let path = "Treino/Volta.wav";
        let start = tr("Iniciar download");
        let stop = tr("Stop · Parar envio");
        let mut frame = ctx.run_ui(RawInput::default(), |ui| {
            hint(
                ui,
                rect(10., 15., 540., 70.),
                ic::UPLOAD_SIMPLE,
                seed_notice(),
                accent_ink(),
            );
            proceed(
                ui,
                rect(300., 96., 210., 40.),
                "start",
                ic::DOWNLOAD_SIMPLE,
                start,
                true,
                seed_notice(),
            );
            caption(ui, rect(13., 150., 54., 24.), path, 13., tones().fg);
            tag(ui, rect(116., 145., 135., 38.), tr("Enviando"), GREEN);
            button(
                ui,
                rect(300., 145., 210., 40.),
                "stop",
                ic::STOP,
                stop,
                Btn::Sub,
            );
            describe_action(ui, "stop", path);
        });
        frame.textures_delta.clear();
        let nodes = frame.platform_output.accesskit_update.unwrap().nodes;
        for (name, detail) in [(start, seed_notice()), (stop, path)] {
            assert!(
                nodes.iter().any(|(_, node)| {
                    node.role() == egui::accesskit::Role::Button
                        && node.label() == Some(name)
                        && node.description() == Some(detail)
                }),
                "button {name}"
            );
        }
        for text in [seed_notice(), path, tr("Enviando")] {
            assert!(
                nodes.iter().any(|(_, node)| {
                    node.role() == egui::accesskit::Role::Label
                        && (node.label() == Some(text) || node.value() == Some(text))
                }),
                "label {text}"
            );
        }
    }
}
