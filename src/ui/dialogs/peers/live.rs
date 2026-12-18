use super::*;
use peer_rooms::{Command as PeerCmd, Controller, Help, View};

mod routes;

pub(crate) struct Live {
    routes: bool,
    tab: usize,
    recovery: Option<Recovery>,
    help: usize,
    speed: usize,
    limit: usize,
    access: invites::Access,
    reports: Reports,
}

struct Recovery {
    code: String,
    focus: bool,
}

const SPEEDS: [u32; 7] = [5, 10, 20, 40, 60, 100, 200];
const LIMITS: [u32; 6] = [128, 512, 1024, 2048, 5120, 10240];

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
pub(super) fn bytes(n: u64) -> String {
    let n = n as f64 / 1_048_576.;
    if n >= 1024. {
        format!("{:.2} GiB", n / 1024.)
    } else {
        format!("{n:.1} MiB")
    }
}

impl Live {
    pub(super) fn new(choices: Choices, invite: bool, dir: PathBuf) -> Self {
        Self {
            routes: false,
            tab: if invite { 3 } else { 0 },
            access: Default::default(),
            recovery: None,
            reports: Reports::new(dir),
            help: match choices.help {
                Help::Never => 0,
                Help::Viewing => 1,
                Help::Blind => 2,
            },
            speed: SPEEDS.iter().position(|v| *v == choices.mbps).unwrap_or(2),
            limit: LIMITS
                .iter()
                .position(|v| *v == choices.limit_mib)
                .unwrap_or(2),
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
        let names = ["Conexão", "Contribuição", "Métricas", "Convites", "Acessos"];
        let labels = &names[..if s.info.owner { 5 } else { 3 }];
        tabs(
            ui,
            rect(x, y + 46., w, 38.),
            "peer-tabs",
            labels,
            &mut f.tab,
        );
        if f.tab != 0 {
            f.recovery = None;
            f.routes = false;
        }
        if f.routes {
            if self.routes(ui, r, &s, &c) {
                f.routes = false;
            }
            return false;
        }
        if let Some(form) = &mut f.recovery {
            if self.recovery(ui, r, &s, &c, form) {
                f.recovery = None;
            }
            return false;
        }
        match f.tab {
            1 => self.contribution(ui, r, &s, &c, f),
            2 => self.peer_reports(ui, r, &mut f.reports),
            3 => self.peer_invites(ui, r, &s, &c, &mut f.access),
            4 => self.access_list(ui, r, &s),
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
                    "peer-reconnect",
                    ic::ARROWS_CLOCKWISE,
                    "Reconectar",
                    Btn::Sub,
                ) {
                    f.recovery = Some(Recovery {
                        code: String::new(),
                        focus: true,
                    });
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

    fn recovery(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        s: &View,
        c: &Controller,
        f: &mut Recovery,
    ) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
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
        back
    }

    fn contribution(&mut self, ui: &Ui, r: Rect, s: &View, c: &Controller, f: &mut Live) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let policy = s.info.policy;
        caption(ui, x, y + 116., "QUANDO POSSO REPASSAR VÍDEO?");
        let names = &["Nunca", "Enquanto assisto", "Mesmo sem assistir"][..];
        let count = match policy {
            Policy::Isolated => 1,
            Policy::Hybrid => 2,
            Policy::Community => 3,
        };
        tabs(
            ui,
            rect(x, y + 133., w, 39.),
            "help-tabs",
            &names[..count],
            &mut f.help,
        );
        let detail = match f.help {
            _ if policy == Policy::Isolated => {
                "O servidor isolado envia o vídeo diretamente. A contribuição de banda fica desativada."
            }
            1 => {
                "Você ajuda até três espectadores da tela escolhida. Ao trocar de tela, o repasse acompanha a escolha. Ao parar de assistir, ele termina."
            }
            2 => {
                "Você pode repassar vídeo cifrado neste canal. Sem assistir, seu aparelho não recebe a chave para decodificá-lo."
            }
            _ => {
                "Você recebe apenas o que escolhe assistir. Nenhum vídeo de outra pessoa será retransmitido por este PC."
            }
        };
        paragraph(ui, rect(x, y + 189., w, 57.), detail, 13.2, SUB);
        if policy != Policy::Isolated {
            caption(ui, x, y + 259., "LIMITE DE UPLOAD");
            caption(ui, x + w / 2. + 6., y + 259., "COTA POR SESSÃO");
            let rate = format!("{} Mbps", SPEEDS[f.speed]);
            cycle(
                ui,
                rect(x, y + 276., w / 2. - 6., 40.),
                "rate",
                &rate,
                SPEEDS.len(),
                &mut f.speed,
            );
            let limit = bytes(u64::from(LIMITS[f.limit]) * 1_048_576);
            cycle(
                ui,
                rect(x + w / 2. + 6., y + 276., w / 2. - 6., 40.),
                "limit",
                &limit,
                LIMITS.len(),
                &mut f.limit,
            );
            label(
                ui,
                pos2(x, y + 341.),
                "Os dois limites se aplicam ao vídeo que você repassa para outras pessoas.",
                12.6,
                MUTED,
            );
        }
        let quota = u64::from(LIMITS[f.limit]) * 1_048_576;
        let amount = (s.contributed as f32 / quota as f32).min(1.);
        let mut heading = "Contribuição nesta sessão".to_owned();
        if s.links
            .iter()
            .any(|l| l.video == Some(peer_rooms::VideoEdge::ToViewer))
            && s.gauges
                .video
                .is_some_and(|v| v.role != peer_rooms::metrics::VideoRole::Source)
        {
            heading.push_str("  ·  ");
            heading.push_str(&paths::upload_label(s.video_upload_kbps));
        }
        strong(ui, pos2(x, y + 385.), &heading, 13., SUB);
        text(
            ui,
            pos2(r.right(), y + 385.),
            Align2::RIGHT_CENTER,
            &bytes(s.contributed),
            BOLD,
            13.,
            LILAC,
        );
        bg(ui, rect(x, y + 407., w, 6.), 3, BASE);
        if amount > 0. {
            bg(ui, rect(x, y + 407., w * amount, 6.), 3, LILAC);
        }
        if policy == Policy::Isolated {
            return false;
        }
        if s.quota_paused() {
            paragraph(
                ui,
                rect(x, y + 448., w - 193., 51.),
                "Repasse pausado perto da cota. Para retomar, aumente o limite desta sessão.",
                12.8,
                GOLD,
            );
        }
        if button(
            ui,
            rect(r.right() - 179., y + 454., 179., 43.),
            "apply-contribution",
            ic::CHECK,
            "Aplicar limites",
            Btn::Main,
        ) {
            let choices = Choices {
                help: [Help::Never, Help::Viewing, Help::Blind][f.help],
                mbps: SPEEDS[f.speed],
                limit_mib: LIMITS[f.limit],
                ..s.info.choices
            };
            match c.request(PeerCmd::Configure(choices)) {
                Ok(()) => self.notify("Preferências de contribuição enviadas."),
                Err(e) => self.notify(e.to_string()),
            }
        }
        false
    }
}
