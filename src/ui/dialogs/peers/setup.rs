use super::*;
use crate::platform::entry::{Open, Request};
use crate::platform::peers::RelayInfo;
use peer_rooms::{Channel, LocalAddress, PublicKey};

enum Origin {
    Create,
    Join(String, PublicKey),
    Saved(PublicKey),
}

pub(crate) struct Setup {
    origin: Origin,
    name: String,
    profile: Profile,
    policy: Policy,
    choices: Choices,
    scope: Uid,
    local: LocalAddress,
    networks: Vec<Network>,
    adapter: usize,
    relays: Vec<RelayInfo>,
    relay: usize,
    copy_channels: bool,
    advanced: bool,
    focus: bool,
}

impl Setup {
    pub(in crate::ui) fn selected_network(&self) -> Option<String> {
        if self.policy != Policy::Isolated && self.relay > 0 {
            Some(self.relays[self.relay - 1].id.clone())
        } else {
            None
        }
    }
    pub(in crate::ui) fn height(&self) -> f32 {
        if self.advanced { 500. } else { 334. }
    }
    pub(in crate::ui) fn title(&self) -> &'static str {
        match self.origin {
            Origin::Create => "Criar servidor",
            Origin::Join(..) => "Entrar no servidor",
            Origin::Saved(_) => "Conexão e apelido",
        }
    }
    fn new(profile: Profile, choices: Choices, qa: bool) -> Self {
        let mut networks = if qa { vec![] } else { platform::interfaces() };
        networks.push(Network {
            name: "Somente neste PC".into(),
            ip: "127.0.0.1".into(),
        });
        Self {
            origin: Origin::Create,
            name: String::new(),
            profile,
            policy: Policy::Hybrid,
            choices,
            scope: 0,
            local: LocalAddress::default(),
            networks,
            adapter: 0,
            relays: vec![],
            relay: 0,
            copy_channels: false,
            advanced: false,
            focus: true,
        }
    }
    fn policy(&mut self, ui: &Ui, r: Rect) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let creating = matches!(self.origin, Origin::Create);
        caption(
            ui,
            x,
            y + 130.,
            if creating {
                "COMO VOCÊS VÃO SE CONECTAR"
            } else {
                "CONEXÃO ESCOLHIDA PELO PROPRIETÁRIO"
            },
        );
        let each = (w - 16.) / 3.;
        for (i, (kind, symbol)) in [
            (Policy::Isolated, ic::LOCK_KEY),
            (Policy::Hybrid, ic::SHARE_NETWORK),
            (Policy::Community, ic::GRAPH),
        ]
        .into_iter()
        .enumerate()
        {
            let b = rect(x + i as f32 * (each + 8.), y + 146., each, 42.);
            let selected = self.policy == kind;
            let hit = if creating {
                Some(action(ui, b, ("policy", i)))
            } else {
                None
            };
            let fg = if selected {
                LILAC
            } else if creating {
                SUB
            } else {
                DIM
            };
            bg(
                ui,
                b,
                9,
                if selected {
                    SELECT
                } else if hit.as_ref().is_some_and(|a| a.hovered()) {
                    OVER
                } else {
                    FIELD
                },
            );
            if selected {
                border(ui, b, 9, VIOLET);
            }
            let text = mode(kind);
            let offset = width(ui, text, BOLD, 14.) / 2.;
            glyph(ui, b.center() - vec2(offset + 4., 0.), symbol, 20., fg);
            middle(ui, b.center() + vec2(12., 0.), text, BOLD, 14., fg);
            if hit.is_some_and(|a| a.clicked()) {
                self.policy = kind;
            }
        }
        if self.policy != Policy::Isolated && !self.relays.is_empty() {
            let row = rect(x, y + 199., w, 40.);
            let name = match self.relay.checked_sub(1).and_then(|i| self.relays.get(i)) {
                Some(own) => format!("Relay próprio  ·  {}  ·  {}", own.url, &own.id[..8]),
                None => "Relays públicos do Iroh".to_owned(),
            };
            if creating {
                cycle(
                    ui,
                    row,
                    "select-relay",
                    &name,
                    self.relays.len() + 1,
                    &mut self.relay,
                );
            } else {
                bg(ui, row, 8, SELECT);
                middle(
                    ui,
                    row.center(),
                    &fit(ui, &name, row.width() - 22., BOLD, 13.),
                    BOLD,
                    13.,
                    LILAC,
                );
            }
            return;
        }
        let detail = match self.policy {
            Policy::Isolated => {
                "Só na rede privada selecionada, sem serviços externos. Cada espectador recebe o vídeo diretamente de quem transmite."
            }
            Policy::Hybrid => {
                "Internet com conexão direta ou relay cifrado. Controle o repasse de vídeo em Configurações → Rede e contribuição."
            }
            Policy::Community => {
                "Internet via Iroh. Participantes do mesmo canal podem optar por repassar o vídeo cifrado mesmo sem assistir. O conteúdo continua restrito aos espectadores."
            }
        };
        paragraph(ui, rect(x, y + 202., w, 50.), detail, 13., SUB);
    }
}

impl App {
    fn new_server_choices(&self) -> Choices {
        self.media_defaults
            .as_ref()
            .unwrap_or(&self.prefs)
            .network_choices()
    }

    pub(in crate::ui) fn create_peer(&mut self) {
        let mut f = Setup::new(self.default_profile(), self.new_server_choices(), self.qa);
        match LocalVault(self.dir.clone()).relays() {
            Ok((relays, failed)) => {
                f.relays = relays;
                if failed > 0 {
                    self.notify("Confira os códigos ilegíveis em Relay próprio.");
                }
            }
            Err(_) => self.notify("Não foi possível listar os relays próprios."),
        }
        self.dialog = Some(Dialog::PeerSetup(Box::new(f)));
    }
    pub(in crate::ui) fn join_peer(&mut self, code: &str, profile: Profile) -> anyhow::Result<()> {
        let vault = LocalVault(self.dir.clone());
        let (invite, relay) = vault.preview(code)?;
        if vault.exists(invite.server()) {
            if let Some(info) = vault
                .saved()?
                .0
                .into_iter()
                .find(|v| v.server == invite.server())
            {
                self.nav = Some(Nav::Select(info.server));
                return Ok(());
            }
            anyhow::bail!("Já há uma cópia protegida deste servidor neste PC.");
        }
        let mut f = Setup::new(profile, self.new_server_choices(), self.qa);
        if let Some(own) = relay {
            f.relays.push(own);
            f.relay = 1;
        }
        f.advanced = f.relay > 0 || invite.policy() != Policy::Hybrid || invite.scope() != 0;
        f.origin = Origin::Join(code.trim().into(), invite.server());
        f.name = invite.name().to_owned();
        f.scope = invite.scope();
        f.policy = invite.policy();
        f.focus = false;
        self.dialog = Some(Dialog::PeerSetup(Box::new(f)));
        Ok(())
    }
    pub(in crate::ui) fn reopen_peer(&mut self, info: Summary) {
        let mut f = Setup::new(info.profile, info.choices, self.qa);
        if let Some(id) = &info.network {
            match LocalVault(self.dir.clone()).relay(id) {
                Ok(relay) => {
                    f.relays.push(RelayInfo::from_credential(&relay));
                    f.relay = 1;
                }
                Err(_) => {
                    self.peer_panel(false);
                    self.notify("Importe o código da rede original em Relay próprio.");
                    return;
                }
            }
        }
        f.advanced = true;
        f.origin = Origin::Saved(info.server);
        f.name = info.name;
        f.scope = info.scope;
        f.policy = info.policy;
        f.local = info.local;
        f.adapter = f
            .networks
            .iter()
            .position(|n| n.ip == info.local.ip.to_string())
            .unwrap_or(0);
        f.focus = false;
        self.dialog = Some(Dialog::PeerSetup(Box::new(f)));
    }

    pub(in crate::ui) fn setup_peer(&mut self, ui: &mut Ui, r: Rect, f: &mut Setup) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let creating = matches!(f.origin, Origin::Create);
        let saved = matches!(f.origin, Origin::Saved(_));
        caption(ui, x, y + 53., "SERVIDOR");
        let split = w * 0.54;
        if creating {
            let field = input(
                ui,
                rect(x, y + 69., split - 12., 40.),
                "new-peer",
                &mut f.name,
                "Ex. Equipe da noite",
                MAX_NAME,
            );
            if f.focus {
                field.request_focus();
                f.focus = false;
            }
        } else {
            let row = rect(x, y + 69., split - 12., 40.);
            bg(ui, row, 8, FIELD);
            glyph(
                ui,
                row.left_center() + vec2(20., 0.),
                ic::SHIELD_CHECK,
                19.,
                GREEN,
            );
            strong(
                ui,
                row.left_center() + vec2(40., 0.),
                &fit(ui, &f.name, row.width() - 52., BOLD, 14.),
                14.,
                FG,
            );
        }
        caption(ui, x + split, y + 53., "SEU NOME NESTE SERVIDOR");
        input(
            ui,
            rect(x + split, y + 69., w - split, 40.),
            "peer-profile",
            &mut f.profile.name,
            "Apelido",
            MAX_NAME,
        );
        if !f.advanced {
            let box_area = rect(x, y + 133., w, 85.);
            bg(ui, box_area, 11, rgb(0x2b263d));
            glyph(ui, pos2(x + 24., y + 157.), ic::SHARE_NETWORK, 21., LILAC);
            strong(
                ui,
                pos2(x + 46., y + 157.),
                "Internet   ·   Modo híbrido",
                14.,
                FG,
            );
            paragraph(
                ui,
                rect(x + 46., y + 174., w - 60., 42.),
                if f.choices.help == peer_rooms::Help::Never {
                    "Pares podem ver seu IP. O relay transporta dados cifrados. O repasse de vídeo está desativado nas suas configurações."
                } else {
                    "Pares podem ver seu IP. O relay transporta dados cifrados. Você só ajuda a repassar a tela que assiste. Ajuste em Rede e contribuição."
                },
                13.,
                SUB,
            );
            if button(
                ui,
                rect(x, y + 232., 246., 38.),
                "more-policy",
                ic::FADERS,
                "Opções avançadas",
                Btn::Sub,
            ) {
                f.advanced = true;
                return false;
            }
            if !creating && let Origin::Join(_, key) = &f.origin {
                let label_text = format!("ID do servidor   {}", &key.to_string()[..12]);
                text(
                    ui,
                    pos2(r.right(), y + 251.),
                    Align2::RIGHT_CENTER,
                    &label_text,
                    NORMAL,
                    12.5,
                    MUTED,
                );
            }
        } else {
            f.policy(ui, r);
            if f.policy == Policy::Isolated {
                let n = &f.networks[f.adapter];
                let name = format!("{}  ·  {}", n.name, n.ip);
                cycle(
                    ui,
                    rect(x, y + 251., w, 37.),
                    "p2p-adapter",
                    &name,
                    f.networks.len(),
                    &mut f.adapter,
                );
            } else {
                let row = rect(x, y + 251., w, 37.);
                bg(ui, row, 8, FIELD);
                glyph(
                    ui,
                    pos2(x + 18., row.center().y),
                    ic::SHIELD_CHECK,
                    17.,
                    LILAC,
                );
                switch(
                    ui,
                    Rect::from_center_size(pos2(row.right() - 30., row.center().y), vec2(48., 33.)),
                    "peer-relay-only",
                    &mut f.choices.relay_only,
                );
                strong(ui, pos2(x + 34., row.center().y), "Só relay", 13.5, FG);
                label(
                    ui,
                    pos2(x + 108., row.center().y),
                    if f.choices.relay_only {
                        "Sem conexão direta. O relay vê seu IP e pode limitar o vídeo."
                    } else {
                        "Pares podem ver seu IP em conexões diretas."
                    },
                    12.6,
                    SUB,
                );
            }
            if creating {
                if self.guild().is_some() {
                    row_switch(
                        ui,
                        rect(x, y + 300., w, 32.),
                        "Copiar os canais do servidor aberto",
                        &mut f.copy_channels,
                    );
                } else {
                    strong(ui, pos2(x, y + 316.), "Canais iniciais", 13.5, FG);
                }
                label(
                    ui,
                    pos2(x, y + 342.),
                    if f.copy_channels {
                        "Serão copiados os nomes, tipos e ícones dos canais. O histórico fica aqui."
                    } else {
                        "Você começa com geral, Gameplay e Resenha. Edite os canais depois."
                    },
                    12.5,
                    MUTED,
                );
            } else {
                let key = match f.origin {
                    Origin::Join(_, k) | Origin::Saved(k) => k,
                    _ => unreachable!(),
                };
                strong(
                    ui,
                    pos2(x, y + 315.),
                    if f.scope == 0 {
                        "Acesso a todos os canais"
                    } else {
                        "Acesso a um canal"
                    },
                    13.5,
                    FG,
                );
                let key = key.to_string();
                let short = format!(
                    "Identidade    {}  {}  {}  {}",
                    &key[..4],
                    &key[4..8],
                    &key[8..12],
                    &key[12..16]
                );
                label(ui, pos2(x, y + 341.), &short, 12.6, MUTED);
                if button(
                    ui,
                    rect(r.right() - 144., y + 305., 144., 36.),
                    "copy-public",
                    ic::COPY,
                    "Copiar chave",
                    Btn::Sub,
                ) {
                    ui.ctx().copy_text(key);
                    self.notify("Chave pública copiada.");
                }
            }
            line(ui, pos2(x, y + 364.), pos2(x + w, y + 364.), LINE);
            row_switch(
                ui,
                rect(x, y + 373., w, 32.),
                "Salvar métricas de qualidade neste PC",
                &mut f.choices.metrics,
            );
            label(
                ui,
                pos2(x, y + 416.),
                if !saved && f.policy != Policy::Isolated {
                    if f.choices.help == peer_rooms::Help::Never {
                        "Repasse de vídeo desativado. Ajuste em Rede e contribuição."
                    } else {
                        "Você só repassa a tela que assiste. Ajuste em Rede e contribuição."
                    }
                } else {
                    "Sem gravação de voz, imagem ou mensagens. O envio é manual."
                },
                12.5,
                MUTED,
            );
        }
        let action = if creating {
            "Criar e abrir"
        } else if saved {
            "Abrir servidor"
        } else {
            "Entrar"
        };
        let (cancel, submit) = footer(ui, r, action);
        if cancel {
            return true;
        }
        if submit {
            let Some(nickname) = clean_name(&f.profile.name) else {
                self.notify("Escolha seu apelido.");
                return false;
            };
            f.profile.name = nickname;
            let launch = match &f.origin {
                Origin::Create => {
                    let Some(name) = clean_name(&f.name) else {
                        self.notify("Escolha o nome do servidor.");
                        return false;
                    };
                    let channels = if f.copy_channels {
                        let gid = self.guild().map_or(0, |g| g.id);
                        self.rooms
                            .iter()
                            .filter(|r| r.guild == gid)
                            .map(|r| Channel::new(&r.name, r.kind, r.icon))
                            .collect()
                    } else {
                        vec![
                            Channel::new("geral", Kind::Text, 0),
                            Channel::new("Gameplay", Kind::Voice, 2),
                            Channel::new("Resenha", Kind::Voice, 4),
                        ]
                    };
                    Open::Create {
                        name,
                        icon: if f.copy_channels {
                            self.guild().map_or(0, |g| g.icon)
                        } else {
                            2
                        },
                        policy: f.policy,
                        channels,
                    }
                }
                Origin::Join(code, _) => Open::Join { code: code.clone() },
                Origin::Saved(server) => Open::Saved { server: *server },
            };
            if f.policy == Policy::Isolated {
                let Ok(ip) = f.networks[f.adapter].ip.parse() else {
                    self.notify("Escolha uma rede local.");
                    return false;
                };
                f.local.ip = ip;
            }
            f.choices.internet = f.policy != Policy::Isolated;
            let network = f.selected_network();
            let request = Request {
                action: launch,
                network,
                profile: f.profile.clone(),
                local: f.local,
                choices: f.choices,
            };
            self.nav = Some(Nav::Open(Box::new(request)));
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peer_rooms::Help;

    #[test]
    fn new_desktop_profiles_help_only_when_viewing_where_allowed() {
        let choices = Setup::new(
            Profile {
                name: "Test".into(),
                avatar: 0,
            },
            Settings::default().network_choices(),
            true,
        )
        .choices;
        for policy in [Policy::Hybrid, Policy::Community] {
            assert_eq!(choices.effective(policy).help, Help::Viewing);
            let off = Choices {
                limit_mib: 0,
                ..choices
            };
            assert_eq!(off.effective(policy).help, Help::Never);
        }
        assert_eq!(choices.effective(Policy::Isolated).help, Help::Never);
        assert_eq!(
            (choices.mbps, choices.limit_mib),
            (Choices::FOLLOW_PC, Choices::UNLIMITED_MIB)
        );
    }
}
