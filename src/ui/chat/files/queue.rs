//! Local draft controls use the original slot and token even if a sheet,
//! dragging, or an asynchronous file operation spans more than one frame.
use super::*;
use egui::text::{CCursor, CCursorRange};

#[derive(Clone, Copy)]
struct Item {
    slot: DraftKey,
    token: u64,
}

impl Batch {
    pub(super) fn position(&self, token: u64) -> Option<usize> {
        self.files
            .iter()
            .position(|f| f.file.info().token() == token)
    }

    fn reorder(&mut self, token: u64, to: usize) {
        if to < self.files.len()
            && let Some(from) = self.position(token)
            && let Some(item) = self.files.remove(from)
        {
            self.files.insert(to, item);
            self.selected = to;
        }
    }
}

pub(in crate::ui) struct Rename {
    item: Item,
    stem: String,
    focus: bool,
}

impl Rename {
    pub(in crate::ui::chat) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        if app.draft_key() != self.item.slot
            || app.editing.is_some()
            || app.chat_ui.files.sending(self.item.slot.thread)
        {
            return true;
        }
        let Some(file) = app
            .chat_ui
            .files
            .prepared
            .get_mut(&self.item.slot)
            .and_then(|batch| {
                batch
                    .files
                    .iter_mut()
                    .find(|f| f.file.info().token() == self.item.token)
            })
        else {
            return true;
        };
        let x = r.left();
        let y = r.top() + 59.;
        let w = r.width();
        let suffix = file.file.info().name_parts().1;
        let limit = peer_rooms::attachment::MAX_NAME.saturating_sub(suffix.len());
        let ext = if suffix.is_empty() {
            0.
        } else {
            (width(ui, suffix, BOLD, 14.) + 20.).min(w / 3.)
        };
        let resp = input(
            ui,
            rect(x, y, w - ext, 39.),
            "draft-filename",
            &mut self.stem,
            tr("Nome do anexo"),
            limit,
        );
        if std::mem::take(&mut self.focus) {
            resp.request_focus();
            let mut state = TextEdit::load_state(ui.ctx(), resp.id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(0),
                CCursor::new(self.stem.chars().count()),
            )));
            state.store(ui.ctx(), resp.id);
        }
        if ext > 0. {
            strong(
                ui,
                pos2(r.right() - ext + 10., y + 19.),
                &fit(ui, suffix, ext - 10., BOLD, 14.),
                14.,
                tones().sub,
            );
        }
        let mut candidate = file.file.clone();
        let valid = candidate.rename_stem(&self.stem).is_ok();
        let help = if valid {
            tr(
                "Só muda o nome que vai para o chat. O arquivo original e os metadados ficam intactos.",
            )
        } else {
            tr("Use um nome de arquivo válido, sem caminhos ou espaços nas pontas.")
        };
        paragraph(
            ui,
            rect(x, y + 51., w, 58.),
            help,
            13.,
            if valid { tones().sub } else { CORAL },
        );
        let right = r.right() - 120.;
        let bottom = r.bottom() - 43.;
        if button(
            ui,
            rect(right - 130., bottom, 120., 38.),
            "draft-name-cancel",
            "",
            tr("Cancelar"),
            Btn::Soft,
        ) {
            app.chat_ui.focus = true;
            return true;
        }
        let confirm = rect(right, bottom, 120., 38.);
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if valid {
            if button(
                ui,
                confirm,
                "draft-name-save",
                ic::CHECK,
                tr("Salvar"),
                Btn::Main,
            ) || enter
            {
                file.file = candidate;
                app.chat_ui.focus = true;
                return true;
            }
        } else {
            bg(ui, confirm, 8, tones().field);
            middle(ui, confirm.center(), tr("Salvar"), BOLD, 13., tones().muted);
            if enter {
                resp.request_focus();
            }
        }
        false
    }
}

fn tile(ui: &Ui, stored: &Stored, frame: Rect) -> bool {
    let info = stored.file.info();
    if !info.spoiler
        && let Some(pic) = &stored.picture
    {
        let size = cards::picture_size(pic, frame.width(), frame.height());
        art(
            ui,
            &pic.image,
            Rect::from_center_size(frame.center(), size),
            6,
            full_uv(),
        );
        true
    } else {
        glyph(
            ui,
            frame.center(),
            if info.spoiler {
                ic::EYE_SLASH
            } else {
                cards::icon(info)
            },
            24.,
            accent_ink(),
        );
        false
    }
}

impl Batch {
    fn strip(&mut self, ui: &Ui, slot: DraftKey, row: Rect, sending: bool) -> Option<Gallery> {
        let step = (row.width() + 6.) / self.files.len() as f32;
        let mut movement = None;
        let mut open = None;
        for (i, stored) in self.files.iter().enumerate() {
            let info = stored.file.info();
            let token = info.token();
            let card = rect(
                row.left() + i as f32 * step,
                row.top(),
                step - 6.,
                row.height(),
            );
            let selected = self.selected == i;
            let id = ("draft-file", i);
            #[cfg(debug_assertions)]
            if ui.is_rect_visible(card) {
                qa::target(id, card.center());
            }
            let resp = ui.interact(
                card,
                ui.scope_id().with(id),
                if sending {
                    Sense::hover()
                } else {
                    Sense::click_and_drag()
                },
            );
            let resp = if sending {
                resp
            } else {
                resp.dnd_set_drag_payload(Item { slot, token });
                resp.on_hover_cursor(CursorIcon::Grab)
                    .on_hover_and_drag_cursor(CursorIcon::Grabbing)
            };
            let over = !sending
                && resp
                    .dnd_hover_payload::<Item>()
                    .is_some_and(|item| item.slot == slot && item.token != token);
            if !sending
                && let Some(item) = resp.dnd_release_payload::<Item>()
                && item.slot == slot
            {
                movement = Some((item.token, i));
            }
            bg(
                ui,
                card,
                9,
                if selected || over {
                    accent_surface()
                } else if resp.hovered() {
                    tones().line
                } else {
                    tones().field
                },
            );
            let mut view = card.shrink(5.);
            if card.width() < 78. {
                view.min.y += 13.;
            }
            let preview = tile(ui, stored, view);
            if selected || over {
                border(ui, card, 9, accent_ink());
                if over {
                    border(ui, card.shrink(2.), 8, accent_ink());
                }
            }
            let size = if card.width() < 78. { 15. } else { 19. };
            let number = rect(card.left() + 4., card.top() + 4., size, size);
            bg(
                ui,
                number,
                6,
                if selected { accent_ink() } else { tones().base },
            );
            middle(
                ui,
                number.center(),
                &(i + 1).to_string(),
                BOLD,
                11.,
                if selected { tones().base } else { tones().fg },
            );
            tab_state(&resp, &info.name, selected);
            let resp = tip(resp, &info.name);
            if !sending && resp.clicked() {
                self.selected = i;
                if preview && resp.double_clicked() {
                    open = Some(Gallery::draft(slot, token));
                }
            }
        }
        if let Some((token, to)) = movement {
            self.reorder(token, to);
        }
        open
    }
}

impl App {
    pub(in crate::ui::chat) fn draft_file(&mut self, ui: &Ui, r: Rect) -> f32 {
        if self.editing.is_some() {
            return 0.;
        }
        let slot = self.draft_key();
        let t = slot.thread;
        let files = &mut self.chat_ui.files;
        let sending = files.sending(t);
        let Some(batch) = files.prepared.get_mut(&slot) else {
            if sending {
                label(
                    ui,
                    pos2(r.left() + 7., r.top() - 14.),
                    tr("Preparando anexo…"),
                    12.,
                    tones().sub,
                );
                return 27.;
            }
            return 0.;
        };
        let multiple = batch.files.len() > 1;
        let w = r.width().min(if multiple { 586. } else { 490. });
        let audio = !sending
            && batch
                .files
                .get(batch.selected)
                .is_some_and(|f| !f.file.info().spoiler && player::playable(f.file.info()));
        let extra = if audio { 44. } else { 0. };
        let stacked = !sending && w < 335.;
        let h = if stacked {
            78.
        } else if multiple {
            48.
        } else {
            63.
        };
        let b = rect(r.left(), r.top() - h - extra - 6., w, h);
        let mut panel = None;
        let mut height = h + extra + 9.;
        if multiple {
            let strip = if w < 335. { 58. } else { 76. };
            let row = rect(b.left(), b.top() - strip - 5., w, strip);
            let before = batch.selected;
            panel = batch.strip(ui, slot, row, sending).map(Panel::Preview);
            self.chat_ui.focus |= batch.selected != before;
            height += strip + 5.;
        }
        let selected = batch.selected;
        let count = batch.files.len();
        let stored = &mut batch.files[selected];
        let info = stored.file.info();
        let token = info.token();
        let hidden = info.spoiler;
        let preview = !hidden && stored.picture.is_some();
        bg(ui, b, 10, tones().field);
        border(ui, b, 10, tones().line);
        let mut left = b.left() + 12.;
        if !multiple {
            let thumb = square(b.left_center() + vec2(31., 0.), 47.);
            if tile(ui, stored, thumb)
                && !sending
                && tip(action(ui, thumb, "draft-preview"), tr("Ampliar imagem")).clicked()
            {
                panel = Some(Panel::Preview(Gallery::draft(slot, token)));
            }
            left += 50.;
        }
        let mut x = b.right() - 18.;
        let buttons = if stacked {
            b.bottom() - 18.
        } else {
            b.center().y
        };
        let mut remove = false;
        let mut spoiler = false;
        let mut move_to = None;
        let mut control = |id, icon, hint, ink| {
            let pressed = icon_btn(ui, square(pos2(x, buttons), 27.), id, icon, hint, ink);
            x -= 31.;
            pressed
        };
        if sending {
            glyph(
                ui,
                b.right_center() - vec2(22., 0.),
                ic::CLOCK,
                19.,
                tones().sub,
            );
            x -= 22.;
        } else {
            remove = control("draft-remove", ic::TRASH, tr("Remover anexo"), CORAL);
            spoiler = control(
                "draft-spoiler",
                if hidden { ic::EYE } else { ic::EYE_SLASH },
                if hidden {
                    tr("Remover spoiler")
                } else {
                    tr("Marcar como spoiler")
                },
                if hidden { accent_ink() } else { tones().sub },
            );
            if control(
                "draft-rename",
                ic::PENCIL_SIMPLE,
                tr("Renomear anexo"),
                tones().sub,
            ) {
                panel = Some(Panel::Rename(Rename {
                    item: Item { slot, token },
                    stem: info.name_parts().0.into(),
                    focus: true,
                }));
            }
            if multiple {
                if preview
                    && control(
                        "draft-preview",
                        ic::MAGNIFYING_GLASS_PLUS,
                        tr("Ampliar imagem"),
                        tones().sub,
                    )
                {
                    panel = Some(Panel::Preview(Gallery::draft(slot, token)));
                }
                if selected + 1 < count
                    && control(
                        "draft-later",
                        ic::ARROW_RIGHT,
                        tr("Mover para a direita"),
                        tones().sub,
                    )
                {
                    move_to = Some(selected + 1);
                }
                if selected > 0
                    && control(
                        "draft-earlier",
                        ic::ARROW_LEFT,
                        tr("Mover para a esquerda"),
                        tones().sub,
                    )
                {
                    move_to = Some(selected - 1);
                }
            }
        }
        let (available, y) = if stacked {
            (b.right() - left - 10., b.top() + 23.)
        } else {
            ((x - left + 8.).max(0.), b.center().y)
        };
        let name = strong(
            ui,
            pos2(left, y - 9.),
            &fit(ui, &info.name, available, BOLD, 13.),
            13.,
            tones().fg,
        );
        tip(
            ui.interact(
                name,
                ui.scope_id().with("draft-current-name"),
                Sense::hover(),
            ),
            &info.name,
        );
        let line = if hidden {
            format!("{} · {}", format_size(info.size), tr("Spoiler"))
        } else if multiple && available > 226. {
            format!(
                "{} · {}",
                format_size(info.size),
                tr("Arraste para reordenar")
            )
        } else {
            format_size(info.size)
        };
        label(
            ui,
            pos2(left, y + 10.),
            &fit(ui, &line, available, NORMAL, 12.),
            12.,
            tones().muted,
        );
        if spoiler {
            stored.file.set_spoiler(!hidden);
        }
        if let Some(to) = move_to {
            batch.reorder(token, to);
        }
        if remove {
            files.take(slot, selected);
        }
        self.chat_ui.focus |= spoiler || remove || move_to.is_some();
        if audio && files.audio_controls(ui, rect(b.left(), b.bottom() + 2., b.width(), 40.), None)
        {
            self.listen(ui.ctx(), None);
        }
        if let Some(panel) = panel {
            self.chat_panel(panel);
        }
        height
    }
}
#[cfg(debug_assertions)]
impl Files {
    pub(in crate::ui) fn queue_sample(&self, slot: DraftKey) -> (usize, usize, usize) {
        let Some(batch) = self.prepared.get(&slot) else {
            return (0, 0, 0);
        };
        let locate = |predicate: fn(&Info) -> bool| {
            batch
                .files
                .iter()
                .position(|item| predicate(item.file.info()))
                .map_or(0, |i| i + 1)
        };
        (
            batch.selected + 1,
            locate(|f| f.name == "Farol à noite.png"),
            locate(|f| f.spoiler),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_and_removing_drafts_preserves_bytes_spoilers_and_selection() {
        let mut batch = Batch::default();
        for n in 0..4 {
            let mut file = File::new(format!("{n}.png"), vec![n]).unwrap();
            file.set_spoiler(n == 1);
            batch.files.push_back(Stored {
                file,
                picture: None,
            });
        }
        let token = batch.files[1].file.info().token();
        let order = |batch: &Batch| {
            batch
                .files
                .iter()
                .map(|s| s.file.data()[0])
                .collect::<Vec<_>>()
        };
        batch.reorder(token, 3);
        assert_eq!(order(&batch), [0, 2, 3, 1]);
        assert_eq!(batch.selected, 3);
        assert!(batch.files[3].file.info().spoiler);
        batch.remove(0);
        assert_eq!(batch.selected, 2);
        batch.reorder(token, 0);
        assert_eq!(order(&batch), [1, 2, 3]);
        assert_eq!(batch.selected, 0);
        batch.reorder(token, 3);
        batch.remove(0);
        batch.reorder(token, 1);
        assert_eq!(order(&batch), [2, 3]);
        assert_eq!(batch.selected, 0);
        assert!(batch.files.iter().all(|s| !s.file.info().spoiler));
    }
}
