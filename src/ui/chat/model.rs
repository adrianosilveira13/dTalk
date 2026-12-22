//! Text conventions for clients that share the Draft 2 feed. A reference
//! only names a row in the current conversation. It grants no read access.
use super::*;
use std::collections::{HashMap, HashSet};

/// The composer belongs to the surface the user selected, even when the
/// parent conversation and one of its topics share the same transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::ui) struct DraftKey {
    pub thread: Thread,
    pub topic: Option<u64>,
}

pub(in crate::ui) use moxim::core::reference::{
    Audience, Reference, SILENT, contents, parse_id, split,
};
pub(super) fn audience(t: Thread, row: &Chat) -> Option<Audience> {
    // The owner is ID one in every authorized channel directory.
    if t.private() || row.author != 1 {
        return None;
    }
    Audience::parse(body(row))
}
pub(super) fn mentions(body: &str, name: &str, user: Uid) -> bool {
    !body.contains("\nmanga://pv/") && peer_rooms::attachment::Info::mentions(body, name, user)
}

/// Options 1 through 6 use the original reaction mask. The final four
/// require the optional feedback extension, including on private chats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::ui) struct Poll<'a> {
    pub question: &'a str,
    pub options: Vec<&'a str>,
    pub multiple: bool,
    pub closes: u64,
}

pub(in crate::ui) const BALLOT: [(&str, u8); 10] = [
    ("❤", 0),
    ("👍", 1),
    ("😀", 2),
    ("🔥", 3),
    ("⭐", 4),
    ("⚡", 5),
    ("🚀", 27),
    ("🎮", 28),
    ("🎉", 29),
    ("🎵", 30),
];
impl<'a> Poll<'a> {
    pub(in crate::ui) fn parse(body: &'a str) -> Option<Self> {
        let mut lines = body.lines();
        let question = lines.next()?.strip_prefix("📊 ")?;
        if question.trim().is_empty() || question.chars().count() > 200 {
            return None;
        }
        let (kind, closes) = lines
            .next_back()?
            .strip_prefix("manga://poll/")?
            .split_once('/')?;
        let multiple = match kind {
            "multi" => true,
            "one" => false,
            _ => return None,
        };
        let closes = closes.parse().ok()?;
        let mut options = Vec::new();
        for (idx, raw) in lines.enumerate() {
            let value = raw.strip_prefix(BALLOT.get(idx)?.0)?.strip_prefix(' ')?;
            if value.trim().is_empty() || value.chars().count() > 100 || options.contains(&value) {
                return None;
            }
            options.push(value);
        }
        (options.len() >= 2).then_some(Self {
            question,
            options,
            multiple,
            closes,
        })
    }

    pub(in crate::ui) fn encode(&self) -> String {
        let mut lines = vec![format!("📊 {}", self.question.trim())];
        for ((icon, _), text) in BALLOT.iter().zip(&self.options) {
            lines.push(format!("{icon} {}", text.trim()));
        }
        let kind = if self.multiple { "multi" } else { "one" };
        lines.push(format!("manga://poll/{kind}/{}", self.closes));
        lines.join("\n")
    }

    pub(super) fn answer(&self, icon: u8) -> Option<&'a str> {
        BALLOT
            .iter()
            .zip(&self.options)
            .find_map(|((_, id), label)| (*id == icon).then_some(*label))
    }
    pub(in crate::ui) fn open(&self, current: u64) -> bool {
        self.closes == 0 || self.closes > current
    }
}

pub(in crate::ui) fn valid(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty()
        && text.chars().count() <= MAX_TEXT
        && text.lines().count() <= 16
        && !text.chars().any(|c| c.is_control() && c != '\n')
}

pub(in crate::ui) fn body(m: &Chat) -> &str {
    split(&m.text).1
}

/// Independent disclosures are scoped to an unedited message. A text
/// position is the byte offset in its original body, before layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(in crate::ui) enum Part {
    Text(usize),
    File,
    Answer(u8),
}

#[derive(Default, Clone, Copy)]
pub(super) enum Disclosure<'a> {
    #[default]
    Hidden,
    All,
    Parts(&'a std::collections::BTreeSet<Part>),
}

impl From<bool> for Disclosure<'_> {
    fn from(all: bool) -> Self {
        if all { Self::All } else { Self::Hidden }
    }
}

impl Disclosure<'_> {
    pub fn shows(self, part: Part) -> bool {
        match self {
            Self::All => true,
            Self::Hidden => false,
            Self::Parts(parts) => parts.contains(&part),
        }
    }
}

/// Clipboard text and quotes never include an internal transfer descriptor.
/// Mask each field separately so a delimiter in a caption cannot expose a file.
pub(super) fn readable<'a>(m: &Chat, reveal: impl Into<Disclosure<'a>>) -> String {
    let reveal = reveal.into();
    let raw = body(m);
    if let Some(poll) = Poll::parse(raw) {
        let mut out = format!("📊 {}", markup::preview(poll.question, reveal));
        for ((icon, code), value) in BALLOT.iter().zip(&poll.options) {
            out.push_str(&format!(
                "\n{icon} {}",
                markup::preview(value, reveal.shows(Part::Answer(*code)))
            ));
        }
        return out;
    }
    if let Some(file) = peer_rooms::hub::PrivateFile::parse(raw, m.id) {
        return format!("📎 {}", file.title);
    }
    if let Some((caption, file)) = peer_rooms::attachment::Info::parse(raw) {
        let mut text = markup::preview(caption, reveal).into_owned();
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str("📎 ");
        text.push_str(if file.spoiler && !reveal.shows(Part::File) {
            "••••"
        } else {
            &file.name
        });
        return text;
    }
    markup::preview(raw, reveal).into_owned()
}

pub(super) fn preview_text(m: &Chat) -> String {
    let text = body(m);
    if let ("", Some(i)) = stickers::split(text) {
        return format!("{} · {}", tr("Figurinha"), stickers::name(i));
    }
    // Apply concealment before truncation, including an unclosed last span.
    let s = readable(m, false);
    let rendered = markup::Document::new(&s, 13., 300., &markup::Names::default(), false, false);
    rendered.job.text
}

pub(in crate::ui) fn short_text(m: &Chat) -> String {
    preview_text(m)
        .lines()
        .find(|s| !s.trim().is_empty())
        .unwrap_or_default()
        .chars()
        .take(160)
        .collect()
}

#[derive(Default, Debug)]
pub(in crate::ui) struct Marks {
    pub muted: bool,
    pub mute_until: u64,
    pub muted_topics: HashSet<u64>,
    pub mentions_only: bool,
    pub channel_sound: bool,
    pub favorite: bool,
    pub hidden: bool,
    pub remember_drafts: bool,
    pub draft_hash: u64,
    pub draft_changed: Option<Instant>,
    pub group_name: String,
    /// Unread messages are separate from the divider, which remains visible
    /// while the reader scrolls. A topic only acknowledges its own entries.
    pub pending: Vec<(u64, Option<u64>)>,
    pub activity: HashMap<u64, u64>,
    pub saved: HashSet<u64>,
    pub pinned: Vec<u64>,
    pub reminders: HashMap<u64, u64>,
    /// Derived from the original deadlines. Reading a chat cannot dismiss
    /// a personal reminder and a timer never creates an unread message.
    pub due: HashSet<u64>,
    pub kept: HashSet<u64>,
    pub revealed: HashMap<u64, std::collections::BTreeSet<Part>>,
    pub unread: Option<u64>,
    pub manual_unread: bool,
    pub away: bool,
}

impl Marks {
    pub(super) fn disclosure(&self, id: u64) -> Disclosure<'_> {
        self.revealed
            .get(&id)
            .map_or(Disclosure::Hidden, Disclosure::Parts)
    }
    pub(super) fn file_revealed(&self, id: u64) -> bool {
        self.disclosure(id).shows(Part::File)
    }
    pub(in crate::ui) fn expire_mute(&mut self, now: u64) -> bool {
        if !self.muted || self.mute_until == 0 || self.mute_until > now {
            return false;
        }
        self.muted = false;
        self.mute_until = 0;
        true
    }
    pub(in crate::ui) fn incoming(&mut self, id: u64, topic: Option<u64>) -> bool {
        if self.muted
            || topic.is_some_and(|root| self.muted_topics.contains(&root))
            || self.pending.iter().any(|(mid, _)| *mid == id)
        {
            return false;
        }
        self.pending.push((id, topic));
        if self.pending.len() > platform::peers::chat::LIMIT {
            self.pending.remove(0);
            self.manual_unread = false;
        }
        self.update_pending();
        true
    }
    pub(in crate::ui) fn update_pending(&mut self) {
        self.activity.clear();
        for &(id, topic) in &self.pending {
            if let Some(root) = topic {
                self.activity.entry(root).or_insert(id);
            }
        }
        if let Some(&(id, _)) = self.pending.first() {
            self.unread = Some(id);
        } else {
            self.manual_unread = false;
        }
    }
    pub(in crate::ui) fn seen(&mut self, topic: Option<u64>) -> bool {
        if self.manual_unread
            && self
                .pending
                .first()
                .is_some_and(|(_, scope)| *scope == topic)
        {
            return false;
        }
        let before = self.pending.len();
        self.pending.retain(|(_, root)| *root != topic);
        if self.pending.len() == before {
            return false;
        }
        self.update_pending();
        true
    }
    pub(super) fn mark(&mut self, id: u64, topic: Option<u64>) {
        self.pending
            .retain(|&(mid, scope)| mid != id && scope != topic);
        self.pending.insert(0, (id, topic));
        self.pending.truncate(platform::peers::chat::LIMIT);
        self.manual_unread = true;
        self.update_pending();
    }
    pub(in crate::ui) fn clear(&mut self) {
        self.pending.clear();
        self.unread = None;
        self.manual_unread = false;
        self.activity.clear();
    }
    pub(in crate::ui) fn remove(&mut self, id: u64) {
        self.muted_topics.remove(&id);
        self.saved.remove(&id);
        self.pinned.retain(|k| *k != id);
        self.set_reminder(id, None);
        self.kept.remove(&id);
        self.revealed.remove(&id);
        self.pending.retain(|(mid, _)| *mid != id);
        for (_, topic) in self.pending.iter_mut() {
            if *topic == Some(id) {
                *topic = None
            }
        }
        if self.unread == Some(id) {
            self.unread = None;
            self.manual_unread = false;
        }
        self.update_pending();
    }
    pub(in crate::ui) fn prune(&mut self, rows: &[Chat]) {
        let ids = rows.iter().map(|m| m.id).collect::<HashSet<_>>();
        self.muted_topics.retain(|id| ids.contains(id));
        self.saved.retain(|id| ids.contains(id));
        self.pinned.retain(|id| ids.contains(id));
        self.reminders.retain(|id, _| ids.contains(id));
        self.due.retain(|id| self.reminders.contains_key(id));
        self.kept.retain(|id| ids.contains(id));
        self.revealed.retain(|id, _| ids.contains(id));
        self.pending.retain(|(id, _)| ids.contains(id));
        for (_, topic) in self.pending.iter_mut() {
            if topic.is_some_and(|root| !ids.contains(&root)) {
                *topic = None
            }
        }
        if self.unread.is_some_and(|id| !ids.contains(&id)) {
            self.unread = None;
            self.manual_unread = false;
        }
        self.update_pending();
    }

    pub(in crate::ui) fn save(&mut self, id: u64) {
        if !self.saved.insert(id) {
            self.saved.remove(&id);
            self.set_reminder(id, None);
        }
    }

    pub(in crate::ui) fn set_reminder(&mut self, id: u64, deadline: Option<u64>) {
        self.due.remove(&id);
        if let Some(at) = deadline {
            self.saved.insert(id);
            self.reminders.insert(id, at);
        } else {
            self.reminders.remove(&id);
        }
    }

    pub(in crate::ui) fn tick_reminders(&mut self, time: u64, next: &mut Option<u64>) -> bool {
        let mut changed = false;
        for (&id, &when) in &self.reminders {
            if when <= time {
                changed |= self.due.insert(id);
            } else {
                self.due.remove(&id);
                *next = Some(next.unwrap_or(when).min(when));
            }
        }
        changed
    }

    pub(in crate::ui) fn pin(&mut self, id: u64) {
        if self.pinned.contains(&id) {
            self.pinned.retain(|k| *k != id)
        } else {
            self.pinned.push(id);
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::ui) enum Filter {
    #[default]
    All,
    Saved,
    Pinned,
    Mentions,
    Files,
    Topic(u64),
}

pub(in crate::ui) use super::query::Query;

pub(in crate::ui) fn folded(s: &str) -> String {
    let key = search_key(s);
    if key.is_empty() {
        s.trim().to_lowercase()
    } else {
        key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u64, text: &str) -> Chat {
        Chat {
            id,
            author: 7,
            profile: Profile {
                name: "João Lima".into(),
                avatar: 0,
            },
            time: 1735761600000,
            text: text.into(),
            edited: false,
            reactions: vec![],
            pinned: false,
        }
    }

    #[test]
    fn server_search_shows_a_late_match_without_revealing_earlier_spoilers() {
        let m = row(
            8,
            &format!("||segredo||\n{} **atenção** ao mapa", "⛵ ".repeat(200)),
        );
        let excerpt = Query::server("atencao").excerpt(&m);
        assert!(excerpt.starts_with('…'));
        assert!(excerpt.contains("atenção ao mapa"));
        assert!(!excerpt.contains("segredo"));
        assert!(!Query::server("segredo").excerpt(&m).contains("segredo"));
    }

    #[test]
    fn exported_message_hides_file_descriptors_spoilers_and_private_names() {
        let file = peer_rooms::attachment::File::new("Secret.jpg".into(), vec![1, 2, 3]).unwrap();
        let mut info = file.info().clone();
        info.spoiler = true;
        let m = row(1, &info.message("ok ||hidden||"));
        assert_eq!(readable(&m, false), "ok ••••\n📎 ••••");
        assert_eq!(readable(&m, true), "ok hidden\n📎 Secret.jpg");
        let mut marks = Marks::default();
        marks
            .revealed
            .entry(m.id)
            .or_default()
            .insert(Part::Text(3));
        assert_eq!(readable(&m, marks.disclosure(m.id)), "ok hidden\n📎 ••••");
        assert!(!marks.file_revealed(m.id));
        marks.revealed.remove(&m.id);
        marks.revealed.entry(m.id).or_default().insert(Part::File);
        assert_eq!(
            readable(&m, marks.disclosure(m.id)),
            "ok ••••\n📎 Secret.jpg"
        );
        assert!(marks.file_revealed(m.id));
        let name_only = row(2, &info.message(""));
        assert!(!short_text(&name_only).contains("Secret"));
        info.spoiler = false;
        assert_eq!(readable(&row(3, &info.message("")), false), "📎 Secret.jpg");
    }

    #[test]
    fn expiry_respects_indefinite_and_topic_mutes() {
        let mut m = Marks {
            muted: true,
            ..Marks::default()
        };
        m.muted_topics.insert(1);
        assert!(!m.expire_mute(u64::MAX));
        m.mute_until = 2048;
        assert!(!m.expire_mute(2047));
        assert!(!m.incoming(2, None));
        assert!(m.expire_mute(2048));
        assert!(!m.expire_mute(2049));
        assert!(m.incoming(2, None));
        assert!(!m.incoming(3, Some(1)));
        assert!(m.incoming(4, Some(2)));
        m.remove(1);
        assert!(m.muted_topics.is_empty());
        assert_eq!(m.pending, [(2, None), (4, Some(2))]);
    }
    #[test]
    fn reading_a_topic_preserves_other_unread_messages_and_manual_markers() {
        let mut marks = Marks::default();
        assert!(marks.incoming(2, Some(1)));
        assert!(marks.incoming(3, None));
        assert!(marks.incoming(4, Some(1)));
        assert!(marks.incoming(6, Some(5)));
        assert!(!marks.incoming(4, Some(1)));
        assert_eq!(marks.activity.len(), 2);
        assert!(marks.seen(Some(1)));
        assert_eq!(marks.pending, [(3, None), (6, Some(5))]);
        assert_eq!(marks.unread, Some(3));
        marks.manual_unread = true;
        assert!(!marks.seen(None));
        marks.remove(3);
        assert_eq!(marks.unread, Some(6));
        assert!(!marks.manual_unread);
        marks.remove(5);
        assert!(marks.activity.is_empty());
        assert!(marks.seen(None));
        assert!(marks.pending.is_empty());
        marks.clear();
        marks.muted = true;
        assert!(!marks.incoming(8, None));
    }
    #[test]
    fn implicit_and_manual_reads_are_scoped_to_the_visible_timeline() {
        let mut m = Marks::default();
        m.incoming(3, Some(1));
        m.incoming(4, None);
        m.incoming(5, Some(2));
        assert!(m.seen(None));
        assert_eq!(m.pending, [(3, Some(1)), (5, Some(2))]);
        m.mark(4, None);
        assert_eq!(m.pending, [(4, None), (3, Some(1)), (5, Some(2))]);
        assert!(!m.seen(None));
        assert!(m.seen(Some(1)));
        assert_eq!(m.pending, [(4, None), (5, Some(2))]);
        m.mark(5, Some(2));
        assert!(m.seen(None));
        assert_eq!(m.pending, [(5, Some(2))]);
        assert!(m.manual_unread);
        assert_eq!(m.unread, Some(5));
    }
    #[test]
    fn references_are_local_and_malformed_markers_remain_plain_text() {
        for r in [
            Reference::Reply(9, true),
            Reference::Reply(u64::MAX, false),
            Reference::Thread(80),
            Reference::TopicReply(1, 2, true),
            Reference::TopicReply(3, 4, false),
        ] {
            let input = r.header() + "测试 👩‍💻";
            assert_eq!(split(&input), (Some(r), "测试 👩‍💻"));
        }
        for input in [
            "↪ manga://reply/0000000000000000\nfoo",
            "↪ manga://thread/123\nfoo",
            "↪ manga://unknown/cccccccccccccccc\nfoo",
            "plain\n↪ manga://reply/0000000000000001\nfoo",
        ] {
            assert_eq!(split(input), (None, input));
        }
    }

    #[test]
    fn revealing_one_answer_does_not_reveal_other_choices_or_the_question() {
        let p = Poll {
            question: "||secret||",
            options: vec!["||first||", "||second||"],
            multiple: false,
            closes: 0,
        };
        let m = row(9, &p.encode());
        let mut marks = Marks::default();
        marks
            .revealed
            .entry(m.id)
            .or_default()
            .insert(Part::Answer(BALLOT[1].1));
        let copy = readable(&m, marks.disclosure(m.id));
        assert!(copy.contains("second"));
        assert_eq!(copy.matches("••••").count(), 2);
        assert!(!copy.contains("first") && !copy.contains("secret"));
    }

    #[test]
    fn polls_round_trip_the_six_existing_reaction_slots() {
        let p = Poll {
            question: "Quando?",
            options: vec!["Hoje", "明日", "Outro dia"],
            multiple: false,
            closes: 70,
        };
        assert_eq!(Poll::parse(&p.encode()), Some(p.clone()));
        assert!(!p.open(70));
        assert!(p.open(69));
        assert!(Poll::parse(&p.encode().replace("👍 明日", "👍 Hoje")).is_none());
    }

    #[test]
    fn search_skips_concealed_terms_names_links_and_poll_options_in_both_scopes() {
        let mut file = peer_rooms::attachment::File::new("secret123.jpg".into(), vec![7]).unwrap();
        file.set_spoiler(true);
        let text = file
            .info()
            .message("🚀 Viagem ||https://secret.invalid/13.png||");
        let m = row(2, &text);
        let mut marks = Marks::default();
        marks.revealed.entry(2).or_default().insert(Part::File);
        let matches = |m: &Chat, s: &str| {
            let local = Query::parse(s).matches(m, 7, "Ana", &marks);
            assert_eq!(local, Query::server(s).matches(m, 7, "Ana", &marks));
            local
        };
        assert!(matches(&m, "viagem has:spoiler has:file -secret"));
        for term in ["has:image", "secret", "secret123", "has:link"] {
            assert!(!matches(&m, term), "{term}");
        }
        let m = row(
            3,
            "`https://example.org/c.gif` [Trilha](https://example.org/b.JpG?q=42) ||caminho||",
        );
        assert!(matches(&m, "has:link has:image -has:gif Trilha -caminho"));
        assert!(!matches(&m, "caminho"));
        let code = row(4, "`https://example.org/c.gif`");
        assert!(matches(&code, "has:code -has:link -has:gif"));
        let poll = Poll {
            question: "Cor?",
            options: vec!["||Rosa||", "Verde"],
            multiple: false,
            closes: 0,
        };
        let m = row(5, &poll.encode());
        assert!(matches(&m, "has:poll Verde -Rosa"));
        assert!(!matches(&m, "Rosa"));
    }

    #[test]
    fn channel_filters_keep_dates_and_quoted_names() {
        let q = Query::server("on:2026-02-01 in:#Sala em:\"Café da tarde\"");
        assert_eq!(q.active("em:2026-2-1"), Some(false));
        assert!(q.includes("Sala de jogos"));
        assert!(q.includes("CAFE DA TARDE"));
        assert!(!q.includes("Outros"));
        assert!(Query::parse("in:#anotacao").includes("Other"));
    }

    #[test]
    fn accented_authors_phrases_filters_and_exclusions() {
        let m = row(1, "**Edição** da reunião @Ana https://example.org/📷");
        let ok = |s| Query::parse(s).matches(&m, 7, "Ana", &Marks::default());
        assert!(ok("de:\"joao lima\" \"edicao da\" has:link -outro"));
        assert!(ok("from:me mentions:me reunião 📷"));
        assert!(!ok("de:Adriano"));
        assert!(!ok("tem:reação"));
        assert!(!ok("before:2023-12-31"));
        assert!(ok("depois:2023-12-31"));
        assert!(mentions("oi! @Ana,", "Ana", 3));
        assert!(!mentions("nome@ana.com @anabela", "ana", 3));
    }

    #[test]
    fn typed_and_visual_search_share_negation_aliases_and_dates() {
        let m = row(
            3,
            "**Edição** da reunião @Ana <@88> https://example.org/a.gif",
        );
        let mut marks = Marks::default();
        marks.pending.push((3, None));
        marks.reminders.insert(3, 123);
        let ok = |s| Query::parse(s).matches(&m, 7, "Ana", &marks);
        assert!(ok(
            "tem:lembrete tem:não-lida tem:imagem -tem:arquivo -de:Pedro"
        ));
        assert!(!ok("-has:link"));
        assert!(!ok("-de:\"joao lima\""));
        assert!(ok("de:Ana de:Joao -de:Lucas"));
        assert!(!ok("de:Ana de:Joao -de:eu"));
        assert!(!ok("-mentions:me"));
        assert!(ok("from:<@7> mentions:<@88>"));
        assert!(!ok("from:<@8>"));
        assert!(!ok("-menciona:<@88>"));
        assert!(!ok("-\"edicao da\""));
        assert!(ok("-\"has:link\""));
        assert!(!Query::server("in:ca -in:casa").includes("Casa dos jogos"));
        let q = "\"Edição da\" de:\"João Lima\" tem:link";
        let next = Query::toggle(q, "has:link", true).unwrap();
        assert_eq!(next, "\"Edição da\" de:\"João Lima\" -has:link ");
        assert!(!ok(&next));
        assert!(ok(&Query::toggle(&next, "tem:link", true).unwrap()));
        let date = "after:2020-01-01 antes:2028-03-16";
        assert_eq!(
            Query::toggle(date, "on:2023-02-03", false).unwrap(),
            "on:2023-02-03 "
        );
        assert_eq!(
            Query::toggle(date, "before:2025-02-03", false).unwrap(),
            "after:2020-01-01 before:2025-02-03 "
        );
        assert!(Query::toggle(&"a".repeat(query::MAX), "has:poll", false).is_none());
    }

    #[test]
    fn personal_deadlines_survive_reading_and_finish_without_losing_bookmarks() {
        let mut marks = Marks {
            muted: true,
            ..Default::default()
        };
        marks.set_reminder(1, Some(10));
        marks.set_reminder(2, Some(20));
        let mut next = Some(30);
        assert!(!marks.tick_reminders(9, &mut next));
        assert_eq!(next, Some(10));
        next = None;
        assert!(marks.tick_reminders(10, &mut next));
        assert_eq!(next, Some(20));
        assert!(!marks.tick_reminders(11, &mut next));
        assert!(marks.pending.is_empty());
        marks.clear();
        assert!(marks.due.contains(&1));
        marks.set_reminder(1, Some(40));
        assert!(marks.due.is_empty());
        assert!(marks.tick_reminders(20, &mut None));
        marks.set_reminder(2, None);
        assert!(marks.saved.contains(&2) && marks.due.is_empty());
        assert!(marks.tick_reminders(40, &mut None));
        marks.save(1);
        assert!(marks.due.is_empty() && marks.reminders.is_empty());
        marks.set_reminder(3, Some(1));
        marks.set_reminder(4, Some(1));
        assert!(marks.tick_reminders(40, &mut None));
        marks.remove(3);
        assert_eq!(marks.due.len(), 1);
        marks.prune(&[row(2, "kept")]);
        assert!(marks.due.is_empty() && marks.reminders.is_empty());
        assert_eq!(marks.saved.len(), 1);
    }

    #[test]
    fn removing_a_bookmark_keeps_the_topic_muted() {
        let mut marks = Marks::default();
        marks.muted_topics.insert(12);
        marks.save(12);
        marks.reminders.insert(12, 20);
        marks.save(12);
        assert!(marks.saved.is_empty() && marks.reminders.is_empty());
        assert!(!marks.incoming(18, Some(12)));
        assert!(marks.pending.is_empty());
        marks.remove(12);
        assert!(marks.muted_topics.is_empty());
    }

    #[test]
    fn delete_removes_all_local_marks_and_spoilers_stay_hidden_in_previews() {
        let mut marks = Marks::default();
        marks.pin(1);
        marks.save(2);
        marks.reminders.insert(2, 99);
        marks.revealed.entry(2).or_default().insert(Part::File);
        marks.unread = Some(2);
        let m = row(1, "test ||hidden|| and ||not closed");
        marks.prune(std::slice::from_ref(&m));
        assert_eq!(marks.pinned, [1]);
        assert!(
            marks.saved.is_empty()
                && marks.reminders.is_empty()
                && marks.revealed.is_empty()
                && marks.unread.is_none()
        );
        assert_eq!(short_text(&m), "test •••• and ••••");
        assert_eq!(
            short_text(&row(4, "**olá** ||privado\nem outra linha||!")),
            "olá ••••!"
        );
        assert_eq!(short_text(&row(5, "`a || b` ||secret||")), "a || b ••••");
        assert_eq!(short_text(&row(6, "`a || b` ||secret")), "a || b ••••");
        assert!(valid(&"📷".repeat(1500)));
        assert!(!valid(&"a".repeat(1501)));
        assert!(!valid(&"x\n".repeat(17)));
    }
}
