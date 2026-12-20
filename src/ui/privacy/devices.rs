use super::*;
use std::collections::BTreeSet;

impl Panel {
    pub(super) fn devices(&mut self, ui: &mut Ui, v: &View) {
        heading(
            ui,
            ic::FINGERPRINT,
            tr("Chaves do dispositivo"),
            accent_ink(),
        );
        note(
            ui,
            tr(
                "Escolha um membro. Compare os oito grupos do código no outro dispositivo por um canal de confiança. O nome do perfil pode ser copiado por outra pessoa.",
            ),
            tones().sub,
        );
        let mut shown = BTreeSet::new();
        let devices = v
            .security
            .changes
            .iter()
            .map(|change| change.presented)
            .chain(v.roster.iter().map(|m| m.device))
            .chain(v.security.blocked.iter().copied())
            .chain(v.security.failed.iter().copied());
        for device in devices {
            if device == v.device || !shown.insert(device) {
                continue;
            }
            let changed = v.security.changes.iter().any(|c| c.presented == device);
            let member = v.roster.iter().find(|m| m.device == device);
            let title = if changed {
                tr("Novo dispositivo")
            } else {
                member.map_or(tr("Dispositivo"), |m| m.profile.name.as_str())
            };
            let (icon, hint, color) = if changed {
                (ic::WARNING, tr("Identidade alterada"), GOLD)
            } else if v.security.blocked.contains(&device) {
                (ic::PROHIBIT, tr("Bloqueado neste dispositivo"), CORAL)
            } else if v.security.failed.contains(&device) {
                (ic::WARNING, tr("Falha na conexão protegida"), GOLD)
            } else if !v.security.confirmable.contains(&device) {
                (ic::CLOCK, tr("Aguardando contato"), tones().sub)
            } else if v.security.verified.contains(&device) {
                (ic::CHECK_CIRCLE, tr("Conferido por você"), GREEN)
            } else {
                (ic::FINGERPRINT, tr("Comparar código"), accent_ink())
            };
            let hint = format!("{hint}  ·  {}", &device.to_string()[..12]);
            if item(ui, ("trust-entry", device), icon, title, &hint, color) {
                self.go(if changed {
                    Screen::Alert(device)
                } else {
                    Screen::Check(device)
                });
            }
            #[cfg(debug_assertions)]
            qa::target(
                format!("device-{}", shown.len()),
                ui.cursor().min + vec2(76., -41.),
            );
        }
        if shown.is_empty() {
            note(
                ui,
                tr("Quando outro membro entrar, o dispositivo dele aparecerá aqui."),
                tones().muted,
            );
        }
        if item(
            ui,
            "own-device",
            ic::COPY,
            tr("Copiar minha chave pública"),
            tr("Compartilhe somente por um canal de confiança."),
            accent_ink(),
        ) {
            ui.ctx().copy_text(v.device.to_string());
        }
    }

    pub(super) fn alert(&mut self, ui: &mut Ui, v: &View, device: PublicKey) {
        let Some(change) = v.security.changes.iter().find(|c| c.presented == device) else {
            self.go(Screen::Devices);
            return;
        };
        heading(ui, ic::WARNING, tr("Identidade alterada"), GOLD);
        note(
            ui,
            tr(
                "O código recebido pertence a outro dispositivo. A conexão com a chave apresentada está pausada. A confiança da chave anterior permanece separada.",
            ),
            tones().sub,
        );
        for (title, key) in [
            (tr("Chave esperada"), change.expected),
            (tr("Chave apresentada"), change.presented),
        ] {
            let r = row(ui, 53.);
            strong(ui, r.left_center() - vec2(0., 11.), title, 13., tones().sub);
            label(
                ui,
                r.left_center() + vec2(0., 8.),
                &key.to_string(),
                13.,
                tones().fg,
            );
        }
        ui.add_space(12.);
        if item(
            ui,
            "review-change",
            ic::FINGERPRINT,
            tr("Conferir dispositivo"),
            tr("Compare todos os grupos antes de aceitar."),
            GOLD,
        ) {
            self.go(Screen::Check(device));
        }
        if item(
            ui,
            "keep-paused",
            ic::LOCK,
            tr("Voltar sem aceitar"),
            tr("Manter a conexão pausada"),
            tones().sub,
        ) {
            self.go(Screen::Center);
        }
    }

    pub(super) fn check(&mut self, ui: &mut Ui, v: &View, device: PublicKey, app: &mut App) {
        let blocked = v.security.blocked.contains(&device);
        let changed = v.security.changes.iter().any(|c| c.presented == device);
        let verified = v.security.verified.contains(&device);
        let member = v.roster.iter().find(|m| m.device == device);
        if !blocked && !changed && member.is_none() && !v.security.failed.contains(&device) {
            self.go(Screen::Devices);
            return;
        }
        let title = if changed {
            tr("Novo dispositivo")
        } else {
            member.map_or(tr("Dispositivo"), |m| m.profile.name.as_str())
        };
        heading(
            ui,
            ic::FINGERPRINT,
            &fit(ui, title, ui.available_width() - 65., BOLD, 18.),
            accent_ink(),
        );
        let send = |app: &mut App, command: Command| {
            if let Some(c) = &app.mesh
                && let Err(e) = c.request(command)
            {
                app.notify(e.to_string());
            }
        };
        if blocked {
            note(
                ui,
                tr(
                    "O bloqueio vale neste PC. Se a chave mudou, confira o código após desbloquear. O acesso ao servidor precisa estar válido.",
                ),
                GOLD,
            );
            let r = row(ui, 39.);
            if button(
                ui,
                r,
                "unblock-device",
                ic::LOCK_OPEN,
                tr("Desbloquear dispositivo"),
                Btn::Sub,
            ) {
                send(app, Command::UnblockDevice { device });
                self.go(Screen::Devices);
            }
            return;
        }
        if !v.security.confirmable.contains(&device) {
            note(
                ui,
                tr(
                    "Ainda não há um contato autorizado com este dispositivo. A verificação e a reconexão ficam disponíveis após o primeiro contato válido.",
                ),
                tones().sub,
            );
            let r = row(ui, 39.);
            if member.is_some()
                && button(
                    ui,
                    r,
                    "block-device",
                    ic::PROHIBIT,
                    tr("Bloquear neste PC"),
                    Btn::Danger,
                )
            {
                send(app, Command::BlockDevice { device });
                self.go(Screen::Devices);
            }
            return;
        }
        note(
            ui,
            tr(
                "Compare todos os oito grupos por outro canal. Confirme apenas se forem idênticos no dispositivo da outra pessoa.",
            ),
            tones().sub,
        );
        let code = peer_rooms::verification_code(v.info.server, v.device, device);
        let card = row(ui, 84.);
        bg(ui, card, 12, tones().base);
        border(ui, card, 12, rim());
        spoken_text(ui, card, &code);
        for (n, part) in code.split_whitespace().enumerate() {
            let x = card.left() + card.width() * (n % 4) as f32 / 4. + card.width() / 8.;
            middle(
                ui,
                pos2(x, card.top() + 26. + (n / 4) as f32 * 32.),
                part,
                DISPLAY,
                16.,
                tones().fg,
            );
        }
        ui.add_space(9.);
        if verified {
            note(
                ui,
                tr("Você já conferiu o código deste dispositivo."),
                GREEN,
            );
        } else {
            let r = row(ui, 36.);
            let toggle = action(ui, r, "trust-confirm");
            toggle.widget_info(|| {
                WidgetInfo::selected(
                    Role::CheckBox,
                    ui.is_enabled(),
                    self.confirmed,
                    tr("Os oito grupos conferem"),
                )
            });
            glyph(
                ui,
                r.left_center() + vec2(14., 0.),
                if self.confirmed {
                    ic::CHECK_SQUARE
                } else {
                    ic::SQUARE
                },
                21.,
                accent_ink(),
            );
            strong(
                ui,
                r.left_center() + vec2(34., 0.),
                tr("Os oito grupos conferem"),
                13.5,
                tones().fg,
            );
            if toggle.clicked() {
                self.confirmed = !self.confirmed;
            }
        }
        let buttons = row(ui, 40.);
        let half = buttons.width() / 2. - 6.;
        if button(
            ui,
            buttons.with_max_x(buttons.left() + half),
            "copy-comparison",
            ic::COPY,
            tr("Copiar código"),
            Btn::Sub,
        ) {
            ui.ctx().copy_text(code);
        }
        let mut confirm = ui.new_child(UiBuilder::new().max_rect(buttons));
        if !self.confirmed || verified {
            confirm.disable();
        }
        if button(
            &confirm,
            buttons.with_min_x(buttons.right() - half),
            "verify",
            ic::SHIELD_CHECK,
            if verified {
                tr("Conferido por você")
            } else {
                tr("Confirmar dispositivo")
            },
            Btn::Main,
        ) && self.confirmed
            && !verified
        {
            send(app, Command::VerifyDevice { device });
            self.go(Screen::Devices);
        }
        ui.add_space(12.);
        let r = row(ui, 40.);
        if button(
            ui,
            r.with_max_x(r.left() + half),
            "block-device",
            ic::PROHIBIT,
            tr("Bloquear neste PC"),
            Btn::Danger,
        ) {
            send(app, Command::BlockDevice { device });
            self.go(Screen::Devices);
        }
        if !changed
            && button(
                ui,
                r.with_min_x(r.right() - half),
                "check-reconnect",
                ic::ARROWS_CLOCKWISE,
                tr("Reconectar com código"),
                Btn::Soft,
            )
        {
            app.reconnect_to(Some(device));
        }
        ui.add_space(14.);
        note(
            ui,
            tr(
                "O bloqueio local impede a conexão com essa chave neste PC. Só o proprietário pode revogar o acesso ao servidor. Outros membros ainda podem manter cópias compartilhadas.",
            ),
            tones().muted,
        );
    }
}
