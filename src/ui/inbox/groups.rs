//! A group is one fixed recipient set. The roster supplies display names,
//! while the authenticated device keys determine who the recipients are.
use super::*;
use peer_rooms::{MAX_GROUP, MAX_PRIVATE_GROUPS, PublicKey, View};

fn enabled(view: &View, key: PublicKey) -> bool {
    key == view.device
        || !view.security.paused(key)
            && view.roster.iter().any(|m| {
                m.device == key
                    && m.status != peer_rooms::Availability::Offline
                    && view.links.iter().any(|l| l.id == m.id && l.groups)
            })
}
fn title(view: &View, group: &PrivateGroup) -> String {
    group
        .members()
        .iter()
        .filter(|&&k| k != view.device)
        .map(|&key| {
            view.roster.iter().find(|m| m.device == key).map_or_else(
                || tr("Participante").to_string(),
                |m| m.profile.name.clone(),
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

impl Contact {
    // Restore authenticated copies even if shutdown happened between the queue
    // checkpoint and the background writer of the display history.
    pub(super) fn reconcile(&mut self, log: &peer_rooms::GroupLog) {
        let mut current = log.messages().map(|m| (m.id, m)).collect::<HashMap<_, _>>();
        self.messages.retain_mut(|row| {
            if let Some(m) = current.remove(&row.id) {
                *row = m;
            }
            !log.removed(row.id)
        });
        self.messages.extend(current.into_values());
        self.messages.sort_by_key(|m| (m.time, m.id));
        self.messages
            .drain(..self.messages.len().saturating_sub(LIMIT));
    }
}

impl App {
    pub(in crate::ui) fn group_delivery(&self, id: u64) -> Option<(usize, usize)> {
        let Thread::Group(g) = self.thread() else {
            return None;
        };
        self.inbox.groups.get(&g)?.delivery.as_ref()?.delivery(id)
    }
    pub(in crate::ui) fn group(&self, id: GroupId) -> Option<&PrivateGroup> {
        self.inbox.groups.get(&id)?.group.as_ref()
    }

    fn ensure_group(&mut self, view: &View, group: PrivateGroup, live: bool) -> bool {
        if !group.contains(view.device)
            || group.server() != view.info.server
            || group.members().iter().any(|&k| view.security.paused(k))
        {
            return false;
        }
        if let Some(c) = self.inbox.groups.get_mut(&group.id()) {
            if c.group.as_ref() != Some(&group) {
                return false;
            }
            c.can_queue = view.group_available(group.members());
            c.connected |= live
                && group
                    .members()
                    .iter()
                    .any(|&k| k != view.device && enabled(view, k));
            return true;
        }
        if self.inbox.groups.len() >= MAX_PRIVATE_GROUPS {
            return false;
        }
        let mut c = Contact::new(Profile {
            name: title(view, &group),
            avatar: 0,
        });
        c.can_queue = view.group_available(group.members());
        c.connected = group
            .members()
            .iter()
            .any(|&k| k != view.device && enabled(view, k));
        let id = group.id();
        c.group = Some(group);
        self.inbox.groups.insert(id, c);
        self.inbox.check_directory = true;
        self.chat_ui.revision = self.chat_ui.revision.wrapping_add(1);
        true
    }
    pub(super) fn restore_group(&mut self, id: GroupId, keys: &[[u8; 32]]) -> bool {
        let Some(view) = self.mesh.as_ref().map(|m| m.view()) else {
            return false;
        };
        let Ok(group) = PrivateGroup::from_keys(view.info.server, keys) else {
            return false;
        };
        group.id() == id && self.ensure_group(&view, group, false)
    }
    pub(super) fn refresh_groups(&mut self, view: &View) {
        let mut touched = false;
        let active: std::collections::HashSet<_> = view.hub.local_pairs(view.device).collect();
        for c in self.inbox.contacts.values_mut() {
            let current = c.device.is_some_and(|k| active.contains(&k));
            touched |= c.has_transfers != current;
            c.has_transfers = current;
        }
        if touched {
            self.chat_ui.revision = self.chat_ui.revision.wrapping_add(1);
        }
        for group in view.hub.local_groups(view.info.server, view.device) {
            if !self.inbox.groups.contains_key(&group.id()) {
                self.ensure_group(view, group, false);
            }
        }
        for (&id, log) in view.group_logs.iter() {
            if !self.inbox.groups.contains_key(&id) && log.messages().next().is_some() {
                self.ensure_group(view, log.group().clone(), false);
            }
        }
        let mut hidden = vec![];
        for (&id, c) in &mut self.inbox.groups {
            let Some(g) = &c.group else { continue };
            if g.members().iter().any(|&k| view.security.paused(k)) {
                hidden.push(id);
                continue;
            }
            c.profile.name = self
                .chat_ui
                .marks
                .get(&Thread::Group(id))
                .filter(|m| !m.group_name.is_empty())
                .map_or_else(|| title(view, g), |m| m.group_name.clone());
            c.can_queue = view.group_available(g.members());
            c.connected = g
                .members()
                .iter()
                .any(|&k| k != view.device && enabled(view, k));
            let delivery = view.group_logs.get(&id);
            if let Some(log) = delivery
                && c.delivery
                    .as_ref()
                    .is_none_or(|previous| previous.revision() != log.revision())
            {
                c.reconcile(log);
                self.chat_ui.revision = self.chat_ui.revision.wrapping_add(1);
            }
            c.delivery = delivery.cloned();
        }
        for id in hidden {
            let t = Thread::Group(id);
            if self.inbox.open == Some(t) {
                self.change_conversation();
                self.inbox.open = Some(Thread::Direct(0));
            }
            self.act(Action::MuteGroup(id, false, vec![]));
            self.inbox.groups.remove(&id);
            self.inbox.loaded.remove(&t);
            self.inbox.dirty.remove(&t);
            self.inbox.failed.remove(&t);
            self.chat_ui.forget(t);
            self.drafts.retain(|key, _| key.thread != t);
            self.chat_ui.revision = self.chat_ui.revision.wrapping_add(1);
        }
    }
    pub(in crate::ui) fn receive_group(
        &mut self,
        keys: &[[u8; 32]],
        author: Uid,
        update: DirectUpdate,
    ) {
        let Some(view) = self.mesh.as_ref().map(|m| m.view()) else {
            return;
        };
        let Ok(group) = PrivateGroup::from_keys(view.info.server, keys) else {
            return;
        };
        let id = group.id();
        if !self.inbox.groups.contains_key(&id) && !matches!(update, DirectUpdate::Message(_)) {
            return;
        }
        if self.ensure_group(&view, group, true) {
            self.receive_private(Thread::Group(id), author, update);
            // Refresh receipts as soon as the authenticated copy is committed.
            self.inbox.last_check = None;
        }
    }
    pub(in crate::ui) fn end_group(&mut self, id: GroupId) {
        if let Some(c) = self.inbox.groups.get_mut(&id) {
            c.connected = false;
            c.live.clear();
            c.typing.clear();
            if self.inbox.open == Some(Thread::Group(id)) {
                self.cancel_edit();
            }
        }
        self.inbox.check_directory = true;
    }
    pub(in crate::ui) fn private_avatar(&self, ui: &Ui, center: Pos2, size: f32, avatar: u8) {
        if let Some(Thread::Direct(id)) = self.inbox.open {
            self.member_avatar(ui, center, size, id, avatar)
        } else {
            group_icon(ui, center, size);
        }
    }
    pub(super) fn private_subtitle(&self, server: &str) -> String {
        if let Some(Thread::Group(id)) = self.inbox.open
            && let Some(g) = self.group(id)
        {
            format!(
                "{}   •   {server}",
                interpolate("Grupo privado · {} pessoas", &[&g.members().len()])
            )
        } else {
            interpolate("Conversa privada  •  {server}", &[&server])
        }
    }
    pub(super) fn new_group(&mut self) {
        self.chat_panel(chat::Panel::Group {
            selected: vec![],
            name: String::new(),
            existing: None,
        });
    }
    pub(super) fn show_group(&mut self, id: GroupId) {
        if let Some(g) = self.group(id) {
            self.chat_panel(chat::Panel::Group {
                selected: g.members().to_vec(),
                name: self
                    .chat_ui
                    .marks
                    .get(&Thread::Group(id))
                    .map(|m| m.group_name.clone())
                    .unwrap_or_default(),
                existing: Some(id),
            });
        }
    }
    fn name_group(&mut self, view: &View, id: GroupId, name: String) {
        let t = Thread::Group(id);
        if let Some(c) = self.inbox.groups.get_mut(&id)
            && let Some(g) = &c.group
        {
            c.profile.name = if name.is_empty() {
                title(view, g)
            } else {
                name.clone()
            };
            self.chat_ui.marks.entry(t).or_default().group_name = name;
            self.chat_ui.revision = self.chat_ui.revision.wrapping_add(1);
            self.persist_chat(t);
        }
    }

    pub(in crate::ui) fn group_picker(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        selected: &mut Vec<PublicKey>,
        existing: Option<GroupId>,
        name: &mut String,
    ) -> bool {
        let Some(view) = self.mesh.as_ref().map(|m| m.view()) else {
            return true;
        };
        let left = r.left();
        let w = r.width();
        let y = r.top() + 49.;
        let info = if existing.is_some() {
            tr("Só as pessoas deste grupo recebem as mensagens.")
        } else {
            tr(
                "Escolha de 2 a 9 pessoas. Quem estiver offline receberá as mensagens ao se conectar a alguém com uma cópia.",
            )
        };
        paragraph(ui, rect(left + 2., y, w - 4., 56.), info, 13., tones().sub);
        let y = y + 49.;
        let hint = tr("Nome opcional");
        let field = input(
            ui,
            rect(left + 169., y, w - 169., 35.),
            "group-name",
            name,
            hint,
            MAX_NAME,
        );
        let done = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let current = existing
            .and_then(|id| self.chat_ui.marks.get(&Thread::Group(id)))
            .map_or("", |m| m.group_name.as_str());
        let changed = name.trim() != current;
        let valid_name = if name.trim().is_empty() {
            Some(String::new())
        } else {
            clean_name(name)
        };
        let caption = tr("Nome só para mim");
        strong(
            ui,
            pos2(left + 2., y + 17.),
            &fit(ui, caption, 164., BOLD, 13.),
            13.,
            tones().sub,
        );
        let list = rect(left, y + 49., w, r.height() - 218.);
        let mut child = ui.new_child(UiBuilder::new().max_rect(list).id_salt("group-list"));
        child.shrink_clip_rect(list);
        let mut options = view
            .roster
            .iter()
            .filter(|m| m.device != view.device && !view.security.paused(m.device))
            .map(|m| m.device)
            .collect::<Vec<_>>();
        if existing.is_some() {
            options = selected.clone();
        }
        let mut active = 0;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("select-group")
            .show(&mut child, |ui| {
                ui.set_min_height(options.len() as f32 * 47.);
                let origin = ui.max_rect().min;
                for (i, &key) in options.iter().enumerate() {
                    let b =
                        Rect::from_min_size(origin + vec2(0., 47. * i as f32), vec2(w - 10., 43.));
                    let m = view.roster.iter().find(|m| m.device == key);
                    let selected_now = selected.contains(&key);
                    let online = enabled(&view, key);
                    if online {
                        active += 1;
                    }
                    let response = action(ui, b, format!("group-member-{i}"));
                    if selected_now || response.hovered() {
                        bg(
                            ui,
                            b,
                            8,
                            if selected_now {
                                accent_surface()
                            } else {
                                tones().over
                            },
                        );
                    }
                    if let Some(person) = m {
                        self.member_avatar(
                            ui,
                            b.left_center() + vec2(22., 0.),
                            30.,
                            person.id,
                            person.profile.avatar,
                        );
                    } else {
                        glyph(
                            ui,
                            b.left_center() + vec2(22., 0.),
                            ic::USER,
                            22.,
                            tones().sub,
                        );
                    }
                    let name = if key == view.device {
                        self.prefs.profile.name.as_str()
                    } else {
                        m.map_or(tr("Participante"), |m| m.profile.name.as_str())
                    };
                    let status = if online
                        && m.is_some_and(|p| p.status == peer_rooms::Availability::Away)
                    {
                        tr("Ausente")
                    } else if online {
                        tr("Online")
                    } else if m.is_none_or(|m| m.status == peer_rooms::Availability::Offline) {
                        tr("Offline")
                    } else {
                        tr("Precisa de uma versão compatível")
                    };
                    strong(
                        ui,
                        b.left_center() + vec2(45., -8.),
                        &fit(ui, name, b.width() - 100., BOLD, 14.),
                        14.,
                        if online { tones().fg } else { tones().muted },
                    );
                    label(
                        ui,
                        b.left_center() + vec2(45., 10.),
                        &fit(ui, status, b.width() - 100., NORMAL, 12.),
                        12.,
                        if online { accent_ink() } else { tones().muted },
                    );
                    if existing.is_none() {
                        let mut prospective = selected.clone();
                        prospective.push(key);
                        let possible = view.group_available(&prospective)
                            && selected.len() < MAX_GROUP - 1
                            || selected_now;
                        let pos = b.right_center() - vec2(20., 0.);
                        glyph(
                            ui,
                            pos,
                            if selected_now {
                                ic::CHECK_CIRCLE
                            } else {
                                ic::CIRCLE
                            },
                            21.,
                            if selected_now {
                                accent_ink()
                            } else {
                                tones().muted
                            },
                        );
                        response.widget_info(|| WidgetInfo::labeled(Role::Button, possible, name));
                        if response.clicked() && possible {
                            if selected_now {
                                selected.retain(|&k| k != key);
                            } else {
                                selected.push(key);
                            }
                        }
                    } else if response.clicked()
                        && let Some(person) = m
                    {
                        self.dialog = Some(Dialog::Person(person.id));
                        return;
                    }
                }
            });
        if options.is_empty() {
            paragraph(
                ui,
                list.shrink(8.),
                tr("Convide mais pessoas para criar um grupo."),
                14.,
                tones().sub,
            );
        }
        if let Some(id) = existing {
            label(
                ui,
                pos2(left, r.bottom() - 28.),
                &format!("{active} / {}   {}", selected.len(), tr("Online")),
                13.,
                tones().sub,
            );
            if button(
                ui,
                rect(r.right() - 118., r.bottom() - 48., 118., 39.),
                "close-group",
                ic::CHECK,
                if changed { tr("Salvar") } else { tr("Fechar") },
                if changed { Btn::Main } else { Btn::Sub },
            ) || done
            {
                if changed {
                    let Some(name) = valid_name else {
                        self.notify(tr("Nome inválido."));
                        return false;
                    };
                    self.name_group(&view, id, name);
                }
                return true;
            }
            return false;
        }
        let ready = selected.len() >= 2 && view.group_available(selected);
        label(
            ui,
            pos2(left, r.bottom() - 28.),
            &format!(
                "{} / {MAX_GROUP}   {}",
                1 + selected.len(),
                tr("Participantes")
            ),
            13.,
            tones().sub,
        );
        if button(
            ui,
            rect(r.right() - 168., r.bottom() - 48., 168., 39.),
            "create-group",
            ic::USERS_THREE,
            tr("Criar grupo"),
            if ready { Btn::Main } else { Btn::Sub },
        ) || done
        {
            let Some(name) = valid_name else {
                self.notify(tr("Nome inválido."));
                return false;
            };
            if !ready {
                self.notify(tr("Selecione pelo menos duas pessoas."));
                return false;
            }
            let mut members = selected.clone();
            members.push(view.device);
            if let Ok(group) = PrivateGroup::new(view.info.server, members) {
                let id = group.id();
                if self.ensure_group(&view, group, true) {
                    if !name.is_empty() {
                        self.name_group(&view, id, name);
                    }
                    self.open_private(Thread::Group(id));
                    self.chat_ui.focus = true;
                    return true;
                }
            }
            self.notify(tr("Grupo privado indisponível."));
        }
        false
    }
}

pub(super) fn group_icon(ui: &Ui, center: Pos2, size: f32) {
    ui.painter()
        .circle_filled(center, size / 2., accent_surface());
    glyph(ui, center, ic::USERS_THREE, size * 0.70, accent_ink());
}
