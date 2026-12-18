//! The percentage belongs to the PC. Forwarding consent, an optional
//! lower rate and the data quota belong to the local membership.
use super::*;
use peer_rooms::{Choices, Command, Help, Policy, View};
use peers::{bytes, mode};

const SPEEDS: &[u32] = &[
    1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 25, 30, 40, 60, 100, 150, 200,
];
const QUOTAS: &[u32] = &[64, 128, 256, 512, 1024, 2048, 5120, 10240];
const MIB: u64 = 1_048_576;

// Unlike a cycling selector, decreasing the lowest limit cannot jump to
// the highest. Keep an existing non-preset value until that control is used.
fn adjacent(values: &[u32], current: u32) -> (Option<u32>, Option<u32>) {
    let lower = values.iter().rev().find(|&&n| n < current).copied();
    let higher = values.iter().find(|&&n| n > current).copied();
    (lower, higher)
}

fn limit(ui: &Ui, r: Rect, id: &str, values: &[u32], value: &mut u32, title: String) {
    bg(ui, r, 9, BASE);
    border(ui, r, 9, LINE);
    let (less, more) = adjacent(values, *value);
    for (at, next, icon, hint) in [
        (r.left() + 22., less, ic::MINUS, "Diminuir"),
        (r.right() - 22., more, ic::PLUS, "Aumentar"),
    ] {
        let c = pos2(at, r.center().y);
        if let Some(n) = next {
            if icon_btn(
                ui,
                square(c, 32.),
                &format!("{id}-{hint}"),
                icon,
                hint,
                LILAC,
            ) {
                *value = n;
            }
        } else {
            glyph(ui, c, icon, 19., DIM);
        }
    }
    middle(ui, r.center(), &title, BOLD, 14., FG);
}

fn contribution(ui: &Ui, r: Rect, policy: Policy, choice: &mut Choices) {
    let (x, y, w) = (r.left(), r.top(), r.width());
    caption(ui, x, y + 10., "QUANDO REPASSAR VÍDEO");
    if policy == Policy::Isolated {
        let area = rect(x, y + 31., w, 105.);
        bg(ui, area, 10, FIELD);
        glyph(ui, pos2(x + 31., y + 83.), ic::LOCK_KEY, 24., LILAC);
        strong(
            ui,
            pos2(x + 60., y + 62.),
            "Repasse desativado neste servidor",
            15.,
            FG,
        );
        paragraph(
            ui,
            rect(x + 60., y + 81., w - 82., 49.),
            "Na rede isolada, cada pessoa recebe o vídeo diretamente de quem transmite.",
            13.,
            SUB,
        );
        return;
    }

    let count = if policy == Policy::Community { 3 } else { 2 };
    let options = [Help::Never, Help::Viewing, Help::Blind];
    let mut index = options
        .iter()
        .position(|&item| item == choice.help)
        .unwrap_or(0);
    tabs(
        ui,
        rect(x, y + 29., w, 41.),
        "forward-video",
        &["Nunca", "Enquanto assisto", "Mesmo sem assistir"][..count],
        &mut index,
    );
    choice.help = options[index];
    let detail = match choice.help {
        Help::Never => {
            "Você pode assistir e transmitir sua tela sem repassar o vídeo de outras pessoas."
        }
        Help::Viewing => {
            "Você ajuda até três pessoas a assistir à tela que escolheu. Se sair, o repasse termina."
        }
        Help::Blind => {
            "Sem assistir, você repassa o vídeo cifrado e não recebe a chave para abri-lo."
        }
    };
    label(ui, pos2(x, y + 86.), detail, 13., SUB);
}

const PERCENTAGES: &[u32] = &[
    5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 100,
];

fn speed(kbps: u32) -> String {
    if kbps < 1000 && kbps != 0 {
        return format!("{kbps} kbps");
    }
    let mbps = kbps / 1000;
    let tenth = kbps / 100 % 10;
    if tenth == 0 {
        format!("{mbps} Mbps")
    } else {
        format!("{mbps},{tenth} Mbps")
    }
}

fn status_line(status: peer_rooms::upload::Status) -> (String, Color32) {
    let active = status.forwarding_kbps;
    match (status.available_kbps, status.allowance_kbps) {
        (None, Some(0)) => ("Aguardando estimativa de upload".into(), MUTED),
        (_, Some(0)) => ("Repasse pausado para proteger a voz".into(), GOLD),
        (_, Some(rate)) if status.recovering => {
            (format!("Retomada gradual · até {}", speed(rate)), GOLD)
        }
        (_, Some(rate)) if active > 0 => (
            format!("Repassando {} · até {}", speed(active), speed(rate)),
            GREEN,
        ),
        (Some(available), Some(rate)) => (
            format!("Até {} de {} disponíveis", speed(rate), speed(available)),
            SUB,
        ),
        (_, None) if active > 0 => (format!("Repassando {}", speed(active)), GREEN),
        _ => ("A voz continua com prioridade".into(), SUB),
    }
}

fn computer(ui: &Ui, r: Rect, status: peer_rooms::upload::Status, percent: &mut Option<u8>) {
    let center = r.center().y;
    let x = r.left() + 15.;
    let right = r.right() - 12.;
    bg(ui, r, 11, FIELD);
    glyph(
        ui,
        pos2(x + 9., center - 11.),
        ic::CLOUD_ARROW_UP,
        20.,
        LILAC,
    );
    strong(
        ui,
        pos2(x + 26., center - 11.),
        "Upload total para repasse",
        14.,
        FG,
    );
    let (detail, color) = status_line(status);
    label(ui, pos2(x, center + 12.), &detail, 13., color);
    let area = rect(right - 276., center - 19., 142., 38.);
    let toggle = rect(right - 124., center - 19., 124., 38.);
    if let Some(p) = percent {
        let mut value = u32::from(*p);
        limit(
            ui,
            area,
            "pc-rate",
            PERCENTAGES,
            &mut value,
            format!("{p}%"),
        );
        *p = value as u8;
        if button(ui, toggle, "uncap", ic::INFINITY, "Sem limite", Btn::Sub) {
            *percent = None;
        }
    } else {
        bg(ui, area, 9, SELECT);
        border(ui, area, 9, rgb(0x634e8b));
        glyph(
            ui,
            pos2(area.left() + 20., center),
            ic::INFINITY,
            20.,
            LILAC,
        );
        middle(
            ui,
            area.center() + vec2(10., 0.),
            "Sem limite",
            BOLD,
            14.,
            LILAC,
        );
        if button(
            ui,
            toggle,
            "reset-pc",
            ic::ARROW_COUNTER_CLOCKWISE,
            "Usar 50%",
            Btn::Sub,
        ) {
            *percent = Some(peer_rooms::upload::DEFAULT_PERCENT);
        }
    }
}

fn limits(ui: &Ui, r: Rect, choice: &mut Choices, home: bool, ceiling: Option<u32>) {
    let (x, y, w) = (r.left(), r.top(), r.width());
    let half = (w - 14.) * 0.5;
    let manual = choice.mbps != Choices::FOLLOW_PC;
    caption(
        ui,
        x,
        y + 8.,
        if home && manual {
            "NOVOS SERVIDORES"
        } else if home {
            "LIMITE PARA NOVOS SERVIDORES"
        } else {
            "LIMITE NESTE SERVIDOR"
        },
    );
    caption(ui, x + half + 14., y + 8., "COTA POR SESSÃO");
    let rate = rect(x, y + 25., half, 39.);
    let speed = if manual {
        format!("{} Mbps", choice.mbps)
    } else {
        "Seguir o PC".into()
    };
    // The first decrease from automatic should actually lower the limit,
    // even on a connection well below the largest manual preset.
    let speeds = if let Some(cap) = ceiling.filter(|_| !manual) {
        &SPEEDS[..SPEEDS.partition_point(|n| n * 1000 < cap).max(1)]
    } else {
        SPEEDS
    };
    limit(ui, rate, "rate", speeds, &mut choice.mbps, speed);
    if manual
        && button(
            ui,
            rect(x + half - 110., y - 5., 110., 26.),
            "follow-pc",
            ic::ARROW_COUNTER_CLOCKWISE,
            "Seguir o PC",
            Btn::Ghost,
        )
    {
        choice.mbps = Choices::FOLLOW_PC;
    }
    let quota = bytes(u64::from(choice.limit_mib) * MIB);
    limit(
        ui,
        rect(x + half + 14., y + 25., half, 39.),
        "quota",
        QUOTAS,
        &mut choice.limit_mib,
        quota,
    );
}

fn usage(ui: &Ui, r: Rect, view: &View, allowance: Option<u32>) {
    let (x, y, w) = (r.left(), r.top(), r.width());
    let c = view.info.choices;
    let quota = u64::from(c.limit_mib) * MIB;
    let share = (view.contributed as f32 / quota.max(1) as f32).min(1.);
    let mut title = "Repassado nesta sessão".to_owned();
    let paused = view.quota_paused();
    if paused {
        title = "Perto da cota • Aumente o limite para retomar".into();
    } else if view
        .links
        .iter()
        .any(|l| l.video == Some(peer_rooms::VideoEdge::ToViewer))
        && view
            .gauges
            .video
            .is_some_and(|v| v.role != peer_rooms::metrics::VideoRole::Source)
    {
        title.push_str("  ·  ");
        title.push_str(&paths::upload_label(view.video_upload_kbps));
    } else if c.help != Help::Never
        && c.mbps != Choices::FOLLOW_PC
        && allowance.is_none_or(|v| v > c.mbps * 1000)
    {
        title.push_str(&format!("  ·  Limite do servidor de {} Mbps", c.mbps));
    }
    strong(
        ui,
        pos2(x, y + 10.),
        &title,
        13.,
        if paused { GOLD } else { SUB },
    );
    text(
        ui,
        pos2(r.right(), y + 10.),
        Align2::RIGHT_CENTER,
        &bytes(view.contributed),
        BOLD,
        13.,
        LILAC,
    );
    bg(ui, rect(x, y + 25., w, 6.), 3, BASE);
    if share > 0. {
        bg(ui, rect(x, y + 25., w * share, 6.), 3, LILAC);
    }
}

impl App {
    pub(super) fn network_preferences(&mut self, ui: &mut Ui, r: Rect, next: &mut Settings) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let server = self.mesh.clone().map(|c| {
            let view = c.view();
            (c, view)
        });
        let desktop = self.upload.status();
        let pc = rect(x, y + 108., w, 65.);
        let limits_area = rect(x, y + 187., w, 64.);
        let mut top = y + 302.;
        let compact = r.height() < 410.;
        if let Some((controller, view)) = &server {
            let policy = view.info.policy;
            text(
                ui,
                pos2(r.right(), y + 10.),
                Align2::RIGHT_CENTER,
                mode(policy),
                BOLD,
                13.,
                LILAC,
            );
            let mut chosen = view.info.choices;
            contribution(ui, r, policy, &mut chosen);
            if policy == Policy::Isolated {
                top = y + 166.;
            } else {
                computer(ui, pc, desktop, &mut next.forward_percent);
                limits(ui, limits_area, &mut chosen, false, desktop.ceiling_kbps);
                usage(ui, rect(x, y + 258., w, 32.), view, desktop.allowance_kbps);
                // Only send the fields edited in this frame. The network
                // worker may still be saving a previous click.
                let current = view.info.choices;
                let edits = [
                    (chosen.help != current.help).then_some(Command::Forwarding(chosen.help)),
                    (chosen.mbps != current.mbps).then_some(Command::UploadLimit(chosen.mbps)),
                    (chosen.limit_mib != current.limit_mib)
                        .then_some(Command::SessionLimit(chosen.limit_mib)),
                ];
                for cmd in edits.into_iter().flatten() {
                    if let Err(e) = controller.request(cmd) {
                        self.notify(e.to_string());
                    }
                }
            }
        } else {
            let mut chosen = next.network_choices();
            contribution(ui, r, Policy::Hybrid, &mut chosen);
            computer(ui, pc, desktop, &mut next.forward_percent);
            limits(ui, limits_area, &mut chosen, true, desktop.ceiling_kbps);
            next.help_while_viewing = chosen.help == Help::Viewing;
            next.forward_mbps = chosen.mbps;
            next.forward_mib = chosen.limit_mib;
            label(
                ui,
                pos2(x, y + 274.),
                "Servidores salvos mantêm os próprios limites. Redes isoladas não fazem repasse.",
                13.,
                MUTED,
            );
        }

        let panel_h = if compact { 54. } else { 65. };
        if compact && top > y + 200. {
            top = y + 289.;
        }
        let actions_y = top + panel_h + if compact { 7. } else { 12. };
        let panel_y = top + panel_h / 2.;
        let panel = rect(x, top, w, panel_h);
        bg(ui, panel, 10, FIELD);
        glyph(ui, pos2(x + 28., panel_y), ic::CHART_LINE_UP, 22., LILAC);
        if let Some((controller, view)) = server {
            strong(
                ui,
                pos2(x + 53., panel_y - 11.),
                "Salvar métricas deste servidor",
                14.,
                FG,
            );
            let enabled_before = view.info.choices.metrics;
            label(
                ui,
                pos2(x + 53., panel_y + 11.),
                if enabled_before {
                    "Ao desativar, a coleta em andamento será descartada."
                } else {
                    "Só neste PC. O histórico não é enviado ao proprietário."
                },
                13.,
                SUB,
            );
            let mut enabled = enabled_before;
            if switch(
                ui,
                square(panel.right_center() - vec2(37., 0.), 42.),
                "local-metrics",
                &mut enabled,
            ) {
                self.set_metrics(&controller, enabled);
            }
            if button(
                ui,
                rect(r.right() - 165., actions_y, 165., 37.),
                "recover-member",
                ic::ARROWS_CLOCKWISE,
                "Reconectar",
                Btn::Sub,
            ) {
                self.reconnect_dialog();
            }
        } else {
            strong(
                ui,
                pos2(x + 53., panel_y - 11.),
                "Métricas desativadas por padrão",
                14.,
                FG,
            );
            label(
                ui,
                pos2(x + 53., panel_y + 11.),
                "Você escolhe em cada servidor se quer salvar o histórico neste PC.",
                13.,
                SUB,
            );
        }
        if button(
            ui,
            rect(x, actions_y, 180., 37.),
            "my-reports",
            ic::CHART_LINE_UP,
            "Métricas locais",
            Btn::Soft,
        ) {
            self.reports();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reducing_a_limit_never_wraps_or_rounds_a_custom_value_up() {
        for values in [SPEEDS, QUOTAS, PERCENTAGES] {
            assert!(values.windows(2).all(|pair| pair[0] < pair[1]));
            assert_eq!(adjacent(values, values[0]).0, None);
            assert_eq!(adjacent(values, *values.last().unwrap()).1, None);
        }
        assert_eq!(adjacent(SPEEDS, 9), (Some(8), Some(10)));
        assert_eq!(adjacent(QUOTAS, 45), (None, Some(64)));
    }

    #[test]
    fn migrating_a_saved_profile_preserves_the_personal_cap_and_explicit_opt_out() {
        let mut profile: Settings =
            serde_json::from_str(r#"{"forward_mbps":20,"help_while_viewing":false}"#).unwrap();
        assert_eq!(profile.forward_percent, Some(50));
        for choice in [None, Some(25), Some(75), Some(100)] {
            profile.forward_percent = choice;
            let saved: Settings =
                serde_json::from_slice(&serde_json::to_vec(&profile).unwrap()).unwrap();
            assert_eq!(saved.forward_percent, choice);
            assert_eq!(saved.network_choices().mbps, 20);
            assert_eq!(saved.network_choices().help, Help::Never);
        }
        assert_eq!(speed(40_000), "40 Mbps");
        assert_eq!(speed(3_875), "3,8 Mbps");
        assert_eq!(speed(500), "500 kbps");
    }

    #[test]
    fn new_memberships_respect_the_personal_default_and_start_without_recording() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.network_choices(), platform::peers::desktop_choices());
        let off = Settings {
            help_while_viewing: false,
            forward_mbps: 4,
            forward_mib: 256,
            ..old
        };
        let saved: Settings = serde_json::from_slice(&serde_json::to_vec(&off).unwrap()).unwrap();
        let choices = saved.network_choices();
        assert_eq!((choices.mbps, choices.limit_mib), (4, 256));
        assert_eq!(choices.help, Help::Never);
        assert!(!choices.metrics);
        assert!(!choices.relay_only);
    }
}
