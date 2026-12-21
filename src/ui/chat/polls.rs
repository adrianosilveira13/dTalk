//! Polls share the reaction model. This client enforces the voting controls
//! locally. Older clients may still send independent reactions.
use super::{model::*, *};
use crate::ui::dialogs::tabs;
use outgoing::Receipt;

const HOURS: [u64; 7] = [1, 4, 8, 24, 72, 168, 0];

pub(in crate::ui) struct Editor {
    pub(super) question: String,
    choices: Vec<String>,
    multiple: bool,
    duration: usize,
    focus: Option<usize>,
    pending: Option<Receipt>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            question: String::new(),
            choices: vec![String::new(); 2],
            multiple: false,
            duration: 3,
            focus: None,
            pending: None,
        }
    }
}

fn accepted(app: &mut App, ui: &mut Ui, r: Rect, pending: &mut Option<Receipt>) -> Option<bool> {
    match pending.as_ref()?.accepted(ui.ctx()) {
        Some(true) => Some(true),
        Some(false) => {
            app.failed_text();
            *pending = None;
            None
        }
        None => {
            middle(ui, r.center(), tr("Enviando…"), BOLD, 14., tones().sub);
            Some(false)
        }
    }
}

impl Editor {
    fn answers(&mut self, ui: &mut Ui, r: Rect, limit: usize) {
        let mut child = ui.new_child(UiBuilder::new().id_salt("poll-choices").max_rect(r));
        child.shrink_clip_rect(r);
        let mut remove = None;
        let count = self.choices.len();
        let focus = self.focus.take();
        ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(&mut child, |ui| {
                ui.spacing_mut().item_spacing.y = 6.;
                for (i, value) in self.choices.iter_mut().enumerate() {
                    let (row, _) =
                        ui.allocate_exact_size(vec2(r.width() - 10., 34.), Sense::hover());
                    draw_reaction(ui, row.left_center() + vec2(14., 0.), BALLOT[i].1, 19.);
                    let field = input(
                        ui,
                        row.with_min_x(row.left() + 33.)
                            .with_max_x(row.right() - 34.),
                        &format!("choice-{i}"),
                        value,
                        &interpolate("Opção {}", &[&(i + 1)]),
                        100,
                    );
                    if focus == Some(i) {
                        field.request_focus();
                        ui.scroll_to_rect(row.expand2(vec2(0., 40.)), None);
                    } else if field.gained_focus() {
                        ui.scroll_to_rect(row, None);
                    }
                    if count > 2
                        && icon_btn(
                            ui,
                            square(row.right_center() - vec2(15., 0.), 28.),
                            &format!("remove-{i}"),
                            ic::X,
                            tr("Remover opção"),
                            tones().muted,
                        )
                    {
                        remove = Some(i);
                    }
                }
                if count < limit {
                    let (area, _) =
                        ui.allocate_exact_size(vec2(r.width() - 10., 31.), Sense::hover());
                    if button(
                        ui,
                        rect(area.left() + 33., area.top(), 217., 31.),
                        "add-option",
                        ic::PLUS,
                        tr("Adicionar opção"),
                        Btn::Ghost,
                    ) {
                        self.focus = Some(count);
                        self.choices.push(String::new());
                    }
                }
            });
        if let Some(i) = remove {
            self.choices.remove(i);
            self.focus = Some(i.min(self.choices.len() - 1));
        }
    }
    pub(super) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        if let Some(done) = accepted(app, ui, r, &mut self.pending) {
            if done {
                if app.draft_key().topic.is_none() {
                    app.end_search();
                }
                app.scroll_to_latest();
            }
            return done;
        }
        let x = r.left();
        let w = r.width();
        let y = r.top() + 52.;
        let end = r.bottom();
        let limit = if app.more_reactions() {
            BALLOT.len()
        } else {
            6
        };
        input(
            ui,
            rect(x, y, w, 38.),
            "poll-title",
            &mut self.question,
            tr("Faça uma pergunta"),
            200,
        );
        self.answers(ui, rect(x, y + 48., w, end - y - 172.), limit);
        let toggler = rect(x, end - 114., w, 26.);
        label(
            ui,
            toggler.left_center(),
            &fit(ui, tr("Permitir várias respostas"), w - 64., NORMAL, 13.5),
            13.5,
            tones().sub,
        );
        switch(
            ui,
            rect(r.right() - 47., toggler.top(), 47., 26.),
            "poll-multiple",
            &mut self.multiple,
        );
        let durations = [
            tr("1 hora"),
            tr("4 horas"),
            tr("8 horas"),
            tr("1 dia"),
            tr("3 dias"),
            tr("7 dias"),
            tr("Sem prazo"),
        ];
        tabs(
            ui,
            rect(x, end - 81., w, 33.),
            "poll-duration",
            &durations,
            &mut self.duration,
        );
        let summary = format!(
            "{} / {limit}   ·   {}",
            self.choices.len(),
            tr("Opções de voto")
        );
        label(
            ui,
            pos2(x, end - 20.),
            &fit(ui, &summary, w - 206., NORMAL, 13.),
            13.,
            tones().muted,
        );
        if button(
            ui,
            rect(r.right() - 196., end - 39., 196., 39.),
            "post-poll",
            ic::PAPER_PLANE_RIGHT,
            tr("Publicar enquete"),
            Btn::Main,
        ) {
            let thread = app.thread();
            if !app.can_send_to(thread) {
                app.sending_offline(thread);
                return false;
            }
            if self.choices.len() > limit {
                app.notify(tr("Esta pessoa ainda usa as seis reações básicas."));
                return false;
            }
            let hours = HOURS[self.duration];
            let poll = Poll {
                question: &self.question,
                options: self.choices.iter().map(String::as_str).collect(),
                multiple: self.multiple,
                closes: if hours == 0 {
                    0
                } else {
                    now() + hours * 3_600_000
                },
            };
            let text = poll.encode();
            let text = if let Some(root) = app.draft_key().topic {
                if !app.thread_messages().iter().any(|m| m.id == root) {
                    app.notify(tr("A mensagem original não está mais disponível."));
                    return false;
                }
                Reference::Thread(root).header() + &text
            } else {
                text
            };
            if !valid(&text) || Poll::parse(split(&text).1).is_none() {
                app.notify(tr("Preencha a pergunta e use opções diferentes."));
                return false;
            }
            self.pending = app.submit_text(thread, None, text);
            ui.ctx().request_repaint();
        }
        false
    }
}

/// Closing changes only the deadline. Use an elapsed, nonzero value even
/// when the participants' clocks disagree about the current time.
fn closed_text(raw: &str, at: u64) -> Option<String> {
    let poll = Poll::parse(split(raw).1)?;
    if !poll.open(at) {
        return None;
    }
    let (prefix, _) = raw.rsplit_once('/')?;
    Some(format!("{prefix}/1"))
}

pub(super) fn end(
    app: &mut App,
    ui: &mut Ui,
    r: Rect,
    id: u64,
    pending: &mut Option<Receipt>,
) -> bool {
    if let Some(done) = accepted(app, ui, r, pending) {
        return done;
    }
    let Some(m) = app
        .thread_messages()
        .iter()
        .find(|m| m.id == id && m.author == app.me)
    else {
        return true;
    };
    let Some(text) = closed_text(&m.text, now()).filter(|_| app.live_message(id)) else {
        return true;
    };
    let label = short_text(m);
    strong(
        ui,
        pos2(r.left(), r.top() + 69.),
        &fit(ui, &label, r.width(), BOLD, 15.),
        15.,
        tones().fg,
    );
    paragraph(
        ui,
        rect(r.left(), r.top() + 94., r.width(), 78.),
        tr("Os votos continuam visíveis. Quem usa esta versão não poderá mais votar."),
        14.,
        tones().sub,
    );
    if button(
        ui,
        rect(r.left(), r.bottom() - 40., 154., 40.),
        "poll-back",
        ic::X,
        tr("Cancelar"),
        Btn::Ghost,
    ) {
        return true;
    }
    if button(
        ui,
        rect(r.right() - 209., r.bottom() - 40., 209., 40.),
        "confirm-poll-end",
        ic::FLAG_CHECKERED,
        tr("Encerrar enquete"),
        Btn::Main,
    ) {
        *pending = app.submit_text(app.thread(), Some(id), text);
        ui.ctx().request_repaint();
    }
    false
}

pub(super) fn participants(app: &mut App, ui: &mut Ui, r: Rect, id: u64) -> bool {
    let Some(m) = app.thread_messages().iter().find(|m| m.id == id) else {
        return true;
    };
    let poll = Poll::parse(body(m));
    let names = app.roster();
    let reveal = app
        .chat_ui
        .marks
        .get(&app.thread())
        .map_or(Disclosure::Hidden, |marks| marks.disclosure(id));
    let mut area = r.with_min_y(r.top() + 52.);
    let can_remove = app.live_message(id)
        && poll.as_ref().is_some_and(|p| {
            p.open(now())
                && m.reactions
                    .iter()
                    .any(|r| p.answer(r.icon).is_some() && r.users.contains(&app.me))
        });
    if can_remove {
        area = area.with_max_y(r.bottom() - 50.);
        if button(
            ui,
            rect(r.right() - 225., r.bottom() - 39., 225., 39.),
            "clear-votes",
            ic::ARROW_U_UP_LEFT,
            tr("Retirar meus votos"),
            Btn::Soft,
        ) {
            for vote in &m.reactions {
                if vote.users.contains(&app.me)
                    && poll.as_ref().is_some_and(|p| p.answer(vote.icon).is_some())
                {
                    app.chat_action(DirectAction::React {
                        id,
                        icon: vote.icon,
                    });
                }
            }
            return true;
        }
    }
    let icons = if let Some(p) = &poll {
        BALLOT[..p.options.len()]
            .iter()
            .map(|&(_, icon)| icon)
            .collect::<Vec<_>>()
    } else {
        m.reactions.iter().map(|v| v.icon).collect()
    };
    let mut child = ui.new_child(UiBuilder::new().id_salt(("reactors", id)).max_rect(area));
    child.shrink_clip_rect(area);
    ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(&mut child, |ui| {
            let w = area.width() - 10.;
            let mut selected = None;
            for icon in icons {
                let users = m
                    .reactions
                    .iter()
                    .find(|r| r.icon == icon)
                    .map_or(&[][..], |r| r.users.as_slice());
                let (row, _) = ui.allocate_exact_size(vec2(w, 33.), Sense::hover());
                if ui.is_rect_visible(row) {
                    bg(ui, row, 7, tones().field);
                    draw_reaction(ui, row.left_center() + vec2(18., 0.), icon, 18.);
                    let n = text(
                        ui,
                        row.right_center() - vec2(12., 0.),
                        Align2::RIGHT_CENTER,
                        &users.len().to_string(),
                        BOLD,
                        14.,
                        tones().sub,
                    );
                    if let Some(answer) = poll.as_ref().and_then(|p| p.answer(icon)) {
                        let choice = markup::preview(answer, reveal.shows(Part::Answer(icon)));
                        strong(
                            ui,
                            row.left_center() + vec2(39., 0.),
                            &fit(ui, &choice, n.left() - row.left() - 55., BOLD, 14.),
                            14.,
                            tones().fg,
                        );
                    }
                }
                for &uid in users {
                    let (row, _) = ui.allocate_exact_size(vec2(w, 28.), Sense::hover());
                    if !ui.is_rect_visible(row) {
                        continue;
                    }
                    let person = names.iter().find(|p| p.id == uid);
                    let name = person.map_or(tr("Participante"), |p| p.profile.name.as_str());
                    if let Some(person) = person {
                        let hit = action(ui, row, ("participant", icon, uid));
                        if hit.hovered() {
                            bg(ui, row, 6, tones().over);
                        }
                        if tip(hit, tr("Ver perfil")).clicked() {
                            selected = Some(uid);
                        }
                        app.member_avatar(
                            ui,
                            row.left_center() + vec2(19., 0.),
                            21.,
                            uid,
                            person.profile.avatar,
                        );
                    }
                    label(
                        ui,
                        row.left_center() + vec2(39., 0.),
                        &fit(ui, name, w - 55., NORMAL, 13.5),
                        13.5,
                        tones().sub,
                    );
                }
            }
            selected
        })
        .inner
        .is_some_and(|uid| {
            app.dialog = Some(Dialog::Person(uid));
            true
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extended_options_bind_to_stable_distinct_feedback_indices() {
        let poll = Poll {
            question: "Hoje?",
            options: vec!["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"],
            closes: 0,
            multiple: true,
        };
        let encoded = poll.encode();
        assert_eq!(Poll::parse(&encoded), Some(poll.clone()));
        assert!(valid(&encoded));
        for (i, (emoji, icon)) in BALLOT.iter().copied().enumerate() {
            assert_eq!(poll.answer(icon), Some(poll.options[i]));
            if i >= 6 {
                assert_eq!(moxim::core::emoji::EMOJI[icon as usize].0, emoji);
            }
        }
        assert!(poll.answer(6).is_none());
        assert!(Poll::parse(&encoded.replace("manga://poll", "💀 k\nmanga://poll")).is_none());
    }

    #[test]
    fn close_only_an_open_poll_and_preserve_references_and_options() {
        let poll = Poll {
            question: "Test / 123",
            options: vec!["a", "b / 9"],
            multiple: false,
            closes: 150,
        };
        let raw = Reference::TopicReply(41, 50, true).header() + &poll.encode();
        let closed = closed_text(&raw, 140).unwrap();
        assert_eq!(closed, raw.replace("/150", "/1"));
        assert!(closed_text(&closed, 142).is_none());
        assert!(closed_text(&raw, 150).is_none());
        assert!(closed_text("manga://poll/one/0", 125).is_none());
    }
}
