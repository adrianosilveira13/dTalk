//! Personal forwarding limits. A room changes only its own encrypted device
//! record. Home supplies defaults only when creating a new membership.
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
            "Este PC não repassa vídeos de outras pessoas. Você continua podendo assistir e transmitir sua própria tela."
        }
        Help::Viewing => {
            "Você ajuda até três pessoas a assistir à tela que escolheu. Ao trocar de tela, o repasse muda junto. Ao parar de assistir, ele termina."
        }
        Help::Blind => {
            "Este PC pode repassar vídeo cifrado do canal mesmo sem assistir. A chave para ver o vídeo só chega quando você escolhe assistir."
        }
    };
    paragraph(ui, rect(x, y + 83., w, 44.), detail, 13.5, SUB);
    let half = (w - 14.) * 0.5;
    caption(ui, x, y + 142., "LIMITE DE UPLOAD");
    caption(ui, x + half + 14., y + 142., "COTA POR SESSÃO");
    let speed = format!("{} Mbps", choice.mbps);
    let quota = bytes(u64::from(choice.limit_mib) * MIB);
    limit(
        ui,
        rect(x, y + 161., half, 41.),
        "rate",
        SPEEDS,
        &mut choice.mbps,
        speed,
    );
    limit(
        ui,
        rect(x + half + 14., y + 161., half, 41.),
        "quota",
        QUOTAS,
        &mut choice.limit_mib,
        quota,
    );
}

fn usage(ui: &Ui, r: Rect, view: &View) {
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
    }
    strong(
        ui,
        pos2(x, y + 226.),
        &title,
        13.,
        if paused { GOLD } else { SUB },
    );
    text(
        ui,
        pos2(r.right(), y + 226.),
        Align2::RIGHT_CENTER,
        &bytes(view.contributed),
        BOLD,
        13.,
        LILAC,
    );
    bg(ui, rect(x, y + 244., w, 6.), 3, BASE);
    if share > 0. {
        bg(ui, rect(x, y + 244., w * share, 6.), 3, LILAC);
    }
}

impl App {
    pub(super) fn network_preferences(&mut self, ui: &mut Ui, r: Rect, next: &mut Settings) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let server = self.mesh.clone().map(|c| {
            let view = c.view();
            (c, view)
        });
        let mut top = y + 270.;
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
                usage(ui, r, view);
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
            next.help_while_viewing = chosen.help == Help::Viewing;
            next.forward_mbps = chosen.mbps;
            next.forward_mib = chosen.limit_mib;
            paragraph(
                ui,
                rect(x, y + 219., w, 43.),
                "Esses limites se aplicam só ao vídeo repassado. Servidores salvos mantêm seus ajustes. Em redes isoladas, o repasse fica desligado.",
                13.,
                MUTED,
            );
        }

        let panel = rect(x, top, w, 65.);
        bg(ui, panel, 10, FIELD);
        glyph(ui, pos2(x + 28., top + 32.), ic::CHART_LINE_UP, 22., LILAC);
        if let Some((controller, view)) = server {
            strong(
                ui,
                pos2(x + 53., top + 21.),
                "Salvar métricas deste servidor",
                14.,
                FG,
            );
            let enabled_before = view.info.choices.metrics;
            label(
                ui,
                pos2(x + 53., top + 43.),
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
                rect(r.right() - 165., top + 77., 165., 37.),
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
                pos2(x + 53., top + 21.),
                "Métricas desativadas por padrão",
                14.,
                FG,
            );
            label(
                ui,
                pos2(x + 53., top + 43.),
                "Você escolhe em cada servidor se quer salvar o histórico neste PC.",
                13.,
                SUB,
            );
        }
        if button(
            ui,
            rect(x, top + 77., 180., 37.),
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
        for values in [SPEEDS, QUOTAS] {
            assert!(values.windows(2).all(|pair| pair[0] < pair[1]));
            assert_eq!(adjacent(values, values[0]).0, None);
            assert_eq!(adjacent(values, *values.last().unwrap()).1, None);
        }
        assert_eq!(adjacent(SPEEDS, 9), (Some(8), Some(10)));
        assert_eq!(adjacent(QUOTAS, 45), (None, Some(64)));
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
