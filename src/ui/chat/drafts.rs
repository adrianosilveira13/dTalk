//! Only the local user can opt a conversation into draft persistence. Nothing
//! in this module sends a message, prepares a file, or continues an edit.
use super::{model::*, *};
use platform::peers::chat::{Draft, LIMIT};

const DELAY: Duration = Duration::from_millis(900);

impl App {
    fn unsent_text(
        &self,
        t: Thread,
    ) -> impl Iterator<Item = (DraftKey, &str, Option<(u64, bool)>)> {
        let editing = self.editing.map(|_| self.draft_key());
        self.drafts.iter().filter_map(move |(&slot, value)| {
            if slot.thread != t {
                return None;
            }
            let text = if Some(slot) == editing {
                self.chat_ui.editing_draft.as_deref()?
            } else {
                value.as_str()
            };
            if text.trim().is_empty() {
                return None;
            }
            let reply = self
                .chat_ui
                .replies
                .get(&slot)
                .map(|r| (r.id(), r.ping().is_some()));
            Some((slot, text, reply))
        })
    }

    pub(in crate::ui) fn text_drafts(&self, t: Thread) -> Vec<Draft> {
        let mut drafts = self
            .unsent_text(t)
            .map(|(slot, text, reply)| Draft {
                topic: slot.topic,
                text: text.chars().take(MAX_TEXT + 1).collect(),
                reply,
            })
            .collect::<Vec<_>>();
        drafts.sort_unstable_by_key(|d| d.topic);
        drafts.truncate(LIMIT + 1);
        drafts
    }

    pub(in crate::ui) fn draft_hash(&self, t: Thread) -> u64 {
        self.unsent_text(t)
            .fold(0, |hash, row| hash ^ egui::epaint::util::hash(row))
    }

    pub(in crate::ui) fn restore_text_drafts(&mut self, t: Thread, drafts: Vec<Draft>) {
        let mut pending = false;
        for d in drafts {
            let slot = DraftKey {
                thread: t,
                topic: d.topic,
            };
            // A slow disk read must never overwrite text typed in the meantime.
            if self.drafts.get(&slot).is_some_and(|v| !v.is_empty())
                || self.chat_ui.replies.contains_key(&slot)
                || self.chat_ui.files.attached(slot)
                || self.editing.is_some() && self.draft_key() == slot
            {
                pending = true;
                continue;
            }
            if let Some((to, ping)) = d.reply {
                let reference = d.topic.map_or(Reference::Reply(to, ping), |root| {
                    Reference::TopicReply(root, to, ping)
                });
                self.chat_ui.replies.insert(slot, reference);
            }
            self.drafts.insert(slot, d.text);
            self.chat_ui.reset_undo.insert(t);
        }
        let current = self.draft_hash(t);
        let marks = self.chat_ui.marks.entry(t).or_default();
        marks.remember_drafts = true;
        marks.draft_hash = current;
        if pending {
            marks.draft_changed = Some(Instant::now());
        }
    }

    /// A successful submission should retire its saved draft immediately.
    /// Never clear edits typed while the writer was accepting a transfer.
    pub(super) fn retire_draft(
        &mut self,
        slot: DraftKey,
        original: &str,
        reference: Option<Reference>,
    ) -> bool {
        let t = slot.thread;
        if self.drafts.get(&slot).map(String::as_str) != Some(original)
            || self.editing.is_some() && self.draft_key() == slot
        {
            return false;
        }
        self.drafts.remove(&slot);
        self.chat_ui.reset_undo.insert(t);
        if self.chat_ui.replies.get(&slot).copied() == reference {
            self.chat_ui.replies.remove(&slot);
        }
        if self
            .chat_ui
            .marks
            .get(&t)
            .is_some_and(|m| m.remember_drafts)
        {
            self.persist_chat(t);
        }
        true
    }

    /// Debounce protected writes and finish any pending snapshot during close.
    pub(in crate::ui) fn check_text_drafts(&mut self, ctx: Option<&Context>) {
        let threads = self
            .chat_ui
            .marks
            .iter()
            .filter_map(|(&t, m)| m.remember_drafts.then_some(t))
            .collect::<Vec<_>>();
        for t in threads {
            let current = self.draft_hash(t);
            let marks = self.chat_ui.marks.get_mut(&t).unwrap();
            if marks.draft_hash != current {
                marks.draft_changed = Some(Instant::now());
                marks.draft_hash = current;
            }
            let Some(changed) = marks.draft_changed else {
                continue;
            };
            if let Some(ctx) = ctx
                && changed.elapsed() < DELAY
            {
                ctx.request_repaint_after(DELAY.saturating_sub(changed.elapsed()));
            } else {
                self.persist_chat(t);
            }
        }
    }

    pub(in crate::ui) fn open_chat_drafts(&mut self) {
        self.chat_panel(Panel::Drafts(None));
    }

    pub(super) fn draft_panel(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        armed: &mut Option<DraftKey>,
    ) -> bool {
        let t = self.thread();
        let x = r.left();
        let y = r.top() + 52.;
        let w = r.width();
        let enabled = self.local_key(t).is_some();
        let mut on = self
            .chat_ui
            .marks
            .get(&t)
            .is_some_and(|m| m.remember_drafts);
        strong(
            ui,
            pos2(x, y + 15.),
            &fit(
                ui,
                tr("Guardar rascunhos desta conversa"),
                w - 55.,
                BOLD,
                15.,
            ),
            15.,
            tones().fg,
        );
        let b = rect(r.right() - 48., y, 48., 30.);
        if enabled {
            if switch(ui, b, "keep-drafts", &mut on) {
                let current = self.draft_hash(t);
                let marks = self.chat_ui.marks.entry(t).or_default();
                marks.remember_drafts = on;
                marks.draft_hash = current;
                self.persist_chat(t);
            }
        } else {
            glyph(ui, b.center(), ic::LOCK_SIMPLE, 18., tones().muted);
        }
        let description = if !enabled {
            tr("Aguarde o histórico local ficar disponível.")
        } else if on {
            tr(
                "Só o texto e a referência da resposta ficam neste dispositivo. Desativar apaga a cópia guardada e mantém o texto aberto.",
            )
        } else {
            tr(
                "Os rascunhos duram só nesta sessão. Ative para retomar o texto ao reabrir. Anexos e gravações são temporários.",
            )
        };
        paragraph(ui, rect(x, y + 34., w, 64.), description, 13., tones().sub);
        let area = r.with_min_y(y + 99.);
        let drafts = self.text_drafts(t);
        if drafts.is_empty() {
            middle(
                ui,
                area.center(),
                tr("Nenhum rascunho de texto nesta conversa."),
                BOLD,
                14.,
                tones().muted,
            );
            return false;
        }
        let mut child = ui.new_child(UiBuilder::new().id_salt("draft-list").max_rect(area));
        child.shrink_clip_rect(area);
        child.spacing_mut().item_spacing.y = 5.;
        let mut open = None;
        let mut erase = None;
        ScrollArea::vertical().auto_shrink([false; 2]).show_rows(
            &mut child,
            64.,
            drafts.len(),
            |ui, range| {
                for i in range {
                    let d = &drafts[i];
                    let slot = DraftKey {
                        thread: t,
                        topic: d.topic,
                    };
                    let (b, _) = ui.allocate_exact_size(vec2(w - 10., 64.), Sense::hover());
                    let parent = d
                        .topic
                        .and_then(|root| self.thread_messages().iter().find(|m| m.id == root));
                    let orphan = d.topic.is_some() && parent.is_none();
                    let title = if let Some(parent) = parent {
                        format!("{}  ·  {}", tr("Tópico"), short_text(parent))
                    } else if orphan {
                        tr("Tópico indisponível").to_owned()
                    } else {
                        tr("Conversa principal").to_owned()
                    };
                    let active = *armed == Some(slot);
                    let row = action(ui, b.with_max_x(b.right() - 89.), ("draft", i));
                    row.widget_info(|| WidgetInfo::labeled(Role::Button, true, &title));
                    bg(
                        ui,
                        b,
                        10,
                        if row.hovered() {
                            tones().over
                        } else {
                            tones().field
                        },
                    );
                    let caption = if active {
                        tr("Clique de novo para apagar o texto.")
                    } else {
                        &title
                    };
                    strong(
                        ui,
                        b.left_top() + vec2(13., 19.),
                        &fit(ui, caption, w - 122., BOLD, 13.5),
                        13.5,
                        if active { CORAL } else { accent_ink() },
                    );
                    let safe = markup::preview(&d.text, false);
                    let line = safe
                        .lines()
                        .find(|v| !v.trim().is_empty())
                        .unwrap_or_default();
                    label(
                        ui,
                        b.left_top() + vec2(13., 43.),
                        &fit(ui, line, w - 122., NORMAL, 13.5),
                        13.5,
                        tones().sub,
                    );
                    if row.clicked() {
                        if orphan {
                            self.notify(tr("A mensagem original não está mais disponível."));
                        } else {
                            open = Some(slot);
                        }
                        *armed = None;
                    }
                    if icon_btn(
                        ui,
                        square(b.right_center() - vec2(63., 0.), 31.),
                        &format!("copy-draft-{i}"),
                        ic::COPY,
                        tr("Copiar texto"),
                        tones().sub,
                    ) {
                        ui.ctx().copy_text(safe.into_owned());
                        self.notify(tr("Texto copiado."));
                        *armed = None;
                    }
                    if icon_btn(
                        ui,
                        square(b.right_center() - vec2(24., 0.), 31.),
                        &format!("remove-draft-{i}"),
                        if active { ic::CHECK } else { ic::TRASH },
                        tr("Apagar rascunho"),
                        if active { CORAL } else { tones().sub },
                    ) {
                        if active {
                            *armed = None;
                            erase = Some(slot);
                        } else {
                            *armed = Some(slot);
                        }
                    }
                }
            },
        );
        if let Some(slot) = erase {
            if slot == self.draft_key() && self.editing.is_some() {
                self.chat_ui.editing_draft = None;
            } else {
                self.drafts.remove(&slot);
            }
            self.chat_ui.replies.remove(&slot);
            self.chat_ui.reset_undo.insert(t);
            self.chat_ui.selection = None;
            self.chat_ui.input_range = None;
            self.persist_chat(t);
        }
        if let Some(slot) = open {
            self.cancel_edit();
            if let Some(root) = slot.topic {
                self.open_topic(root);
            } else {
                self.end_search();
            }
            self.chat_ui.focus = true;
            return true;
        }
        false
    }
}
