use super::*;

impl App {
    pub(in crate::ui) fn invite_dialog(&mut self) {
        self.peer_panel(true);
    }

    pub(in crate::ui) fn join_dialog(&mut self) {
        self.dialog = Some(Dialog::Join {
            code: String::new(),
            focus: true,
        });
    }

    pub(super) fn join_form(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        code: &mut String,
        focus: &mut bool,
    ) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        label(
            ui,
            pos2(x, y + 51.),
            tr("Cole o convite que você recebeu de um amigo."),
            13.5,
            tones().sub,
        );
        caption(ui, x, y + 84., tr("CÓDIGO DO CONVITE"));
        let response = masked_code(
            ui,
            rect(x, y + 100., w, 42.),
            "code",
            code,
            tr("Começa com P2P2-"),
            focus,
        );
        let value = code.trim();
        let (hint, color) = if value.starts_with("P2PN1-") {
            (
                tr(
                    "Este é um código de rede. Importe-o em Relay próprio e peça o convite do servidor.",
                ),
                GOLD,
            )
        } else if value.starts_with("P2P1-") || value.starts_with("FX1") || value.starts_with("FX2")
        {
            (
                tr(
                    "Este convite é da versão antiga. Peça ao seu amigo um novo convite pelo Manga.",
                ),
                GOLD,
            )
        } else if value.is_empty() {
            (
                tr("Você poderá conferir o servidor e escolher seu apelido antes de entrar."),
                tones().muted,
            )
        } else if !value.starts_with(peer_rooms::PREFIX) {
            (
                tr("Confira se copiou o código completo, incluindo P2P2-."),
                GOLD,
            )
        } else {
            (
                tr("Só aceite convites de pessoas que você conhece. O código fica oculto."),
                tones().sub,
            )
        };
        paragraph(ui, rect(x, y + 156., w, 52.), hint, 13., color);
        let (cancel, submit) = footer(ui, r, tr("Continuar"));
        if submit || response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            if !value.starts_with(peer_rooms::PREFIX) {
                self.notify(tr("Cole um convite que começa com P2P2-."));
                return false;
            }
            return match self.join_peer(value, self.default_profile()) {
                Ok(()) => true,
                Err(e) => {
                    if matches!(peer_rooms::Invitation::relay_hint(value), Ok(Some(_))) {
                        self.notify(e.to_string());
                    } else {
                        self.notify(tr(
                            "Convite inválido ou expirado. Confira o código ou peça um novo.",
                        ));
                    }
                    false
                }
            };
        }
        cancel
    }
}
