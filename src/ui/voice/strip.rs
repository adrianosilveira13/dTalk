//! The roster and the set of published screens have different cardinalities.
//! The strip is a viewport over either, never the source of a subscription.
use super::*;

const GAP: f32 = 10.;

// Size cards from the viewport, so people joining a call do not resize
// everyone else. Center just the visible cards, including screen cards.
fn row_layout(r: Rect, count: usize) -> (usize, f32, f32) {
    let min_width = if count == 3 && r.width() < 416. {
        102.
    } else {
        132.
    };
    let capacity = (((r.width() + GAP) / (min_width + GAP)).floor() as usize).max(1);
    let width = ((r.width() + GAP) / capacity as f32 - GAP).min(188.);
    let visible = count.min(capacity);
    let used = visible as f32 * width + visible.saturating_sub(1) as f32 * GAP;
    (capacity, width, r.center().x - used / 2.)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Card {
    Person(Uid),
    Screen(Uid),
}

fn cards(room: &Room) -> Vec<Card> {
    let mut items = Vec::with_capacity(room.members.len() + room.broadcasts.len());
    for person in &room.members {
        items.push(Card::Person(person.id));
        if room.broadcast(person.id).is_some() {
            items.push(Card::Screen(person.id));
        }
    }
    items
}

#[derive(Default)]
pub(in crate::ui) struct Strip {
    room: Uid,
    first: usize,
    capacity: usize,
    wheel: f32,
    selected: Option<Uid>,
    cursor: Option<Card>,
}

impl Strip {
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn position(&self) -> usize {
        self.first
    }

    fn show(&mut self, index: usize) {
        if index < self.first {
            self.first = index;
        } else if index >= self.first + self.capacity {
            self.first = index + 1 - self.capacity;
        }
    }
    fn layout(&mut self, room: Uid, list: &[Card], capacity: usize, selected: Option<Uid>) {
        if self.room != room {
            *self = Self {
                room,
                ..Self::default()
            };
        }
        let reveal = selected != self.selected || capacity != self.capacity;
        self.capacity = capacity.max(1);
        self.selected = selected;
        if reveal
            && let Some(index) = list
                .iter()
                .position(|&c| Some(c) == selected.map(Card::Screen))
        {
            self.show(index);
        }
        self.first = self.first.min(list.len().saturating_sub(self.capacity));
        if self.cursor.is_some_and(|key| {
            !list
                .iter()
                .skip(self.first)
                .take(self.capacity)
                .any(|&c| c == key)
        }) {
            self.cursor = None;
        }
    }
    fn move_by(&mut self, count: usize, steps: isize) {
        self.first = self
            .first
            .saturating_add_signed(steps)
            .min(count.saturating_sub(self.capacity));
        self.cursor = None;
    }
    fn navigate(&mut self, list: &[Card], key: Key) {
        if list.is_empty() {
            return;
        }
        let at = self
            .cursor
            .and_then(|id| list.iter().position(|&c| c == id));
        let to = match key {
            Key::Home => 0,
            Key::End => list.len() - 1,
            Key::ArrowLeft => at.unwrap_or(self.first).saturating_sub(1),
            Key::ArrowRight => at.map_or(self.first, |i| (i + 1).min(list.len() - 1)),
            _ => return,
        };
        self.show(to);
        self.cursor = Some(list[to]);
    }
    fn scroll(&mut self, ui: &Ui, r: Rect, count: usize) {
        if !ui.rect_contains_pointer(r) || self.capacity >= count {
            return;
        }
        let amount = ui.input(|input| {
            input
                .events
                .iter()
                .filter_map(|event| {
                    let Event::MouseWheel {
                        unit,
                        delta,
                        modifiers,
                        ..
                    } = event
                    else {
                        return None;
                    };
                    if modifiers.command || modifiers.ctrl {
                        return None;
                    }
                    let d = if delta.x.abs() > delta.y.abs() {
                        delta.x
                    } else {
                        delta.y
                    };
                    Some(match unit {
                        MouseWheelUnit::Point => d / 36.,
                        MouseWheelUnit::Line => d,
                        MouseWheelUnit::Page => d * self.capacity as f32,
                    })
                })
                .sum::<f32>()
        });
        if amount == 0. {
            return;
        }
        if amount.signum() != self.wheel.signum() {
            self.wheel = 0.;
        }
        self.wheel += amount;
        let steps = self.wheel.trunc();
        if steps != 0. {
            self.wheel -= steps;
            self.move_by(count, -steps as isize);
        }
    }
}

impl App {
    pub(super) fn participants(&mut self, ui: &mut Ui, r: Rect, room: &Room) {
        let items = cards(room);
        let count = items.len();
        let y = r.top() + 17.;
        let selected = self
            .live()
            .filter(|_| self.voice == room.id)
            .map(|l| l.user);
        let (capacity, w, left) = row_layout(r, count);
        self.strip.layout(room.id, &items, capacity, selected);
        #[cfg(debug_assertions)]
        {
            let n = count.min(capacity);
            self.checks.cards = rect(
                left,
                r.top() + 40.,
                w * n as f32 + GAP * n.saturating_sub(1) as f32,
                r.height() - 40.,
            );
        }
        let interactive = self.dialog.is_none() && self.quick_audio.is_none() && ui.is_enabled();
        let mut activate = None;
        if interactive {
            self.strip.scroll(ui, r, count);
            if !ui.ctx().egui_wants_keyboard_input() {
                ui.input_mut(|i| {
                    for key in [Key::Home, Key::End, Key::ArrowLeft, Key::ArrowRight] {
                        if i.consume_key(Modifiers::NONE, key) {
                            self.strip.navigate(&items, key);
                        }
                    }
                    if self.strip.cursor.is_some() && i.consume_key(Modifiers::NONE, Key::Enter) {
                        activate = self.strip.cursor;
                    }
                });
            } else {
                self.strip.cursor = None;
            }
        }
        let people = room.members.len();
        let screens = room.broadcasts.len();
        let title = if people == 0 && screens == 0 {
            tr("Ninguém na chamada").to_owned()
        } else if r.width() < 400. && screens > 0 {
            interpolate("{people}  ·  {screens} ao vivo", &[&people, &screens])
        } else {
            let mut title = moxim::i18n::count(people, "{people} pessoa", "{people} pessoas");
            match screens {
                0 => {}
                1 => title.push_str(tr("  ·  1 tela ao vivo")),
                n => title.push_str(&interpolate("  ·  {n} telas ao vivo", &[&n])),
            }
            title
        };
        // Keep our own mic state visible even when the local card scrolls
        // away. Reserve space for the arrows before laying out the heading.
        let status = (self.voice == room.id).then(|| self.mic_status());
        let badge = status
            .as_ref()
            .map_or(0., |(s, _)| 36. + width(ui, s, BOLD, 12.));
        let space = r.width() - if count > capacity { 76. } else { 0. };
        let mut heading_width = 25. + width(ui, &title, BOLD, 13.);
        let title = if heading_width + badge + GAP > space {
            let short = people.to_string();
            heading_width = 25. + width(ui, &short, BOLD, 13.);
            short
        } else {
            title
        };
        let total = heading_width + if status.is_some() { GAP + badge } else { 0. };
        let heading = if count > capacity {
            r.left()
        } else {
            r.center().x - total / 2.
        };
        glyph(ui, pos2(heading + 9., y), ic::USERS, 16., tones().sub);
        strong(ui, pos2(heading + 25., y), &title, 13., tones().fg);
        if let Some((label, color)) = status {
            let tag = rect(heading + heading_width + GAP, y - 12., badge, 24.);
            let button = action(ui, tag, "my-mic-status");
            let hover = interactive && button.hovered();
            bg(
                ui,
                tag,
                12,
                color.gamma_multiply(if hover { 0.23 } else { 0.13 }),
            );
            let icon = if self.mic() {
                ic::MICROPHONE
            } else {
                ic::MICROPHONE_SLASH
            };
            glyph(ui, pos2(tag.left() + 15., y), icon, 15., color);
            strong(ui, pos2(tag.left() + 26., y), &label, 12., color);
            if interactive {
                if self.mic_volume_warning() {
                    if tip(button, tr("Ajustar volume de entrada")).clicked() {
                        self.microphone_dialog();
                    }
                } else if tip(button, &self.mic_tip()).clicked() {
                    self.toggle_mic();
                }
            }
        }
        if count > capacity {
            for (back, dx, name, icon, hint) in [
                (
                    true,
                    51.,
                    "strip-left",
                    ic::CARET_LEFT,
                    tr("Cartões anteriores  ·  ←"),
                ),
                (
                    false,
                    15.,
                    "strip-right",
                    ic::CARET_RIGHT,
                    tr("Próximos cartões  ·  →"),
                ),
            ] {
                let enabled = if back {
                    self.strip.first > 0
                } else {
                    self.strip.first + capacity < count
                };
                let a = square(pos2(r.right() - dx, y), 30.);
                bg(ui, a, 8, tones().panel);
                border(ui, a, 8, tones().line);
                if !enabled {
                    glyph(ui, a.center(), icon, 16., tones().dim);
                } else if icon_btn(ui, a, name, icon, hint, tones().fg) {
                    let step = self.strip.capacity as isize;
                    self.strip.move_by(count, if back { -step } else { step });
                }
            }
            let first = self.strip.first;
            let range = interpolate(
                "{}–{} de {count}",
                &[&(first + 1), &(first + capacity).min(count), &count],
            );
            if total + GAP + width(ui, &range, BOLD, 12.) < space {
                text(
                    ui,
                    pos2(r.right() - 78., y),
                    Align2::RIGHT_CENTER,
                    &range,
                    BOLD,
                    12.,
                    tones().muted,
                );
            }
        }
        let h = r.height() - 40.;
        for (i, &card) in items
            .iter()
            .skip(self.strip.first)
            .take(capacity)
            .enumerate()
        {
            let tile = rect(left + i as f32 * (w + GAP), r.top() + 40., w, h);
            let id = match card {
                Card::Person(id) | Card::Screen(id) => id,
            };
            let Some(person) = room.members.iter().find(|p| p.id == id) else {
                continue;
            };
            let hit = action(ui, tile, ("call-card", room.id, card));
            let click = hit.clicked() || activate == Some(card);
            let name = person.profile.name.as_str();
            match card {
                Card::Person(_) => {
                    self.person_card(ui, tile, person, hit.hovered());
                    let open = click || hit.secondary_clicked();
                    tip(hit, name);
                    if open {
                        self.dialog = Some(Dialog::Person(id));
                    }
                }
                Card::Screen(_) => {
                    let Some(live) = room.broadcast(id) else {
                        continue;
                    };
                    #[cfg(debug_assertions)]
                    qa::target(format!("stream-{}", live.quality.height), tile.center());
                    let mine = id == self.me;
                    let active = selected == Some(id);
                    let caption = if mine {
                        tr("Minha tela")
                    } else if active {
                        tr("Assistindo")
                    } else {
                        tr("Assistir")
                    };
                    let title = if mine {
                        tr("Sua tela").to_string()
                    } else {
                        interpolate("Tela de {name}", &[&name])
                    };
                    self.screen_card(ui, tile, person, (&title, caption), active, hit.hovered());
                    let hint = if mine && active {
                        tr("Mudar fonte, som ou qualidade")
                    } else if mine {
                        tr("Voltar à minha prévia")
                    } else if active {
                        tr("Parar de assistir")
                    } else if self.voice != room.id {
                        tr("Entre na chamada para assistir")
                    } else {
                        tr("Assistir")
                    };
                    tip(hit, &format!("{hint}  ·  {title}"));
                    if click {
                        if self.voice != room.id {
                            self.choose(room.id);
                        } else if mine && active {
                            self.show_picker();
                        } else {
                            self.send(Client::SelectScreen {
                                room: room.id,
                                screen: (!mine && !active).then(|| live.screen()),
                            });
                        }
                    }
                }
            }
            if self.strip.cursor == Some(card) {
                border(ui, tile.expand(3.), 13, accent_ink());
            }
        }
    }

    fn person_card(&self, ui: &Ui, r: Rect, member: &Person, hover: bool) {
        let speaking = self.speaker(member.id);
        let (light, dark) = avatar_colors(member.profile.avatar);
        let fill = if speaking {
            tones().body.lerp_to_gamma(GREEN, 0.12)
        } else {
            tones().panel.lerp_to_gamma(dark, 0.19).gamma_multiply(0.68)
        };
        bg(
            ui,
            r,
            11,
            if hover {
                fill.gamma_multiply(1.22)
            } else {
                fill
            },
        );
        border(
            ui,
            r,
            11,
            if speaking {
                GREEN
            } else {
                glass(tones().sub, 28)
            },
        );
        let c = r.center() - vec2(0., 7.);
        let size = (r.height() * 0.46).min(54.);
        self.member_avatar(ui, c, size, member.id, member.profile.avatar);
        if speaking {
            ui.painter()
                .circle_stroke(c, size / 2. + 3., Stroke::new(2., GREEN));
        }
        if member.host {
            solid(
                ui,
                r.left_top() + vec2(16., 16.),
                ic::CROWN_SIMPLE,
                14.,
                GOLD,
            );
        }
        let icon = if member.deaf {
            ic::SPEAKER_SLASH
        } else if member.mic {
            ic::MICROPHONE
        } else {
            ic::MICROPHONE_SLASH
        };
        glyph(
            ui,
            r.right_top() + vec2(-16., 16.),
            icon,
            15.,
            if speaking {
                GREEN
            } else if member.mic {
                light
            } else {
                tones().sub
            },
        );
        let name = fit(ui, &member.profile.name, r.width() - 20., BOLD, 12.);
        strong(
            ui,
            r.left_bottom() + vec2(10., -15.),
            &name,
            12.,
            tones().fg,
        );
    }

    fn screen_card(
        &self,
        ui: &Ui,
        r: Rect,
        member: &Person,
        labels: (&str, &str),
        active: bool,
        hovered: bool,
    ) {
        // The artwork is local. An unselected card costs no media subscription.
        let mut uv = cover_uv(&self.art, r);
        let x = (member.profile.avatar % 7) as f32 / 6.0;
        let span = uv.width() * 0.65;
        uv.min.x = (1. - span) * x;
        uv.max.x = uv.min.x + span;
        art(ui, &self.art, r, 11, uv);
        bg(
            ui,
            r,
            11,
            Color32::from_black_alpha(if hovered { 65 } else { 109 }),
        );
        let badge = rect(r.left() + 8., r.top() + 7., 51., 16.);
        bg(ui, badge, 5, RED);
        middle(ui, badge.center(), tr("AO VIVO"), HEAVY, 9.5, tones().fg);
        let (title, caption) = labels;
        let c = r.center();
        let width = width(ui, caption, HEAVY, 11.5) + 34.;
        let pill = Rect::from_center_size(c, vec2(width, 26.));
        let color = if active { tones().base } else { tones().fg };
        bg(
            ui,
            pill,
            14,
            if active {
                GOLD
            } else if hovered {
                accent_fill()
            } else {
                tones().base
            },
        );
        if !active {
            border(ui, pill, 14, rim());
        }
        solid(
            ui,
            pos2(pill.left() + 15., c.y),
            if active { ic::BROADCAST } else { ic::PLAY },
            13.,
            color,
        );
        text(
            ui,
            pos2(pill.left() + 26., c.y),
            Align2::LEFT_CENTER,
            caption,
            HEAVY,
            11.5,
            color,
        );
        let text = fit(ui, title, r.width() - 19., BOLD, 12.);
        strong(
            ui,
            r.left_bottom() + vec2(10., -15.),
            &text,
            12.,
            tones().fg,
        );
        let stroke = if active {
            Stroke::new(2., GOLD)
        } else {
            Stroke::new(1., glass(tones().sub, 42))
        };
        ui.painter().rect_stroke(r, 11, stroke, StrokeKind::Inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_share_the_video_center_with_and_without_chat_or_overflow() {
        for width in [130., 274., 353., 724., 1070., 1851., 2204.] {
            let r = rect(332., 1150., width, 160.);
            for n in 1..=24 {
                let (capacity, w, first) = row_layout(r, n);
                let end = first + (n.min(capacity) - 1) as f32 * (w + GAP) + w;
                assert!((first + end - r.center().x * 2.).abs() < 0.001);
                assert!(first >= r.left() - 0.001 && end <= r.right() + 0.001);
                assert!(w > 0. && w <= 188.);
            }
        }
    }

    #[test]
    fn every_card_is_reachable_and_resizing_reveals_the_selection() {
        let cards: Vec<_> = (1..=12)
            .flat_map(|id| [Card::Person(id), Card::Screen(id)])
            .collect();
        let mut strip = Strip::default();
        strip.layout(7, &cards, 5, Some(6));
        assert_eq!(strip.first, 7);
        strip.navigate(&cards, Key::Home);
        for &card in &cards {
            assert_eq!(strip.cursor, Some(card));
            assert!(cards[strip.first..][..5].contains(&card));
            strip.navigate(&cards, Key::ArrowRight);
        }
        strip.move_by(cards.len(), -25);
        assert_eq!(strip.first, 0);
        strip.layout(7, &cards, 2, Some(6));
        assert_eq!((strip.first, strip.selected), (10, Some(6)));
        strip.navigate(&cards, Key::End);
        assert_eq!(strip.first, 22);
        strip.layout(7, &cards[..3], 2, None);
        assert_eq!(strip.first, 1);
        assert_eq!(strip.cursor, None);
    }
}
