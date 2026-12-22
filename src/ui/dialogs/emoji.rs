//! Stable while picking several emoji. Recently used entries move to the
//! front the next time the palette opens. Only text uses the full catalog.
use super::*;
use chat::emoji::{self as catalog, TONES};

pub(in crate::ui) struct Picker {
    pub(super) message: Option<u64>,
    query: String,
    order: Vec<usize>,
    results: Vec<usize>,
    category: u8,
    shades: bool,
    cursor: usize,
    focus: bool,
    grid: bool,
}

impl App {
    pub(in crate::ui) fn emoji_picker(&mut self, message: Option<u64>) {
        let order = catalog::order(message.is_some(), &self.chat_ui.recent_emoji);
        self.dialog = Some(Dialog::Emoji(Box::new(Picker {
            message,
            query: String::new(),
            results: order.clone(),
            order,
            category: 0,
            shades: false,
            cursor: 0,
            focus: true,
            grid: false,
        })));
    }
}

const MAX_COLUMNS: usize = 8;
const HEIGHT: f32 = 40.;

impl Picker {
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn observation(&self) -> (u8, usize) {
        (self.category, self.results.len())
    }
    fn filter(&mut self) {
        self.results = catalog::find(&self.order, &self.query, self.category);
        self.cursor = 0;
        self.grid = false;
    }

    fn categories(&mut self, ui: &mut Ui, r: Rect, tone: &mut usize) -> bool {
        bg(ui, r, 8, tones().base);
        let r = r.shrink(3.);
        if self.shades {
            let labels = [
                tr("Tom padrão"),
                tr("Pele clara"),
                tr("Pele morena clara"),
                tr("Pele morena"),
                tr("Pele morena escura"),
                tr("Pele escura"),
            ];
            let width = r.width() / TONES.len() as f32;
            for (i, suffix) in TONES.iter().enumerate() {
                let b = rect(r.left() + width * i as f32, r.top(), width - 1., r.height());
                let a = action(ui, b, format!("emoji-tone-{i}"));
                let label = labels[i];
                a.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
                if *tone == i || a.has_focus() || a.hovered() {
                    bg(
                        ui,
                        b,
                        6,
                        if *tone == i {
                            accent_surface()
                        } else {
                            tones().over
                        },
                    );
                }
                middle(
                    ui,
                    b.center(),
                    &format!("👋{suffix}"),
                    NORMAL,
                    20.,
                    tones().fg,
                );
                if tip(a, label).clicked() {
                    *tone = i;
                    self.shades = false;
                    self.focus = true;
                }
            }
            return false;
        }
        let groups = [
            (ic::GRID_FOUR, tr("Todos")),
            (ic::SMILEY, tr("Carinhas e emoções")),
            (ic::HAND_WAVING, tr("Pessoas e gestos")),
            (ic::PAW_PRINT, tr("Animais e natureza")),
            (ic::HAMBURGER, tr("Comidas e bebidas")),
            (ic::AIRPLANE, tr("Viagens e lugares")),
            (ic::SOCCER_BALL, tr("Atividades")),
            (ic::LIGHTBULB, tr("Objetos")),
            (ic::HASH, tr("Símbolos e bandeiras")),
        ];
        let width = r.width() / groups.len() as f32;
        let mut changed = false;
        for (i, (symbol, label)) in groups.iter().enumerate() {
            let b = rect(r.left() + width * i as f32, r.top(), width - 1., r.height());
            let active = self.category == i as u8;
            if active {
                bg(ui, b, 6, accent_surface());
            }
            if icon_btn(
                ui,
                b,
                &format!("emoji-category-{i}"),
                symbol,
                label,
                if active { accent_ink() } else { tones().sub },
            ) {
                self.category = i as u8;
                self.query.clear();
                self.focus = true;
                self.filter();
                changed = true;
            }
        }
        changed
    }

    fn keys(&mut self, input: &mut InputState, columns: usize) -> (bool, bool, bool) {
        if self.results.is_empty() {
            return (false, false, false);
        }
        let next = if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
            columns as isize
        } else if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
            -(columns as isize)
        } else if (self.grid || self.query.is_empty())
            && input.consume_key(Modifiers::NONE, Key::ArrowRight)
        {
            1
        } else if (self.grid || self.query.is_empty())
            && input.consume_key(Modifiers::NONE, Key::ArrowLeft)
        {
            -1
        } else {
            0
        };
        if next != 0 {
            self.grid = true;
            self.cursor =
                (self.cursor as isize + next).rem_euclid(self.results.len() as isize) as usize;
        }
        let multiple = input.consume_key(Modifiers::SHIFT, Key::Enter);
        (
            next != 0,
            multiple || input.consume_key(Modifiers::NONE, Key::Enter),
            multiple,
        )
    }

    pub(super) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        if self.message.is_some_and(|id| {
            !app.live_message(id) || !app.thread_messages().iter().any(|m| m.id == id)
        }) || ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::E))
        {
            return true;
        }
        let text_mode = self.message.is_none();
        let columns = (((r.width() - 8.) / 37.).floor() as usize).clamp(4, MAX_COLUMNS);
        let (moved, enter, mut multiple) = ui.input_mut(|input| self.keys(input, columns));
        let bar = rect(r.left(), r.top() + 38., r.width(), 35.);
        let search = input(
            ui,
            bar.with_max_x(bar.right() - if text_mode { 42. } else { 0. }),
            "emoji-search",
            &mut self.query,
            tr("Buscar emoji"),
            42,
        );
        if std::mem::take(&mut self.focus) {
            search.request_focus();
        }
        let mut reset = search.changed();
        if reset {
            self.category = 0;
            self.shades = false;
            self.filter();
        } else if search.clicked() {
            self.grid = false;
        }
        let mut top = bar.bottom() + 9.;
        if text_mode {
            let b = square(bar.right_center() - vec2(17., 0.), 34.);
            let a = action(ui, b, "emoji-tones");
            let name = tr("Tom de pele");
            a.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
            bg(
                ui,
                b,
                8,
                if self.shades {
                    accent_surface()
                } else if a.hovered() {
                    tones().over
                } else {
                    tones().base
                },
            );
            let hand = format!("👋{}", TONES[app.chat_ui.emoji_tone]);
            middle(ui, b.center(), &hand, NORMAL, 20., tones().fg);
            if tip(a, name).clicked() {
                self.shades = !self.shades;
            }
            reset |= self.categories(
                ui,
                rect(r.left(), top, r.width(), 38.),
                &mut app.chat_ui.emoji_tone,
            );
            top += 46.;
        }
        let hint = tr("Segure Shift para escolher mais");
        let hint_width = width(ui, hint, NORMAL, 11.5);
        let stacked = r.width() - hint_width < 150. && r.bottom() - top >= 126.;
        let list = r
            .with_min_y(top)
            .with_max_y(r.bottom() - if stacked { 45. } else { 27. });
        if self.results.is_empty() {
            middle(
                ui,
                list.center(),
                tr("Nenhum resultado"),
                BOLD,
                15.,
                tones().muted,
            );
            return false;
        }
        let mut selected = enter.then_some(self.results[self.cursor]);
        let mut child = ui.new_child(UiBuilder::new().id_salt("emoji-choices").max_rect(list));
        child.shrink_clip_rect(list);
        let mut scroll = ScrollArea::vertical().id_salt(("emoji-list", text_mode));
        if reset || self.cursor == 0 && moved {
            scroll = scroll.vertical_scroll_offset(0.);
        } else if moved {
            let stride = HEIGHT + child.spacing().item_spacing.y;
            scroll = scroll.vertical_scroll_offset(
                ((self.cursor / columns) as f32 * stride + HEIGHT * 0.5 - list.height() * 0.5)
                    .max(0.),
            );
        }
        let mut hovered = None;
        let message = self
            .message
            .and_then(|id| app.thread_messages().iter().find(|m| m.id == id));
        let tone = if text_mode { app.chat_ui.emoji_tone } else { 0 };
        let entries = catalog::catalog();
        scroll.show_rows(
            &mut child,
            HEIGHT,
            self.results.len().div_ceil(columns),
            |ui, range| {
                let col_width = (list.width() - 8.) / columns as f32;
                for row in range {
                    let (row_rect, _) =
                        ui.allocate_exact_size(vec2(list.width() - 8., HEIGHT), Sense::hover());
                    for (j, &i) in self.results[row * columns..]
                        .iter()
                        .take(columns)
                        .enumerate()
                    {
                        let item = &entries[i];
                        let icon = item.symbol(tone);
                        let c = row_rect.left_center() + vec2((j as f32 + 0.5) * col_width, 0.);
                        let a = action(
                            ui,
                            square(c, (col_width - 2.).min(38.)),
                            ("emoji", item.base),
                        );
                        a.widget_info(|| {
                            WidgetInfo::labeled(Role::Button, ui.is_enabled(), item.name)
                        });
                        let active = message.is_some_and(|m| {
                            m.reactions
                                .iter()
                                .any(|v| Some(v.icon) == item.reaction && v.users.contains(&app.me))
                        });
                        let current = row * columns + j == self.cursor;
                        if a.hovered() {
                            hovered = Some(i);
                        }
                        if current || active || a.has_focus() || a.hovered() {
                            bg(
                                ui,
                                a.rect,
                                8,
                                if active {
                                    accent_surface()
                                } else {
                                    tones().over
                                },
                            );
                            if active || current {
                                border(ui, a.rect, 8, if active { GREEN } else { accent_ink() });
                            }
                        }
                        centered_ink(ui, c, &icon, NORMAL, 22., tones().fg);
                        if tip(a, &format!("{}   :{}:", item.name, item.code)).clicked() {
                            selected = Some(i);
                            multiple = ui.input(|i| i.modifiers.shift);
                        }
                    }
                }
            },
        );
        let item = &entries[hovered.unwrap_or(self.results[self.cursor])];
        let x = r.left() + 4.;
        let y = r.bottom() - 9.;
        let space = if stacked {
            r.width()
        } else {
            (r.width() - hint_width - 15.).max(r.width() * 0.43)
        };
        strong(
            ui,
            pos2(x, y - if stacked { 18. } else { 0. }),
            &fit(ui, item.name, space - 10., BOLD, 11.5),
            11.5,
            accent_ink(),
        );
        text(
            ui,
            pos2(if stacked { x } else { r.right() - 4. }, y),
            if stacked {
                Align2::LEFT_CENTER
            } else {
                Align2::RIGHT_CENTER
            },
            &fit(
                ui,
                hint,
                if stacked {
                    r.width() - 8.
                } else {
                    r.width() - space - 6.
                },
                NORMAL,
                11.5,
            ),
            NORMAL,
            11.5,
            tones().muted,
        );
        if let Some(i) = selected {
            let item = &entries[i];
            if let Some(id) = self.message {
                if let Some(icon) = item.reaction {
                    app.chat_intent(ui.ctx(), chat::Intent::React(id, icon));
                }
            } else {
                app.insert_text(ui.ctx(), &item.symbol(tone));
            }
            app.remember_emoji(item.base);
            if !multiple {
                return true;
            }
            self.query.clear();
            self.shades = false;
            self.filter();
            self.grid = true;
            self.focus = true;
            self.cursor = self.results.iter().position(|&idx| idx == i).unwrap_or(0);
        }
        false
    }
}
