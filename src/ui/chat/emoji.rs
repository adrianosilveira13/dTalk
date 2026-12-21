//! Searchable text emoji are Unicode strings. Only the fixed reaction table
//! in the protocol has wire indices, including when a search reorders icons.
use super::*;
use moxim::core::emoji::EMOJI;
use std::{borrow::Cow, sync::OnceLock};

pub(in crate::ui) const TONES: [&str; 6] = ["", "🏻", "🏼", "🏽", "🏾", "🏿"];

impl App {
    pub(in crate::ui) fn remember_emoji(&mut self, base: &str) {
        self.chat_ui.recent_emoji.retain(|e| e != base);
        self.chat_ui.recent_emoji.insert(0, base.to_owned());
        self.chat_ui.recent_emoji.truncate(8);
    }
}

pub(in crate::ui) struct Entry {
    pub base: &'static str,
    pub name: &'static str,
    pub code: String,
    pub category: u8,
    pub reaction: Option<u8>,
    tone: bool,
    title: String,
    english: String,
    tags: String,
}

impl Entry {
    pub fn symbol(&self, tone: usize) -> Cow<'static, str> {
        if self.tone
            && let Some(suffix) = TONES.get(tone).filter(|s| !s.is_empty())
        {
            Cow::Owned(format!("{}{suffix}", self.base))
        } else {
            Cow::Borrowed(self.base)
        }
    }
}

// Preserve the zoom treatment for pasted pictographs outside our picker
// and include the standard arrows, clocks and symbols in the text catalog.
pub(super) fn pictograph(c: char) -> bool {
    static GLYPHS: std::sync::LazyLock<std::collections::HashSet<char>> =
        std::sync::LazyLock::new(|| {
            include_str!("../../../assets/emoji.tsv")
                .lines()
                .filter_map(|line| line.chars().next())
                .collect()
        });
    !c.is_ascii()
        && (matches!(c,'\u{1f300}'..='\u{1faff}'|'\u{2600}'..='\u{27bf}') || GLYPHS.contains(&c))
}

fn build(language: usize) -> Vec<Entry> {
    let codes = EMOJI
        .iter()
        .enumerate()
        .map(|(i, &(base, tags))| (base, (i as u8, tags)))
        .collect::<std::collections::HashMap<_, _>>();
    include_str!("../../../assets/emoji.tsv")
        .lines()
        .map(|line| {
            let mut fields = line.split('\t');
            let base = fields.next().unwrap();
            let category = fields.next().unwrap().parse().unwrap();
            let tone = fields.next() == Some("1");
            let data: [&str; 6] = std::array::from_fn(|_| fields.next().unwrap());
            let name = data[language].split('|').next().unwrap();
            let english = search_key(data[1].split('|').next().unwrap());
            let (reaction, aliases) = codes
                .get(base)
                .map_or((None, ""), |&(id, words)| (Some(id), words));
            let code = aliases
                .split_whitespace()
                .next()
                .map(str::to_owned)
                .unwrap_or_else(|| english.replace(' ', "_"));
            let tags = search_key(&format!("{} {} {aliases}", data[language], data[1]));
            Entry {
                base,
                name,
                code,
                category,
                tone,
                reaction,
                title: search_key(name),
                english,
                tags,
            }
        })
        .collect()
}

fn localized(language: usize) -> &'static [Entry] {
    static CATALOGS: [OnceLock<Vec<Entry>>; 6] = [const { OnceLock::new() }; 6];
    CATALOGS[language].get_or_init(|| build(language))
}

pub(in crate::ui) fn catalog() -> &'static [Entry] {
    localized(moxim::i18n::language() as usize)
}

/// Keep the original shortcuts first when the query is empty. Category
/// browsing uses the CLDR order. Recent choices stay local to this session.
pub(in crate::ui) fn order(reaction: bool, recent: &[String]) -> Vec<usize> {
    let entries = catalog();
    let mut order = (0..entries.len())
        .filter(|&i| !reaction || entries[i].reaction.is_some())
        .collect::<Vec<_>>();
    order.sort_by_cached_key(|&i| {
        (
            recent
                .iter()
                .position(|s| s == entries[i].base)
                .unwrap_or(usize::MAX),
            entries[i].reaction.unwrap_or(u8::MAX),
        )
    });
    order
}

pub(in crate::ui) fn default_order() -> &'static [usize] {
    static ORDER: OnceLock<Vec<usize>> = OnceLock::new();
    ORDER.get_or_init(|| order(false, &[]))
}

pub(in crate::ui) fn find(order: &[usize], query: &str, category: u8) -> Vec<usize> {
    matches(catalog(), order, query, category)
}

fn matches(entries: &[Entry], order: &[usize], query: &str, category: u8) -> Vec<usize> {
    let raw = query.trim().trim_matches(':').trim();
    if raw.is_empty() {
        if category == 0 {
            return order.to_vec();
        }
        let mut list = order
            .iter()
            .copied()
            .filter(|&i| entries[i].category == category)
            .collect::<Vec<_>>();
        list.sort_unstable();
        return list;
    }
    let q = search_key(raw);
    let glyph = raw.trim_end_matches(|c| matches!(c, '\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}'));
    let mut buckets: [Vec<usize>; 5] = Default::default();
    for &i in order {
        let e = &entries[i];
        let rank = if e.base == glyph
            || matches!((raw, e.base), ("+1", "👍") | ("-1", "👎"))
            || raw.eq_ignore_ascii_case(&e.code)
        {
            0
        } else if q.is_empty() {
            continue;
        } else if q == e.title || q == e.english {
            1
        } else if e.title.starts_with(&q) || e.english.starts_with(&q) || e.code.starts_with(&q) {
            2
        } else if e.tags.contains(&q) {
            3
        } else if q.contains(' ') && q.split_whitespace().all(|part| e.tags.contains(part)) {
            4
        } else {
            continue;
        };
        buckets[rank].push(i);
    }
    buckets.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_catalog_is_complete_and_preserves_the_wire_palette() {
        let mut icons = std::collections::HashSet::new();
        let entries = catalog();
        assert_eq!(entries.len(), 1383);
        assert!(
            entries
                .iter()
                .all(|entry| pictograph(entry.base.chars().next().unwrap()))
        );
        assert!(!pictograph('1'));
        assert!(!pictograph('日'));
        assert!(
            entries
                .iter()
                .all(|e| e.base.chars().count() == 1 && icons.insert(e.base))
        );
        assert_eq!(entries.iter().filter(|e| e.tone).count(), 133);
        assert!((1..=8).all(|category| entries.iter().any(|e| e.category == category)));
        let choices = order(true, &[]);
        assert_eq!(choices.len(), EMOJI.len());
        for (id, &i) in choices.iter().enumerate() {
            let entry = &entries[i];
            assert_eq!(entry.reaction, Some(id as u8));
            assert_eq!(entry.base, EMOJI[id].0);
            assert_eq!(
                find(&choices, &entry.code, 0).first(),
                Some(&i),
                "{}",
                entry.code
            );
        }
        let all = order(false, &["🐙".to_owned()]);
        assert_eq!(entries[all[0]].base, "🐙");
        assert!(!choices.contains(&all[0]));
        assert_eq!(entries[find(&all, "👋🏽", 0)[0]].symbol(4), "👋🏾");
        assert_eq!(entries[find(&all, "rocket", 0)[0]].symbol(4), "🚀");
        assert_eq!(entries[find(&all, ":-1:", 0)[0]].base, "👎");
    }

    #[test]
    fn insertion_search_understands_the_active_language_and_english_aliases() {
        let order = order(false, &[]);
        for (i, word) in ["polvo", "octopus", "pulpo", "poulpe", "章鱼", "タコ"]
            .into_iter()
            .enumerate()
        {
            let data = localized(i);
            assert!(
                data.iter()
                    .all(|e| !e.name.is_empty() && !e.code.is_empty())
            );
            for term in [word, ":octopus:", ":rocket:", "fire"] {
                let hits = matches(data, &order, term, 5);
                assert!(!hits.is_empty(), "{term}");
                let expected = match term {
                    ":rocket:" => "🚀",
                    "fire" => "🔥",
                    _ => "🐙",
                };
                assert_eq!(data[hits[0]].base, expected, "{term}");
            }
        }
    }
}
