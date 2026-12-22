//! Explicit multi-destination forwarding. The final button is the only
//! action that submits anything. Keep accepted rows out of a manual retry.
use super::{model::*, *};
use crate::ui::dialogs::menu_row;
use peer_rooms::{ChatTarget, attachment::Info};

const LIMIT: usize = 5;

struct Choice {
    thread: Thread,
    to: ChatTarget,
    name: String,
}
enum Ticket {
    Text(outgoing::Receipt),
    File(files::Publication),
}

pub(in crate::ui) struct Form {
    id: u64,
    original: Option<String>,
    query: String,
    selecting: bool,
    choices: Vec<Choice>,
    note: String,
    pending: Vec<(Thread, Ticket)>,
}
impl Form {
    pub(super) fn new(id: u64) -> Self {
        Self {
            id,
            original: None,
            query: String::new(),
            selecting: true,
            choices: vec![],
            note: String::new(),
            pending: vec![],
        }
    }
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn count(&self) -> usize {
        self.choices.len()
    }

    fn submit(&mut self, app: &mut App, m: &Chat) {
        if self.choices.is_empty() || self.choices.len() > LIMIT {
            return;
        }
        // Resolve against the original device keys, even if a nickname is
        // reused or the server directory changes while the form is open.
        if self
            .choices
            .iter()
            .any(|c| app.destination(c.thread).as_ref() != Some(&c.to))
        {
            app.notify(tr("Confira os destinos indisponíveis antes de enviar."));
            return;
        }
        let source = body(m);
        if peer_rooms::hub::PrivateFile::parse(source, m.id).is_some() {
            app.notify(tr(
                "Para compartilhar em outra conversa, selecione os arquivos locais novamente.",
            ));
            return;
        }
        let attachment = Info::parse(source);
        let file = if let Some((_, info)) = attachment.as_ref() {
            let Some(file) = app.forward_file(m.id, info) else {
                app.notify(tr("Baixe o arquivo antes de encaminhar."));
                return;
            };
            Some(file)
        } else {
            None
        };
        let value = if let Some((caption, _)) = &attachment {
            (*caption).to_owned()
        } else if Poll::parse(source).is_some() {
            readable(m, false)
        } else {
            source.to_owned()
        };
        let text = quote(&m.profile.name, &value, &self.note);
        if !valid(&text) {
            app.notify(tr("O texto ultrapassa o limite desta mensagem."));
            return;
        }
        if attachment.is_some_and(|(_, info)| !valid(&info.message(&text))) {
            app.notify(tr("Encurte a legenda para enviar o anexo."));
            return;
        }
        for c in &self.choices {
            let ticket = if let Some(file) = &file {
                file.publish(app, c.to.clone(), text.clone())
                    .map(Ticket::File)
            } else {
                app.submit_text(c.thread, None, text.clone())
                    .map(Ticket::Text)
            };
            if let Some(receipt) = ticket {
                self.pending.push((c.thread, receipt));
            }
        }
        if self.pending.is_empty() {
            app.failed_text();
        }
    }

    fn poll(&mut self, app: &mut App, ui: &Ui, r: Rect) -> Option<bool> {
        if self.pending.is_empty() {
            return None;
        }
        self.pending.retain(|(thread, ticket)| {
            let status = match ticket {
                Ticket::Text(receipt) => receipt.accepted(ui.ctx()),
                Ticket::File(receipt) => receipt.accepted(app, *thread, ui.ctx()),
            };
            if status == Some(true) {
                self.choices.retain(|c| c.thread != *thread);
            }
            status.is_none()
        });
        if !self.pending.is_empty() {
            middle(ui, r.center(), tr("Enviando…"), BOLD, 14., tones().sub);
            Some(false)
        } else if self.choices.is_empty() {
            app.notify(tr("Mensagem encaminhada."));
            Some(true)
        } else {
            app.notify(tr(
                "Confira os destinos restantes. O envio para eles falhou.",
            ));
            None
        }
    }

    pub(super) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        if let Some(close) = self.poll(app, ui, r) {
            return close;
        }
        let Some(m) = app.thread_messages().iter().find(|m| m.id == self.id) else {
            return true;
        };
        if self.original.get_or_insert_with(|| m.text.clone()) != &m.text {
            app.notify(tr("A mensagem mudou. Abra o encaminhamento novamente."));
            return true;
        }
        let x = r.left();
        let w = r.width();
        let y = r.top() + 52.;
        let box_r = rect(x, y, w, 51.);
        bg(ui, box_r, 9, tones().field);
        let title = Info::parse(body(m)).map_or_else(
            || m.profile.name.clone(),
            |(_, f)| {
                let name = if f.spoiler { tr("Spoiler") } else { &f.name };
                format!("{}   ·   📎 {name}", m.profile.name)
            },
        );
        strong(
            ui,
            pos2(x + 12., y + 15.),
            &fit(ui, &title, w - 24., BOLD, 13.),
            13.,
            accent_ink(),
        );
        label(
            ui,
            pos2(x + 12., y + 35.),
            &fit(ui, &short_text(m), w - 24., NORMAL, 13.),
            13.,
            tones().sub,
        );
        if self.selecting {
            self.pick(app, ui, r.with_min_y(y + 64.));
            return false;
        }

        let head = y + 73.;
        let count = interpolate("{} de 5 destinos", &[&self.choices.len()]);
        strong(ui, pos2(x, head), &count, 13., tones().sub);
        if self.choices.len() < LIMIT
            && button(
                ui,
                rect(r.right() - 186., head - 15., 186., 30.),
                "forward-add",
                ic::PLUS,
                tr("Adicionar destino"),
                Btn::Sub,
            )
        {
            self.selecting = true;
            self.query.clear();
        }
        let mut remove = None;
        let mut invalid = false;
        for (i, c) in self.choices.iter().enumerate() {
            let b = rect(x, y + 94. + i as f32 * 28., w, 27.);
            let accessible = app.destination(c.thread).as_ref() == Some(&c.to);
            invalid |= !accessible;
            let color = if accessible { tones().fg } else { CORAL };
            glyph(
                ui,
                b.left_center() + vec2(13., 0.),
                if accessible {
                    destination_icon(app, c.thread)
                } else {
                    ic::WARNING
                },
                16.,
                color,
            );
            strong(
                ui,
                b.left_center() + vec2(30., 0.),
                &fit(ui, &c.name, w - 66., BOLD, 13.5),
                13.5,
                color,
            );
            if icon_btn(
                ui,
                square(b.right_center() - vec2(14., 0.), 26.),
                &format!("forward-remove-{i}"),
                ic::X,
                tr("Remover destino"),
                tones().sub,
            ) {
                remove = Some(i);
            }
        }
        if let Some(i) = remove {
            self.choices.remove(i);
            self.selecting = self.choices.is_empty();
            return false;
        }
        let below = y + 104. + self.choices.len() as f32 * 28.;
        input(
            ui,
            rect(x, below, w, 38.),
            "forward-note",
            &mut self.note,
            tr("Adicionar comentário"),
            200,
        );
        if app.thread().private() {
            paragraph(
                ui,
                rect(x, below + 49., w, 68.),
                tr(
                    "Esta mensagem é privada. Confira o destino antes de compartilhar o texto e os anexos.",
                ),
                14.,
                GOLD,
            );
        }
        let send = rect(r.right() - 171., r.bottom() - 38., 171., 38.);
        if invalid {
            paragraph(
                ui,
                rect(x, send.top() - 2., w - 186., 44.),
                tr("Confira os destinos indisponíveis antes de enviar."),
                12.,
                CORAL,
            );
        }
        if button(
            ui,
            send,
            "forward-send",
            ic::ARROW_BEND_UP_RIGHT,
            tr("Encaminhar"),
            Btn::Main,
        ) {
            let message = m.clone();
            self.submit(app, &message);
            ui.ctx().request_repaint();
        }
        false
    }

    fn pick(&mut self, app: &App, ui: &mut Ui, r: Rect) {
        let mut field = r.with_max_y(r.top() + 36.);
        if !self.choices.is_empty() {
            field.min.x += 39.;
            if icon_btn(
                ui,
                square(r.left_top() + vec2(15., 18.), 30.),
                "forward-back",
                ic::ARROW_LEFT,
                tr("Voltar"),
                tones().sub,
            ) {
                self.selecting = false;
                return;
            }
        }
        input(
            ui,
            field,
            "forward-search",
            &mut self.query,
            tr("Buscar canal ou pessoa"),
            64,
        );
        let key = folded(self.query.trim_start_matches(['@', '#']));
        let list = r.with_min_y(r.top() + 46.);
        let mut child = ui.new_child(UiBuilder::new().id_salt("destinations").max_rect(list));
        child.shrink_clip_rect(list);
        let mut n = 0;
        ScrollArea::vertical().show(&mut child, |ui| {
            for (thread, name) in app.destinations() {
                if thread == app.thread()
                    || self.choices.iter().any(|c| c.thread == thread)
                    || !folded(&name).contains(&key)
                {
                    continue;
                }
                let Some(to) = app.destination(thread) else {
                    continue;
                };
                let (row, _) = ui.allocate_exact_size(vec2(r.width() - 12., 37.), Sense::hover());
                n += 1;
                if !ui.is_rect_visible(row) {
                    continue;
                }
                #[cfg(debug_assertions)]
                {
                    if let Thread::Room(id) = thread {
                        qa::target(format!("forward-room-{id}"), row.center());
                    }
                    qa::target(
                        if thread.private() {
                            "forward-direct"
                        } else {
                            "forward-room"
                        },
                        row.center(),
                    );
                }
                let chosen = ui
                    .push_id(thread, |ui| {
                        menu_row(
                            ui,
                            row,
                            &fit(ui, &name, r.width() - 64., BOLD, 13.5),
                            destination_icon(app, thread),
                            tones().sub,
                        )
                    })
                    .inner;
                if chosen {
                    self.choices.push(Choice { thread, to, name });
                    self.selecting = false;
                    return;
                }
            }
        });
        if n == 0 {
            middle(
                ui,
                list.center(),
                tr("Nenhum resultado"),
                BOLD,
                14.,
                tones().muted,
            );
        }
    }
}

fn destination_icon(app: &App, t: Thread) -> &'static str {
    match t {
        Thread::Room(id) if app.channel(id).is_some_and(|r| r.kind == Kind::Voice) => {
            ic::SPEAKER_HIGH
        }
        Thread::Room(_) => ic::HASH,
        Thread::Direct(_) => ic::LOCK_SIMPLE,
        Thread::Group(_) => ic::USERS_THREE,
    }
}

fn quote(person: &str, value: &str, note: &str) -> String {
    // A display name cannot turn a forward into reply metadata.
    let author = person
        .replace('\\', "\\\\")
        .replace(':', "\\:")
        .replace(['\n', '\r'], " ");
    let mut text = format!("↪ {}\n> {}", author, value.replace('\n', "\n> "));
    if !note.trim().is_empty() {
        text.push('\n');
        text.push_str(note.trim());
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_forwarded_excerpt_never_inherits_a_ping_or_reply() {
        let text = quote("manga://reply/0000000000000001", "@Alex\n@Nina", "Oi @Caio");
        assert!(split(&text).0.is_none());
        assert!(!mentions(&text, "Alex", 7));
        assert!(!mentions(&text, "Nina", 8));
        assert!(mentions(&text, "Caio", 9));
    }
}
