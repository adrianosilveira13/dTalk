//! A viewer is tied to a visible conversation or to one local draft, never both.
//! Browsing is offline, never a request to another device.
use super::*;

#[derive(Clone, Copy)]
struct View {
    zoom: f32,
    pan: Vec2,
}

impl Default for View {
    fn default() -> Self {
        Self {
            zoom: 1.,
            pan: Vec2::ZERO,
        }
    }
}

impl View {
    fn scale(&mut self, to: f32, anchor: Vec2) {
        let next = to.clamp(1., 8.);
        self.pan = anchor + (self.pan - anchor) * (next / self.zoom);
        self.zoom = next;
    }

    fn bounds(&mut self, area: Rect, source: Vec2) -> (Rect, Rect) {
        let fit = (area.width() / source.x)
            .min(area.height() / source.y)
            .min(3.);
        let size = source * (fit * self.zoom);
        let limit = (size - area.size()).max(Vec2::ZERO) * 0.5;
        self.pan = self.pan.clamp(-limit, limit);
        let raw = Rect::from_center_size(area.center() + self.pan, size);
        let shown = raw.intersect(area);
        let uv = |p: Pos2| {
            ((p - raw.min) / size)
                .clamp(Vec2::ZERO, Vec2::splat(1.))
                .to_pos2()
        };
        (shown, Rect::from_min_max(uv(shown.min), uv(shown.max)))
    }
}

pub(in crate::ui) struct Gallery {
    // Drafts use their transfer token, published pictures use the message id.
    id: u64,
    draft: Option<DraftKey>,
    pub(in crate::ui) expanded: bool,
    view: View,
    #[cfg(debug_assertions)]
    pub(in crate::ui) observation: (usize, usize, u32),
}

impl Gallery {
    pub(in crate::ui::chat) fn new(id: u64) -> Self {
        Self {
            id,
            draft: None,
            expanded: false,
            view: View::default(),
            #[cfg(debug_assertions)]
            observation: (0, 0, 0),
        }
    }

    pub(super) fn draft(slot: DraftKey, token: u64) -> Self {
        Self {
            draft: Some(slot),
            ..Self::new(token)
        }
    }

    fn ids(&self, app: &App) -> Vec<u64> {
        if let Some(slot) = self.draft {
            if slot != app.draft_key()
                || app.editing.is_some()
                || app.chat_ui.files.sending(slot.thread)
            {
                return Vec::new();
            }
            return app
                .chat_ui
                .files
                .prepared
                .get(&slot)
                .into_iter()
                .flat_map(|batch| batch.files.iter())
                .filter(|item| !item.file.info().spoiler && item.picture.is_some())
                .map(|item| item.file.info().token())
                .collect();
        }
        let thread = app.thread();
        let marks = app.chat_ui.marks.get(&thread);
        let mut list = Vec::new();
        let roots = matches!(app.chat_ui.filter, model::Filter::Topic(_))
            .then(|| super::super::topics::roots(app.thread_messages()))
            .unwrap_or_default();
        for row in app.thread_messages() {
            if !row.text.contains("\nmanga://file/") {
                continue;
            }
            if let model::Filter::Topic(root) = app.chat_ui.filter
                && row.id != root
                && roots.get(&row.id) != Some(&root)
            {
                continue;
            }
            let Some((_, info)) = Info::parse(model::body(row)) else {
                continue;
            };
            let revealed = marks.is_some_and(|m| m.file_revealed(row.id));
            if app.file_picture(row.id, &info, revealed).is_some() {
                list.push(row.id);
            }
        }
        list
    }

    pub(in crate::ui::chat) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        let t = app.thread();
        let list = self.ids(app);
        let Some(mut index) = list.iter().position(|id| *id == self.id) else {
            return true;
        };
        let key = |k| ui.ctx().input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let a = pos2(r.center().x, r.top() + 16.);
        if list.len() > 1 {
            let prev = icon_btn(
                ui,
                square(a - vec2(56., 0.), 30.),
                "picture-prev",
                ic::CARET_LEFT,
                tr("Imagem anterior"),
                tones().sub,
            ) || key(Key::ArrowLeft);
            let next = icon_btn(
                ui,
                square(a + vec2(56., 0.), 30.),
                "picture-next",
                ic::CARET_RIGHT,
                tr("Próxima imagem"),
                tones().sub,
            ) || key(Key::ArrowRight);
            if prev || next {
                index = if prev {
                    index.checked_sub(1).unwrap_or(list.len() - 1)
                } else {
                    (index + 1) % list.len()
                };
                self.id = list[index];
                self.view = View::default();
            }
            middle(
                ui,
                a,
                &format!("{} / {}", index + 1, list.len()),
                BOLD,
                13.,
                tones().sub,
            );
        }
        if icon_btn(
            ui,
            square(pos2(r.right() - 53., a.y), 30.),
            "picture-expand",
            if self.expanded {
                ic::CORNERS_IN
            } else {
                ic::CORNERS_OUT
            },
            if self.expanded {
                tr("Reduzir visualizador")
            } else {
                tr("Ampliar visualizador")
            },
            tones().sub,
        ) || key(Key::F)
        {
            self.expanded = !self.expanded;
            ui.ctx().request_repaint();
        }
        let files = &mut app.chat_ui.files;
        let stored = if let Some(slot) = self.draft {
            files.prepared.get_mut(&slot).and_then(|batch| {
                batch.selected = batch.position(self.id)?;
                batch.files.get_mut(batch.selected)
            })
        } else {
            files
                .ready
                .iter_mut()
                .find(|(target, id, _)| *target == t && *id == self.id)
                .map(|(_, _, item)| item)
        };
        let Some(stored) = stored else { return true };
        let Some(pic) = stored.picture.as_mut() else {
            return true;
        };
        let area = r.with_min_y(r.top() + 43.).with_max_y(r.bottom() - 53.);
        let y = r.bottom() - 19.;
        let mut x = r.left() + 15.;
        if pic.frames.frames.len() > 1 {
            if icon_btn(
                ui,
                square(pos2(x, y), 31.),
                "animate-gif",
                if pic.playing { ic::PAUSE } else { ic::PLAY },
                if pic.playing {
                    tr("Pausar")
                } else {
                    tr("Reproduzir")
                },
                accent_ink(),
            ) || key(Key::Space)
            {
                pic.playing = !pic.playing;
                pic.next = Instant::now();
                ui.ctx().request_repaint();
            }
            x += 38.;
        }
        if app.foreground {
            pic.tick(ui.ctx());
        }
        if icon_btn(
            ui,
            square(pos2(x, y), 31.),
            "copy-image",
            ic::COPY,
            tr("Copiar prévia"),
            tones().sub,
        ) || ui
            .ctx()
            .input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::C))
            || ui.input(|i| i.events.iter().any(|e| matches!(e, Event::Copy)))
        {
            ui.ctx()
                .copy_image(image_data(&pic.frames.frames[pic.frame].0));
        }
        x += 25.;
        let z = r.right() - 221.;
        label(
            ui,
            pos2(x, y),
            &fit(ui, &stored.file.info().name, z - x - 90., NORMAL, 13.),
            13.,
            tones().sub,
        );
        let out = icon_btn(
            ui,
            square(pos2(z - 59., y), 30.),
            "picture-out",
            ic::MAGNIFYING_GLASS_MINUS,
            tr("Diminuir zoom"),
            tones().sub,
        ) || key(Key::Minus);
        let enlarge = icon_btn(
            ui,
            square(pos2(z + 59., y), 30.),
            "picture-in",
            ic::MAGNIFYING_GLASS_PLUS,
            tr("Aumentar zoom"),
            tones().sub,
        ) || key(Key::Equals)
            || key(Key::Plus);
        let percentage = rect(z - 36., y - 15., 72., 30.);
        let reset = tip(
            action(ui, percentage, "picture-fit"),
            tr("Ajustar à janela"),
        )
        .clicked()
            || key(Key::Num0);
        let drag = ui
            .interact(
                area,
                ui.scope_id().with("pan-picture"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(if self.view.zoom > 1. {
                CursorIcon::Grab
            } else {
                CursorIcon::ZoomIn
            })
            .on_hover_and_drag_cursor(CursorIcon::Grabbing);
        if reset {
            self.view = View::default();
        } else if out || enlarge {
            self.view.scale(
                self.view.zoom * if out { 1. / 1.5 } else { 1.5 },
                Vec2::ZERO,
            );
        } else if drag.dragged() {
            self.view.pan += drag.drag_delta();
        } else if let Some(at) = drag.hover_pos() {
            let anchor = at - area.center();
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if drag.double_clicked() {
                self.view
                    .scale(if self.view.zoom > 1. { 1. } else { 2. }, anchor);
            } else if wheel.abs() > 0.1 {
                self.view
                    .scale(self.view.zoom * (wheel / 200.).exp(), anchor);
            }
        }
        let percent = (self.view.zoom * 100.).round() as u32;
        middle(
            ui,
            percentage.center(),
            &format!("{percent}%"),
            BOLD,
            13.,
            if percent == 100 {
                tones().sub
            } else {
                accent_ink()
            },
        );
        let (target, uv) = self.view.bounds(area, pic.image.resolution_vec2());
        bg(ui, area, 9, tones().base);
        art(ui, &pic.image, target, 8, uv);
        #[cfg(debug_assertions)]
        {
            self.observation = (index + 1, list.len(), percent);
            qa::target("picture-stage", area.center());
        }
        if button(
            ui,
            rect(r.right() - 127., y - 18., 127., 36.),
            "save-image",
            if self.draft.is_some() {
                ic::CHECK
            } else {
                ic::DOWNLOAD_SIMPLE
            },
            if self.draft.is_some() {
                tr("Voltar")
            } else {
                tr("Salvar")
            },
            Btn::Main,
        ) {
            if self.draft.is_some() {
                app.chat_ui.focus = true;
            } else {
                app.open_file(ui.ctx(), self.id);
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
    fn zoom_preserves_the_anchor_and_limits_drag_to_the_image() {
        let area = Rect::from_center_size(Pos2::ZERO, vec2(800., 400.));
        let image = vec2(1600., 800.);
        let mut v = View::default();
        assert_eq!(v.bounds(area, image), (area, full_uv()));
        v.scale(2., vec2(200., 0.));
        let (target, uv) = v.bounds(area, image);
        assert_eq!(target, area);
        assert_eq!(uv, Rect::from_min_max(pos2(0.375, 0.25), pos2(0.875, 0.75)));
        v.pan = vec2(10000., -10000.);
        assert_eq!(
            v.bounds(area, image).1,
            Rect::from_min_max(pos2(0., 0.5), pos2(0.5, 1.))
        );
        v.scale(0., Vec2::ZERO);
        assert_eq!(v.bounds(area, image), (area, full_uv()));
        assert_eq!(v.pan, Vec2::ZERO);
    }
}
