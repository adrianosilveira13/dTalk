use super::*;
impl App {
    pub(in crate::ui) fn edit_guild(&mut self, g: Option<Guild>) {
        let mut form = Edit {
            id: None,
            kind: None,
            name: String::new(),
            icon: (self.guilds.len() % 8) as u8,
            focus: true,
        };
        if let Some(g) = g {
            form.name = g.name;
            form.id = Some(g.id);
            form.icon = g.icon;
        }
        self.dialog = Some(Dialog::Create(form));
    }
    pub(in crate::ui) fn edit_channel(&mut self, room: Option<Room>, kind: Kind) {
        let mut form = Edit {
            id: None,
            kind: Some(kind),
            name: String::new(),
            icon: 0,
            focus: true,
        };
        if let Some(r) = room {
            form.name = r.name;
            form.id = Some(r.id);
            form.icon = r.icon;
        }
        self.dialog = Some(Dialog::Create(form));
    }
    pub(super) fn server_menu(&mut self, ui: &Ui, r: Rect) -> bool {
        let Some(guild) = self.guild().cloned() else {
            return true;
        };
        let (x, y, w) = (r.left(), r.top(), r.width());
        label(ui, pos2(x, y + 47.), &guild.name, 14., MUTED);
        let actions = if self.admin() {
            vec![
                (ic::USER_PLUS, tr("Convidar amigos")),
                (ic::PLUS, tr("Criar canal")),
                (ic::PENCIL_SIMPLE, tr("Editar servidor")),
                (ic::GEAR_SIX, tr("Minhas configurações")),
                (ic::TRASH, tr("Limpar chat deste canal")),
                (ic::QUESTION, tr("Ajuda e atalhos")),
            ]
        } else {
            vec![
                (ic::USER_GEAR, tr("Editar perfil")),
                (ic::FADERS, tr("Ajustar volume")),
                (ic::QUESTION, tr("Ajuda e atalhos")),
            ]
        };
        for (idx, (ico, title)) in actions.iter().enumerate() {
            #[cfg(debug_assertions)]
            qa::target(
                format!("server-action-{idx}"),
                pos2(x + w / 2., y + 87.5 + idx as f32 * 40.),
            );
            if menu_row(
                ui,
                rect(x, y + 69. + idx as f32 * 40., w, 37.),
                title,
                ico,
                if *ico == ic::TRASH {
                    CORAL
                } else if idx == 0 {
                    accent_ink()
                } else {
                    SUB
                },
            ) {
                match *ico {
                    ic::USER_PLUS => self.invite_dialog(),
                    ic::PLUS => self.edit_channel(None, Kind::Text),
                    ic::PENCIL_SIMPLE => self.edit_guild(Some(guild)),
                    ic::TRASH => self.dialog = Some(Dialog::Confirm(Confirm::Clear)),
                    ic::QUESTION => self.dialog = Some(Dialog::Help),
                    ic::FADERS => self.dialog = Some(Dialog::Volume),
                    _ => self.settings_dialog(),
                }
                return true;
            }
        }
        false
    }
    pub(super) fn create_form(&mut self, ui: &mut Ui, r: Rect, form: &mut Edit) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let mut top = y + 66.;
        if let Some(kind) = &mut form.kind {
            if form.id.is_none() {
                let mut index = usize::from(*kind == Kind::Voice);
                tabs(
                    ui,
                    rect(x, y + 54., w, 41.),
                    "channel-type",
                    &[tr("Canal de texto"), tr("Canal de voz")],
                    &mut index,
                );
                *kind = if index == 0 { Kind::Text } else { Kind::Voice };
                top += 55.;
            }
            caption(ui, x, top, tr("NOME DO CANAL"));
        } else {
            caption(ui, x, top, tr("NOME DO SERVIDOR"));
        }
        let field = input(
            ui,
            rect(x, top + 16., w, 43.),
            "channel-name",
            &mut form.name,
            if form.kind.is_some() {
                tr("Nome do canal")
            } else {
                tr("Nome do servidor")
            },
            MAX_NAME,
        );
        if form.focus {
            field.request_focus();
            form.focus = false;
        }
        if form.kind.is_none() {
            caption(ui, x, y + 159., tr("ÍCONE"));
            for i in 0..8 {
                let b = square(pos2(x + 23. + i as f32 * 54., y + 203.), 43.);
                let a = action(ui, b, ("guild-icon", i));
                let (fg, bg_col) = avatar_colors(i);
                if i == 0 {
                    art(
                        ui,
                        &self.art,
                        b,
                        12,
                        Rect::from_min_size(pos2(0.525, 0.025), vec2(0.328, 0.582)),
                    );
                } else {
                    bg(ui, b, 12, bg_col);
                    solid(ui, b.center(), room_symbol(i), 25., fg);
                }
                if i == form.icon || a.hovered() {
                    border(
                        ui,
                        b.expand(3.),
                        15,
                        if i == form.icon { accent_ink() } else { MUTED },
                    );
                }
                if a.clicked() {
                    form.icon = i;
                }
            }
        } else {
            let explanation = if form.kind == Some(Kind::Voice) {
                tr("Voz, transmissões e chat da chamada.")
            } else {
                tr("Mensagens de texto com histórico local.")
            };
            label(ui, pos2(x, top + 84.), explanation, 13., SUB);
        }
        if let Some(id) = form.id
            && form.kind.is_some()
            && button(
                ui,
                rect(x, r.bottom() - 39., 108., 39.),
                "delete",
                ic::TRASH,
                tr("Excluir"),
                Btn::Ghost,
            )
        {
            self.dialog = Some(Dialog::Confirm(Confirm::DeleteRoom(id)));
            return true;
        }
        let (cancel, submit) = footer(
            ui,
            r,
            if form.id.is_some() {
                tr("Salvar")
            } else {
                tr("Criar")
            },
        );
        if submit || field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            let Some(name) = clean_name(&form.name) else {
                self.notify(tr("Escolha um nome com até 24 caracteres."));
                return false;
            };
            if let Some(kind) = form.kind {
                let Some(guild) = self.guild().map(|g| g.id) else {
                    return true;
                };
                if self.on_air() && kind == Kind::Voice && form.id.is_none() {
                    self.notify(tr("Encerre a transmissão antes de mudar de canal de voz."));
                    return false;
                }
                self.send(Client::SaveRoom {
                    room: form.id,
                    guild,
                    kind,
                    name,
                    icon: form.icon,
                });
            } else {
                self.send(Client::SaveGuild {
                    guild: form.id,
                    name,
                    icon: form.icon,
                });
            }
            return true;
        }
        cancel
    }
    pub(super) fn confirm(&mut self, ui: &Ui, r: Rect, kind: &Confirm) -> bool {
        let switch;
        let (title, description, button_title) = match kind {
            Confirm::Transfer { message, .. } => (
                tr("Mudar de chamada?"),
                message.as_str(),
                tr("Mudar de chamada"),
            ),
            Confirm::Switch(_) => {
                switch = interpolate(
                    "Sua transmissão atual será encerrada. {}",
                    &[&self.voice_entry_hint()],
                );
                (
                    tr("Mudar de canal de voz?"),
                    switch.as_str(),
                    tr("Mudar de canal"),
                )
            }
            Confirm::Leave => (
                tr("Sair da chamada?"),
                if self.on_air() {
                    tr(
                        "Você está transmitindo. Sair da voz vai encerrar a transmissão e desligar o microfone.",
                    )
                } else {
                    tr("Você vai sair da voz. O restante do grupo pode continuar a chamada.")
                },
                tr("Sair da voz"),
            ),
            Confirm::Clear => (
                tr("Limpar o chat?"),
                tr(
                    "As mensagens salvas neste canal serão apagadas para todos. Não será possível recuperar o histórico.",
                ),
                tr("Limpar chat"),
            ),
            Confirm::DeleteMessage { thread, id } => {
                // A direct chat may end while the prompt is open. A channel
                // message with the same numeric id must never be targeted.
                if self.thread() != *thread
                    || !self.thread_messages().iter().any(|message| {
                        message.id == *id
                            && (message.author == self.me
                                || self.admin() && matches!(thread, Thread::Room(_)))
                    })
                {
                    return true;
                }
                (
                    tr("Excluir mensagem?"),
                    tr("A mensagem será removida da conversa. Não é possível desfazer essa ação."),
                    tr("Excluir mensagem"),
                )
            }
            Confirm::DeleteRoom(_) => (
                tr("Excluir este canal?"),
                tr("O canal e o histórico de mensagens serão excluídos permanentemente."),
                tr("Excluir canal"),
            ),
            Confirm::Kick(_) => (
                tr("Bloquear este dispositivo?"),
                tr(
                    "O dispositivo perderá o acesso e todos os convites atuais serão revogados. Os demais participantes continuam na chamada.",
                ),
                tr("Bloquear"),
            ),
            Confirm::StopGuest(_) => (
                tr("Encerrar a transmissão?"),
                tr("Só a tela selecionada e o áudio dela serão encerrados para todos no canal."),
                tr("Encerrar"),
            ),
        };
        let (x, y, w) = (r.left(), r.top(), r.width());
        strong(ui, pos2(x, y + 66.), title, 16., FG);
        paragraph(ui, rect(x, y + 84., w, 55.), description, 13.5, SUB);
        if button(
            ui,
            rect(r.right() - 267., r.bottom() - 39., 100., 39.),
            "back",
            "",
            tr("Cancelar"),
            Btn::Ghost,
        ) {
            return true;
        }
        if button(
            ui,
            rect(r.right() - 155., r.bottom() - 39., 155., 39.),
            "confirm",
            "",
            button_title,
            Btn::Danger,
        ) {
            match kind {
                Confirm::Transfer { from, room, .. } => {
                    self.nav = Some(Nav::Transfer(*from, *room))
                }
                Confirm::Switch(room) => self.nav = Some(Nav::Voice(*room)),
                Confirm::Leave => self.send(Client::LeaveVoice),
                Confirm::Clear => self.send(Client::Clear),
                Confirm::DeleteMessage { id, .. } => {
                    self.chat_action(DirectAction::Remove { id: *id })
                }
                Confirm::DeleteRoom(room) => self.send(Client::DeleteRoom { room: *room }),
                Confirm::Kick(id) => self.send(Client::Kick { id: *id }),
                Confirm::StopGuest(screen) => self.send(Client::StopScreen { screen: *screen }),
            }
            return true;
        }
        false
    }
    fn effect_setting(&mut self, ui: &Ui, row: Rect, key: peer_rooms::PublicKey) {
        let mut muted = self.overrides.board.muted.contains(&key);
        bg(ui, row, 9, BODY);
        strong(
            ui,
            row.min + vec2(12., 16.),
            tr("Silenciar efeitos sonoros"),
            14.,
            FG,
        );
        label(
            ui,
            row.min + vec2(12., 35.),
            tr("Só o Soundboard desta pessoa neste PC"),
            12.,
            SUB,
        );
        let caption = Rect::from_min_max(row.min, row.max - vec2(56., 0.));
        let clicked = action(ui, caption, "mute-effects-label").clicked();
        if clicked {
            muted = !muted;
        }
        if switch(
            ui,
            rect(row.right() - 56., row.top(), 50., row.height()),
            "mute-effects",
            &mut muted,
        ) || clicked
        {
            self.set_effect_mute(key, muted);
        }
    }

    pub(super) fn member_info(&mut self, ui: &Ui, r: Rect, id: Uid) -> bool {
        // A known device can keep a local mute across reconnects. Voice and
        // private messaging controls are only relevant while it is online.
        let roster = self.roster();
        let entry = roster.iter().find(|p| p.id == id);
        let live = self.person(id).cloned();
        let (profile, host) = if let Some(member) = &live {
            (&member.profile, member.host)
        } else if let Some(member) = entry {
            (&member.profile, member.host)
        } else {
            return true;
        };
        let (x, y, w) = (r.left(), r.top(), r.width());
        let c = pos2(x + 35., y + 93.);
        self.member_avatar(ui, c, 68., id, profile.avatar);
        status_dot(ui, c + vec2(24., 23.), PANEL, self.availability(id));
        let title = fit(ui, &profile.name, w - 102., HEAVY, 19.);
        text(
            ui,
            pos2(x + 89., c.y - 13.),
            Align2::LEFT_CENTER,
            &title,
            HEAVY,
            19.,
            FG,
        );
        label(
            ui,
            pos2(x + 89., c.y + 15.),
            match (host, live.is_some()) {
                (true, true) => tr("Anfitrião"),
                (true, false) => tr("Anfitrião · Offline"),
                (false, true) => tr("Convidado"),
                (false, false) => tr("Convidado · Offline"),
            },
            13.,
            accent_ink(),
        );
        let Some(member) = live else {
            if let Some(entry) = entry {
                self.effect_setting(ui, rect(x, y + 149., w, 49.), entry.device);
            }
            return false;
        };
        let status = if member.room == 0 {
            tr("Fora da chamada")
        } else if member.deaf {
            tr("Som desligado")
        } else if member.mic {
            tr("Microfone ligado")
        } else {
            tr("Microfone desligado")
        };
        glyph(
            ui,
            pos2(x + 11., y + 159.),
            if member.mic {
                ic::MICROPHONE
            } else {
                ic::MICROPHONE_SLASH
            },
            18.,
            MUTED,
        );
        label(ui, pos2(x + 27., y + 159.), status, 13., SUB);
        let b = rect(x, r.bottom() - 38., w, 38.);
        if member.id == self.me {
            paragraph(
                ui,
                rect(x, y + 190., w, 55.),
                tr("Ajuste seu apelido, avatar e microfone nas configurações."),
                13.,
                MUTED,
            );
            if button(
                ui,
                b,
                "profile-edit",
                ic::USER_GEAR,
                tr("Editar meu perfil"),
                Btn::Main,
            ) {
                self.settings_dialog();
                return true;
            }
        } else {
            let gain = self.voice_gains.entry(member.id).or_insert(1.);
            if settings::slider(
                ui,
                rect(x, y + 188., w, 54.),
                tr("Volume da voz neste PC"),
                gain,
            ) {
                let value = *gain;
                self.act(Action::SpeakerVolume(member.id, value));
            }
            let mut enabled = self.wind.contains(&member.id);
            let row = rect(x, y + 251., w, 49.);
            bg(ui, row, 9, BODY);
            strong(ui, pos2(x + 12., y + 267.), tr("Reduzir vento"), 14., FG);
            label(
                ui,
                pos2(x + 12., y + 286.),
                tr("Só nesta voz, no seu PC"),
                12.,
                SUB,
            );
            let caption = Rect::from_min_max(row.min, row.max - vec2(56., 0.));
            let clicked = action(ui, caption, "wind-label").clicked();
            if clicked {
                enabled = !enabled;
            }
            if switch(
                ui,
                rect(row.right() - 56., row.top(), 50., row.height()),
                "speaker-wind",
                &mut enabled,
            ) || clicked
            {
                if enabled {
                    self.wind.insert(member.id);
                } else {
                    self.wind.remove(&member.id);
                }
                self.act(Action::SpeakerWind(member.id, enabled));
            }
            if let Some(entry) = entry {
                self.effect_setting(ui, rect(x, y + 309., w, 49.), entry.device);
            }
            let mut direct = b;
            if self.admin() {
                direct.max.x -= 48.;
            }
            if button(
                ui,
                direct,
                "start-dm",
                ic::CHAT_CIRCLE,
                tr("Mensagem direta"),
                Btn::Main,
            ) {
                self.open_inbox(Some(id));
                return true;
            }
            if self.admin()
                && icon_btn(
                    ui,
                    square(b.right_center() - vec2(19., 0.), 38.),
                    "kick",
                    ic::USER_MINUS,
                    tr("Bloquear dispositivo e revogar convites"),
                    CORAL,
                )
            {
                self.dialog = Some(Dialog::Confirm(Confirm::Kick(id)));
                return true;
            }
        }
        false
    }
}
