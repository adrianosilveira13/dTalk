use super::{model::*, *};
use egui::text::{CCursor, CCursorRange};
use std::ops::Range;

mod complete;
mod format;

// egui's logical shortcut matching accepts extra Shift and Alt modifiers.
// Sending must be exact, even when a suggestion is selected or several
// input events arrive in a single frame. Holding Return cannot resend.
fn confirm(ctx: &Context, pattern: Modifiers) -> bool {
    ctx.input_mut(|input| {
        let mut once = false;
        input.events.retain(|event| {
            if let Event::Key {
                key: Key::Enter,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
                && modifiers.matches_exact(pattern)
            {
                once |= !repeat;
                return false;
            }
            true
        });
        once
    })
}

// egui schedules focus navigation before widgets process the key. On the
// first frame after a click, TextEdit's focus filter is not active yet.
// A consumed arrow or completion must not also select another control.
fn keep_text_focus(ctx: &Context, suggestions: bool) {
    let keep = ctx.input(|i| {
        if i.key_pressed(Key::Tab) {
            suggestions
        } else {
            [
                Key::ArrowUp,
                Key::ArrowDown,
                Key::ArrowLeft,
                Key::ArrowRight,
            ]
            .into_iter()
            .any(|key| i.key_pressed(key))
        }
    });
    if keep {
        ctx.memory_mut(|mem| mem.move_focus(FocusDirection::None));
    }
}

fn silent_draft(draft: &str) -> Option<&str> {
    let rest = draft.trim_start().strip_prefix(SILENT)?;
    if rest.is_empty() {
        Some("")
    } else {
        rest.strip_prefix([' ', '\n'])
    }
}

fn byte(s: &str, n: usize) -> usize {
    s.char_indices().nth(n).map_or(s.len(), |(start, _)| start)
}

// Selections in TextEdit count Unicode scalar values. Never splice directly
// into the UTF-8 buffer at a cursor index.
fn replace(
    draft: &mut String,
    range: Range<usize>,
    left: &str,
    right: &str,
    wrap: bool,
) -> Option<Range<usize>> {
    let start = byte(draft, range.start);
    let end = byte(draft, range.end);
    if end < start {
        return None;
    }
    let value = if wrap { &draft[start..end] } else { "" };
    let new = format!("{left}{value}{right}");
    let next = draft[..start].chars().count() + left.chars().count();
    let last = next + value.chars().count();
    if draft[..start].chars().count() + new.chars().count() + draft[end..].chars().count()
        > MAX_TEXT
        || draft[..start].matches('\n').count()
            + new.matches('\n').count()
            + draft[end..].matches('\n').count()
            > 15
    {
        return None;
    }
    draft.replace_range(start..end, &new);
    Some(next..last)
}

/// Pasting a plain web address on a selected caption creates one Markdown
/// link. Preserve ordinary replacement for URLs, multiline text and syntax.
fn pasted_link(draft: &str, range: &Range<usize>, value: &str) -> Option<String> {
    if range.is_empty() || !value.starts_with("http") {
        return None;
    }
    let start = byte(draft, range.start);
    let end = byte(draft, range.end);
    let label = draft.get(start..end)?;
    if label.trim().is_empty()
        || label != label.trim()
        || label.contains(['[', ']', '|', '`', '\r', '\n'])
        || label.contains("://")
        || draft[..start].ends_with(['[', '\\'])
        || draft[end..].starts_with("](")
        || draft[..start].matches('`').count() % 2 == 1
    {
        return None;
    }
    markup::web_url(value)?;
    let replacement = format!("[{label}]({value})");
    (moxim::core::reference::labeled_link(&replacement) == Some((label, value)))
        .then_some(replacement)
}

impl App {
    // Decide before TextEdit applies its character cap. Never silently
    // truncate the clipboard, replace a selection or send an overflow.
    fn check_paste(&mut self, ctx: &Context) -> bool {
        if !ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Paste(_)))) {
            return false;
        }
        let slot = self.draft_key();
        let range = self.selected_text(ctx);
        let draft = self.drafts.get(&slot).map_or("", String::as_str);
        let overflow = ctx.input_mut(|i| {
            let n = i.events.iter().position(|e| matches!(e, Event::Paste(_)))?;
            let Event::Paste(value) = &mut i.events[n] else {
                return None;
            };
            if value.len() <= 4 * MAX_TEXT {
                let clean = value.replace("\r\n", "\n").replace('\r', "\n");
                let replacement = if i.modifiers.shift {
                    None
                } else {
                    pasted_link(draft, &range, &clean)
                };
                let mut text = draft.to_owned();
                let fits = replace(
                    &mut text,
                    range,
                    replacement.as_ref().unwrap_or(&clean),
                    "",
                    false,
                )
                .is_some()
                    && (text.trim().is_empty() || model::valid(&text));
                if fits {
                    *value = replacement.unwrap_or(clean);
                    return None;
                }
            }
            let Event::Paste(full) = i.events.remove(n) else {
                return None;
            };
            Some(full)
        });
        let Some(full) = overflow else {
            return false;
        };
        if self.editing.is_some() {
            self.notify(tr("Use de 1 a 1500 caracteres e até 16 linhas."));
        } else if self.thread().private() && self.needs_disk_paste(full.len()) {
            self.offer_private_paste(files::PrivatePaste::Text(full));
        } else if full.len() > peer_rooms::attachment::MAX_SIZE {
            self.notify(tr("Escolha um arquivo local de 1 byte a 10 MiB."));
        } else {
            self.chat_panel(Panel::Pasted(full));
        }
        true
    }

    pub(super) fn compose_id(&self) -> Id {
        self.scope.with(("compose", self.draft_key()))
    }

    pub(super) fn selected_text(&self, ctx: &Context) -> Range<usize> {
        let end = self
            .drafts
            .get(&self.draft_key())
            .map_or(0, |d| d.chars().count());
        if let Some(r) = &self.chat_ui.input_range {
            return r.clone();
        }
        if let Some((slot, range)) = &self.chat_ui.selection
            && (!ctx.memory(|m| m.has_focus(self.compose_id()))
                || ctx.input(|i| i.pointer.any_released()))
            && *slot == self.draft_key()
            && range.end <= end
        {
            return range.clone();
        }
        TextEdit::load_state(ctx, self.compose_id())
            .and_then(|s| s.cursor.char_range())
            .map_or(end..end, |r| {
                let r = r.as_sorted_char_range();
                r.start.0.min(end)..r.end.0.min(end)
            })
    }

    pub(in crate::ui) fn insert_text(&mut self, ctx: &Context, value: &str) {
        let range = self.selected_text(ctx);
        self.substitute(range, value, "", false);
    }
    fn substitute(&mut self, range: Range<usize>, left: &str, right: &str, wrap: bool) {
        let t = self.draft_key();
        let draft = self.drafts.entry(t).or_default();
        if let Some(r) = replace(draft, range, left, right, wrap) {
            self.chat_ui.selection = Some((t, r.clone()));
            self.chat_ui.input_range = Some(r);
            self.chat_ui.focus = true;
            self.chat_ui.dismissed = true;
        } else {
            self.notify(tr("O texto ultrapassa o limite desta mensagem."))
        }
    }
    pub(super) fn compose_rect(&self, ui: &Ui, r: Rect, side: bool) -> Rect {
        let height = if side { 44. } else { 50. };
        let w = (r.width()
            - if r.width() > 580. {
                256.
            } else if r.width() > 520. {
                223.
            } else if wider(r) {
                190.
            } else {
                118.
            })
        .max(60.);
        let draft = self.drafts.get(&self.draft_key()).filter(|d| !d.is_empty());
        let size = self.prefs.appearance.reading.editor(side);
        let rows = draft.map_or(1, |d| {
            ui.painter()
                .layout(d.clone(), font(NORMAL, size), tones().fg, w)
                .rows
                .len()
        });
        let h = height + rows.saturating_sub(1).min(5) as f32 * (size + 6.);
        r.with_min_y(r.bottom() - h.min((r.height() * 0.4).max(height)))
    }
    pub(super) fn composer_header(&mut self, ui: &mut Ui, r: Rect, side: bool, start: f32) -> f32 {
        let t = self.thread();
        let slot = self.draft_key();
        if self.recording_note() {
            return r.top() - 6.;
        }
        let mut top = r.top() - self.draft_file(ui, r);
        top -= self.sticker_draft(ui, r.with_max_y(top));
        let x = r.left();
        let w = r.width();
        if self.chat_ui.format {
            top -= 36.;
            self.formatting(ui, rect(x, top, w, 32.));
        }
        let reply = self.chat_ui.replies.get(&slot).copied();
        if self.editing.is_some() || reply.is_some() {
            top -= 36.;
            let b = rect(x, top, w, 33.);
            bg(ui, b, 8, glass(accent_surface(), 150));
            let editing = self.editing.is_some();
            let y = b.center().y;
            let ping = reply.and_then(Reference::ping).is_some();
            let can_ping = !editing && matches!(t, Thread::Room(_));
            let caption = if editing {
                tr("Editando mensagem").to_owned()
            } else {
                let m = self
                    .thread_messages()
                    .iter()
                    .find(|m| Some(m.id) == reply.map(Reference::id));
                m.map_or_else(
                    || tr("Mensagem indisponível.").to_owned(),
                    |m| {
                        if side {
                            format!("@{}", m.profile.name)
                        } else {
                            format!(
                                "{}   ·   {}",
                                interpolate("Respondendo a {}", &[&m.profile.name]),
                                short_text(m)
                            )
                        }
                    },
                )
            };
            let max = if can_ping { w - 104. } else { w - 73. };
            glyph(
                ui,
                pos2(x + 16., y),
                if editing {
                    ic::PENCIL_SIMPLE
                } else {
                    ic::ARROW_BEND_UP_LEFT
                },
                16.,
                accent_ink(),
            );
            strong(
                ui,
                pos2(x + 31., y),
                &fit(ui, &caption, max, BOLD, 12.5),
                12.5,
                tones().fg,
            );
            if can_ping
                && icon_btn(
                    ui,
                    square(pos2(b.right() - 47., y), 26.),
                    "reply-mention",
                    ic::AT,
                    if ping {
                        tr("Desativar menção")
                    } else {
                        tr("Mencionar ao responder")
                    },
                    if ping { accent_ink() } else { tones().dim },
                )
                && let Some(Reference::Reply(_, on) | Reference::TopicReply(_, _, on)) =
                    self.chat_ui.replies.get_mut(&slot)
            {
                *on = !*on;
                self.chat_ui.focus = true;
            }
            if icon_btn(
                ui,
                square(pos2(b.right() - 16., y), 26.),
                "cancel-edit",
                ic::X,
                if editing {
                    tr("Cancelar edição")
                } else {
                    tr("Cancelar resposta")
                },
                tones().sub,
            ) {
                if editing {
                    self.cancel_edit()
                } else {
                    self.chat_ui.replies.remove(&slot);
                }
                self.chat_ui.focus = true;
            }
        }
        let n = self.drafts.get(&slot).map_or(0, |s| s.chars().count());
        let connected = self.can_send_to(t);
        let typing = self.typing_status();
        if !connected || n > MAX_TEXT - 200 || typing.is_some() {
            top -= 23.;
            let y = top + 10.;
            if !connected {
                label(
                    ui,
                    pos2(x + 2., y),
                    &fit(
                        ui,
                        if matches!(t, Thread::Group(_)) {
                            tr("Grupo privado indisponível.")
                        } else {
                            tr("Offline · Seu rascunho fica aqui")
                        },
                        w - 5.,
                        NORMAL,
                        12.,
                    ),
                    12.,
                    GOLD,
                );
            } else {
                if n > MAX_TEXT - 200 {
                    text(
                        ui,
                        pos2(r.right() - 2., y),
                        Align2::RIGHT_CENTER,
                        &format!("{n} / {MAX_TEXT}"),
                        NORMAL,
                        11.,
                        if n >= MAX_TEXT { CORAL } else { tones().muted },
                    );
                }
                if let Some(s) = typing {
                    let space = w - if n > MAX_TEXT - 200 { 89. } else { 5. };
                    label(
                        ui,
                        pos2(x + 2., y),
                        &fit(ui, &s, space, NORMAL, 12.),
                        12.,
                        tones().sub,
                    );
                }
            }
        }
        let preview = Rect::from_min_max(pos2(x, start + 62.), pos2(x + w, top - 5.));
        top - self.draft_preview(ui, preview)
    }

    pub(super) fn composer(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        chat_area: Rect,
        side: bool,
        name: &str,
    ) {
        let thread = self.thread();
        let slot = self.draft_key();
        if self.recording_note() {
            self.note_controls(ui, r);
            return;
        }
        let focus = self.compose_id();
        if self.chat_ui.reset_undo.remove(&thread) {
            self.chat_ui.selection = None;
            egui::text_edit::TextEditState::default().store(ui.ctx(), focus);
        }
        let y = r.center().y;
        let left = r.left();
        let right = r.right();
        let wide = wider(r);
        let available_input = ui.is_enabled() && self.dialog.is_none() && self.foreground;
        let type_to_chat = available_input
            && self.search.is_none()
            && !self.search_focus
            && ui.memory(|m| m.focused().is_none())
            && ui.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::PasteImage(_)
                    )
                })
            });
        if available_input && (self.chat_ui.focus || type_to_chat) {
            ui.memory_mut(|m| m.request_focus(focus));
        }
        let typing = available_input && ui.memory(|mem| mem.has_focus(focus));
        if typing && self.check_paste(ui.ctx()) {
            return;
        }
        self.file_input(ui, chat_area, typing);
        let attached = self.editing.is_none() && self.chat_ui.files.attached(slot);
        let waiting = self
            .chat_ui
            .sending
            .as_ref()
            .is_some_and(|s| s.slot == slot);
        let available = self.can_send_to(thread) && !self.chat_ui.files.sending(thread) && !waiting;
        let ctx = ui.ctx().clone();
        bg(ui, r, 13, glass(tones().field, 230));
        if icon_btn(
            ui,
            square(pos2(left + 21., y), 29.),
            "chat-plus",
            ic::PLUS_CIRCLE,
            tr("Mais opções"),
            tones().sub,
        ) {
            if matches!(&self.dialog,Some(Dialog::Conversation{panel,..}) if matches!(panel.as_ref(),Panel::Create(_)))
            {
                self.dialog = None;
                self.chat_ui.focus = true;
            } else {
                self.chat_panel(Panel::Create(thread.private()));
            }
        }
        let has_collection = r.width() > 580.;
        if has_collection
            && icon_btn(
                ui,
                square(pos2(right - 189., y), 29.),
                "chat-stickers",
                ic::STICKER,
                tr("Figurinhas e GIFs"),
                tones().sub,
            )
        {
            self.open_stickers(&ctx);
        }
        let has_mic = r.width() > 520.;
        if has_mic
            && icon_btn(
                ui,
                square(pos2(right - 156., y), 29.),
                "chat-note",
                ic::MICROPHONE,
                tr("Gravar mensagem de voz"),
                tones().sub,
            )
        {
            self.start_note(&ctx);
            return;
        }
        if wide {
            if icon_btn(
                ui,
                square(pos2(right - 123., y), 29.),
                "chat-format",
                ic::TEXT_AA,
                tr("Formatação"),
                if self.chat_ui.format {
                    accent_ink()
                } else {
                    tones().sub
                },
            ) {
                self.chat_ui.input_range = Some(self.selected_text(&ctx));
                self.chat_ui.format = !self.chat_ui.format;
                self.chat_ui.focus = true;
            }
            if icon_btn(
                ui,
                square(pos2(right - 90., y), 29.),
                "chat-poll",
                ic::CHART_BAR_HORIZONTAL,
                tr("Criar enquete"),
                tones().sub,
            ) {
                self.chat_panel(Panel::poll());
            }
        }
        if icon_btn(
            ui,
            square(pos2(right - 57., y), 29.),
            "emoji",
            ic::SMILEY,
            tr("Inserir emoji"),
            tones().sub,
        ) {
            if matches!(&self.dialog, Some(Dialog::Emoji(_))) {
                self.dialog = None;
                self.chat_ui.focus = true;
            } else {
                self.emoji_picker(None);
            }
        }
        let t = rect(
            left + 39.,
            r.top() + 2.,
            r.width()
                - if has_collection {
                    248.
                } else if has_mic {
                    215.
                } else if wide {
                    182.
                } else {
                    115.
                },
            r.height() - 4.,
        );
        let size = self.prefs.appearance.reading.editor(side);
        let hint = if slot.topic.is_some() {
            tr("Responder no tópico").into()
        } else if matches!(slot.thread, Thread::Group(_)) {
            tr("Mensagem para o grupo").into()
        } else if let Some(p) = self.direct_profile() {
            interpolate("Mensagem para @{}", &[&p.name])
        } else if side || self.chat_ui.expanded == Some(self.focus) {
            tr("Mensagem na sala").into()
        } else {
            interpolate("Mensagem em #{}", &[&name])
        };
        let hint = fit(ui, &hint, t.width() - 12., NORMAL, size);
        #[cfg(debug_assertions)]
        qa::target("composer", t.center());

        let mut submit = false;
        let last_choice = self.chat_ui.suggestion;
        let mut menu = self.suggestions(&ctx);
        let mut reveal = !self.chat_ui.suggesting || self.chat_ui.popup.is_none();
        self.chat_ui.popup = None;
        if typing {
            keep_text_focus(&ctx, !menu.is_empty());
            if !menu.is_empty() {
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
                    self.chat_ui.suggestion = (self.chat_ui.suggestion + 1) % menu.len();
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
                    self.chat_ui.suggestion =
                        (self.chat_ui.suggestion + menu.len() - 1) % menu.len();
                }
                let page = complete::rows(r, chat_area);
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::PageDown)) {
                    self.chat_ui.suggestion = (self.chat_ui.suggestion + page).min(menu.len() - 1);
                    reveal = true;
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::PageUp)) {
                    self.chat_ui.suggestion = self.chat_ui.suggestion.saturating_sub(page);
                    reveal = true;
                }
                let enter = confirm(&ctx, Modifiers::NONE);
                if enter || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
                    let picked = self.chat_ui.suggestion % menu.len();
                    let exact = self
                        .drafts
                        .get(&slot)
                        .is_some_and(|s| matches!(s.as_str(), "/tableflip" | "/unflip" | "/shrug"));
                    if enter && exact && picked == 0 {
                        submit = true;
                    } else {
                        self.complete(&ctx, menu.choice(picked));
                    }
                    menu = complete::Menu::default();
                }
            } else if !attached
                && self.drafts.get(&slot).is_none_or(String::is_empty)
                && self.editing.is_none()
                && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp))
            {
                let roots = topics::roots(self.thread_messages());
                if let Some(m) = self.thread_messages().iter().rev().find(|m| {
                    m.author == self.me
                        && self.live_message(m.id)
                        && Poll::parse(body(m)).is_none()
                        && (slot.topic == roots.get(&m.id).copied() || slot.topic == Some(m.id))
                }) {
                    self.begin_edit(m.id);
                }
            } else {
                submit = confirm(
                    &ctx,
                    if self.prefs.appearance.reading.multiline {
                        Modifiers::COMMAND
                    } else {
                        Modifiers::NONE
                    },
                );
            }
            for (mods, key, marker) in [
                (Modifiers::COMMAND, Key::B, "**"),
                (Modifiers::COMMAND, Key::I, "*"),
                (Modifiers::COMMAND, Key::U, "__"),
                (Modifiers::COMMAND | Modifiers::SHIFT, Key::S, "~~"),
                (Modifiers::COMMAND | Modifiers::SHIFT, Key::C, "`"),
            ] {
                if ctx.input_mut(|i| i.consume_key(mods, key)) {
                    self.apply_format(&ctx, marker);
                }
            }
        }
        let requested = self.chat_ui.input_range.take();
        if let Some(range) = &requested {
            let mut state = TextEdit::load_state(&ctx, focus).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(range.start),
                CCursor::new(range.end),
            )));
            state.store(&ctx, focus);
        }
        let draft = self.drafts.entry(slot).or_default();
        let mut field = ui.new_child(UiBuilder::new().id_salt(("write", thread)).max_rect(t));
        field.shrink_clip_rect(t);
        let response = ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(("input-scroll", thread))
            .show(&mut field, |ui| {
                ui.add(
                    TextEdit::multiline(draft)
                        .id(focus)
                        .font(font(NORMAL, size))
                        .desired_width(t.width())
                        .min_size(t.size())
                        .desired_rows(1)
                        .align(Align2::LEFT_CENTER)
                        .char_limit(MAX_TEXT + 1)
                        .frame(egui::Frame::NONE)
                        .hint_text(RichText::new(hint).color(tones().muted))
                        .text_color(tones().fg),
                )
            })
            .inner;
        // A toolbar click surrenders focus while TextEdit processes the
        // pointer event. Restore the requested caret after that transition.
        let outside = ctx.input(|input| {
            (input.pointer.any_pressed() || input.pointer.any_released())
                && input.pointer.interact_pos().is_some_and(|p| !t.contains(p))
        });
        if let Some(range) = requested.filter(|_| outside && !response.changed()) {
            let mut state = TextEdit::load_state(&ctx, focus).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(range.start),
                CCursor::new(range.end),
            )));
            state.store(&ctx, focus);
            self.chat_ui.selection = Some((slot, range));
        } else if (response.changed() || !outside && ui.memory(|m| m.has_focus(focus)))
            && let Some(range) =
                TextEdit::load_state(&ctx, focus).and_then(|s| s.cursor.char_range())
        {
            let range = range.as_sorted_char_range();
            self.chat_ui.selection = Some((slot, range.start.0..range.end.0));
        }
        ctx.accesskit_node_builder(response.id, |node| node.set_label(tr("Escrever mensagem")));
        let new_recipient = thread.private() && std::mem::take(&mut self.inbox.focus_input);
        if (self.chat_ui.focus || new_recipient) && available_input && self.dialog.is_none() {
            self.chat_ui.focus = false;
            response.request_focus()
        }
        border(
            ui,
            r,
            13,
            if response.has_focus() {
                glass(accent_ink(), 215)
            } else {
                rim()
            },
        );
        let quiet = self.editing.is_none() && silent_draft(draft).is_some();
        let ready = (!draft.trim().is_empty() || attached) && available;
        let c = pos2(right - 22., y);
        let send = action(ui, square(c, 31.), "send");
        send.widget_info(|| {
            WidgetInfo::labeled(
                Role::Button,
                ready,
                if quiet {
                    tr("Enviar sem som")
                } else {
                    tr("Enviar")
                },
            )
        });
        bg(
            ui,
            square(c, 31.),
            10,
            if !ready {
                accent_surface()
            } else if send.hovered() {
                accent_hover()
            } else {
                accent_fill()
            },
        );
        solid(
            ui,
            c,
            if waiting {
                ic::CLOCK
            } else if self.editing.is_some() {
                ic::CHECK
            } else if quiet {
                ic::BELL_SLASH
            } else {
                ic::PAPER_PLANE_RIGHT
            },
            17.,
            if ready { tones().fg } else { accent_ink() },
        );
        let send_tip = if self.prefs.appearance.reading.multiline {
            format!(
                "{}   {}  •  {}   Enter",
                tr("Enviar"),
                self.prefs.appearance.reading.send_key(),
                tr("Nova linha")
            )
        } else {
            tr("Enviar   Enter  •  Nova linha   Shift+Enter").to_string()
        };
        let send_tip = if self.editing.is_some() {
            send_tip
        } else {
            format!(
                "{send_tip}\n{}",
                if quiet {
                    tr("Envio sem som. Clique com o botão direito para voltar ao normal.")
                } else {
                    tr("Clique com o botão direito para enviar sem som em versões compatíveis.")
                }
            )
        };
        let send = tip(send, &send_tip);
        if send.secondary_clicked() && self.editing.is_none() && !waiting {
            if let Some(body) = silent_draft(draft) {
                *draft = body.to_owned();
            } else if draft.chars().count() + SILENT.len() < MAX_TEXT {
                draft.insert_str(0, "@silent ");
            } else {
                self.notify(tr("O texto ultrapassa o limite desta mensagem."));
                return;
            }
            let end = draft.chars().count();
            self.chat_ui.focus = true;
            self.chat_ui.input_range = Some(end..end);
            self.chat_ui.dismissed = true;
            ui.ctx().request_repaint();
            return;
        }
        if send.clicked() {
            submit = true;
        }
        if response.changed() {
            self.chat_ui.dismissed = false;
            self.chat_ui.suggestion = 0;
        }
        if submit && (!draft.trim().is_empty() || attached) {
            response.request_focus();
            self.submit_message(&ctx, false);
        } else if ready
            && !self.prefs.appearance.reading.hide_typing
            && response.changed()
            && self
                .last_typing
                .is_none_or(|t| t.elapsed() > Duration::from_secs(1))
        {
            self.chat_action(DirectAction::Typing);
            self.last_typing = Some(Instant::now());
        }
        if response.changed() {
            menu = self.suggestions(&ctx)
        }
        self.chat_ui.suggesting =
            (response.has_focus() || typing) && !menu.is_empty() && self.dialog.is_none();
        if self.chat_ui.suggesting {
            ui.memory_mut(|mem| {
                mem.set_focus_lock_filter(
                    focus,
                    EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        tab: true,
                        ..Default::default()
                    },
                )
            });
            reveal |= response.changed() || self.chat_ui.suggestion != last_choice;
            self.suggestion_list(ui, r, chat_area, menu, reveal);
        }
    }

    pub(super) fn submit_message(&mut self, ctx: &Context, confirmed: bool) {
        let t = self.thread();
        let slot = self.draft_key();
        if self.chat_ui.files.sending(t) {
            return;
        }
        if !self.can_send_to(t) {
            self.sending_offline(t);
            return;
        }
        let Some(draft) = self.drafts.get(&slot) else {
            return;
        };
        let mut text = draft.trim().to_owned();
        let attached = self.editing.is_none() && self.chat_ui.files.attached(slot);
        if text.is_empty() && !attached {
            return;
        }
        let id = self.editing;
        let reference = if let Some(id) = id {
            if !self.live_message(id) {
                self.cancel_edit();
                return;
            }
            let Some(m) = self
                .thread_messages()
                .iter()
                .find(|m| m.id == id && m.author == self.me)
            else {
                self.cancel_edit();
                return;
            };
            let (reference, was_silent, original) = contents(&m.text);
            if was_silent && silent_draft(&text).is_none() {
                text = format!("{SILENT} {text}");
            }
            if let Some((_, info)) = peer_rooms::attachment::Info::parse(original) {
                text = info.message(&text);
            }
            reference
        } else {
            if !attached && text == SILENT {
                self.notify(tr("Escreva uma mensagem após @silent."));
                return;
            }
            if !attached && self.command_text(ctx, &mut text) {
                return;
            }
            self.chat_ui.replies.get(&slot).copied().or({
                if let Filter::Topic(root) = self.chat_ui.filter {
                    Some(Reference::Thread(root))
                } else {
                    None
                }
            })
        };
        if let Some(r) = reference {
            if id.is_none() && !self.thread_messages().iter().any(|m| m.id == r.id()) {
                self.notify(tr("A mensagem original não está mais disponível."));
                return;
            }
            text = r.header() + &text;
        }
        if !confirmed
            && id.is_none()
            && !t.private()
            && let Some(tag) = Audience::parse(split(&text).1)
            && self.admin()
        {
            self.chat_panel(Panel::Broadcast(tag, slot, self.drafts[&slot].clone()));
            return;
        }
        if attached {
            self.post_file(slot, text, reference);
            return;
        }
        if !valid(&text) {
            self.notify(tr("Use de 1 a 1500 caracteres e até 16 linhas."));
            return;
        }
        self.send_draft(ctx, slot, id, text);
    }
}

fn wider(r: Rect) -> bool {
    r.width() > 395.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_key_after_focus_routes_arrows_and_completion_to_the_composer() {
        for (key, suggestions, keep) in [
            (Key::ArrowUp, false, true),
            (Key::ArrowDown, true, true),
            (Key::Tab, true, true),
            (Key::Tab, false, false),
        ] {
            let ctx = Context::default();
            let id = Id::unique("composer");
            let mut draft = String::new();
            for frame in 0..2 {
                let mut input = RawInput::default();
                if frame == 1 {
                    input.events.push(Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    });
                }
                let mut output = ctx.run_ui(input, |ui| {
                    let _ = ui.button("Previous");
                    if ui.memory(|m| m.has_focus(id)) {
                        keep_text_focus(ui.ctx(), suggestions);
                    }
                    let composer = ui.add(TextEdit::multiline(&mut draft).id(id));
                    if frame == 0 {
                        composer.request_focus();
                    }
                    let _ = ui.button("Next");
                });
                output.textures_delta.clear();
            }
            assert_eq!(
                ctx.memory(|m| m.has_focus(id)),
                keep,
                "{key:?}, suggestions={suggestions}"
            );
        }
    }

    #[test]
    fn pasted_web_addresses_wrap_only_ordinary_selected_text() {
        let url = "https://example.org/maps/(day_1)";
        assert_eq!(
            pasted_link("🌙 seleção 日本", &(2..9), url),
            Some(format!("[seleção]({url})"))
        );
        for raw in [
            "",
            "`code`",
            "a\nb",
            "[hidden]",
            "https://example.com",
            "||masked||",
        ] {
            assert!(pasted_link(raw, &(0..raw.chars().count()), url).is_none());
        }
        for url in [
            "https://example.org) invisible",
            "https://example.org)",
            "https://user@example.org/",
            "javascript:void(0)",
        ] {
            assert!(pasted_link("ok", &(0..2), url).is_none());
        }
        assert!(pasted_link("`code`", &(1..5), url).is_none());
        assert!(pasted_link("[label](url)", &(1..6), url).is_none());
    }

    #[test]
    fn formatting_and_insertion_follow_unicode_selections_and_reject_overflow() {
        let mut d = "olá🐈茶".to_owned();
        assert_eq!(replace(&mut d, 3..5, "**", "**", true), Some(5..7));
        assert_eq!(d, "olá**🐈茶**");
        assert_eq!(replace(&mut d, 5..7, "🙏", "", false), Some(6..6));
        assert_eq!(d, "olá**🙏**");
        assert_eq!(
            replace(&mut d, 0..0, &"a".repeat(MAX_TEXT), "", false),
            None
        );
        assert_eq!(d, "olá**🙏**");
    }
}
