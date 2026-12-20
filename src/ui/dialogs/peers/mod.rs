use super::*;
use crate::platform::peers::LocalVault;
use peer_rooms::{Choices, Policy, Summary};

mod invites;
mod live;
mod relays;
mod reports;
mod setup;
pub(super) use live::{Live, Recovery, bytes};
pub(super) use relays::Relays;
pub(super) use reports::Reports;
pub(super) use setup::Setup;

pub(super) fn mode(policy: Policy) -> &'static str {
    match policy {
        Policy::Isolated => tr("Isolado"),
        Policy::Hybrid => tr("Híbrido"),
        Policy::Community => tr("Comunitário"),
    }
}

pub(crate) struct Panel {
    photo: Option<server_icon::Thumbnail>,
    info: Summary,
    connected: bool,
    calling: bool,
    remove: bool,
    confirmation: String,
}

impl App {
    pub(in crate::ui) fn peer_panel(&mut self, invites: bool) {
        if let Some(mesh) = &self.mesh {
            self.peer_code = None;
            if mesh.view().is_owner() {
                self.dialog = Some(Dialog::PeerLive(Box::new(Live::new(invites))));
            } else if !invites {
                self.network_dialog();
            }
        } else {
            self.nav = Some(Nav::Refresh);
        }
    }

    pub(in crate::ui) fn reports(&mut self) {
        self.dialog = Some(Dialog::PeerReports(Box::new(Reports::new(
            self.dir.clone(),
        ))));
    }

    pub(in crate::ui) fn server_options(&mut self, info: Summary, connected: bool, calling: bool) {
        self.dialog = Some(Dialog::PeerPanel(Box::new(Panel {
            photo: info.photo.clone().map(server_icon::Thumbnail::new),
            info,
            connected,
            calling,
            remove: false,
            confirmation: String::new(),
        })));
    }

    pub(in crate::ui) fn server_details(&mut self, ui: &mut Ui, r: Rect, f: &mut Panel) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let info = &f.info;
        let key = info.server;
        let name = &info.name;
        let role = if info.owner {
            tr("Proprietário")
        } else {
            tr("Participante")
        };
        let connection = if info.network.is_some() {
            tr("Relay próprio")
        } else {
            mode(info.policy)
        };
        let detail = format!(
            "{role}   ·   {connection}   ·   ID {}",
            &key.to_string()[..8]
        );
        bg(ui, rect(x, y + 54., w, 78.), 12, tones().field);
        server_icon::draw(
            ui,
            &self.art,
            square(pos2(x + 30., y + 93.), 38.),
            info.icon,
            f.photo.as_mut(),
        );
        strong(
            ui,
            pos2(x + 58., y + 82.),
            &fit(ui, name, w - 73., BOLD, 16.),
            16.,
            tones().fg,
        );
        label(ui, pos2(x + 58., y + 105.), &detail, 12., tones().sub);
        if f.remove {
            strong(ui, pos2(x, y + 162.), tr("Esquecer neste PC?"), 17., CORAL);
            let warning = if info.owner {
                tr(
                    "Você perderá a chave de proprietário, o histórico e o acesso. Ninguém poderá recuperar sua permissão de administrador.",
                )
            } else {
                tr(
                    "Seu acesso e o histórico deste servidor serão apagados deste PC. Para voltar, você precisará de um novo convite.",
                )
            };
            paragraph(ui, rect(x, y + 182., w, 65.), warning, 13.5, tones().sub);
            strong(
                ui,
                pos2(x, y + 256.),
                tr("Digite o nome do servidor para confirmar"),
                13.,
                tones().fg,
            );
            input(
                ui,
                rect(x, y + 275., w, 41.),
                "delete-local",
                &mut f.confirmation,
                name,
                MAX_NAME,
            );
            if button(
                ui,
                rect(x, y + 347., 120., 40.),
                "keep-local",
                "",
                tr("Voltar"),
                Btn::Ghost,
            ) {
                f.remove = false;
                f.confirmation.clear();
            } else if button(
                ui,
                rect(r.right() - 161., y + 347., 161., 40.),
                "forget-local",
                ic::TRASH,
                tr("Esquecer"),
                Btn::Danger,
            ) {
                if &f.confirmation != name {
                    self.notify(tr("Digite o nome exatamente como aparece."));
                    return false;
                }
                match LocalVault(self.dir.clone()).forget(key) {
                    Ok(()) => {
                        self.nav = Some(Nav::Refresh);
                        self.notify(tr("Servidor esquecido neste PC."));
                        return true;
                    }
                    Err(e) => self.notify(e.to_string()),
                }
            }
            return false;
        }
        if button(
            ui,
            rect(x, y + 155., w, 45.),
            "open-saved",
            ic::ARROW_RIGHT,
            tr("Abrir servidor"),
            Btn::Main,
        ) {
            self.nav = Some(Nav::Select(key));
            return true;
        }
        if f.connected {
            let explanation = if f.calling {
                tr(
                    "Desconectar encerra sua chamada e qualquer transmissão neste servidor. Ele continua salvo na barra superior.",
                )
            } else {
                tr(
                    "Este servidor está aberto. Você pode desconectá-lo e voltar pela barra superior. Seu acesso será mantido.",
                )
            };
            paragraph(ui, rect(x, y + 226., w, 72.), explanation, 14., tones().sub);
            label(
                ui,
                pos2(x, y + 310.),
                tr("Para mudar a rede ou esquecer o servidor, desconecte primeiro."),
                12.5,
                tones().muted,
            );
            if button(
                ui,
                rect(x, y + 347., w, 40.),
                "disconnect-server",
                ic::SIGN_OUT,
                if f.calling {
                    tr("Sair da chamada e desconectar")
                } else {
                    tr("Desconectar servidor")
                },
                Btn::Sub,
            ) {
                self.nav = Some(Nav::Close(key));
                return true;
            }
        } else {
            if button(
                ui,
                rect(x, y + 210., w, 45.),
                "server-network",
                ic::FADERS,
                tr("Ajustar conexão e apelido"),
                Btn::Sub,
            ) {
                self.reopen_peer(info.clone());
                return true;
            }
            paragraph(
                ui,
                rect(x, y + 279., w, 52.),
                tr(
                    "O acesso fica salvo para este usuário. Só esqueça o servidor se quiser remover o acesso deste PC.",
                ),
                13.,
                tones().muted,
            );
            if button(
                ui,
                rect(x, y + 347., w, 40.),
                "forget",
                ic::TRASH,
                tr("Esquecer neste PC"),
                Btn::Ghost,
            ) {
                f.remove = true;
            }
        }
        false
    }
}
