use super::*;

impl Panel {
    pub(super) fn route(
        &mut self,
        ui: &mut Ui,
        view: Option<&View>,
        next: &mut Settings,
        app: &mut App,
    ) {
        let required = view.map_or(next.relay_only, |v| v.info.choices.relay_only);
        if let Some(v) = view {
            let (name, color) = match v.security.relay {
                RelayStatus::Unavailable => (tr("Relay indisponível"), GOLD),
                RelayStatus::Connecting => (tr("Conectando ao relay…"), accent_ink()),
                RelayStatus::Connected => (tr("Somente relay"), GREEN),
                RelayStatus::NotRequired if v.info.policy == peer_rooms::Policy::Isolated => {
                    (tr("Somente rede local"), tones().fg)
                }
                RelayStatus::NotRequired => (tr("Conexão e IP"), accent_ink()),
            };
            heading(ui, ic::BROADCAST, name, color);
            if v.info.policy == peer_rooms::Policy::Isolated {
                note(
                    ui,
                    tr(
                        "Este servidor usa uma rede local. A conexão direta revela seu endereço local aos participantes. O modo somente relay requer um servidor com acesso à internet.",
                    ),
                    tones().sub,
                );
                return;
            }
            if v.security.relay == RelayStatus::Unavailable {
                note(
                    ui,
                    tr(
                        "Sem relay, a conexão fica suspensa. Se a abertura falhar, use Tentar novamente. O Manga mantém a conexão direta desativada.",
                    ),
                    GOLD,
                );
                if item(
                    ui,
                    "relay-retry",
                    ic::ARROWS_CLOCKWISE,
                    tr("Tentar novamente"),
                    tr("Manter a preferência de privacidade"),
                    accent_ink(),
                ) && let Some(mesh) = &app.mesh
                {
                    if mesh.is_stopped() {
                        app.nav = Some(Nav::Retry(v.info.server));
                    } else if let Err(error) = mesh.request(Command::CheckLinks) {
                        app.notify(error.to_string());
                    }
                }
            }
        } else {
            heading(
                ui,
                ic::BROADCAST,
                tr("Rotas de novos servidores"),
                accent_ink(),
            );
            note(
                ui,
                tr(
                    "Esta escolha vale ao criar ou entrar em servidores pela internet. Os servidores salvos mantêm suas próprias preferências.",
                ),
                tones().sub,
            );
        }
        note(
            ui,
            tr(
                "Mesmo uma tentativa de conexão direta pode revelar seu IP aos participantes. Os provedores de rede veem horários e volume de tráfego. O relay vê o IP da conexão.",
            ),
            tones().sub,
        );
        for (id, on, title, description) in [
            (
                "route-hybrid",
                false,
                tr("Híbrido"),
                tr("Conexão direta quando possível, com relay se necessário."),
            ),
            (
                "route-relay",
                true,
                tr("Somente relay"),
                tr("Evitar conexão direta, mesmo se o relay cair."),
            ),
        ] {
            if item(
                ui,
                id,
                if on == required {
                    ic::CHECK_CIRCLE
                } else {
                    ic::CIRCLE
                },
                title,
                description,
                if on == required { GREEN } else { tones().sub },
            ) && on != required
            {
                if view.is_some() {
                    self.go(Screen::ConfirmRoute(on));
                } else {
                    next.relay_only = on;
                }
            }
        }
        if view.is_some()
            && item(
                ui,
                "route-data",
                ic::CHART_LINE_UP,
                tr("Rede e contribuição"),
                tr("Conferir as opções de repasse de vídeo e métricas"),
                accent_ink(),
            )
        {
            app.network_dialog();
        }
    }

    pub(super) fn confirm_route(&mut self, ui: &mut Ui, v: &View, only: bool, app: &mut App) {
        heading(
            ui,
            ic::BROADCAST,
            if only {
                tr("Usar somente relay?")
            } else {
                tr("Permitir conexões diretas?")
            },
            if only { accent_ink() } else { GOLD },
        );
        note(
            ui,
            if only {
                tr(
                    "O Manga vai salvar a escolha e reabrir este servidor somente pelo relay. Se o relay estiver indisponível, tente novamente mais tarde.",
                )
            } else {
                tr(
                    "No modo híbrido, tentar uma conexão direta pode revelar seu IP aos participantes, mesmo se o tráfego acabar passando pelo relay. A escolha fica salva neste PC.",
                )
            },
            tones().sub,
        );
        let busy = app.voice != 0 || app.on_air();
        if busy {
            note(
                ui,
                tr("Saia da chamada para mudar a rota deste servidor."),
                GOLD,
            );
        }
        let r = row(ui, 42.);
        if button(
            ui,
            r.with_max_x(r.left() + 155.),
            "cancel-reroute",
            ic::X,
            tr("Cancelar"),
            Btn::Ghost,
        ) {
            self.go(Screen::Route);
        } else if !busy
            && button(
                ui,
                r.with_min_x(r.right() - 248.),
                "confirm-reroute",
                ic::ARROWS_CLOCKWISE,
                tr("Salvar e reconectar"),
                Btn::Main,
            )
        {
            app.nav = Some(Nav::Route(v.info.server, only));
        }
    }
}
