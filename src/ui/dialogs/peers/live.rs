use super::*;
use peer_rooms::{Command as PeerCmd, View};

mod routes;

pub(crate) struct Live {
    routes: bool,
    tab: usize,
    access: invites::Access,
}

pub(crate) struct Recovery {
    code: String,
    focus: bool,
}

use paths::ping_label;

fn card(ui: &Ui, r: Rect, title: &str, value: &str, color: Color32) {
    bg(ui, r, 10, FIELD);
    caption(ui, r.left() + 14., r.top() + 18., title);
    text(
        ui,
        pos2(r.left() + 14., r.bottom() - 23.),
        Align2::LEFT_CENTER,
        &fit(ui, value, r.width() - 28., BOLD, 18.),
        BOLD,
        18.,
        color,
    );
}
pub(in crate::ui::dialogs) fn bytes(n: u64) -> String {
    let n = n as f64 / 1_048_576.;
    if n >= 1024. {
        format!("{:.2} GiB", n / 1024.)
    } else {
        format!("{n:.1} MiB")
    }
}

impl Live {
    pub(super) fn new(invite: bool) -> Self {
        Self {
            routes: false,
            tab: usize::from(invite),
            access: Default::default(),
        }
    }
}

impl App {
    pub(in crate::ui) fn live_panel(&mut self, ui: &mut Ui, r: Rect, f: &mut Live) -> bool {
        let Some(c) = self.mesh.clone() else {
            return true;
        };
        let s = c.view();
        let (x, y, w) = (r.left(), r.top(), r.width());
        let labels = &["Conexão", "Convites", "Acessos"];
        tabs(
            ui,
            rect(x, y + 46., w, 38.),
            "peer-tabs",
            labels,
            &mut f.tab,
        );
        if f.tab != 0 {
            f.routes = false;
        }
        if f.routes {
            if self.routes(ui, r, &s, &c) {
                f.routes = false;
            }
            return false;
        }
        match f.tab {
            1 => self.peer_invites(ui, r, &s, &c, &mut f.access),
            2 => self.access_list(ui, r, &s),
            _ => {
                self.overview(ui, r, &s);
                if button(
                    ui,
                    rect(r.right() - 309., y + 452., 137., 40.),
                    "peer-routes",
                    ic::WIFI_HIGH,
                    "Ver rotas",
                    Btn::Sub,
                ) {
                    f.routes = true;
                }
                if button(
                    ui,
                    rect(r.right() - 162., y + 452., 162., 40.),
                    "peer-network",
                    ic::FADERS,
                    "Minha rede",
                    Btn::Sub,
                ) {
                    self.network_dialog();
                    return true;
                }
                false
            }
        }
    }
    fn overview(&mut self, ui: &Ui, r: Rect, s: &View) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let header = rect(x, y + 104., w, 73.);
        bg(ui, header, 10, SELECT);
        glyph(ui, pos2(x + 30., y + 140.), ic::SHIELD_CHECK, 28., LILAC);
        strong(
            ui,
            pos2(x + 56., y + 128.),
            &fit(ui, &s.info.name, w - 245., BOLD, 15.),
            15.,
            FG,
        );
        let server = s.info.server.to_string();
        let stamp = format!(
            "{}{}{}   ·   {}  {}  {}  {}",
            mode(s.info.policy),
            if s.info.network.is_some() {
                " · Próprio"
            } else {
                ""
            },
            if s.info.choices.relay_only {
                " · Só relay"
            } else {
                ""
            },
            &server[..4],
            &server[4..8],
            &server[8..12],
            &server[12..16]
        );
        label(ui, pos2(x + 56., y + 152.), &stamp, 12.5, LILAC);
        if button(
            ui,
            rect(r.right() - 154., y + 122., 140., 36.),
            "peer-key",
            ic::COPY,
            "Copiar chave",
            Btn::Sub,
        ) {
            ui.ctx().copy_text(server);
            self.notify("Chave pública do servidor copiada.");
        }
        let each = (w - 20.) / 3.;
        let ping = ping_label(s.rtt_ms);
        let routes = format!("{}  /  {}", s.gauges.direct, s.gauges.relay);
        let quality = if s.gauges.relay > 0 { GOLD } else { GREEN };
        card(
            ui,
            rect(x, y + 192., each, 71.),
            "ONLINE",
            &format!("{} de 12", s.online),
            FG,
        );
        card(
            ui,
            rect(x + each + 10., y + 192., each, 71.),
            "DIRETAS / RELAY",
            &routes,
            quality,
        );
        card(
            ui,
            rect(x + 2. * each + 20., y + 192., each, 71.),
            "MAIOR LATÊNCIA",
            &ping,
            FG,
        );
        let leader = self
            .person(s.coordinator)
            .map_or("Aguardando", |p| p.profile.name.as_str());
        let elapsed = s.uptime_secs;
        let rows = [
            (
                "Coordenação temporária",
                if s.coordinator == self.me {
                    "Você".into()
                } else {
                    leader.into()
                },
            ),
            (
                "Duração desta sessão",
                format!(
                    "{:02}h {:02}min {:02}s",
                    elapsed / 3600,
                    elapsed / 60 % 60,
                    elapsed % 60
                ),
            ),
            (
                "Enviado / recebido",
                format!(
                    "{}  /  {}",
                    bytes(s.totals.up_bytes),
                    bytes(s.totals.down_bytes)
                ),
            ),
            (
                "Reconexões / trocas de coordenação",
                format!("{}  /  {}", s.totals.reconnects, s.totals.handovers),
            ),
            ("Vídeo repassado por você", bytes(s.contributed)),
        ];
        for (i, (name, value)) in rows.iter().enumerate() {
            let y = y + 292. + i as f32 * 30.;
            label(ui, pos2(x + 3., y), name, 13., SUB);
            text(
                ui,
                pos2(r.right() - 3., y),
                Align2::RIGHT_CENTER,
                value,
                BOLD,
                13.,
                FG,
            );
        }
        line(ui, pos2(x, y + 436.), pos2(r.right(), y + 436.), LINE);
        paragraph(
            ui,
            rect(x, y + 452., w - 322., 46.),
            "Em Ver rotas, confira se os colegas já se encontraram antes de sair da voz.",
            12.7,
            MUTED,
        );
    }

    pub(in crate::ui::dialogs) fn reconnect_dialog(&mut self) {
        self.dialog = Some(Dialog::PeerRecovery(Recovery {
            code: String::new(),
            focus: true,
        }));
    }

    pub(in crate::ui) fn peer_recovery(&mut self, ui: &mut Ui, r: Rect, f: &mut Recovery) -> bool {
        let Some(c) = self.mesh.clone() else {
            return true;
        };
        let s = c.view();
        let (x, y, w) = (r.left(), r.top(), r.width());
        label(
            ui,
            pos2(x, y + 65.),
            &fit(ui, &s.info.name, w, BOLD, 14.),
            14.,
            LILAC,
        );
        let key = s.device.to_string();
        bg(ui, rect(x, y + 103., w, 68.), 10, SELECT);
        glyph(ui, pos2(x + 27., y + 137.), ic::KEY, 23., LILAC);
        strong(
            ui,
            pos2(x + 52., y + 125.),
            "Chave pública deste dispositivo",
            14.,
            FG,
        );
        let stamp = format!(
            "{}   {}   {}   {}",
            &key[0..8],
            &key[8..16],
            &key[16..24],
            &key[24..32]
        );
        label(ui, pos2(x + 52., y + 149.), &stamp, 12.5, LILAC);
        if button(
            ui,
            rect(r.right() - 154., y + 119., 140., 36.),
            "peer-device",
            ic::COPY,
            "Copiar chave",
            Btn::Sub,
        ) {
            ui.ctx().copy_text(key);
            self.notify("Chave pública do dispositivo copiada.");
        }
        strong(
            ui,
            pos2(x, y + 204.),
            "O grupo ficou offline e os endereços mudaram?",
            16.,
            FG,
        );
        paragraph(
            ui,
            rect(x, y + 222., w, 52.),
            "Envie seu código em particular para alguém que já tem acesso ao mesmo canal. Ele inclui sua rota de conexão e só funciona entre membros deste servidor.",
            13.,
            SUB,
        );
        if button(
            ui,
            rect(x, y + 277., 278., 39.),
            "recover-copy",
            ic::COPY,
            "Copiar código de reconexão",
            Btn::Sub,
        ) {
            match s.recovery_code() {
                Ok(code) => {
                    ui.ctx().copy_text(code);
                    self.notify("Código de reconexão copiado.");
                }
                Err(e) => self.notify(e.to_string()),
            }
        }
        line(ui, pos2(x, y + 339.), pos2(r.right(), y + 339.), LINE);
        caption(ui, x, y + 365., "RECEBEU UM CÓDIGO DE RECONEXÃO?");
        let entry = masked_code(
            ui,
            rect(x, y + 382., w, 42.),
            "peer-code",
            &mut f.code,
            "P2PR1-",
            &mut f.focus,
        );
        let back = button(
            ui,
            rect(x, y + 454., 106., 40.),
            "recover-back",
            "",
            "Voltar",
            Btn::Ghost,
        );
        if button(
            ui,
            rect(r.right() - 162., y + 454., 162., 40.),
            "recover-try",
            ic::ARROWS_CLOCKWISE,
            "Reconectar",
            Btn::Main,
        ) || (entry.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
        {
            let code = f.code.trim().to_owned();
            if !code.starts_with("P2PR1-") {
                self.notify("Cole o código de reconexão de outro participante.");
            } else if let Err(e) = c.request(PeerCmd::Reconnect { code }) {
                self.notify(e.to_string());
            } else {
                return true;
            }
        }
        if back {
            self.diagnostics_dialog();
        }
        back
    }
}
