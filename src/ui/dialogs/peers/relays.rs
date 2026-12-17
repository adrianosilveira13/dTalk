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
    bg(ui, r, 9, FIELD);
    label(ui, r.left_center() + vec2(14., 0.), id, 13., LILAC);
    if icon_btn(
        ui,
        square(r.right_center() - vec2(21., 0.), 30.),
        "copy-network-id",
        ic::COPY,
        "Copiar ID público da rede",
        SUB,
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
            glyph(ui, pos2(x + 18., y + 83.), ic::SHIELD_CHECK, 31., LILAC);
            strong(
                ui,
                pos2(x + 45., y + 83.),
                if update {
                    "Atualizar acesso à rede"
                } else {
                    "Conferir a rede do grupo"
                },
                17.,
                FG,
            );
            paragraph(
                ui,
                rect(x, y + 114., w, 62.),
                "Compare o endereço e o ID completo com o operador por outro canal de confiança. O código também define o certificado aceito para este relay.",
                14.,
                SUB,
            );
            caption(ui, x, y + 194., "ENDEREÇO DO RELAY");
            let url = candidate.url();
            let address = rect(x, y + 206., w, 46.);
            let mut area =
                ui.new_child(UiBuilder::new().id_salt("relay-address").max_rect(address));
            egui::ScrollArea::horizontal().show(&mut area, |ui| {
                ui.add(
                    egui::Label::new(egui::RichText::new(url).color(FG).font(font(BOLD, 14.)))
                        .selectable(true)
                        .extend(),
                );
            });
            caption(ui, x, y + 266., "ID PÚBLICO DA REDE");
            identity(ui, rect(x, y + 281., w, 42.), candidate.id());
            paragraph(
                ui,
                rect(x, y + 342., w, 84.),
                "O operador poderá ver seu IP, os horários e o volume de tráfego. Ao salvar, o código fica protegido nesta conta do Windows. A conexão só começa ao abrir um servidor nessa rede.",
                13.5,
                SUB,
            );
            let (cancel, submit) = footer(
                ui,
                r,
                if update {
                    "Atualizar código"
                } else {
                    "Salvar rede"
                },
            );
            if cancel {
                f.review = None;
                f.focus = true;
            } else if submit {
                match vault.save_relay(candidate) {
                    Ok(()) => {
                        self.peer_panel(false);
                        self.notify("Rede salva. Escolha o relay ao criar um servidor ou use o convite P2P1-.");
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
                "Esquecer o código desta rede?",
                HEAVY,
                19.,
                FG,
            );
            middle(
                ui,
                pos2(r.center().x, y + 188.),
                &fit(ui, &current.url, w - 56., BOLD, 14.),
                BOLD,
                14.,
                LILAC,
            );
            identity(ui, rect(x + 32., y + 218., w - 64., 40.), &current.id);
            paragraph(
                ui,
                rect(x + 32., y + 288., w - 64., 108.),
                "As chamadas em andamento continuam. As identidades e conversas ficam salvas. Para reabrir os servidores dessa rede, você precisará importar o código novamente.",
                14.,
                SUB,
            );
            if button(
                ui,
                rect(x, r.bottom() - 40., 106., 40.),
                "keep-network",
                "",
                "Voltar",
                Btn::Ghost,
            ) {
                f.removing = false;
            } else if button(
                ui,
                rect(r.right() - 176., r.bottom() - 40., 176., 40.),
                "forget-network",
                ic::TRASH,
                "Esquecer código",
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
            "Opcional para grupos que mantêm um retransmissor. Para usar a rede pública do Iroh, volte e crie um servidor normalmente.",
            14.,
            SUB,
        );
        caption(ui, x, y + 122., "CÓDIGO DE REDE DO OPERADOR");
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
            "Esse código dá acesso ao relay. Mantenha-o em segredo e cuide do histórico da área de transferência. O convite do servidor é separado.",
            13.,
            MUTED,
        );
        line(ui, pos2(x, y + 253.), pos2(x + w, y + 253.), LINE);
        caption(ui, x, y + 277., "REDES SALVAS NESTE COMPUTADOR");
        if f.items.is_empty() {
            let empty = rect(x, y + 296., w, 87.);
            bg(ui, empty, 10, BODY);
            middle(
                ui,
                empty.center(),
                "Nenhum relay próprio salvo",
                BOLD,
                14.,
                MUTED,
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
                "Esquecer código desta rede",
                MUTED,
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
                "Há um código local ilegível. Reimporte a rede original.",
                13.,
                GOLD,
            );
        }
        let (cancel, submit) = footer(ui, r, "Conferir rede");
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
                Err(_) => self.notify("Confira o código de rede completo. Ele começa com P2PN1-."),
            }
        }
        false
    }
}
