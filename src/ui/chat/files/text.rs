//! Explicit, local reading only. No URL detection, executable previews,
//! remote fonts, markup interpretation or system file handlers.
use super::*;
use std::ops::Range;

const LIMIT: usize = 512 * 1024;
const MAX_ROWS: usize = 32768;
const WIDTH: usize = 128;

pub(super) fn readable(name: &str) -> bool {
    let Some((_, ext)) = name.rsplit_once('.') else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "txt"
            | "md"
            | "csv"
            | "tsv"
            | "log"
            | "json"
            | "toml"
            | "yaml"
            | "yml"
            | "xml"
            | "css"
            | "html"
            | "rs"
            | "py"
            | "go"
            | "js"
            | "ts"
            | "jsx"
            | "tsx"
            | "swift"
            | "c"
            | "h"
            | "cpp"
            | "cs"
            | "java"
            | "kt"
            | "sql"
            | "rb"
            | "lua"
            | "sh"
            | "bash"
    )
}

struct Line {
    number: usize,
    bytes: Range<usize>,
}

fn lines(data: &[u8]) -> Option<Vec<Line>> {
    if data.len() > LIMIT {
        return None;
    }
    let text = std::str::from_utf8(data).ok()?;
    if text.chars().any(|c| {
        (c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
            || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
    }) {
        return None;
    }
    let mut rows = Vec::new();
    let mut offset = 0;
    for (index, line) in text.split('\n').enumerate() {
        let mut remaining = line.strip_suffix('\r').unwrap_or(line);
        let mut at = offset;
        loop {
            if rows.len() >= MAX_ROWS {
                return None;
            }
            let n = remaining
                .char_indices()
                .nth(WIDTH)
                .map_or(remaining.len(), |(i, _)| i);
            rows.push(Line {
                number: index + 1,
                bytes: at..at + n,
            });
            if n == remaining.len() {
                break;
            }
            remaining = &remaining[n..];
            at += n;
        }
        offset += line.len() + 1;
    }
    Some(rows)
}

fn matching(content: &str, rows: &[Line], q: &str) -> Vec<usize> {
    if q.is_empty() {
        return vec![];
    }
    rows.iter()
        .enumerate()
        .filter_map(|(n, row)| {
            let mut line = content[row.bytes.clone()].to_lowercase();
            let cut = line.len();
            if let Some(next) = rows.get(n + 1).filter(|part| part.number == row.number) {
                line.push_str(&content[next.bytes.clone()].to_lowercase());
            }
            line.find(q).filter(|start| *start < cut).map(|_| n)
        })
        .collect()
}

pub(in crate::ui) struct Reader {
    id: u64,
    token: u64,
    rows: Option<Vec<Line>>,
    query: String,
    hits: Vec<usize>,
    cursor: usize,
    focus: bool,
}

impl App {
    pub(in crate::ui::chat) fn read_attachment(&mut self, id: u64) {
        let Some(stored) = self.chat_ui.files.find(self.thread(), id) else {
            return;
        };
        let file = &stored.file;
        let view = Reader {
            id,
            token: file.info().token(),
            rows: lines(file.data()),
            query: String::new(),
            hits: vec![],
            cursor: 0,
            focus: true,
        };
        self.chat_panel(Panel::Read(Box::new(view)));
    }

    pub(in crate::ui::chat) fn large_paste(&mut self, ui: &Ui, r: Rect, value: &str) -> bool {
        let x = r.left();
        let w = r.width();
        paragraph(
            ui,
            rect(x, r.top() + 53., w, 59.),
            tr(
                "O texto não cabe em uma mensagem. Anexe o conteúdo completo como Manga.txt e mantenha o rascunho.",
            ),
            14.,
            tones().sub,
        );
        let body = rect(x, r.top() + 122., w, 97.);
        bg(ui, body, 10, tones().base);
        for (i, line) in value.lines().take(3).enumerate() {
            let row = line.chars().take(180).collect::<String>();
            label(
                ui,
                body.left_top() + vec2(13., 17. + i as f32 * 21.),
                &fit(ui, &row, w - 26., NORMAL, 12.),
                12.,
                tones().sub,
            );
        }
        strong(
            ui,
            body.left_bottom() + vec2(13., -15.),
            &format!("Manga.txt  ·  {}", format_size(value.len())),
            12.,
            accent_ink(),
        );
        let y = r.bottom() - 44.;
        let half = (w - 9.) * 0.5;
        if button(
            ui,
            rect(x, y, half, 39.),
            "paste-cancel",
            ic::X,
            tr("Cancelar"),
            Btn::Sub,
        ) {
            self.chat_ui.focus = true;
            return true;
        }
        if button(
            ui,
            rect(x + half + 9., y, half, 39.),
            "paste-file",
            ic::PAPERCLIP,
            tr("Anexar arquivo"),
            Btn::Main,
        ) {
            let bytes = value.as_bytes().to_vec();
            self.accept_file(ui.ctx(), 1, move || {
                Ok(Some(vec![File::new("Manga.txt".into(), bytes)?]))
            });
            return true;
        }
        false
    }
}

impl Reader {
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn observation(&self) -> (usize, usize) {
        (self.rows.as_ref().map_or(0, Vec::len), self.hits.len())
    }

    pub(in crate::ui::chat) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        let t = app.thread();
        let Some(stored) = app.chat_ui.files.find(t, self.id) else {
            return true;
        };
        let info = stored.file.info();
        if info.token() != self.token
            || (info.spoiler
                && !app
                    .chat_ui
                    .marks
                    .get(&t)
                    .is_some_and(|m| m.file_revealed(self.id)))
            || !app.thread_messages().iter().any(|m| {
                m.id == self.id && Info::parse(model::body(m)).is_some_and(|(_, f)| &f == info)
            })
        {
            return true;
        }
        let footer = r.bottom() - 20.;
        let area = r.with_min_y(r.top() + 46.).with_max_y(footer - 31.);
        if let (Some(rows), Ok(content)) = (&self.rows, std::str::from_utf8(stored.file.data())) {
            let search = input(
                ui,
                rect(area.left(), area.top(), area.width() - 157., 34.),
                "text-search",
                &mut self.query,
                tr("Buscar neste arquivo"),
                84,
            );
            if std::mem::take(&mut self.focus) {
                search.request_focus();
            }
            let mut jump = search.changed();
            if search.changed() {
                let q = self.query.trim().to_lowercase();
                self.hits = matching(content, rows, &q);
                self.cursor = 0;
            }
            let inside = area.with_min_y(area.top() + 43.);
            let n = self.hits.len();
            let y = area.top() + 17.;
            let nav = |name: &str, offset: f32, icon: &str, hint: &str| {
                icon_btn(
                    ui,
                    square(pos2(area.right() - offset, y), 29.),
                    name,
                    icon,
                    hint,
                    tones().sub,
                )
            };
            if n != 0 {
                let prev = nav("text-prev", 51., ic::CARET_UP, tr("Anterior"))
                    || ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Enter));
                let next = nav("text-next", 17., ic::CARET_DOWN, tr("Próximo"))
                    || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
                if prev || next {
                    self.cursor = if prev {
                        (self.cursor + n - 1) % n
                    } else {
                        (self.cursor + 1) % n
                    };
                    jump = true;
                    search.request_focus();
                }
            }
            let count = if n == 0 {
                "0".into()
            } else {
                format!("{} / {n}", self.cursor + 1)
            };
            middle(
                ui,
                pos2(area.right() - 110., y),
                &count,
                BOLD,
                12.,
                tones().sub,
            );
            bg(ui, inside, 9, tones().base);
            let pad = inside.shrink(9.);
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id_salt(("file-content", self.id))
                    .max_rect(pad),
            );
            child.shrink_clip_rect(pad);
            child.spacing_mut().item_spacing.y = 0.;
            let mut scroll = ScrollArea::both().auto_shrink([false; 2]).id_salt("lines");
            let current = self.hits.get(self.cursor).copied();
            const LINE: f32 = 22.;
            if jump {
                scroll = scroll.vertical_scroll_offset(
                    (current.unwrap_or_default() as f32 * LINE - pad.height() * 0.38).max(0.),
                );
            }
            let ext = info.name.rsplit_once('.').map_or("", |(_, suffix)| suffix);
            scroll.show_rows(&mut child, LINE, rows.len(), |ui, visible| {
                for index in visible {
                    let line = &rows[index];
                    let s = &content[line.bytes.clone()];
                    let layout = markup::source_line(s, ext);
                    let galley = ui.painter().layout_job(layout);
                    let w = (galley.size().x + 65.).max(pad.width() - 14.);
                    let (b, _) = ui.allocate_exact_size(vec2(w, LINE), Sense::hover());
                    if self.hits.binary_search(&index).is_ok() {
                        bg(
                            ui,
                            b,
                            3,
                            if current == Some(index) {
                                accent_surface()
                            } else {
                                tones().over
                            },
                        );
                    }
                    let number = if index > 0 && rows[index - 1].number == line.number {
                        "·".to_owned()
                    } else {
                        line.number.to_string()
                    };
                    text(
                        ui,
                        b.left_center() + vec2(41., 0.),
                        Align2::RIGHT_CENTER,
                        &number,
                        NORMAL,
                        11.,
                        tones().muted,
                    );
                    ui.place(
                        Rect::from_min_size(
                            b.left_top() + vec2(52., 0.),
                            vec2(galley.size().x.max(1.), LINE),
                        ),
                        egui::Label::new(galley).selectable(true).extend(),
                    );
                }
            });
            if icon_btn(
                ui,
                square(pos2(r.right() - 155., footer), 32.),
                "text-copy",
                ic::COPY,
                tr("Copiar texto"),
                tones().sub,
            ) {
                ui.ctx().copy_text(content.to_owned());
                app.notify(tr("Texto copiado."));
                return true;
            }
        } else {
            paragraph(
                ui,
                area.shrink(23.),
                tr("A prévia aceita texto UTF-8 de até 512 KiB e 32.768 linhas."),
                14.,
                tones().sub,
            );
        }
        label(
            ui,
            pos2(r.left() + 5., footer),
            &fit(
                ui,
                &format!("{} · {}", info.name, format_size(info.size)),
                r.width() - 191.,
                BOLD,
                13.,
            ),
            13.,
            tones().fg,
        );
        if button(
            ui,
            rect(r.right() - 127., footer - 18., 127., 36.),
            "save-text",
            ic::DOWNLOAD_SIMPLE,
            tr("Salvar"),
            Btn::Main,
        ) {
            app.open_file(ui.ctx(), self.id);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_reader_limits_text_and_preserves_unicode_boundaries() {
        let text = format!("{}九\r\nend", "🥭".repeat(WIDTH));
        let rows = lines(text.as_bytes()).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(matching(&text, &rows, "🥭九"), vec![0]);
        assert_eq!(matching(&text, &rows, "九"), vec![1]);
        assert_eq!(&text[rows[1].bytes.clone()], "九");
        assert_eq!(rows[1].number, 1);
        assert_eq!(&text[rows[2].bytes.clone()], "end");
        assert!(lines(&[255]).is_none());
        assert!(lines(b"abc\0d").is_none());
        assert!(lines("name\u{202e}txt".as_bytes()).is_none());
        assert!(lines(&vec![b'x'; LIMIT + 1]).is_none());
        assert!(lines(&vec![b'\n'; MAX_ROWS + 1]).is_none());
    }
}
