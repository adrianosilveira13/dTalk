//! Local interpretations of ordinary chat text. References are scoped
//! to the containing conversation, never an authorization to read another.
use super::Id;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reference {
    Reply(u64, bool),
    Thread(u64),
    TopicReply(u64, u64, bool),
}

impl Reference {
    pub fn id(self) -> u64 {
        match self {
            Self::Reply(id, _) | Self::Thread(id) | Self::TopicReply(_, id, _) => id,
        }
    }

    pub fn topic(self) -> Option<u64> {
        match self {
            Self::Thread(id) | Self::TopicReply(id, ..) => Some(id),
            Self::Reply(..) => None,
        }
    }
    pub fn ping(self) -> Option<u64> {
        match self {
            Self::TopicReply(_, id, true) | Self::Reply(id, true) => Some(id),
            _ => None,
        }
    }
    pub fn header(self) -> String {
        let kind = match self {
            Self::Reply(_, true) => "reply",
            Self::Reply(_, false) => "quiet",
            Self::Thread(_) => "thread",
            Self::TopicReply(root, id, on) => {
                return format!(
                    "↪ manga://thread/{root:016x}/{}/{id:016x}\n",
                    if on { "reply" } else { "quiet" }
                );
            }
        };
        format!("↪ manga://{kind}/{:016x}\n", self.id())
    }

    pub fn parse(text: &str) -> Option<(Self, &str)> {
        let (header, body) = text.strip_prefix("↪ manga://")?.split_once('\n')?;
        let (kind, hex) = header.split_once('/')?;
        if kind == "thread"
            && let Some((root, tail)) = hex.split_once('/')
        {
            let root = parse_id(root)?;
            let (reply, target) = tail.split_once('/')?;
            let ping = match reply {
                "reply" => true,
                "quiet" => false,
                _ => return None,
            };
            return (!body.trim().is_empty())
                .then_some((Self::TopicReply(root, parse_id(target)?, ping), body));
        }
        let id = parse_id(hex)?;
        if body.trim().is_empty() {
            return None;
        }
        let reference = match kind {
            "reply" => Self::Reply(id, true),
            "quiet" => Self::Reply(id, false),
            "thread" => Self::Thread(id),
            _ => return None,
        };
        Some((reference, body))
    }
}

pub fn parse_id(hex: &str) -> Option<u64> {
    if hex.len() != 16 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(hex, 16).ok().filter(|id| *id != 0)
}

pub const SILENT: &str = "@silent";

/// Only a leading token after reply and silent prefixes can address a
/// channel. The receiver must also authenticate the channel owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Audience {
    Everyone,
    Here,
}
impl Audience {
    pub fn token(self) -> &'static str {
        match self {
            Self::Everyone => "@everyone",
            Self::Here => "@here",
        }
    }
    pub fn parse(body: &str) -> Option<Self> {
        [Self::Everyone, Self::Here].into_iter().find(|tag| {
            body.strip_prefix(tag.token()).is_some_and(|tail| {
                tail.chars()
                    .next()
                    .is_none_or(|c| c.is_whitespace() || ",:!?;".contains(c))
            })
        })
    }
    pub fn includes(self, away: bool) -> bool {
        self == Self::Everyone || !away
    }
}

/// Only a leading, complete directive after the optional reference counts.
/// A captionless file uses a newline instead of a space before its marker.
pub fn contents(text: &str) -> (Option<Reference>, bool, &str) {
    let (reference, body) =
        Reference::parse(text).map_or((None, text), |(r, body)| (Some(r), body));
    if let Some(payload) = body
        .strip_prefix(SILENT)
        .and_then(|s| s.strip_prefix([' ', '\n']))
        .filter(|s| !s.trim().is_empty())
    {
        (reference, true, payload)
    } else {
        (reference, false, body)
    }
}

pub fn split(text: &str) -> (Option<Reference>, &str) {
    let (reference, _, body) = contents(text);
    (reference, body)
}

/// Name spans are measured in the original string. Unicode case mapping can
/// change both the byte length and the number of characters.
pub fn name_span(text: &str, name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    let mut expected = name.chars().flat_map(char::to_lowercase).peekable();
    for (at, c) in text.char_indices() {
        for lower in c.to_lowercase() {
            if expected.next() != Some(lower) {
                return None;
            }
        }
        if expected.peek().is_none() {
            let end = at + c.len_utf8();
            return text[end..]
                .chars()
                .next()
                .is_none_or(boundary)
                .then_some(end);
        }
    }
    None
}

fn boundary(c: char) -> bool {
    !c.is_alphanumeric() && c != '_'
}

/// Extract the label and destination of an inline web link. Match balanced
/// parentheses in a path so the renderer and mention scanner agree on where
/// the label and its literal URL end. The UI validates the URL separately.
pub fn labeled_link(s: &str) -> Option<(&str, &str)> {
    let (label, dest) = s.strip_prefix('[')?.split_once("](")?;
    if label.trim().is_empty()
        || label.contains(['[', ']', '\n', '\r', '|', '`'])
        || !(dest.starts_with("https://") || dest.starts_with("http://"))
    {
        return None;
    }
    let mut depth = 0;
    for (at, c) in dest.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some((label, &dest[..at])),
            ')' => depth -= 1,
            '<' | '>' | '|' | '`' => return None,
            c if c.is_whitespace() || c.is_control() => return None,
            _ => {}
        }
    }
    None
}

/// Ignore the portions of rich text that are presented as literals or
/// external links. This is also used by the headless notification path.
fn literal_len(s: &str) -> Option<usize> {
    if let Some(escaped) = s.strip_prefix('\\')
        && escaped.starts_with(|c: char| c.is_ascii_punctuation())
    {
        return Some(2);
    }
    if s.starts_with('`') {
        for marker in ["```", "``", "`"] {
            if let Some(remaining) = s.strip_prefix(marker)
                && let Some((inside, _)) = remaining.split_once(marker)
                && (!inside.trim().is_empty())
                && (marker == "```" || !inside.contains('\n'))
            {
                return Some(inside.len() + 2 * marker.len());
            }
        }
    }
    if let Some((label, url)) = labeled_link(s) {
        return Some(label.len() + url.len() + 4);
    }
    if s.starts_with("https://") || s.starts_with("http://") {
        return Some(
            s.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '|' | '`'))
                .unwrap_or(s.len()),
        );
    }
    None
}

pub fn mentions(text: &str, name: &str, user: Id) -> bool {
    if !text.contains('@') || (user == 0 && name.is_empty()) {
        return false;
    }
    let mut at = 0;
    while at < text.len() {
        let tail = &text[at..];
        if at == 0 || text.as_bytes()[at - 1] == b'\n' {
            if tail.starts_with(">>> ") {
                return false;
            }
            if tail.starts_with("> ") || at == 0 && tail.starts_with("↪ ") && tail.contains("\n> ")
            {
                at += tail.find('\n').unwrap_or(tail.len());
                continue;
            }
        }
        if let Some(n) = literal_len(tail) {
            at += n;
            continue;
        }
        let c = tail.chars().next().unwrap();
        if matches!(c, '<' | '@') && text[..at].chars().next_back().is_none_or(boundary) {
            if let Some(raw) = tail.strip_prefix("<@")
                && let Some((id, _)) = raw.split_once('>')
                && id.bytes().all(|b| b.is_ascii_digit())
                && let Ok(id_value) = id.parse::<Id>()
            {
                if user != 0 && id_value == user {
                    return true;
                }
                at += 3 + id.len();
                continue;
            }
            if c == '@' && name_span(&tail[1..], name).is_some() {
                return true;
            }
        }
        at += c.len_utf8();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audience_requires_a_leading_complete_token_outside_quoted_or_example_text() {
        assert_eq!(
            Audience::parse("@everyone, agora"),
            Some(Audience::Everyone)
        );
        assert_eq!(Audience::parse("@here\nolá!"), Some(Audience::Here));
        assert!(Audience::Everyone.includes(true));
        assert!(Audience::Here.includes(false));
        assert!(!Audience::Here.includes(true));
        for quoted in [
            "olá @here",
            "> @everyone",
            "`@here`",
            "@here.png",
            "@everyone_2",
            "||@everyone||",
            "\\@here",
            "@here@example.com",
            "📎 @everyone",
        ] {
            assert_eq!(Audience::parse(quoted), None);
        }
        let s = Reference::Reply(2, false).header() + "@silent @here oi";
        let (_, silent, text) = contents(&s);
        assert!(silent);
        assert_eq!(Audience::parse(text), Some(Audience::Here));
    }
    #[test]
    fn only_a_full_leading_silent_directive_suppresses_alerts() {
        let reply = Reference::TopicReply(13, 91, true);
        let msg = reply.header() + "@silent Te vejo às 21h";
        assert_eq!(contents(&msg), (Some(reply), true, "Te vejo às 21h"));
        assert_eq!(split(&msg), (Some(reply), "Te vejo às 21h"));
        assert_eq!(
            contents("@silent\n📎 clip.mp4"),
            (None, true, "📎 clip.mp4")
        );
        for body in [
            "@silent",
            "@silent  ",
            "@silently today",
            "Hi @silent",
            "`@silent later`",
            "> @silent mail",
            r"\@silent hi",
        ] {
            assert_eq!(contents(body), (None, false, body));
        }
    }
    #[test]
    fn name_boundaries_handle_utf8_and_case_expansion() {
        assert_eq!(name_span("Kai!", "Kai"), Some(3));
        assert_eq!(name_span("Kai.", "kai"), Some(5));
        assert_eq!(name_span("İvo ❤️", "i\u{307}vo"), Some(4));
        assert_eq!(name_span("İvo", "i"), None);
        assert_eq!(name_span("Alexandra", "alex"), None);
        assert_eq!(name_span("Alex_2", "alex"), None);
        assert_eq!(name_span("Alex", ""), None);
    }
    #[test]
    fn literal_mentions_never_notify() {
        for example in [
            "@Alexander @alex_3",
            "foo@alex.io",
            "name_@alex",
            r"\@Alex",
            r"\<@7>",
            "`@Alex`",
            "``@Alex ` <@7>``",
            "```js\n@Alex\n<@7>\n```",
            "`<@7>`",
            "https://example.org/@alex",
            "[@Alex](https://example.org/@alex)",
            "[Nome @Alex](https://example.org/wiki/partida_(a)/@alex)",
            "<https://example.org/wiki/partida_(a)/@alex>",
            "> @Alex",
            "↪ @Alex\n> @Alex\n> <@7>",
            ">>>> more\n>>> ignore\n@Alex",
            "x<@7>",
            "<@77>",
            "<@0>",
        ] {
            assert!(!mentions(example, "Alex", 7), "{example}");
        }
        for example in [
            "<@7>",
            "**@Alex**, vem",
            "🪐 @ALEX!",
            "↪ Nina\n> hello\n<@7>",
            "> @Alex\n@Alex",
            "`@Alex` <@7>",
            "```txt\n@Alex\n```\n@Alex",
            r"\\@Alex",
            "https://example.org/@alex @Alex",
            "||@Alex||",
        ] {
            assert!(mentions(example, "Alex", 7), "{example}");
        }
        assert!(mentions("@José da Silva, oi", "JOSÉ DA SILVA", 4));
        assert!(!mentions("abc <@37>", "37", 4));
    }
}
