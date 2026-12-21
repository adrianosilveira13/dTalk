//! Rich text is interpreted on this device only. No remote resources are
//! loaded while rendering. Hidden spans never enter text selection, tooltips
//! or accessibility descriptions before the reader reveals them.
mod code;
use super::{
    model::{Disclosure, Part},
    *,
};
use egui::text::{LayoutJob, TextFormat};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::ui) enum Target {
    Reveal(Part),
    Hide,
    Link(String),
    User(Uid),
    Channel(Uid),
    Time(i64, String),
    Jump(permalink::MessageLink),
}

#[derive(Default, Hash)]
pub(super) struct Names {
    pub members: Vec<(Uid, String)>,
    pub rooms: Vec<(Uid, String)>,
}

impl Names {
    pub fn new(app: &App) -> Self {
        let members = app
            .roster()
            .iter()
            .map(|m| (m.id, m.profile.name.clone()))
            .collect();
        let rooms = app.rooms.iter().map(|r| (r.id, r.name.clone())).collect();
        Self { members, rooms }
    }
    fn lookup(&self, s: &str) -> Option<(usize, String, Target)> {
        if let Some(raw) = s.strip_prefix('<') {
            let (marker, _) = raw.split_once('>')?;
            let (prefix, choices) = match marker.as_bytes().first()? {
                b'@' => ('@', &self.members),
                b'#' => ('#', &self.rooms),
                _ => return None,
            };
            let id = marker[1..].parse::<Uid>().ok()?;
            let (_, name) = choices.iter().find(|(k, _)| *k == id)?;
            return Some((
                marker.len() + 2,
                format!("{prefix}{name}"),
                if prefix == '@' {
                    Target::User(id)
                } else {
                    Target::Channel(id)
                },
            ));
        }
        let user = s.starts_with('@');
        let choices = if user { &self.members } else { &self.rooms };
        let (id, len) = choices
            .iter()
            .filter_map(|(id, n)| {
                moxim::core::reference::name_span(&s[1..], n).map(|len| (id, len))
            })
            .max_by_key(|(_, len)| *len)?;
        Some((
            1 + len,
            s[..1 + len].to_owned(),
            if user {
                Target::User(*id)
            } else {
                Target::Channel(*id)
            },
        ))
    }
}

// Resolve spoilers before splitting lines or parsing other formatting. A
// heading, link or code fence inside a spoiler must never reach the renderer
// while it is hidden. Literal code samples keep their bars.
pub(super) fn preview<'a, 'b>(
    s: &'a str,
    revealed: impl Into<Disclosure<'b>>,
) -> std::borrow::Cow<'a, str> {
    spoilers(s, revealed.into(), None)
}
fn spoilers<'a>(
    s: &'a str,
    revealed: Disclosure<'_>,
    mut offsets: Option<&mut std::collections::BTreeMap<usize, usize>>,
) -> std::borrow::Cow<'a, str> {
    let preview = offsets.is_none();
    use std::borrow::Cow;
    if !s.contains("||") {
        return Cow::Borrowed(s);
    }
    let mut rest = s;
    let mut out = String::with_capacity(s.len());
    let mut edited = false;
    while let Some(at) = rest.find(['|', '`', '\\']) {
        let tail = &rest[at..];
        out.push_str(&rest[..at]);
        if let Some(escaped) = tail.strip_prefix('\\')
            && let Some(next) = escaped.chars().next()
        {
            out.push_str(&tail[..1 + next.len_utf8()]);
            rest = &escaped[next.len_utf8()..];
            continue;
        }
        if tail.starts_with('`')
            && let Some((_, _, more)) = delimited(tail, true)
        {
            out.push_str(&tail[..tail.len() - more.len()]);
            rest = more;
            continue;
        }
        if let Some(content) = tail.strip_prefix("||")
            && let Some((inside, more)) = content.split_once("||")
            && !inside.trim().is_empty()
        {
            edited = true;
            let pos = s.len() - tail.len();
            out.push_str(if revealed.shows(Part::Text(pos)) {
                inside
            } else if preview {
                "••••"
            } else {
                if let Some(map) = offsets.as_mut() {
                    map.insert(out.len(), pos);
                }
                "||••••||"
            });
            rest = more;
            continue;
        }
        if preview
            && !matches!(revealed, Disclosure::All)
            && tail.starts_with("||")
            && !tail[2..].contains("||")
        {
            out.push_str("••••");
            return Cow::Owned(out);
        }
        out.push(char::from(tail.as_bytes()[0]));
        rest = &tail[1..];
    }
    if !edited {
        return Cow::Borrowed(s);
    }
    out.push_str(rest);
    Cow::Owned(out)
}

#[derive(Default)]
pub(super) struct Document {
    pub job: LayoutJob,
    links: Vec<(Range<usize>, Target)>,
    chars: usize,
    pub quoted: bool,
    pub blocks: Vec<code::Block>,
    pub spoiler: bool,
    // Map positions in the masked document back to the original input.
    concealed: std::collections::BTreeMap<usize, usize>,
}

/// Only emitted web targets count. Code, hidden spans and internal links
/// do not take part in the conversation's web index.
pub(super) fn links(raw: &str) -> Vec<(String, String)> {
    let doc = Document::for_links(raw);
    doc.links
        .into_iter()
        .filter_map(|(span, target)| {
            let Target::Link(url) = target else {
                return None;
            };
            let title = doc
                .job
                .text
                .chars()
                .skip(span.start)
                .take(span.len())
                .collect();
            Some((title, url))
        })
        .collect()
}

pub(super) fn source_line(s: &str, ext: &str) -> LayoutJob {
    let mut doc = Document::default();
    let fmt = TextFormat {
        font_id: FontId::monospace(13.),
        color: tones().fg,
        ..Default::default()
    };
    code::Block::new(ext, 0).line(&mut doc, s, &fmt);
    doc.job
}

impl Document {
    pub(super) fn for_links(raw: &str) -> Self {
        if !raw.contains("://") {
            return Self::default();
        }
        Self::new(raw, 14., 480., &Names::default(), false, false)
    }
    pub(super) fn has_link(&self) -> bool {
        self.links
            .iter()
            .any(|(_, target)| matches!(target, Target::Link(_) | Target::Jump(_)))
    }
    pub(super) fn has_media(&self, matches: impl Fn(&str) -> bool) -> bool {
        self.links.iter().any(|(_, target)| {
            let Target::Link(url) = target else {
                return false;
            };
            url.split(['?', '#']).next().is_some_and(&matches)
        })
    }

    #[cfg(debug_assertions)]
    pub fn hidden_spans(&self) -> impl Iterator<Item = usize> + '_ {
        self.links.iter().filter_map(|(span, t)| {
            matches!(t, Target::Reveal(Part::Text(_))).then_some(span.start + 3)
        })
    }
    #[cfg(debug_assertions)]
    pub fn web_link(&self) -> Option<usize> {
        self.links
            .iter()
            .find_map(|(span, t)| matches!(t, Target::Link(_)).then_some(span.start))
    }
    #[cfg(debug_assertions)]
    pub fn message_link(&self) -> Option<usize> {
        self.links
            .iter()
            .find_map(|(span, t)| matches!(t, Target::Jump(..)).then_some(span.start))
    }
    #[cfg(debug_assertions)]
    pub fn timestamp(&self) -> Option<usize> {
        self.links
            .iter()
            .find_map(|(span, t)| matches!(t, Target::Time(..)).then_some(span.start))
    }
    pub fn at(&self, index: usize) -> Option<&Target> {
        self.links
            .iter()
            .find_map(|(span, t)| span.contains(&index).then_some(t))
    }

    fn append(&mut self, s: &str, f: &TextFormat, target: Option<Target>) {
        if s.is_empty() {
            return;
        }
        let end = self.chars + s.chars().count();
        if let Some(t) = target {
            self.links.push((self.chars..end, t));
        }
        self.job.append(s, 0., f.clone());
        self.chars = end;
    }

    pub fn new(
        text: &str,
        size: f32,
        width: f32,
        names: &Names,
        revealed: bool,
        edited: bool,
    ) -> Self {
        Self::for_row(text, size, width, names, revealed.into(), edited, None)
    }

    pub fn for_row(
        text: &str,
        size: f32,
        width: f32,
        names: &Names,
        revealed: Disclosure<'_>,
        edited: bool,
        audience: Option<model::Audience>,
    ) -> Self {
        let mut concealed = Default::default();
        let protected = spoilers(text, revealed, Some(&mut concealed));
        let mut doc = Self {
            concealed,
            spoiler: matches!(&protected, std::borrow::Cow::Owned(_)),
            ..Default::default()
        };
        let text = protected.as_ref();
        doc.job.wrap.max_width = width.max(16.);
        let base = TextFormat {
            font_id: font(NORMAL, size),
            color: tones().fg,
            line_height: Some((size + 6.).round()),
            valign: Align::Center,
            ..Default::default()
        };
        let mut quote_rest = false;
        let mut fenced: Option<code::Block> = None;
        let mut first = true;
        let mut lines = text.split('\n');
        let mut offset = 0;
        while let Some(line) = lines.next() {
            let end = offset + line.len();
            offset = end + 1;
            let mut fmt = base.clone();
            let mut line = line;
            if let Some(lang) = line.strip_prefix("```") {
                if lang.trim().is_empty()
                    && let Some(block) = fenced.take()
                {
                    if !block.source.trim().is_empty() {
                        doc.blocks.push(block);
                    }
                    continue;
                }
                if fenced.is_none()
                    && !lang.contains('`')
                    && lines.clone().any(|l| l.trim_end() == "```")
                {
                    fenced = Some(code::Block::new(lang, doc.chars + usize::from(!first)));
                    doc.job.wrap.max_width = (width.min(607.) - 34.).max(24.);
                    continue;
                }
            }
            if !first {
                doc.append("\n", &base, None);
            }
            first = false;
            if let Some(block) = fenced.as_mut() {
                fmt.font_id = FontId::monospace(size - 1.);
                block.line(&mut doc, line, &fmt);
                continue;
            }
            if let Some(t) = line.strip_prefix(">>> ") {
                quote_rest = true;
                line = t
            }
            if quote_rest || line.starts_with("> ") {
                line = line.strip_prefix("> ").unwrap_or(line);
                doc.quoted = true;
                fmt.color = tones().sub;
            } else if let Some(t) = line.strip_prefix("-# ") {
                line = t;
                fmt.font_id = font(NORMAL, size - 2.);
                fmt.color = tones().muted;
            } else if let Some((n, t)) = [("# ", 8.), ("## ", 5.), ("### ", 2.)]
                .into_iter()
                .find_map(|(p, n)| line.strip_prefix(p).map(|t| (n, t)))
            {
                line = t;
                fmt.font_id = font(HEAVY, size + n);
                fmt.line_height = Some((size + n + 6.).round());
            } else if let Some(t) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
                line = t;
                doc.append("•  ", &fmt, None);
            }
            if doc.chars == 0
                && let Some(tag) = audience
                && let Some(rest) = line.strip_prefix(tag.token())
            {
                let style = TextFormat {
                    font_id: font(BOLD, size),
                    color: accent_ink(),
                    background: accent_surface(),
                    background_corner_radius: 3.into(),
                    ..fmt.clone()
                };
                doc.append(tag.token(), &style, None);
                line = rest;
            }
            doc.inline(line, &fmt, names, end, 0);
        }
        if edited {
            doc.append(
                &format!("   {}", tr("(editada)")),
                &TextFormat {
                    font_id: font(NORMAL, 10.5),
                    color: tones().muted,
                    ..base
                },
                None,
            );
        }
        doc
    }

    fn inline(&mut self, mut s: &str, fmt: &TextFormat, names: &Names, end: usize, depth: u8) {
        let mut plain = 0;
        while plain < s.len() {
            let tail = &s[plain..];
            let c = tail.chars().next().unwrap();
            if !matches!(
                c,
                '*' | '_' | '~' | '|' | '`' | '\\' | '[' | 'h' | '@' | '#' | '<' | 'm'
            ) {
                plain += c.len_utf8();
                continue;
            }
            let boundary = s[..plain]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphanumeric());
            if c == '\\'
                && let Some(next) = tail[1..].chars().next()
                && next.is_ascii_punctuation()
            {
                self.append(&s[..plain], fmt, None);
                self.append(&tail[1..2], fmt, None);
                s = &tail[2..];
                plain = 0;
                continue;
            }
            if c == '<'
                && let Some((length, label, target)) = timestamp::parse(tail)
            {
                self.append(&s[..plain], fmt, None);
                self.append(
                    &label,
                    &TextFormat {
                        background: tones().over,
                        background_corner_radius: 4.into(),
                        color: tones().fg,
                        ..fmt.clone()
                    },
                    Some(target),
                );
                s = &tail[length..];
                plain = 0;
                continue;
            }
            if boundary
                && !s[..plain].ends_with('_')
                && matches!(c, '@' | '#' | '<')
                && let Some((n, label, which)) = names.lookup(tail)
            {
                self.append(&s[..plain], fmt, None);
                let f = TextFormat {
                    font_id: font(BOLD, fmt.font_id.size),
                    color: accent_ink(),
                    background: accent_surface(),
                    background_corner_radius: 3.into(),
                    ..fmt.clone()
                };
                self.append(&label, &f, Some(which));
                s = &tail[n..];
                plain = 0;
                continue;
            }
            if boundary
                && c == 'm'
                && let Some((link, rest)) = permalink::MessageLink::parse(tail)
            {
                self.append(&s[..plain], fmt, None);
                let f = TextFormat {
                    color: accent_ink(),
                    background: accent_surface(),
                    ..fmt.clone()
                };
                self.append(tr("Ir à mensagem"), &f, Some(Target::Jump(link)));
                s = rest;
                plain = 0;
                continue;
            }
            if (matches!(c, '[' | '<') || (boundary && c == 'h'))
                && let Some((n, label, url)) = link(tail)
            {
                self.append(&s[..plain], fmt, None);
                let f = TextFormat {
                    color: rgb(0x69caff),
                    underline: Stroke::new(1., rgb(0x439cd1)),
                    ..fmt.clone()
                };
                self.append(label, &f, Some(Target::Link(url)));
                s = &tail[n..];
                plain = 0;
                continue;
            }
            if depth < 5
                && matches!(c, '*' | '_' | '~' | '|' | '`')
                && let Some((marker, inside, rest)) = delimited(tail, boundary)
            {
                self.append(&s[..plain], fmt, None);
                let mut f = fmt.clone();
                match marker {
                    "**" | "***" => {
                        f.font_id = font(HEAVY, f.font_id.size);
                        f.italics |= marker == "***";
                    }
                    "*" | "_" => f.italics = true,
                    "__" => f.underline = Stroke::new(1., f.color),
                    "~~" => f.strikethrough = Stroke::new(1., f.color),
                    "||" => {
                        self.spoiler = true;
                        f.background = tones().over;
                        f.background_corner_radius = 4.into();
                    }
                    _ => {
                        f.font_id = FontId::monospace(f.font_id.size - 1.);
                        f.background = tones().field;
                        f.background_corner_radius = 3.into();
                    }
                }
                if marker == "||" {
                    f.color = tones().muted;
                    let target = self
                        .concealed
                        .get(&(end - tail.len()))
                        .map(|&at| Target::Reveal(Part::Text(at)));
                    self.append("  ••••••  ", &f, target);
                } else if marker.starts_with('`') {
                    self.append(inside, &f, None)
                } else {
                    self.inline(
                        inside,
                        &f,
                        names,
                        end - rest.len() - marker.len(),
                        depth + 1,
                    )
                }
                s = rest;
                plain = 0;
                continue;
            }
            plain += c.len_utf8();
        }
        self.append(s, fmt, None);
    }
}

fn delimited(text: &str, boundary: bool) -> Option<(&'static str, &str, &str)> {
    for marker in ["```", "``", "`", "***", "**", "__", "~~", "||", "*", "_"] {
        if marker.starts_with('_') && !boundary {
            continue;
        }
        let Some(content) = text.strip_prefix(marker) else {
            continue;
        };
        let Some((inside, rest)) = content.split_once(marker) else {
            continue;
        };
        if !inside.trim().is_empty() {
            return Some((marker, inside, rest));
        }
    }
    None
}

pub(super) fn web_url(text: &str) -> Option<String> {
    if !(text.starts_with("https://") || text.starts_with("http://"))
        || text.chars().any(|c| {
            c.is_control()
                || c.is_whitespace()
                || matches!(c,'\\'|'"'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
    {
        return None;
    }
    let parsed = reqwest::Url::parse(text).ok()?;
    if !parsed.has_host() || !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    Some(parsed.to_string())
}

fn link(tail: &str) -> Option<(usize, &str, String)> {
    if let Some((label, dest)) = moxim::core::reference::labeled_link(tail) {
        Some((label.len() + dest.len() + 4, label, web_url(dest)?))
    } else if let Some(raw) = tail.strip_prefix('<') {
        let (dest, _) = raw.split_once('>')?;
        Some((dest.len() + 2, dest, web_url(dest)?))
    } else if tail.starts_with("https://") || tail.starts_with("http://") {
        // Strip surrounding punctuation but preserve a balanced path and
        // IPv6 addresses. An unmatched closer belongs to the surrounding text.
        let mut depth = 0;
        let mut brackets = 0;
        let mut end = tail.len();
        for (at, c) in tail.char_indices() {
            match c {
                '(' => depth += 1,
                '[' => brackets += 1,
                ')' if depth > 0 => depth -= 1,
                ']' if brackets > 0 => brackets -= 1,
                '<' | '>' | '|' | '`' | ')' | ']' | '"' => {
                    end = at;
                    break;
                }
                c if c.is_whitespace() => {
                    end = at;
                    break;
                }
                _ => {}
            }
        }
        let url =
            tail[..end].trim_end_matches(['.', ',', '!', ':', '?', '*', '。', '，', '！', '？']);
        Some((url.len(), url, web_url(url)?))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn render(s: &str) -> Document {
        Document::new(s, 15., 240., &Names::default(), false, false)
    }
    #[test]
    fn concealed_text_is_not_exposed_to_copy_or_accessible_labels() {
        let d = render("**Olá** ||segredo https://example.org|| *猫* `**x**`");
        assert!(!d.job.text.contains("segredo"));
        assert!(!d.job.text.contains("example"));
        assert!(d.job.text.ends_with("猫 **x**"));
        assert_eq!(d.at(6), Some(&Target::Reveal(Part::Text("**Olá** ".len()))));
        assert!(d.job.sections.iter().any(|s| s.format.italics));
        assert_eq!(d.links.len(), 1);
    }
    #[test]
    fn spoilers_cover_newlines_code_mentions_and_external_links() {
        let raw = "Before ||**top secret**\n# Heading\nhttps://example.org/\n```\ncode\n```\nend|| after ||second||";
        let hidden = render(raw);
        assert!(hidden.spoiler);
        assert_eq!(hidden.links.len(), 2);
        assert!(
            hidden
                .links
                .iter()
                .all(|(_, target)| matches!(target, Target::Reveal(Part::Text(_))))
        );
        assert_eq!(hidden.job.text, "Before   ••••••   after   ••••••  ");
        let visible = Document::new(raw, 15., 260., &Names::default(), true, false);
        assert!(visible.spoiler);
        assert!(visible.job.text.contains("top secret"));
        assert!(visible.job.text.contains("Heading"));
        assert!(visible.job.text.contains("second"));
        assert!(!visible.job.text.contains("||"));
        assert_eq!(render("`a || b || c`").job.text, "a || b || c");
    }

    #[test]
    fn partial_disclosure_survives_reflow_nested_markup_and_non_ascii_text() {
        let raw = "🌙 **Olá ||dois||**\n> mapa ||secreto\nhttps://example.org|| e ||終||";
        let parts = [Part::Text(raw.find("||secreto").unwrap())]
            .into_iter()
            .collect();
        for width in [97., 413.] {
            let d = Document::for_row(
                raw,
                15.,
                width,
                &Names::default(),
                Disclosure::Parts(&parts),
                false,
                None,
            );
            assert!(d.job.text.contains("secreto"));
            assert!(d.job.text.contains("example.org"));
            for word in ["dois", "終"] {
                assert!(!d.job.text.contains(word));
            }
            let offsets = d
                .links
                .iter()
                .filter_map(|(_, target)| match target {
                    Target::Reveal(Part::Text(pos)) => Some(*pos),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(
                offsets,
                [raw.find("||dois").unwrap(), raw.find("||終").unwrap()]
            );
        }
        assert_eq!(
            preview(raw, Disclosure::Parts(&parts)),
            "🌙 **Olá ••••**\n> mapa secreto\nhttps://example.org e ••••"
        );
    }

    #[test]
    fn labels_and_delimiters_keep_the_entire_balanced_destination() {
        let uri = "https://example.org/aná_lise_(a_(2))?x=1";
        let target = Target::Link(web_url(uri).unwrap());
        let d = render(&format!("Veja [o mapa]({uri}), <{uri}> e ({uri})."));
        assert_eq!(d.links.len(), 3);
        assert!(d.links.iter().all(|(_, t)| *t == target));
        assert_eq!(d.job.text, format!("Veja o mapa, {uri} e ({uri})."));
        assert_eq!(
            link("https://[::1]/(file).").unwrap().1,
            "https://[::1]/(file)"
        );
        assert!(link("[a](https://example.org/(b)").is_none());
    }

    #[test]
    fn links_are_http_only_explicit_actions_and_masked_links_show_destinations() {
        for url in [
            "file:///etc",
            "javascript:alert(1)",
            "https://x@y.com/",
            "https://evil.org\\test",
            "https://x/\u{202e}moc",
            "https://a\nbad",
        ] {
            assert!(web_url(url).is_none());
        }
        let d = render("💡 [aqui](https://example.com/) e https://example.org.");
        assert_eq!(d.at(2), Some(&Target::Link("https://example.com/".into())));
        assert_eq!(d.links.len(), 2);
        assert!(d.job.text.ends_with("org."));
    }
    #[test]
    fn mention_indices_use_characters_not_bytes() {
        let n = Names {
            members: vec![(3, "王 林".into())],
            rooms: vec![(4, "sala".into())],
        };
        let d = Document::new("🔥 <@3> #sala", 14., 100., &n, false, false);
        assert_eq!(d.job.text, "🔥 @王 林 #sala");
        assert_eq!(d.at(2), Some(&Target::User(3)));
        assert_eq!(d.at(7), Some(&Target::Channel(4)));
        assert_eq!(render(r"\*a\* foo_bar_here").job.text, "*a* foo_bar_here");
    }
    #[test]
    fn mentions_use_the_longest_name_and_keep_original_byte_offsets() {
        let names = Names {
            members: vec![
                (3, "Álvaro".into()),
                (4, "Álvaro Lima".into()),
                (5, "Kai".into()),
            ],
            rooms: vec![(8, "Geral".into())],
        };
        let d = Document::new(
            "📚 @ÁLVARO Lima #geral @Kai nome_@Álvaro",
            14.,
            360.,
            &names,
            false,
            false,
        );
        assert_eq!(d.at(2), Some(&Target::User(4)));
        assert_eq!(d.at(15), Some(&Target::Channel(8)));
        assert_eq!(d.at(22), Some(&Target::User(5)));
        assert_eq!(d.links.len(), 3);
    }
    #[test]
    fn code_spans_ignore_spoilers_and_keep_unicode_and_whitespace() {
        let d = render(
            "Intro\n```py\n# π\n\nprint('🪐')\n```\n||```js\nsecret\n```||\n```rs\nlet k = 2;\n```",
        );
        assert_eq!(d.blocks.len(), 2);
        assert_eq!(d.blocks[0].source, "# π\n\nprint('🪐')");
        for block in &d.blocks {
            let visible = d
                .job
                .text
                .chars()
                .skip(block.span.start)
                .take(block.span.len())
                .collect::<String>();
            assert_eq!(visible, block.source);
            assert!(!visible.contains("secret"));
        }
        let incomplete = render("```rs\ntext\n```rs");
        assert!(incomplete.blocks.is_empty());
    }
    #[test]
    fn multiline_code_and_lists() {
        let d = render("## A\n- one\n```rs\n**plain**\n```");
        assert_eq!(d.blocks.len(), 1);
        assert_eq!(d.blocks[0].source, "**plain**");
        assert_eq!(d.job.text, "A\n•  one\n**plain**");
    }
}
