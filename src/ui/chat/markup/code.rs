//! Present common code tokens with a bounded, non-executing highlighter.
//! Selection and the copy action both use the original characters.
use super::*;

pub(in crate::ui::chat) struct Block {
    pub span: Range<usize>,
    pub source: String,
    pub lang: String,
}

impl Block {
    pub(super) fn new(tag: &str, start: usize) -> Self {
        let lang = tag.trim().to_ascii_lowercase();
        Self {
            span: start..start,
            source: String::new(),
            lang,
        }
    }

    pub(super) fn line(&mut self, doc: &mut Document, line: &str, fmt: &TextFormat) {
        if doc.chars > self.span.start {
            self.source.push('\n');
        }
        self.source.push_str(line);
        self.span.end = doc.chars + line.chars().count();
        let prefix = match self.lang.as_str() {
            "py" | "python" | "sh" | "bash" | "zsh" | "rb" | "ruby" | "yaml" | "yml" | "toml" => {
                "#"
            }
            "sql" | "lua" => "--",
            "rs" | "rust" | "c" | "cpp" | "c++" | "cs" | "c#" | "go" | "js" | "ts" | "jsx"
            | "tsx" | "java" | "javascript" | "typescript" | "swift" | "kt" | "dart" | "php"
            | "json" => "//",
            _ => return doc.append(line, fmt, None),
        };
        let mut rest = line;
        while !rest.is_empty() {
            let (token, color) = token(rest, prefix);
            let mut format = fmt.clone();
            format.color = color;
            doc.append(token, &format, None);
            rest = &rest[token.len()..];
        }
    }
}

fn token<'a>(s: &'a str, comment: &str) -> (&'a str, Color32) {
    let first = s.chars().next().unwrap();
    if s.starts_with(comment) {
        return (s, tones().muted);
    }
    if matches!(first, '"' | '\'' | '`') {
        let mut escaped = false;
        let mut end = s.len();
        for (i, ch) in s.char_indices().skip(1) {
            if !escaped && ch == first {
                end = i + 1;
                break;
            }
            escaped = ch == '\\' && !escaped;
        }
        return (&s[..end], rgb(0x80e5bf));
    }
    if first.is_whitespace() {
        return (&s[..s.len() - s.trim_start().len()], tones().fg);
    }
    if !first.is_alphanumeric() && first != '_' {
        return (&s[..first.len_utf8()], tones().sub);
    }
    let word = s
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap();
    let color = if first.is_ascii_digit() {
        GOLD
    } else {
        match word.to_ascii_lowercase().as_str() {
            "false" | "true" | "null" | "nil" | "none" | "undefined" => GOLD,
            "as" | "async" | "await" | "and" | "break" | "case" | "class" | "const"
            | "continue" | "def" | "do" | "else" | "enum" | "export" | "fn" | "for" | "from"
            | "func" | "function" | "if" | "impl" | "import" | "in" | "interface" | "let"
            | "match" | "mod" | "mut" | "new" | "or" | "pub" | "public" | "private" | "return"
            | "self" | "select" | "static" | "struct" | "switch" | "throw" | "try" | "type"
            | "use" | "val" | "var" | "void" | "where" | "while" | "yield" => rgb(0xe8aaff),
            _ if s[word.len()..].starts_with(['(', '!']) => rgb(0x80d9ff),
            _ => tones().fg,
        }
    };
    (word, color)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn syntax_never_changes_the_source_or_splits_a_character() {
        for s in [
            "let x = \"Olá 🌕\\\"\"; // comentário",
            "x = 3.14\n",
            "🔥🔥⾉α = 'hi # test'",
            "'no end",
            "=",
            "# test",
        ] {
            let mut tail = s;
            let mut text = String::new();
            while !tail.is_empty() {
                let (chunk, _) = token(tail, "//");
                assert!(!chunk.is_empty());
                text.push_str(chunk);
                tail = &tail[chunk.len()..];
            }
            assert_eq!(text, s);
        }
    }
}
