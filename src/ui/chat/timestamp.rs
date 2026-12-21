//! Unix seconds in the message, local time only at the presentation edge.
//! A non-existent or ambiguous wall time must never silently change the instant.
use super::*;
use chrono::{DateTime, Datelike, Local, NaiveDateTime, TimeZone};
use moxim::i18n::{count, language};

fn local(seconds: i64) -> Option<DateTime<Local>> {
    (0..=253402300799).contains(&seconds).then_some(())?;
    Local
        .timestamp_opt(seconds, 0)
        .single()
        .filter(|d| d.year() <= 9999)
}

pub(super) fn deadline(ms: u64) -> Option<String> {
    if ms == 0 {
        return None;
    }
    local(i64::try_from(ms / 1000).ok()?).map(|t| display(t, "s", (now() / 1000) as i64))
}

pub(super) fn month(n: usize) -> &'static str {
    [
        tr("janeiro"),
        tr("fevereiro"),
        tr("março"),
        tr("abril"),
        tr("maio"),
        tr("junho"),
        tr("julho"),
        tr("agosto"),
        tr("setembro"),
        tr("outubro"),
        tr("novembro"),
        tr("dezembro"),
    ][n]
}
pub(super) fn weekday(n: usize) -> &'static str {
    [
        tr("segunda-feira"),
        tr("terça-feira"),
        tr("quarta-feira"),
        tr("quinta-feira"),
        tr("sexta-feira"),
        tr("sábado"),
        tr("domingo"),
    ][n]
}

fn relative(seconds: i64, current: i64) -> String {
    let delta = seconds.abs_diff(current);
    let span = if delta < 10 {
        return tr("agora").to_string();
    } else if delta < 60 {
        interpolate("{} s", &[&delta])
    } else if delta < 3600 {
        interpolate("{} min", &[&(delta / 60)])
    } else if delta < 86400 {
        interpolate("{} h", &[&(delta / 3600)])
    } else if delta < 365 * 86400 {
        count((delta / 86400) as usize, "{} dia", "{} dias")
    } else {
        count((delta / (365 * 86400)) as usize, "{} ano", "{} anos")
    };
    if seconds >= current {
        interpolate("em {}", &[&span])
    } else {
        interpolate("há {}", &[&span])
    }
}

fn display(time: DateTime<Local>, style: &str, current: i64) -> String {
    let year = time.year();
    let m = time.month();
    let day = time.day();
    let clock = time.format("%H:%M");
    let lang = language();
    let compact = || match lang {
        1 => format!("{m:02}/{day:02}/{year}"),
        4 | 5 => format!("{year}/{m:02}/{day:02}"),
        _ => format!("{day:02}/{m:02}/{year}"),
    };
    match style {
        "R" => relative(time.timestamp(), current),
        "t" => clock.to_string(),
        "T" => time.format("%H:%M:%S").to_string(),
        "d" => compact(),
        "s" => format!("{}  {clock}", compact()),
        "S" => format!("{}  {}", compact(), time.format("%H:%M:%S")),
        _ => {
            let month = month(time.month0() as usize);
            let mut long = match lang {
                1 => format!("{month} {day}, {year}"),
                3 => format!("{day} {month} {year}"),
                4 | 5 => format!("{year}年{m}月{day}日"),
                _ => format!("{day} de {month} de {year}"),
            };
            if style == "D" {
                return long;
            }
            if style == "F" {
                let week = weekday(time.weekday().num_days_from_monday() as usize);
                long = match lang {
                    3 => format!("{week} {long}"),
                    4 | 5 => format!("{long} ({week})"),
                    _ => format!("{week}, {long}"),
                };
            }
            format!("{long}  {clock}")
        }
    }
}

pub(super) fn parse(s: &str) -> Option<(usize, String, markup::Target)> {
    let tail = s.strip_prefix("<t:")?;
    let (expr, _) = tail.split_once('>')?;
    let (raw, style) = expr.split_once(':').unwrap_or((expr, "f"));
    if raw.is_empty()
        || raw.len() > 12
        || !raw.bytes().all(|c| c.is_ascii_digit())
        || !matches!(style, "t" | "T" | "d" | "D" | "f" | "F" | "s" | "S" | "R")
    {
        return None;
    }
    let seconds = raw.parse().ok()?;
    let time = local(seconds)?;
    let current = (now() / 1000) as i64;
    let title = format!(
        "{} · UTC{}",
        display(time, "F", current),
        time.format("%:z")
    );
    Some((
        expr.len() + 4,
        display(time, style, current),
        markup::Target::Time(seconds, title),
    ))
}

pub(in crate::ui) struct Form {
    message: Option<u64>,
    date: String,
    clock: String,
    format: usize,
    selected: Option<i64>,
    error: bool,
}

impl Form {
    pub(super) fn new(message: Option<u64>, at: Option<i64>) -> Self {
        let date = at
            .and_then(local)
            .unwrap_or_else(|| Local::now() + chrono::Duration::hours(1));
        Self {
            message,
            date: date.format("%Y-%m-%d").to_string(),
            clock: date.format("%H:%M").to_string(),
            format: 0,
            selected: at,
            error: false,
        }
    }
    pub(super) fn reminder(&self) -> bool {
        self.message.is_some()
    }
    fn moment(&self) -> Option<DateTime<Local>> {
        if let Some(at) = self.selected {
            return local(at);
        }
        let text = format!("{} {}", self.date.trim(), self.clock.trim());
        let input = NaiveDateTime::parse_from_str(&text, "%Y-%m-%d %H:%M").ok()?;
        let value = Local.from_local_datetime(&input).single()?;
        local(value.timestamp())
    }
    pub(super) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        let x = r.left();
        let w = r.width();
        let y = r.top() + 55.;
        if self
            .message
            .is_some_and(|id| !app.thread_messages().iter().any(|m| m.id == id))
        {
            return true;
        }
        strong(
            ui,
            pos2(x, y + 8.),
            tr("Data e hora locais"),
            14.,
            tones().fg,
        );
        let date = input(
            ui,
            rect(x, y + 25., w * 0.60, 38.),
            "stamp-date",
            &mut self.date,
            tr("AAAA-MM-DD"),
            10,
        );
        let clock = input(
            ui,
            rect(x + w * 0.60 + 9., y + 25., w * 0.40 - 9., 38.),
            "stamp-clock",
            &mut self.clock,
            "HH:MM",
            5,
        );
        if date.changed() || clock.changed() {
            self.error = false;
            self.selected = None;
        }
        let step = (w + 6.) / 3.;
        for (i, (minutes, title)) in [
            (30, tr("Em 30 minutos")),
            (60, tr("Em 1 hora")),
            (1440, tr("Em 24 horas")),
        ]
        .into_iter()
        .enumerate()
        {
            let area = rect(x + i as f32 * step, y + 73., step - 6., 32.);
            let hit = action(ui, area, ("stamp-delay", i));
            if i == 0 {
                #[cfg(debug_assertions)]
                qa::target("stamp-half-hour", area.center());
            }
            bg(
                ui,
                area,
                7,
                if hit.hovered() {
                    tones().over
                } else {
                    tones().field
                },
            );
            middle(
                ui,
                area.center(),
                &fit(ui, title, area.width() - 6., BOLD, 12.),
                BOLD,
                12.,
                accent_ink(),
            );
            if hit.clicked() {
                let at = Local::now() + chrono::Duration::minutes(minutes);
                self.date = at.format("%Y-%m-%d").to_string();
                self.clock = at.format("%H:%M").to_string();
                self.selected = None;
                self.error = false;
            }
        }
        if self.message.is_none() {
            crate::ui::dialogs::tabs(
                ui,
                rect(x, y + 115., w, 38.),
                "stamp-format",
                &[tr("Data e hora"), tr("Hora"), tr("Relativo")],
                &mut self.format,
            );
        }
        let mode = ["f", "t", "R"][self.format];
        let current = (now() / 1000) as i64;
        let top = if self.message.is_some() {
            y + 121.
        } else {
            y + 163.
        };
        let card = rect(x, top, w, 67.);
        let parsed = self.moment();
        bg(ui, card, 9, tones().field);
        let valid = parsed.is_some_and(|t| self.message.is_none() || t.timestamp() > current);
        if let Some(at) = parsed {
            let first = display(at, mode, current);
            middle(
                ui,
                card.center() - vec2(0., 11.),
                &fit(ui, &first, w - 18., BOLD, 14.),
                BOLD,
                14.,
                accent_ink(),
            );
            let local = format!("{} · UTC{}", display(at, "s", current), at.format("%:z"));
            middle(
                ui,
                card.center() + vec2(0., 12.),
                &local,
                NORMAL,
                12.,
                tones().sub,
            );
        } else {
            middle(
                ui,
                card.center(),
                tr("Confira a data e a hora."),
                BOLD,
                13.,
                CORAL,
            );
        }
        let message = if self.error || (self.message.is_some() && !valid) {
            if self.message.is_some() {
                tr("Escolha uma data e hora futuras.")
            } else {
                tr("Confira a data e a hora.")
            }
        } else if self.message.is_some() {
            tr("O Manga precisa estar aberto para avisar.")
        } else {
            tr("Cada pessoa verá o horário no próprio fuso.")
        };
        paragraph(
            ui,
            rect(x + 3., card.bottom() + 8., w - 6., 42.),
            message,
            12.5,
            if !valid { CORAL } else { tones().muted },
        );
        let title = if self.reminder() {
            tr("Salvar lembrete")
        } else {
            tr("Inserir horário")
        };
        if button(
            ui,
            rect(x, r.bottom() - 44., w, 39.),
            "stamp-submit",
            if self.reminder() { ic::BELL } else { ic::CLOCK },
            title,
            Btn::Main,
        ) || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
        {
            let Some(at) = parsed.filter(|_| valid) else {
                self.error = true;
                return false;
            };
            if let Some(id) = self.message {
                let thread = app.thread();
                let marks = app.chat_ui.marks.entry(thread).or_default();
                marks.set_reminder(id, Some(at.timestamp() as u64 * 1000));
                app.persist_chat(thread);
                app.notify(tr("Lembrete salvo para quando o servidor estiver aberto."));
            } else {
                app.insert_text(ui.ctx(), &format!("<t:{}:{mode}>", at.timestamp()));
            }
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognizes_only_valid_time_styles_and_uses_local_dates() {
        for code in ["t", "T", "d", "D", "f", "F", "s", "S", "R"] {
            let text = format!("<t:1797804000:{code}>");
            let (n, shown, _) = parse(&text).unwrap();
            assert_eq!(n, text.len());
            assert!(!shown.is_empty());
            if code == "t" {
                assert_eq!(shown, platform::formatted_time(1797804000000));
            }
        }
        for bad in [
            "<t:-1>",
            "<t:+1>",
            "<t:253402300800>",
            "<t:400:Q>",
            "<t:10:>",
            "<t:12:tt>",
            "<t:60",
            "<t:a>",
        ] {
            assert!(parse(bad).is_none());
        }
        assert_eq!(parse("<t:10>!").unwrap().0, 6);
        assert_ne!(relative(3600, 0), relative(0, 3600));
        let mut form = Form::new(None, None);
        form.date = "2028-02-29".into();
        form.clock = "19:36".into();
        assert_eq!(form.moment().unwrap().format("%H:%M").to_string(), "19:36");
        form.date = "2027-02-29".into();
        assert!(form.moment().is_none());
        form.clock = "24:03".into();
        assert!(form.moment().is_none());
    }
}
