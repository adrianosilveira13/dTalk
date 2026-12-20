use super::*;

/// The passphrase only lives in the open form and the owning worker.
pub(in crate::ui) struct Transfer {
    pub(in crate::ui) restore: bool,
    pub(in crate::ui) password: Zeroizing<String>,
}

fn password(ui: &mut Ui, id: &str, text: &mut String, caption: &str) {
    let r = row(ui, 41.);
    bg(ui, r, 9, tones().base);
    let response = ui.place(
        r.shrink2(vec2(14., 2.)),
        TextEdit::singleline(text)
            .id_salt(id)
            .password(true)
            .char_limit(1024)
            .align(Align2::LEFT_CENTER)
            .hint_text(caption)
            .desired_width(r.width() - 28.)
            .font(font(NORMAL, 14.))
            .text_color(tones().fg)
            .frame(egui::Frame::NONE),
    );
    // TextEdit's undo history outlives a closed modal by default.
    if let Some(mut state) = TextEdit::load_state(ui.ctx(), response.id) {
        state.clear_undoer();
        state.store(ui.ctx(), response.id);
    }
    border(
        ui,
        r,
        9,
        if response.has_focus() {
            accent_ink()
        } else {
            rim()
        },
    );
    #[cfg(debug_assertions)]
    qa::target(id, r.center());
    ui.add_space(7.);
}
fn validate(pass: &str, again: &str, restore: bool) -> Result<(), &'static str> {
    if pass.trim().len() < 12 || pass.len() > 1024 {
        Err(tr(
            "Use uma senha de 12 a 1024 bytes. Os espaços nas pontas não contam para o mínimo.",
        ))
    } else if !restore && pass != again {
        Err(tr("As senhas precisam ser iguais."))
    } else {
        Ok(())
    }
}

impl Panel {
    pub(super) fn recovery(&mut self, ui: &mut Ui) {
        heading(ui, ic::KEY, tr("Recuperação de acesso"), accent_ink());
        note(
            ui,
            tr(
                "A cópia inclui sua identidade, acessos, histórico dos canais e arquivos próprios. Guarde a senha e a cópia separadamente. O Manga não recupera senhas perdidas.",
            ),
            tones().sub,
        );
        note(
            ui,
            tr(
                "Use a identidade em um PC por vez. Para ter acessos separados, peça outro convite. Para retirar o acesso antigo, peça ao proprietário que remova o dispositivo.",
            ),
            tones().sub,
        );
        if item(
            ui,
            "new-backup",
            ic::LOCK_KEY,
            tr("Criar cópia criptografada"),
            tr("Escolher uma pasta e proteger com senha"),
            accent_ink(),
        ) {
            self.go(Screen::Transfer(false));
        }
        if item(
            ui,
            "import-backup",
            ic::DOWNLOAD_SIMPLE,
            tr("Restaurar neste computador"),
            tr("Usar um perfil sem servidores salvos"),
            accent_ink(),
        ) {
            self.go(Screen::Transfer(true));
        }
        note(
            ui,
            tr(
                "Para servidores com relay próprio, importe primeiro o código de rede original. Ele não faz parte da cópia.",
            ),
            tones().muted,
        );
    }

    pub(super) fn transfer(&mut self, ui: &mut Ui, app: &mut App, restore: bool) {
        heading(
            ui,
            ic::LOCK_KEY,
            if restore {
                tr("Restaurar neste computador")
            } else {
                tr("Criar cópia criptografada")
            },
            accent_ink(),
        );
        note(
            ui,
            if restore {
                tr(
                    "Escolha um arquivo .manga.age criado por você. O nome e a foto do perfil geral deste PC são mantidos. Você decide quando conectar aos servidores.",
                )
            } else {
                tr(
                    "Use uma senha longa e exclusiva. A cópia inclui seus acessos. Quem tiver o arquivo e a senha poderá usar sua identidade.",
                )
            },
            tones().sub,
        );
        password(
            ui,
            "backup-password",
            &mut self.password,
            tr("Senha da cópia"),
        );
        if !restore {
            password(ui, "backup-repeat", &mut self.again, tr("Repita a senha"));
        }
        let acknowledgement = if restore {
            tr("Vou usar esta identidade em um PC por vez.")
        } else {
            tr("Guardei a senha em um lugar seguro.")
        };
        let r = row(ui, 41.);
        let a = action(ui, r, "backup-ack");
        a.widget_info(|| {
            WidgetInfo::selected(
                Role::CheckBox,
                ui.is_enabled(),
                self.confirmed,
                acknowledgement,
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
            r.left_center() + vec2(33., 0.),
            acknowledgement,
            13.5,
            tones().fg,
        );
        if a.clicked() {
            self.confirmed = !self.confirmed;
        }
        if let Some(error) = self.error {
            note(ui, error, GOLD);
        }
        ui.add_space(8.);
        let r = row(ui, 42.);
        if button(
            ui,
            r,
            "choose-archive",
            ic::FOLDER_OPEN,
            if restore {
                tr("Escolher arquivo e restaurar")
            } else {
                tr("Escolher pasta e criar cópia")
            },
            Btn::Main,
        ) {
            self.error = validate(&self.password, &self.again, restore).err();
            if self.error.is_none() && !self.confirmed {
                self.error = Some(tr("Marque a confirmação para continuar."));
            }
            if self.error.is_none() {
                app.nav = Some(Nav::Archive(Transfer {
                    restore,
                    password: std::mem::take(&mut self.password),
                }));
                self.go(Screen::Recovery);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_password_confirmation_and_storage_limits_are_consistent() {
        assert!(validate("            1", "", true).is_err());
        assert!(validate(&"a".repeat(1025), "", true).is_err());
        assert!(validate("Doze letras!", "Outra senha!", false).is_err());
        assert!(validate("パスワードの例", "パスワードの例", false).is_ok());
        assert!(validate("A long password", "", true).is_ok());
    }
}
