use super::*;
use crate::platform::peers::RelayInfo;
use peer_rooms::{MAX_RELAY_CODE, RelayCredential};
use zeroize::Zeroizing;

pub(crate) struct Relays {
    items: Vec<RelayInfo>,
    failed: usize,
    index: usize,
    code: Zeroizing<String>,
    focus: bool,
    review: Option<RelayCredential>,
    removing: bool,
}

fn identity(ui: &mut Ui, r: Rect, id: &str) {
    bg(ui, r, 9, tones().field);
    label(ui, r.left_center() + vec2(14., 0.), id, 13., accent_ink());
    if icon_btn(
        ui,
        square(r.right_center() - vec2(21., 0.), 30.),
        "copy-network-id",
        ic::COPY,
        tr("Copiar ID público da rede"),
        tones().sub,
    ) {
        ui.ctx().copy_text(id.to_owned());
    }
}
impl App {
    pub(in crate::ui) fn open_relays(&mut self) {
        let (items, failed) = LocalVault(self.dir.clone()).relays().unwrap_or_else(|e| {
            self.notify(e.to_string());
            (vec![], 1)
        });
        self.dialog = Some(Dialog::PeerRelays(Box::new(Relays {
            items,
            failed,
            index: 0,
            code: Zeroizing::new(String::new()),
            focus: true,
            review: None,
            removing: false,
        })));
    }

    pub(in crate::ui) fn relay_form(&mut self, ui: &mut Ui, r: Rect, f: &mut Relays) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let vault = LocalVault(self.dir.clone());
        if let Some(candidate) = &f.review {
            let update = f.items.iter().any(|saved| saved.id == candidate.id());
            glyph(
                ui,
                pos2(x + 18., y + 83.),
                ic::SHIELD_CHECK,
                31.,
                accent_ink(),
            );
            strong(
                ui,
                pos2(x + 45., y + 83.),
                if update {
                    tr("Atualizar acesso à rede")
                } else {
                    tr("Conferir a rede do grupo")
                },
                17.,
                tones().fg,
            );
            paragraph(
                ui,
                rect(x, y + 114., w, 62.),
                tr(
                    "Compare o endereço e o ID completo com o operador por outro canal de confiança. O código também define o certificado aceito para este relay.",
                ),
                14.,
                tones().sub,
            );
            caption(ui, x, y + 194., tr("ENDEREÇO DO RELAY"));
            let url = candidate.url();
            let address = rect(x, y + 206., w, 46.);
            let mut area =
                ui.new_child(UiBuilder::new().id_salt("relay-address").max_rect(address));
            egui::ScrollArea::horizontal().show(&mut area, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(url)
                            .color(tones().fg)
                            .font(font(BOLD, 14.)),
                    )
                    .selectable(true)
                    .extend(),
                );
            });
            caption(ui, x, y + 266., tr("ID PÚBLICO DA REDE"));
            identity(ui, rect(x, y + 281., w, 42.), candidate.id());
            paragraph(
                ui,
                rect(x, y + 342., w, 84.),
                tr(
                    "O operador poderá ver seu IP, os horários e o volume de tráfego. Ao salvar, o código fica protegido na sua conta local. A conexão só começa ao abrir um servidor nessa rede.",
                ),
                13.5,
                tones().sub,
            );
            let (cancel, submit) = footer(
                ui,
                r,
                if update {
                    tr("Atualizar código")
                } else {
                    tr("Salvar rede")
                },
            );
            if cancel {
                f.review = None;
                f.focus = true;
            } else if submit {
                match vault.save_relay(candidate) {
                    Ok(()) => {
                        self.peer_panel(false);
                        self.notify(tr("Rede salva. Escolha o relay ao criar um servidor ou use o convite P2P2-."));
                        return true;
                    }
                    Err(e) => self.notify(e.to_string()),
                }
            }
            return false;
        }
        if f.removing
            && let Some(current) = f.items.get(f.index)
        {
            glyph(
                ui,
                pos2(r.center().x, y + 94.),
                ic::WARNING_CIRCLE,
                41.,
                GOLD,
            );
            middle(
                ui,
                pos2(r.center().x, y + 147.),
                tr("Esquecer o código desta rede?"),
                HEAVY,
                19.,
                tones().fg,
            );
            middle(
                ui,
                pos2(r.center().x, y + 188.),
                &fit(ui, &current.url, w - 56., BOLD, 14.),
                BOLD,
                14.,
                accent_ink(),
            );
            identity(ui, rect(x + 32., y + 218., w - 64., 40.), &current.id);
            paragraph(
                ui,
                rect(x + 32., y + 288., w - 64., 108.),
                tr(
                    "As chamadas em andamento continuam. As identidades e conversas ficam salvas. Para reabrir os servidores dessa rede, você precisará importar o código novamente.",
                ),
                14.,
                tones().sub,
            );
            if button(
                ui,
                rect(x, r.bottom() - 40., 106., 40.),
                "keep-network",
                "",
                tr("Voltar"),
                Btn::Ghost,
            ) {
                f.removing = false;
            } else if button(
                ui,
                rect(r.right() - 176., r.bottom() - 40., 176., 40.),
                "forget-network",
                ic::TRASH,
                tr("Esquecer código"),
                Btn::Danger,
            ) {
                match vault.remove_relay(&current.id) {
                    Ok(()) => {
                        self.open_relays();
                        return true;
                    }
                    Err(e) => self.notify(e.to_string()),
                }
            }
            return false;
        }
        paragraph(
            ui,
            rect(x, y + 52., w, 56.),
            tr(
                "Opcional para grupos que mantêm um retransmissor. Para usar a rede pública do Iroh, volte e crie um servidor normalmente.",
            ),
            14.,
            tones().sub,
        );
        caption(ui, x, y + 122., tr("CÓDIGO DE REDE DO OPERADOR"));
        masked_field(
            ui,
            rect(x, y + 138., w, 42.),
            "private-network",
            &mut f.code,
            "P2PN1-",
            &mut f.focus,
            MAX_RELAY_CODE,
        );
        paragraph(
            ui,
            rect(x, y + 193., w, 55.),
            tr(
                "Esse código dá acesso ao relay. Mantenha-o em segredo e cuide do histórico da área de transferência. O convite do servidor é separado.",
            ),
            13.,
            tones().muted,
        );
        line(ui, pos2(x, y + 253.), pos2(x + w, y + 253.), tones().line);
        caption(ui, x, y + 277., tr("REDES SALVAS NESTE COMPUTADOR"));
        if f.items.is_empty() {
            let empty = rect(x, y + 296., w, 87.);
            bg(ui, empty, 10, tones().body);
            middle(
                ui,
                empty.center(),
                tr("Nenhum relay próprio salvo"),
                BOLD,
                14.,
                tones().muted,
            );
        } else {
            let n = f.items.len();
            let name = &f.items[f.index].url;
            cycle(
                ui,
                rect(x, y + 295., w - 46., 40.),
                "saved-relays",
                name,
                n,
                &mut f.index,
            );
            if icon_btn(
                ui,
                square(pos2(r.right() - 20., y + 315.), 32.),
                "remove-network",
                ic::TRASH,
                tr("Esquecer código desta rede"),
                tones().muted,
            ) {
                f.removing = true;
            }
            let id = &f.items[f.index].id;
            identity(ui, rect(x, y + 345., w - 46., 40.), id);
        }
        if f.failed > 0 {
            label(
                ui,
                pos2(x, y + 412.),
                tr("Há um código local ilegível. Reimporte a rede original."),
                13.,
                GOLD,
            );
        }
        let (cancel, submit) = footer(ui, r, tr("Conferir rede"));
        if cancel {
            self.peer_panel(false);
            return true;
        }
        if submit {
            match RelayCredential::parse(&f.code) {
                Ok(c) => {
                    f.code = Zeroizing::new(String::new());
                    f.review = Some(c);
                }
                Err(_) => self.notify(tr(
                    "Confira o código de rede completo. Ele começa com P2PN1-.",
                )),
            }
        }
        false
    }
}
