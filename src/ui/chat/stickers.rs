//! Built-in expressions are ordinary text shortcuts, so a receiver can
//! always render them offline. Personal images use the attachment path.
use super::*;

pub(super) const CODES: [&str; 8] = [
    ":manga_wow:",
    ":manga_love:",
    ":manga_gg:",
    ":manga_laugh:",
    ":manga_zzz:",
    ":manga_oops:",
    ":manga_rage:",
    ":manga_cool:",
];

pub(super) fn name(index: usize) -> &'static str {
    [
        tr("Incrível"),
        tr("Amei"),
        tr("Bora jogar"),
        tr("Rindo muito"),
        tr("Com sono"),
        tr("Ops"),
        tr("Que raiva"),
        tr("De boa"),
    ][index]
}

pub(in crate::ui) fn split(text: &str) -> (&str, Option<usize>) {
    if !text.ends_with(':') {
        return (text, None);
    }
    let (caption, last) = text.rsplit_once('\n').unwrap_or(("", text));
    if let Some(i) = CODES.iter().position(|&code| code == last)
        && !caption.contains("||")
        && !caption.contains("```")
    {
        (caption, Some(i))
    } else {
        (text, None)
    }
}

pub(super) fn draw(ui: &Ui, r: Rect, index: usize) {
    let key = Id::unique("manga.chat.stickers");
    let sprite = ui
        .ctx()
        .data(|m| m.get_temp::<TextureHandle>(key))
        .unwrap_or_else(|| {
            let pixels = image::load_from_memory(include_bytes!("../../../assets/stickers.png"))
                .expect("embedded Manga sticker sheet")
                .into_rgba8();
            let sprite = ui.ctx().load_texture(
                "Manga stickers",
                ColorImage::from_rgba_unmultiplied(
                    [pixels.width() as usize, pixels.height() as usize],
                    pixels.as_raw(),
                ),
                TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear)),
            );
            ui.ctx().data_mut(|m| m.insert_temp(key, sprite.clone()));
            sprite
        });
    let origin = pos2((index % 4) as f32 / 4., (index / 4) as f32 / 2.);
    art(
        ui,
        &sprite,
        r,
        0,
        Rect::from_min_size(origin, vec2(0.25, 0.5)),
    );
}

impl App {
    pub(super) fn select_sticker(&mut self, index: Option<usize>) {
        let key = self.draft_key();
        let draft = self.drafts.get(&key).map_or("", String::as_str);
        let (base, _) = split(draft.trim_end());
        let mut next = base.to_owned();
        if let Some(i) = index {
            if !next.is_empty() {
                next.push('\n');
            }
            next.push_str(CODES[i]);
            if !model::valid(&next) || split(&next).1.is_none() {
                self.notify(tr(
                    "Coloque a figurinha fora de spoilers e blocos de código.",
                ));
                return;
            }
        }
        let end = next.chars().count();
        self.drafts.insert(key, next);
        self.chat_ui.input_range = Some(end..end);
        self.chat_ui.focus = true;
        self.chat_ui.dismissed = true;
    }
    pub(super) fn sticker_draft(&mut self, ui: &Ui, r: Rect) -> f32 {
        let Some(i) = self
            .drafts
            .get(&self.draft_key())
            .and_then(|s| split(s.trim_end()).1)
        else {
            return 0.;
        };
        let b = rect(r.left(), r.bottom() - 66., r.width().min(254.), 62.);
        bg(ui, b, 11, tones().field);
        border(ui, b, 11, tones().line);
        draw(ui, square(b.left_center() + vec2(33., 0.), 56.), i);
        let space = b.width() - 104.;
        strong(
            ui,
            b.left_center() + vec2(69., -9.),
            &fit(ui, name(i), space, BOLD, 13.),
            13.,
            tones().fg,
        );
        label(
            ui,
            b.left_center() + vec2(69., 9.),
            &fit(ui, tr("Figurinha"), space, NORMAL, 12.),
            12.,
            tones().muted,
        );
        if icon_btn(
            ui,
            square(b.right_center() - vec2(20., 0.), 29.),
            "remove-sticker",
            ic::X,
            tr("Remover figurinha"),
            tones().sub,
        ) {
            self.select_sticker(None);
        }
        70.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_standalone_trailing_codes_are_interpreted() {
        for (i, code) in CODES.iter().enumerate() {
            assert_eq!(split(code), ("", Some(i)));
            assert_eq!(split(&format!("Oi\n{code}")), ("Oi", Some(i)));
            for prefix in ["a ", "||\n", "```\n", "oi\n||\n"] {
                assert!(split(&format!("{prefix}{code}")).1.is_none());
            }
        }
        let sheet =
            image::load_from_memory(include_bytes!("../../../assets/stickers.png")).unwrap();
        assert_eq!(sheet.width(), 1024);
        assert_eq!(sheet.height(), 512);
    }
}
