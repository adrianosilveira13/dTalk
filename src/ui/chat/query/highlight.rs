//! Highlight the actual display text, after spoiler, link and file handling.
//! Source offsets in raw Markdown have no meaning in an egui layout job.
use super::*;
use egui::text::LayoutJob;
use std::ops::Range;

impl Query {
    fn terms(&self) -> impl Iterator<Item = &str> {
        self.rules.iter().filter_map(|(negative, rule)| match rule {
            Rule::Term(word) if !negative => Some(word.as_str()),
            _ => None,
        })
    }

    fn ranges(&self, s: &str) -> Vec<Range<usize>> {
        let mut spans: Vec<Range<usize>> = Vec::new();
        if s.is_empty() || self.terms().next().is_none() {
            return spans;
        }
        let mut key = String::with_capacity(s.len());
        let mut offsets = Vec::with_capacity(s.len());
        search_chars(s, |at, ch| {
            key.push(ch);
            offsets.extend(std::iter::repeat_n(at, ch.len_utf8()));
        });
        for term in self.terms() {
            if !term.chars().any(char::is_alphanumeric) {
                spans.extend(s.match_indices(term).map(|(i, t)| i..i + t.len()));
                continue;
            }
            for (i, t) in key.match_indices(term) {
                let start = offsets[i];
                let last = offsets[i + t.len() - 1];
                let end = s[last..]
                    .char_indices()
                    .skip(1)
                    .find(|(_, c)| !matches!(c, '\u{300}'..='\u{36f}'))
                    .map_or(s.len(), |(n, _)| last + n);
                spans.push(start..end);
            }
        }
        spans.sort_unstable_by_key(|span| span.start);
        spans.dedup_by(|next, prev| {
            if next.start <= prev.end {
                prev.end = prev.end.max(next.end);
                true
            } else {
                false
            }
        });
        spans
    }

    pub(in crate::ui::chat) fn excerpt(&self, message: &Chat) -> String {
        if self.terms().next().is_none() {
            return short_text(message);
        }
        let plain = preview_text(message);
        let text = plain.split_whitespace().collect::<Vec<_>>().join(" ");
        let at = self.ranges(&text).first().map_or(0, |r| r.start);
        let cut = text[..at]
            .char_indices()
            .rev()
            .nth(15)
            .map_or(0, |(p, _)| p);
        let mut snippet = if cut == 0 {
            String::new()
        } else {
            "…".into()
        };
        snippet.extend(text[cut..].chars().take(160));
        snippet
    }

    pub(in crate::ui::chat) fn highlight(&self, job: &mut LayoutJob) {
        let spans = self.ranges(&job.text);
        if spans.is_empty() {
            return;
        }
        let mut index = 0;
        for section in std::mem::take(&mut job.sections) {
            let mut left = section.byte_range.start.0;
            let end = section.byte_range.end.0;
            if left == end {
                job.sections.push(section);
                continue;
            }
            while left < end {
                while index < spans.len() && spans[index].end <= left {
                    index += 1;
                }
                let mut next = section.clone();
                if left != section.byte_range.start.0 {
                    next.leading_space = 0.;
                }
                let mut right = end;
                if let Some(span) = spans.get(index) {
                    if span.start > left {
                        right = end.min(span.start);
                    } else {
                        right = end.min(span.end);
                        next.format.background = GOLD;
                        next.format.color = rgb(0x221902);
                    }
                }
                next.byte_range = left.into()..right.into();
                job.sections.push(next);
                left = right;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_keep_unicode_offsets_and_do_not_apply_negative_filters() {
        let s = "Niño e AC\u{327}A\u{303}O… 東京 🚀 três *** dias";
        let query = Query::server(r#"de:eu -e nino acao 東京 🚀 "tres dias" has:reply"#);
        let words: Vec<_> = query.ranges(s).into_iter().map(|r| &s[r]).collect();
        assert_eq!(
            words,
            ["Niño", "AC\u{327}A\u{303}O", "東京", "🚀", "três *** dias"]
        );
        assert!(Query::server("-acao from:eu").ranges(s).is_empty());
    }

    #[test]
    fn overlaps_preserve_markup_selection_and_masked_text() {
        let mut doc = markup::Document::new(
            "olá **bo**la! ||bola||",
            14.,
            300.,
            &markup::Names::default(),
            false,
            false,
        );
        let original = doc.job.text.clone();
        Query::parse("bola bo ola").highlight(&mut doc.job);
        let marked = doc
            .job
            .sections
            .iter()
            .filter(|s| s.format.background == GOLD)
            .map(|s| &doc.job.text[s.byte_range.start.0..s.byte_range.end.0])
            .collect::<String>();
        assert_eq!(marked, "olábola");
        assert_eq!(original, doc.job.text);
        let all: String = doc
            .job
            .sections
            .iter()
            .map(|s| &doc.job.text[s.byte_range.start.0..s.byte_range.end.0])
            .collect();
        assert_eq!(original, all);
        assert!(original.contains("••••"));
    }
}
