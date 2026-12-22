//! The visual picker and the text field use the same tokens. Preserve quoted
//! phrases, accents and manually typed aliases when changing a different filter.
use super::{model::*, *};
use std::cell::OnceCell;
mod highlight;

pub(super) const MAX: usize = 320;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Has {
    Link,
    Image,
    Audio,
    Video,
    Gif,
    Sticker,
    File,
    Reaction,
    Poll,
    Reply,
    Code,
    Spoiler,
    Pin,
    Saved,
    Kept,
    Edited,
    Thread,
    Reminder,
    Unread,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum When {
    On,
    Before,
    After,
}

#[derive(Debug, PartialEq, Eq)]
enum Rule {
    From(String),
    Channel(String),
    Mention(String),
    Has(Has),
    Date(When, u32),
    Term(String),
}

#[derive(Default, Debug)]
pub(in crate::ui) struct Query {
    from: Vec<(bool, String)>,
    channels: Vec<(bool, String)>,
    rules: Vec<(bool, Rule)>,
}

fn date(s: &str) -> Option<u32> {
    let mut parts = s.split('-');
    let y = parts.next()?.parse::<u32>().ok()?;
    let m = parts.next()?.parse::<u32>().ok()?;
    let d = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some()
        || !(1970..=9999).contains(&y)
        || chrono::NaiveDate::from_ymd_opt(y as i32, m, d).is_none()
    {
        return None;
    }
    Some(y * 10000 + m * 100 + d)
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    let mut quote = false;
    let mut escaped = false;
    s.split(move |c: char| {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            quote = !quote;
        } else if c.is_whitespace() && !quote {
            return true;
        }
        false
    })
    .filter(|s| !s.is_empty())
}

fn unquote(s: &str) -> String {
    let mut text = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if matches!(chars.peek(), Some('"' | '\\')) => text.push(chars.next().unwrap()),
            '"' => (),
            _ => text.push(c),
        }
    }
    text
}

pub(super) fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
}

fn rule(raw: &str, global: bool) -> (bool, Rule) {
    let input = raw.to_lowercase();
    let (negative, part) = input
        .strip_prefix('-')
        .filter(|s| !s.is_empty())
        .map_or((false, input.as_str()), |s| (true, s));
    let literal = || Rule::Term(folded(&unquote(part)));
    let Some((tag, value)) = part.split_once(':') else {
        return (negative, literal());
    };
    let value = unquote(value);
    let value = value.trim();
    if value.is_empty() {
        return (negative, literal());
    }
    let test = match tag {
        "de" | "from" if !value.trim_start_matches('@').is_empty() => {
            let name = value.trim_start_matches('@');
            Rule::From(if user_id(name).is_some() {
                name.to_owned()
            } else {
                folded(name)
            })
        }
        "menciona" | "mentions" if !value.trim_start_matches('@').is_empty() => {
            Rule::Mention(value.trim_start_matches('@').to_string())
        }
        "antes" | "before" => date(value).map_or_else(literal, |d| Rule::Date(When::Before, d)),
        "depois" | "after" => date(value).map_or_else(literal, |d| Rule::Date(When::After, d)),
        "em" | "durante" | "on" | "during" if date(value).is_some() => {
            Rule::Date(When::On, date(value).unwrap())
        }
        "in" | "em" | "canal" if global && !value.trim_start_matches(['#', '@']).is_empty() => {
            Rule::Channel(folded(value.trim_start_matches(['#', '@'])))
        }
        "tem" | "has" | "is" | "é" => {
            let kind = match value {
                "link" | "url" => Some(Has::Link),
                "image" | "imagem" => Some(Has::Image),
                "audio" | "áudio" | "voz" | "voice" | "som" => Some(Has::Audio),
                "video" | "vídeo" => Some(Has::Video),
                "gif" => Some(Has::Gif),
                "sticker" | "figurinha" => Some(Has::Sticker),
                "arquivo" | "file" => Some(Has::File),
                "reaction" | "reação" | "reacao" => Some(Has::Reaction),
                "enquete" | "poll" => Some(Has::Poll),
                "reply" | "resposta" => Some(Has::Reply),
                "code" | "código" | "codigo" => Some(Has::Code),
                "spoiler" => Some(Has::Spoiler),
                "pinned" | "fixada" | "fixado" => Some(Has::Pin),
                "saved" | "salva" | "salvo" => Some(Has::Saved),
                "offline" | "local" => Some(Has::Kept),
                "edited" | "editada" | "editado" => Some(Has::Edited),
                "tópico" | "topico" | "thread" => Some(Has::Thread),
                "lembrete" | "reminder" => Some(Has::Reminder),
                "unread" | "não-lida" | "nao-lida" => Some(Has::Unread),
                _ => None,
            };
            kind.map_or_else(literal, Rule::Has)
        }
        _ => literal(),
    };
    (negative, test)
}

fn user_id(name: &str) -> Option<Uid> {
    name.strip_prefix("<@")?
        .strip_suffix('>')?
        .parse()
        .ok()
        .filter(|n| *n != 0)
}

fn any_included(list: &[(bool, String)], test: impl Fn(&str) -> bool) -> bool {
    let mut include = None;
    for (exclude, value) in list {
        if *exclude {
            if test(value) {
                return false;
            }
        } else if include != Some(true) {
            include = Some(test(value));
        }
    }
    include.unwrap_or(true)
}

impl Query {
    pub(in crate::ui) fn parse(s: &str) -> Self {
        Self::new(s, false)
    }
    pub(super) fn server(s: &str) -> Self {
        Self::new(s, true)
    }
    fn new(s: &str, global: bool) -> Self {
        let mut q = Self::default();
        for raw in words(s) {
            let (negative, condition) = rule(raw, global);
            match condition {
                Rule::From(name) => q.from.push((negative, name)),
                Rule::Channel(name) => q.channels.push((negative, name)),
                Rule::Term(ref word) if word.is_empty() => (),
                _ => q.rules.push((negative, condition)),
            }
        }
        q
    }

    pub(super) fn selected_date(&self) -> Option<(chrono::NaiveDate, usize)> {
        self.rules.iter().rev().find_map(|(neg, rule)| match rule {
            Rule::Date(kind, day) if !neg => {
                let date = chrono::NaiveDate::from_ymd_opt(
                    (day / 10_000) as i32,
                    day / 100 % 100,
                    day % 100,
                )?;
                let mode = match kind {
                    When::On => 0,
                    When::After => 1,
                    When::Before => 2,
                };
                Some((date, mode))
            }
            _ => None,
        })
    }

    pub(super) fn includes(&self, name: &str) -> bool {
        if self.channels.is_empty() {
            return true;
        }
        let key = folded(name);
        any_included(&self.channels, |n| key.contains(n))
    }

    // The picker only creates channel rules when global search is active.
    pub(super) fn active(&self, value: &str) -> Option<bool> {
        match rule(value, true).1 {
            Rule::From(author) => self
                .from
                .iter()
                .find(|(_, a)| *a == author)
                .map(|(n, _)| *n),
            Rule::Channel(channel) => self
                .channels
                .iter()
                .find(|(_, a)| *a == channel)
                .map(|(n, _)| *n),
            which => self
                .rules
                .iter()
                .find(|(_, r)| *r == which)
                .map(|(n, _)| *n),
        }
    }

    pub(super) fn toggle(s: &str, value: &str, exclude: bool) -> Option<String> {
        let chosen = rule(value, true).1;
        let mut add = true;
        let mut parts = vec![];
        for word in words(s) {
            let (negative, current) = rule(word, true);
            if chosen == current {
                add &= exclude != negative;
                continue;
            }
            if !exclude
                && !negative
                && let (Rule::Date(a, _), Rule::Date(b, _)) = (&chosen, &current)
                && (a == b || *a == When::On || *b == When::On)
            {
                continue;
            }
            parts.push(word);
        }
        let mut next = parts.join(" ");
        if add {
            if !next.is_empty() {
                next.push(' ');
            }
            if exclude {
                next.push('-');
            }
            next.push_str(value);
            next.push(' ');
        }
        (next.chars().count() <= MAX).then_some(next)
    }

    pub(in crate::ui) fn matches(&self, m: &Chat, me: Uid, name: &str, marks: &Marks) -> bool {
        if self.rules.is_empty() && self.from.is_empty() {
            return true;
        }
        let (reference, body) = split(&m.text);
        let author = OnceCell::new();
        if !any_included(&self.from, |n| match n {
            "me" | "eu" => m.author == me,
            _ => user_id(n).map_or_else(
                || author.get_or_init(|| folded(&m.profile.name)).contains(n),
                |id| m.author == id,
            ),
        }) {
            return false;
        }
        let private = peer_rooms::hub::PrivateFile::parse(body, m.id);
        let attachment = OnceCell::new();
        let file = || {
            attachment
                .get_or_init(|| peer_rooms::attachment::Info::parse(body))
                .as_ref()
        };
        let caption = || {
            if private.is_some() {
                ""
            } else {
                file().map_or(body, |(caption, _)| *caption)
            }
        };
        // Keep concealed text and filenames out of matching and excerpts.
        // Keep explicit mention filters consistent with notification rules.
        let searchable = OnceCell::new();
        let text = || -> &str {
            searchable
                .get_or_init(|| {
                    let raw = caption();
                    if raw.starts_with("📊 ") && Poll::parse(raw).is_some() {
                        std::borrow::Cow::Owned(readable(m, false))
                    } else {
                        markup::preview(raw, false)
                    }
                })
                .as_ref()
        };
        let visible_file = || file().filter(|(_, info)| !info.spoiler);
        let targets = OnceCell::new();
        let links = || targets.get_or_init(|| markup::Document::for_links(text()));
        let media = |extensions: &[&str]| {
            let matches = |name: &str| {
                name.rsplit_once('.')
                    .is_some_and(|(_, ext)| extensions.iter().any(|e| ext.eq_ignore_ascii_case(e)))
            };
            visible_file().is_some_and(|(_, info)| matches(&info.name))
                || links().has_media(matches)
        };
        let key = OnceCell::new();
        let lower = OnceCell::new();
        let day = OnceCell::new();
        self.rules.iter().all(|(negative, condition)| {
            let yes = match condition {
                Rule::Mention(n) => match n.as_str() {
                    "me" | "eu" => mentions(caption(), name, me),
                    _ => user_id(n).map_or_else(
                        || mentions(caption(), n, 0),
                        |id| mentions(caption(), "", id),
                    ),
                },
                Rule::Date(when, d) => {
                    let Some(day) = day.get_or_init(|| platform::day_number(m.time)) else {
                        return false;
                    };
                    match when {
                        When::Before => day < d,
                        When::After => day > d,
                        When::On => day == d,
                    }
                }
                Rule::Has(kind) => match kind {
                    Has::Link => links().has_link(),
                    Has::Image => media(&["png", "webp", "jpg", "jpeg", "gif"]),
                    Has::Audio => media(&["mp3", "wav", "opus", "ogg", "m4a", "flac", "aac"]),
                    Has::Video => media(&["mp4", "m4v", "webm", "mov", "mkv", "avi"]),
                    Has::Gif => media(&["gif"]),
                    Has::Sticker => {
                        stickers::split(text()).1.is_some()
                            || visible_file().is_some_and(|(_, f)| {
                                f.name == platform::peers::chat::album::STICKER
                            })
                    }
                    Has::File => private.is_some() || file().is_some(),
                    Has::Reaction => !m.reactions.is_empty(),
                    Has::Poll => Poll::parse(body).is_some(),
                    Has::Reply => matches!(
                        reference,
                        Some(Reference::Reply(..) | Reference::TopicReply(..))
                    ),
                    Has::Thread => reference.and_then(Reference::topic).is_some(),
                    Has::Code => text().contains('`'),
                    Has::Spoiler => body.contains("||"),
                    Has::Pin => m.pinned || marks.pinned.contains(&m.id),
                    Has::Saved => marks.saved.contains(&m.id),
                    Has::Kept => marks.kept.contains(&m.id),
                    Has::Edited => m.edited,
                    Has::Reminder => marks.reminders.contains_key(&m.id),
                    Has::Unread => marks.pending.iter().any(|&(id, _)| id == m.id),
                },
                Rule::Term(term) => {
                    key.get_or_init(|| {
                        format!(
                            "{} {} {}",
                            author.get_or_init(|| folded(&m.profile.name)),
                            folded(text()),
                            private.as_ref().map_or_else(
                                || visible_file()
                                    .map_or_else(String::new, |(_, f)| folded(&f.name)),
                                |f| folded(&f.title)
                            )
                        )
                    })
                    .contains(term)
                        || lower.get_or_init(|| text().to_lowercase()).contains(term)
                }
                Rule::From(_) | Rule::Channel(_) => unreachable!(),
            };
            yes != *negative
        })
    }
}
