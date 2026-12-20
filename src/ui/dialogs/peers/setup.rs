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
    saved_route: Option<bool>,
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
            Origin::Create => tr("Criar servidor"),
            Origin::Join(..) => tr("Entrar no servidor"),
            Origin::Saved(_) => tr("Conexão e apelido"),
        }
    }
    fn new(profile: Profile, choices: Choices, qa: bool) -> Self {
        let mut networks = if qa { vec![] } else { platform::interfaces() };
        networks.push(Network {
            name: tr("Somente neste PC").into(),
            ip: "127.0.0.1".into(),
        });
        Self {
            origin: Origin::Create,
            name: String::new(),
            profile,
            policy: Policy::Hybrid,
            choices,
            saved_route: None,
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
                tr("COMO VOCÊS VÃO SE CONECTAR")
            } else {
                tr("CONEXÃO ESCOLHIDA PELO PROPRIETÁRIO")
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
                accent_ink()
            } else if creating {
                tones().sub
            } else {
                tones().dim
            };
            bg(
                ui,
                b,
                9,
                if selected {
                    accent_surface()
                } else if hit.as_ref().is_some_and(|a| a.hovered()) {
                    tones().over
                } else {
                    tones().field
                },
            );
            if selected {
                border(ui, b, 9, accent_fill());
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
                Some(own) => interpolate("Relay próprio  ·  {}  ·  {}", &[&own.url, &&own.id[..8]]),
                None => tr("Relays públicos do Iroh").to_owned(),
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
                bg(ui, row, 8, accent_surface());
                middle(
                    ui,
                    row.center(),
                    &fit(ui, &name, row.width() - 22., BOLD, 13.),
                    BOLD,
                    13.,
                    accent_ink(),
                );
            }
            return;
        }
        let detail = match self.policy {
            Policy::Isolated => tr(
                "Só na rede privada selecionada, sem serviços externos. Cada espectador recebe o vídeo diretamente de quem transmite.",
            ),
            Policy::Hybrid => tr(
                "Internet com conexão direta ou relay cifrado. Controle o repasse de vídeo em Configurações → Rede e contribuição.",
            ),
            Policy::Community => tr(
                "Internet via Iroh. Participantes do mesmo canal podem optar por repassar o vídeo cifrado mesmo sem assistir. O conteúdo continua restrito aos espectadores.",
            ),
        };
        paragraph(ui, rect(x, y + 202., w, 50.), detail, 13., tones().sub);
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
                    self.notify(tr("Confira os códigos ilegíveis em Relay próprio."));
                }
            }
            Err(_) => self.notify(tr("Não foi possível listar os relays próprios.")),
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
            anyhow::bail!(tr("Já há uma cópia protegida deste servidor neste PC."));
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
                    self.notify(tr("Importe o código da rede original em Relay próprio."));
                    return;
                }
            }
        }
        f.advanced = true;
        f.saved_route = Some(info.choices.relay_only);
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
        caption(ui, x, y + 53., tr("SERVIDOR"));
        let split = w * 0.54;
        if creating {
            let field = input(
                ui,
                rect(x, y + 69., split - 12., 40.),
                "new-peer",
                &mut f.name,
                tr("Ex. Equipe da noite"),
                MAX_NAME,
            );
            if f.focus {
                field.request_focus();
                f.focus = false;
            }
        } else {
            let row = rect(x, y + 69., split - 12., 40.);
            bg(ui, row, 8, tones().field);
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
                tones().fg,
            );
        }
        caption(ui, x + split, y + 53., tr("SEU NOME NESTE SERVIDOR"));
        input(
            ui,
            rect(x + split, y + 69., w - split, 40.),
            "peer-profile",
            &mut f.profile.name,
            tr("Apelido"),
            MAX_NAME,
        );
        if !f.advanced {
            let box_area = rect(x, y + 133., w, 85.);
            bg(ui, box_area, 11, tones().panel);
            glyph(
                ui,
                pos2(x + 24., y + 157.),
                ic::SHARE_NETWORK,
                21.,
                accent_ink(),
            );
            strong(
                ui,
                pos2(x + 46., y + 157.),
                tr("Internet   ·   Modo híbrido"),
                14.,
                tones().fg,
            );
            paragraph(
                ui,
                rect(x + 46., y + 174., w - 60., 42.),
                if f.choices.help == peer_rooms::Help::Never {
                    tr(
                        "Pares podem ver seu IP. O relay transporta dados cifrados. O repasse de vídeo está desativado nas suas configurações.",
                    )
                } else {
                    tr(
                        "Pares podem ver seu IP. O relay transporta dados cifrados. Você só ajuda a repassar a tela que assiste. Ajuste em Rede e contribuição.",
                    )
                },
                13.,
                tones().sub,
            );
            if button(
                ui,
                rect(x, y + 232., 246., 38.),
                "more-policy",
                ic::FADERS,
                tr("Opções avançadas"),
                Btn::Sub,
            ) {
                f.advanced = true;
                return false;
            }
            if !creating && let Origin::Join(_, key) = &f.origin {
                let label_text = interpolate("ID do servidor   {}", &[&&key.to_string()[..12]]);
                text(
                    ui,
                    pos2(r.right(), y + 251.),
                    Align2::RIGHT_CENTER,
                    &label_text,
                    NORMAL,
                    12.5,
                    tones().muted,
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
                bg(ui, row, 8, tones().field);
                glyph(
                    ui,
                    pos2(x + 18., row.center().y),
                    ic::SHIELD_CHECK,
                    17.,
                    accent_ink(),
                );
                switch(
                    ui,
                    Rect::from_center_size(pos2(row.right() - 30., row.center().y), vec2(48., 33.)),
                    "peer-relay-only",
                    &mut f.choices.relay_only,
                );
                strong(
                    ui,
                    pos2(x + 34., row.center().y),
                    tr("Só relay"),
                    13.5,
                    tones().fg,
                );
                label(
                    ui,
                    pos2(x + 108., row.center().y),
                    if f.choices.relay_only {
                        tr("Sem conexão direta. O relay vê seu IP e pode limitar o vídeo.")
                    } else {
                        tr("Só tentar a conexão direta já pode revelar seu IP.")
                    },
                    12.6,
                    tones().sub,
                );
            }
            if creating {
                if self.guild().is_some() {
                    row_switch(
                        ui,
                        rect(x, y + 300., w, 32.),
                        tr("Copiar os canais do servidor aberto"),
                        &mut f.copy_channels,
                    );
                } else {
                    strong(
                        ui,
                        pos2(x, y + 316.),
                        tr("Canais iniciais"),
                        13.5,
                        tones().fg,
                    );
                }
                label(
                    ui,
                    pos2(x, y + 342.),
                    if f.copy_channels {
                        tr(
                            "Serão copiados os nomes, tipos e ícones dos canais. O histórico fica aqui.",
                        )
                    } else {
                        tr("Você começa com geral, Gameplay e Resenha. Edite os canais depois.")
                    },
                    12.5,
                    tones().muted,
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
                        tr("Acesso a todos os canais")
                    } else {
                        tr("Acesso a um canal")
                    },
                    13.5,
                    tones().fg,
                );
                let key = key.to_string();
                let short = interpolate(
                    "Identidade    {}  {}  {}  {}",
                    &[&&key[..4], &&key[4..8], &&key[8..12], &&key[12..16]],
                );
                label(ui, pos2(x, y + 341.), &short, 12.6, tones().muted);
                if button(
                    ui,
                    rect(r.right() - 144., y + 305., 144., 36.),
                    "copy-public",
                    ic::COPY,
                    tr("Copiar chave"),
                    Btn::Sub,
                ) {
                    ui.ctx().copy_text(key);
                    self.notify(tr("Chave pública copiada."));
                }
            }
            line(ui, pos2(x, y + 364.), pos2(x + w, y + 364.), tones().line);
            row_switch(
                ui,
                rect(x, y + 373., w, 32.),
                tr("Salvar métricas de qualidade neste PC"),
                &mut f.choices.metrics,
            );
            label(
                ui,
                pos2(x, y + 416.),
                if !saved && f.policy != Policy::Isolated {
                    if f.choices.help == peer_rooms::Help::Never {
                        tr("Repasse de vídeo desativado. Ajuste em Rede e contribuição.")
                    } else {
                        tr("Você só repassa a tela que assiste. Ajuste em Rede e contribuição.")
                    }
                } else {
                    tr("Sem gravação de voz, imagem ou mensagens. O envio é manual.")
                },
                12.5,
                tones().muted,
            );
        }
        let editing_current = matches!(f.origin, Origin::Saved(id) if self.mesh.as_ref().is_some_and(|m|m.view().info.server==id));
        let action = if creating {
            tr("Criar e abrir")
        } else if editing_current {
            tr("Reconectar ao servidor")
        } else if saved {
            tr("Abrir servidor")
        } else {
            tr("Entrar")
        };
        let (cancel, submit) = footer(ui, r, action);
        if cancel {
            return true;
        }
        if submit {
            if editing_current && (self.voice != 0 || self.on_air()) {
                self.notify(tr(
                    "Saia da chamada e aguarde a conexão terminar para mudar de rota.",
                ));
                return false;
            }
            let Some(nickname) = clean_name(&f.profile.name) else {
                self.notify(tr("Escolha seu apelido."));
                return false;
            };
            f.profile.name = nickname;
            let launch = match &f.origin {
                Origin::Create => {
                    let Some(name) = clean_name(&f.name) else {
                        self.notify(tr("Escolha o nome do servidor."));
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
                            // Only seed a new server in its creator's current language.
                            // Saved channel names and copies stay identical for all peers.
                            Channel::new(tr("geral"), Kind::Text, 0),
                            Channel::new(tr("Gameplay"), Kind::Voice, 2),
                            Channel::new(tr("Resenha"), Kind::Voice, 4),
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
                    self.notify(tr("Escolha uma rede local."));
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
            self.nav = Some(if let Some(before) = f.saved_route {
                let route = (before != f.choices.relay_only).then_some(f.choices.relay_only);
                Nav::EditSaved(Box::new(request), route)
            } else {
                Nav::Open(Box::new(request))
            });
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
