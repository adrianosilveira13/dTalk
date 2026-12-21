//! Local trust and connection choices. A display name is never an identity.
use super::*;
use peer_rooms::{Command, PublicKey, RelayStatus, View};
use zeroize::Zeroizing;
mod archive;
mod devices;
mod route;
pub(super) use archive::Transfer;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Screen {
    #[default]
    Center,
    Protection,
    Devices,
    Check(PublicKey),
    Alert(PublicKey),
    Route,
    ConfirmRoute(bool),
    Local,
    ClearPrivate(PublicKey),
    Recovery,
    Transfer(bool),
}

#[derive(Default)]
pub(super) struct Panel {
    screen: Screen,
    password: Zeroizing<String>,
    again: Zeroizing<String>,
    confirmed: bool,
    error: Option<&'static str>,
}

impl Panel {
    #[cfg(debug_assertions)]
    pub(super) fn test_screen(&self) -> &'static str {
        match self.screen {
            Screen::Center => "center",
            Screen::Protection => "protection",
            Screen::Devices => "devices",
            Screen::Check(_) => "check",
            Screen::Alert(_) => "alert",
            Screen::Route => "route",
            Screen::ConfirmRoute(_) => "change-route",
            Screen::Local => "local",
            Screen::ClearPrivate(_) => "clear-private",
            Screen::Recovery => "recovery",
            Screen::Transfer(true) => "restore",
            Screen::Transfer(false) if self.error.is_some() => "backup-error",
            Screen::Transfer(false) => "backup",
        }
    }

    fn go(&mut self, to: Screen) {
        *self = Self {
            screen: to,
            ..Default::default()
        };
    }

    pub(super) fn attention(&mut self, view: &View) {
        if let Some(change) = view.security.changes.first() {
            self.go(Screen::Alert(change.presented));
        } else if view.security.relay == RelayStatus::Unavailable {
            self.go(Screen::Route);
        } else if !view.security.failed.is_empty() {
            self.go(Screen::Devices);
        }
    }

    pub(super) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect, next: &mut Settings) {
        let view = app.mesh.as_ref().map(|m| m.view());
        // A detached server may disappear while a sheet is open.
        if view.is_none()
            && matches!(
                self.screen,
                Screen::Check(_) | Screen::Alert(_) | Screen::Devices | Screen::ConfirmRoute(_)
            )
        {
            self.go(Screen::Center);
        }
        let screen = self.screen;
        // Keep Back reachable even after scrolling to the last device or field.
        let mut content = r;
        if screen != Screen::Center {
            let top = rect(r.left(), r.top(), 129., 36.);
            let previous = match screen {
                Screen::Check(_) | Screen::Alert(_) => Screen::Devices,
                Screen::ConfirmRoute(_) => Screen::Route,
                Screen::Transfer(_) => Screen::Recovery,
                Screen::ClearPrivate(_) => Screen::Local,
                _ => Screen::Center,
            };
            if button(
                ui,
                top,
                "privacy-back",
                ic::ARROW_LEFT,
                tr("Voltar"),
                Btn::Ghost,
            ) {
                self.go(previous);
                return;
            }
            content.min.y += 44.;
        }
        let mut area = ui.new_child(
            UiBuilder::new()
                .max_rect(content)
                .id_salt("privacy-content"),
        );
        area.shrink_clip_rect(content);
        #[cfg(debug_assertions)]
        qa::target("privacy-body", content.center());
        ScrollArea::vertical()
            .id_salt(("privacy", screen))
            .auto_shrink([false, false])
            .show(&mut area, |ui| {
                ui.set_width(content.width() - 10.);
                match (screen, view.as_ref()) {
                    (Screen::Center, view) => self.center(ui, view),
                    (Screen::Protection, view) => self.protection(ui, view),
                    (Screen::Devices, Some(v)) => self.devices(ui, v),
                    (Screen::Alert(device), Some(v)) => self.alert(ui, v, device),
                    (Screen::Check(device), Some(v)) => self.check(ui, v, device, app),
                    (Screen::Route, view) => self.route(ui, view, next, app),
                    (Screen::ConfirmRoute(enabled), Some(v)) => {
                        self.confirm_route(ui, v, enabled, app)
                    }
                    (Screen::Local, _) => self.local(ui, app, view.as_ref()),
                    (Screen::ClearPrivate(key), Some(v))
                        if v.info.server == key && app.archive.is_some() =>
                    {
                        self.clear_private(ui, app, v)
                    }
                    (Screen::Recovery, _) => self.recovery(ui),
                    (Screen::Transfer(restore), _) => self.transfer(ui, app, restore),
                    _ => self.go(Screen::Center),
                }
            });
        if self.screen != screen {
            ui.ctx().request_repaint();
        }
    }

    fn center(&mut self, ui: &mut Ui, view: Option<&View>) {
        if let Some(v) = view {
            if let Some(change) = v.security.changes.first()
                && item(
                    ui,
                    "warn-change",
                    ic::WARNING,
                    tr("Identidade alterada"),
                    tr("Conexão pausada. Confira o código do novo dispositivo."),
                    GOLD,
                )
            {
                self.go(Screen::Alert(change.presented));
            }
            if v.security.relay == RelayStatus::Unavailable
                && item(
                    ui,
                    "warn-relay",
                    ic::WIFI_SLASH,
                    tr("Relay indisponível"),
                    tr("A conexão direta permanece desativada."),
                    GOLD,
                )
            {
                self.go(Screen::Route);
            }
        }
        if item(
            ui,
            "privacy-protection",
            ic::LOCK_KEY,
            tr("Proteção da conversa"),
            tr("Quem recebe mensagens, voz, tela e arquivos"),
            accent_ink(),
        ) {
            self.go(Screen::Protection);
        }
        if let Some(v) = view
            && item(
                ui,
                "privacy-devices",
                ic::FINGERPRINT,
                tr("Chaves do dispositivo"),
                if v.security.failed.is_empty() {
                    tr("Comparar códigos e gerenciar bloqueios neste servidor")
                } else {
                    tr("Uma conexão protegida falhou. Confira os dispositivos.")
                },
                if v.security.failed.is_empty() {
                    accent_ink()
                } else {
                    GOLD
                },
            )
        {
            self.go(Screen::Devices);
        }
        if item(
            ui,
            "privacy-route",
            ic::BROADCAST,
            tr("Conexão e IP"),
            tr("Escolher rotas e entender os dados expostos"),
            accent_ink(),
        ) {
            self.go(Screen::Route);
        }
        if item(
            ui,
            "privacy-local",
            ic::HARD_DRIVES,
            tr("Histórico e arquivos"),
            tr("Cópias neste computador e arquivos compartilhados"),
            accent_ink(),
        ) {
            self.go(Screen::Local);
        }
        if item(
            ui,
            "privacy-recovery",
            ic::KEY,
            tr("Recuperação de acesso"),
            tr("Guardar ou restaurar uma cópia criptografada"),
            accent_ink(),
        ) {
            self.go(Screen::Recovery);
        }
    }

    fn protection(&mut self, ui: &mut Ui, view: Option<&View>) {
        heading(
            ui,
            ic::SHIELD_CHECK,
            tr("Proteção da conversa"),
            accent_ink(),
        );
        note(
            ui,
            tr(
                "Cada conexão usa um canal criptografado e autenticado entre dispositivos. O relay de rede encaminha tráfego cifrado. Se a verificação falhar, o Manga interrompe a conexão.",
            ),
            tones().sub,
        );
        note(
            ui,
            tr(
                "Participantes autorizados podem guardar e compartilhar o que recebem. Mesmo com o autor offline, outra pessoa pode repassar sons e histórico dos canais. Mensagens privadas ficam fora desse histórico.",
            ),
            tones().sub,
        );
        note(
            ui,
            tr(
                "Um participante que só retransmite a tela recebe o vídeo cifrado. Um espectador autorizado pode ver e gravar a transmissão. Uma chamada não impede capturas ou gravações.",
            ),
            tones().sub,
        );
        if view.is_some()
            && item(
                ui,
                "protection-devices",
                ic::FINGERPRINT,
                tr("Conferir dispositivos"),
                tr("Compare o código em outro canal de confiança."),
                accent_ink(),
            )
        {
            self.go(Screen::Devices);
        }
        if item(
            ui,
            "protection-route",
            ic::BROADCAST,
            tr("Conexão e IP"),
            tr("O relay ainda pode ver endereços, horários e volume de tráfego."),
            accent_ink(),
        ) {
            self.go(Screen::Route);
        }
    }

    fn clear_private(&mut self, ui: &mut Ui, app: &mut App, v: &View) {
        heading(ui, ic::TRASH, tr("Apagar conversas privadas?"), CORAL);
        note(ui, &v.info.name, tones().fg);
        note(
            ui,
            tr(
                "Apaga deste dispositivo o histórico privado deste servidor, inclusive grupos, anexos guardados no chat, rascunhos e marcações. Canais, arquivos salvos em pastas e cópias de outros participantes permanecem.",
            ),
            tones().sub,
        );
        if let Some(reason) = self.error {
            note(ui, tr(reason), CORAL);
        }
        let r = row(ui, 40.);
        if button(
            ui,
            r,
            "privacy-erase-confirm",
            ic::TRASH,
            tr("Apagar para mim"),
            Btn::Danger,
        ) {
            match app.erase_all_private() {
                Ok(()) => {
                    self.go(Screen::Local);
                    app.notify(tr("Histórico apagado deste dispositivo."));
                }
                Err(_) => self.error = Some("Não foi possível apagar a cópia local."),
            }
        }
    }
    fn local(&mut self, ui: &mut Ui, app: &mut App, view: Option<&View>) {
        heading(
            ui,
            ic::HARD_DRIVES,
            tr("Histórico e arquivos"),
            accent_ink(),
        );
        note(
            ui,
            tr(
                "O cofre do sistema protege a identidade, o perfil, o histórico e as mídias salvas pelo Manga. Quem tem acesso à sua sessão desbloqueada ainda pode acessar esses dados.",
            ),
            tones().sub,
        );
        note(
            ui,
            tr(
                "Limpar o cache remove cópias temporárias neste PC. Os arquivos originais, os históricos e as cópias guardadas por outros membros continuam disponíveis.",
            ),
            tones().sub,
        );
        note(
            ui,
            tr(
                "Arquivos exportados, capturas de tela e itens copiados para a área de transferência ficam fora do cofre. Compartilhe convites apenas em particular.",
            ),
            tones().sub,
        );
        if item(
            ui,
            "privacy-storage",
            ic::FOLDER_OPEN,
            tr("Armazenamento e dados"),
            tr("Revisar cache, downloads e repasse de arquivos"),
            accent_ink(),
        ) {
            app.storage_dialog();
        }
        if item(
            ui,
            "local-recovery",
            ic::KEY,
            tr("Recuperação de acesso"),
            tr("Guardar ou restaurar uma cópia criptografada"),
            accent_ink(),
        ) {
            self.go(Screen::Recovery);
        }
        note(
            ui,
            tr(
                "O Manga guarda até 1.000 mensagens por conversa privada neste dispositivo. A recuperação de acesso não inclui essas conversas.",
            ),
            tones().sub,
        );
        if let Some(v) = view
            && app.archive.is_some()
            && item(
                ui,
                "privacy-erase",
                ic::TRASH,
                tr("Apagar conversas privadas"),
                &v.info.name,
                CORAL,
            )
        {
            self.go(Screen::ClearPrivate(v.info.server));
        }
    }
}

fn row(ui: &mut Ui, h: f32) -> Rect {
    ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover())
        .0
}
fn heading(ui: &mut Ui, icon: &str, title: &str, color: Color32) {
    let r = row(ui, 38.);
    glyph(ui, r.left_center() + vec2(15., 0.), icon, 25., color);
    strong(ui, r.left_center() + vec2(40., 0.), title, 18., tones().fg);
    ui.add_space(9.);
}
fn note(ui: &mut Ui, line: &str, color: Color32) {
    let galley = ui.painter().layout(
        line.to_owned(),
        font(NORMAL, 14.),
        color,
        ui.available_width() - 4.,
    );
    let r = row(ui, galley.size().y);
    spoken_text(ui, r, line);
    ui.painter().galley(r.min, galley, color);
    ui.add_space(if ui.available_width() < 630. {
        10.
    } else {
        15.
    });
}
fn item(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    icon: &str,
    title: &str,
    hint: &str,
    color: Color32,
) -> bool {
    let r = row(ui, 62.);
    let a = action(ui, r, id);
    a.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), title));
    if a.gained_focus() && !ui.clip_rect().contains_rect(r) {
        a.scroll_to_me(None);
    }
    bg(
        ui,
        r,
        12,
        if a.hovered() {
            tones().over
        } else {
            tones().field
        },
    );
    border(ui, r, 12, if a.has_focus() { accent_ink() } else { rim() });
    glyph(ui, r.left_center() + vec2(28., 0.), icon, 23., color);
    let available = r.width() - 102.;
    strong(
        ui,
        r.left_center() + vec2(55., -10.),
        &fit(ui, title, available, BOLD, 14.5),
        14.5,
        tones().fg,
    );
    label(
        ui,
        r.left_center() + vec2(55., 11.),
        &fit(ui, hint, available, NORMAL, 12.5),
        12.5,
        tones().sub,
    );
    glyph(
        ui,
        r.right_center() - vec2(23., 0.),
        ic::CARET_RIGHT,
        16.,
        tones().sub,
    );
    ui.add_space(10.);
    tip(a, hint).clicked()
}
