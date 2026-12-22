//! Only interface literals and known diagnostic messages pass through the
//! catalogue. Never translate arbitrary chat, profiles, filenames or clipboard data.
use std::{
    collections::HashMap,
    fmt::{Display, Write},
    sync::{
        OnceLock,
        atomic::{AtomicU8, Ordering},
    },
};

pub const CODES: [&str; 6] = ["pt-BR", "en", "es", "fr", "zh-Hans", "ja"];
pub const NAMES: [&str; 6] = [
    "Português (Brasil)",
    "English",
    "Español",
    "Français",
    "简体中文",
    "日本語",
];
pub const CATALOGS: &[&str] = &[
    include_str!("../assets/locale/desktop.tsv"),
    include_str!("../assets/locale/settings.tsv"),
    include_str!("../assets/locale/library.tsv"),
    include_str!("../assets/locale/shell.tsv"),
    include_str!("../assets/locale/privacy.tsv"),
    include_str!("../assets/locale/extra.tsv"),
    include_str!("../assets/locale/platform.tsv"),
    include_str!("../assets/locale/network.tsv"),
    include_str!("../assets/locale/other.tsv"),
    include_str!("../assets/locale/guide.tsv"),
    include_str!("../assets/locale/chat.tsv"),
    include_str!("../assets/locale/hub.tsv"),
    include_str!("../assets/locale/packages.tsv"),
];

static ACTIVE: AtomicU8 = AtomicU8::new(0);
type Rows = HashMap<&'static str, [&'static str; 6]>;
static DICT: OnceLock<Rows> = OnceLock::new();

pub fn parse(name: &str) -> Option<u8> {
    let language = name.trim().split(['-', '_', '.', '@']).next()?;
    CODES
        .iter()
        .position(|id| {
            id.split('-')
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case(language))
        })
        .map(|n| n as u8)
}
pub fn system() -> u8 {
    static AUTO: OnceLock<u8> = OnceLock::new();
    *AUTO.get_or_init(|| {
        #[cfg(windows)]
        {
            let mut name = [0u16; 85];
            // SAFETY: length is in UTF-16 code units, including the terminator.
            let n = unsafe {
                windows_sys::Win32::Globalization::GetUserDefaultLocaleName(
                    name.as_mut_ptr(),
                    name.len() as i32,
                )
            };
            if n > 1
                && let Some(lang) = parse(&String::from_utf16_lossy(&name[..n as usize - 1]))
            {
                return lang;
            }
        }
        #[cfg(target_os = "macos")]
        {
            unsafe extern "C" {
                fn mg_language(dest: *mut u8, count: usize) -> bool;
            }
            let mut name = [0u8; 96];
            // Finder does not always set LANG. Use the preferred language
            // unless a language was explicitly saved in the profile.
            if unsafe { mg_language(name.as_mut_ptr(), name.len()) }
                && let Ok(value) = std::ffi::CStr::from_bytes_until_nul(&name)
                && let Ok(value) = value.to_str()
                && let Some(lang) = parse(value)
            {
                return lang;
            }
        }
        for key in ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"] {
            if let Ok(value) = std::env::var(key)
                && !value.is_empty()
            {
                return value.split(':').find_map(parse).unwrap_or(1);
            }
        }
        1
    })
}
pub fn language() -> u8 {
    ACTIVE.load(Ordering::Relaxed)
}
pub fn activate(preferred: Option<u8>) -> u8 {
    let lang = preferred
        .filter(|i| usize::from(*i) < CODES.len())
        .unwrap_or_else(system);
    ACTIVE.store(lang, Ordering::Relaxed);
    lang
}

fn dictionary() -> &'static Rows {
    DICT.get_or_init(|| {
        let mut rows = HashMap::new();
        for catalog in CATALOGS {
            for line in catalog
                .lines()
                .filter(|s| !s.is_empty() && !s.starts_with("# "))
            {
                let mut cells = line.split('\t');
                let row = std::array::from_fn(|_| cells.next().unwrap_or_default());
                debug_assert!(
                    cells.next().is_none() && row.iter().all(|cell| !cell.is_empty()),
                    "Invalid row {}",
                    row[0]
                );
                let old = rows.insert(row[0], row);
                debug_assert!(old.is_none(), "Duplicate key {}", row[0]);
            }
        }
        rows
    })
}

fn lookup(key: &str, lang: u8) -> Option<&'static str> {
    dictionary()
        .get(key)
        .and_then(|texts| texts.get(usize::from(lang)))
        .copied()
        .filter(|s| !s.is_empty())
}
/// Resolve only a complete, known message. Never echo an untrusted diagnostic.
pub fn known_message(source: &str) -> Option<&'static str> {
    lookup(source, language())
}

pub fn tr(source: &str) -> &str {
    #[cfg(target_os = "macos")]
    let source = match source {
        "Servidores neste PC" => "Servidores neste Mac",
        "Salvo neste PC" => "Salvo neste Mac",
        "Atualizar servidores deste PC" => "Atualizar servidores deste Mac",
        "Buscar no chat   Ctrl+F" => "Buscar no chat   ⌘F",
        "Pesquisar   Ctrl+F" => "Pesquisar   ⌘F",
        "Buscar som ou categoria   Ctrl+F" => "Buscar som ou categoria   ⌘F",
        "Ctrl + F busca ajustes. F1 na janela principal mostra os demais atalhos." => {
            "⌘F busca ajustes. F1 na janela principal mostra os demais atalhos."
        }
        _ => source,
    };
    let lang = language();
    if lang == 0 {
        source
    } else {
        lookup(source, lang).unwrap_or(source)
    }
}

// Single pass, so even text resembling a placeholder cannot alter the template.
// Anonymous and named fields follow the order in the catalogue. Numeric
// slots can be repeated without re-evaluating their arguments.
pub fn interpolate(source: &str, args: &[&dyn Display]) -> String {
    let mut next = 0;
    let mut rest = tr(source);
    let mut out = String::with_capacity(rest.len() + 16);
    while let Some((left, right)) = rest.split_once('{') {
        out.push_str(left);
        if let Some((n, suffix)) = right.split_once('}')
            && let Some(value) = args.get(n.parse::<usize>().unwrap_or_else(|_| {
                let pos = next;
                next += 1;
                pos
            }))
        {
            write!(out, "{value}").expect("String writes cannot fail");
            rest = suffix;
        } else {
            out.push('{');
            rest = right;
        }
    }
    out.push_str(rest);
    out
}

fn singular_for(n: usize, lang: u8) -> bool {
    match lang {
        0 | 3 => n <= 1,
        4 | 5 => false,
        _ => n == 1,
    }
}

pub fn count(n: usize, one: &str, other: &str) -> String {
    let singular = singular_for(n, language());
    interpolate(if singular { one } else { other }, &[&n])
}

/// Use only with display numbers and fixed units. Protocol data, paths and
/// editable fields always keep their original bytes.
pub fn decimal(text: String) -> String {
    decimal_for(text, language())
}

fn decimal_for(text: String, lang: u8) -> String {
    if matches!(lang, 0 | 2 | 3) {
        text.replace('.', ",")
    } else {
        text
    }
}

pub fn report_time(day: i32, month: i32, hour: i32, minute: i32) -> String {
    local_stamp(day, month, hour, minute, language())
}

fn local_stamp(day: i32, month: i32, hour: i32, minute: i32, lang: u8) -> String {
    match lang {
        0 => format!("{day:02}/{month:02} às {hour:02}:{minute:02}"),
        1 => format!("{month:02}/{day:02} at {hour:02}:{minute:02}"),
        2 => format!("{day:02}/{month:02} a las {hour:02}:{minute:02}"),
        3 => format!("{day:02}/{month:02} à {hour:02}:{minute:02}"),
        4 | 5 => format!("{month}月{day}日 {hour:02}:{minute:02}"),
        _ => format!("{day:02}/{month:02} {hour:02}:{minute:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn operating_system_variants_use_the_right_catalogue() {
        for (s, index) in [
            ("pt_PT.UTF-8", 0),
            ("en-US", 1),
            ("es-419", 2),
            ("FR_fr", 3),
            ("zh-Hans-CN", 4),
            ("ja_JP.UTF-8", 5),
        ] {
            assert_eq!(parse(s), Some(index));
        }
        assert_eq!(parse("invented"), None);
        assert_eq!(lookup("Idioma", 5), Some("言語"));
        assert_eq!(lookup("Idioma", 55), None);
    }
    #[test]
    fn arguments_are_substituted_only_once() {
        assert_eq!(interpolate("{0} {1} {0}", &[&"{1}", &"A"]), "{1} A {1}");
        assert_eq!(
            interpolate("{peer} {} {}", &[&"{}", &"{peer}", &15]),
            "{} {peer} 15"
        );
    }
    #[test]
    fn dates_quantities_and_decimal_separators_follow_the_language() {
        for (lang, stamp) in [
            "23/05 às 08:09",
            "05/23 at 08:09",
            "23/05 a las 08:09",
            "23/05 à 08:09",
            "5月23日 08:09",
            "5月23日 08:09",
        ]
        .into_iter()
        .enumerate()
        {
            let lang = lang as u8;
            assert_eq!(local_stamp(23, 5, 8, 9, lang), stamp);
            let expected = if matches!(lang, 0 | 2 | 3) {
                "1,5 Mbps"
            } else {
                "1.5 Mbps"
            };
            assert_eq!(decimal_for("1.5 Mbps".into(), lang), expected);
            assert_eq!(singular_for(0, lang), matches!(lang, 0 | 3));
            assert_eq!(singular_for(1, lang), lang < 4);
            assert!(!singular_for(2, lang));
        }
    }

    #[test]
    fn only_known_diagnostics_are_exposed() {
        assert!(known_message("Fechar").is_some());
        assert!(known_message("user_name_A42 invalid private data").is_none());
    }

    #[test]
    fn every_locale_has_the_same_substitutions() {
        fn tokens(s: &str) -> Vec<&str> {
            s.split('{')
                .skip(1)
                .filter_map(|f| Some(f.split_once('}')?.0))
                .collect()
        }
        let mut seen = std::collections::HashSet::new();
        for file in CATALOGS {
            for line in file
                .lines()
                .filter(|l| !l.starts_with("# ") && !l.is_empty())
            {
                let columns: Vec<_> = line.split('\t').collect();
                assert_eq!(columns.len(), CODES.len(), "{}", columns[0]);
                assert!(
                    columns.iter().all(|v| !v.trim().is_empty()),
                    "{}",
                    columns[0]
                );
                assert!(seen.insert(columns[0]), "{}", columns[0]);
            }
        }
        for row in dictionary().values() {
            for entry in row {
                assert_eq!(tokens(row[0]), tokens(entry), "{}", row[0]);
            }
        }
    }
}
