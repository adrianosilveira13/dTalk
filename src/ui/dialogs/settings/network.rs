//! The percentage belongs to the PC. Forwarding consent, an optional
//! lower rate and the data quota belong to the local membership.
use super::*;
use peer_rooms::{Choices, Command, Help, Policy, View};
use peers::{bytes, mode};

const SPEEDS: &[u32] = &[
    1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 25, 30, 40, 60, 100, 150, 200,
];
const QUOTAS: &[u32] = &[64, 128, 256, 512, 1024, 2048, 5120, 10240];

// Unlike a cycling selector, decreasing the lowest limit cannot jump to
// the highest. Keep an existing non-preset value until that control is used.
fn adjacent(values: &[u32], current: u32) -> (Option<u32>, Option<u32>) {
    let lower = values.iter().rev().find(|&&n| n < current).copied();
    let higher = values.iter().find(|&&n| n > current).copied();
    (lower, higher)
}

fn limit(ui: &Ui, r: Rect, id: &str, values: &[u32], value: &mut u32, title: String) {
    bg(ui, r, 9, tones().base);
    border(ui, r, 9, tones().line);
    let (less, more) = adjacent(values, *value);
    for (at, next, icon, suffix, hint) in [
        (r.left() + 22., less, ic::MINUS, "less", tr("Diminuir")),
        (r.right() - 22., more, ic::PLUS, "more", tr("Aumentar")),
    ] {
        let c = pos2(at, r.center().y);
        if let Some(n) = next {
            if icon_btn(
                ui,
                square(c, 32.),
                &format!("{id}-{suffix}"),
                icon,
                hint,
                accent_ink(),
            ) {
                *value = n;
            }
        } else {
            glyph(ui, c, icon, 19., tones().dim);
        }
    }
    middle(ui, r.center(), &title, BOLD, 14., tones().fg);
}

const PERCENTAGES: &[u32] = &[
    5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 100,
];

fn speed(kbps: u32) -> String {
    if kbps < 1000 && kbps != 0 {
        return interpolate("{kbps} kbps", &[&kbps]);
    }
    let mbps = kbps / 1000;
    let tenth = kbps / 100 % 10;
    if tenth == 0 {
        format!("{mbps} Mbps")
    } else {
        moxim::i18n::decimal(format!("{mbps}.{tenth} Mbps"))
    }
}

fn status_line(status: peer_rooms::upload::Status) -> (String, Color32) {
    let active = status.forwarding_kbps;
    match (status.available_kbps, status.allowance_kbps) {
        (None, Some(0)) => (tr("Aguardando estimativa de upload").into(), tones().muted),
        (_, Some(0)) => (tr("Repasse pausado para proteger a voz").into(), GOLD),
        (_, Some(rate)) if status.recovering => (
            interpolate("Retomada gradual · até {}", &[&speed(rate)]),
            GOLD,
        ),
        (_, Some(rate)) if active > 0 => (
            interpolate("Repassando {} · até {}", &[&speed(active), &speed(rate)]),
            GREEN,
        ),
        (Some(available), Some(rate)) => (
            interpolate(
                "Até {} de {} disponíveis",
                &[&speed(rate), &speed(available)],
            ),
            tones().sub,
        ),
        (_, None) if active > 0 => (interpolate("Repassando {}", &[&speed(active)]), GREEN),
        _ => (tr("Sem teto de velocidade no PC").into(), tones().sub),
    }
}

pub(super) struct Network {
    tab: usize,
    pub(super) changed: Option<Instant>,
    last_quota: u32,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            tab: 0,
            changed: None,
            last_quota: 1024,
        }
    }
}

impl Network {
    pub(super) fn diagnostics(&mut self) {
        self.tab = 1;
    }

    pub(super) fn search(&mut self, query: &str) {
        let diagnostics = super::sections::diagnostics(query);
        let tab = usize::from(diagnostics);
        if self.tab != tab {
            self.tab = tab;
            self.changed = Some(Instant::now());
        }
    }

    fn tabs(&mut self, ui: &mut Ui, r: Rect) -> (Ui, Rect) {
        let before = self.tab;
        segments(
            ui,
            rect(r.left(), r.top(), r.width(), CONTROL_HEIGHT),
            "network-tabs",
            &[tr("Repasse de vídeo"), tr("Métricas e conexão")],
            &[ic::CLOUD_ARROW_UP, ic::CHART_LINE_UP],
            &mut self.tab,
        );
        if self.tab != before {
            self.changed = Some(Instant::now());
        }
        let body = Rect::from_min_max(r.min + vec2(0., CONTROL_HEIGHT + SECTION_GAP), r.max);
        page_content(ui, body, ("network-tab", self.tab), self.changed)
    }
}

fn quota_label(mib: u32) -> String {
    if mib == Choices::UNLIMITED_MIB {
        tr("Sem limite").into()
    } else if mib > 0 && mib.is_multiple_of(1024) {
        format!("{} GiB", mib / 1024)
    } else {
        format!("{mib} MiB")
    }
}

// Align the value and the action on every row. In particular, a user can
// always lift the data cap directly, even at the last numeric preset.
fn controls(ui: &Ui, r: Rect, title: &str, detail: &str, color: Color32) -> (Rect, Rect) {
    let y = r.center().y;
    let toggle = rect(r.right() - 136., y - 20., 136., CONTROL_HEIGHT);
    let value = rect(toggle.left() - 172., y - 20., 162., CONTROL_HEIGHT);
    strong(ui, pos2(r.left(), y - 11.), title, 14., tones().fg);
    let width = value.left() - r.left() - 12.;
    let shown = fit(ui, detail, width, NORMAL, 12.5);
    let line = label(ui, pos2(r.left(), y + 11.), &shown, 12.5, color);
    if shown != detail {
        tip(
            ui.interact(line, ui.scope_id().with(("hint", title)), Sense::hover()),
            detail,
        );
    }
    (value, toggle)
}

fn automatic(ui: &Ui, r: Rect, icon: &str, label: &str) {
    bg(ui, r, 9, accent_surface());
    let c = r.center();
    glyph(
        ui,
        c - vec2(width(ui, label, BOLD, 13.5) * 0.5 + 5., 0.),
        icon,
        19.,
        accent_ink(),
    );
    middle(ui, c + vec2(12., 0.), label, BOLD, 13.5, accent_ink());
}

fn computer(ui: &Ui, r: Rect, status: peer_rooms::upload::Status, percent: &mut Option<u8>) {
    bg(ui, r, 11, tones().field);
    let (detail, color) = status_line(status);
    let (value, toggle) = controls(
        ui,
        r.shrink2(vec2(14., 0.)),
        tr("Upload total do PC"),
        &detail,
        color,
    );
    if let Some(p) = percent {
        let mut n = u32::from(*p);
        limit(ui, value, "pc-rate", PERCENTAGES, &mut n, format!("{p}%"));
        *p = n as u8;
        if button(
            ui,
            toggle,
            "uncap",
            ic::INFINITY,
            tr("Sem limite"),
            Btn::Sub,
        ) {
            *percent = None;
        }
    } else {
        automatic(ui, value, ic::INFINITY, tr("Sem limite"));
        if button(
            ui,
            toggle,
            "reset-pc",
            ic::ARROW_COUNTER_CLOCKWISE,
            tr("Usar 50%"),
            Btn::Sub,
        ) {
            *percent = Some(peer_rooms::upload::DEFAULT_PERCENT);
        }
    }
}

fn contribution(ui: &Ui, r: Rect, policy: Option<Policy>, choice: &mut Choices) {
    let (x, y, w) = (r.left(), r.top(), r.width());
    strong(
        ui,
        pos2(x, y + 10.),
        tr("Quando repassar vídeo"),
        14.,
        tones().fg,
    );
    let scope = match policy {
        Some(policy) => interpolate("Neste servidor  ·  {}", &[&mode(policy)]),
        None => tr("Padrão para novos servidores").into(),
    };
    text(
        ui,
        pos2(r.right(), y + 10.),
        Align2::RIGHT_CENTER,
        &scope,
        BOLD,
        12.5,
        accent_ink(),
    );
    let count = if policy == Some(Policy::Community) {
        3
    } else {
        2
    };
    let options = [Help::Never, Help::Viewing, Help::Blind];
    let mut index = options
        .iter()
        .position(|&item| item == choice.help)
        .unwrap_or(0);
    tabs(
        ui,
        rect(x, y + 28., w, CONTROL_HEIGHT),
        "forward-video",
        &[
            tr("Nunca"),
            tr("Enquanto assisto"),
            tr("Mesmo sem assistir"),
        ][..count],
        &mut index,
    );
    choice.help = options[index];
    let detail = match choice.help {
        Help::Never => {
            tr("Você pode assistir e transmitir sua tela sem repassar vídeos de outras pessoas.")
        }
        Help::Viewing => tr(
            "Você ajuda até três pessoas a ver a mesma tela. Ao parar de assistir, o repasse termina.",
        ),
        Help::Blind => {
            tr("Você pode repassar vídeo criptografado sem receber a chave para assistir.")
        }
    };
    paragraph(ui, rect(x, y + 76., w, 34.), detail, 12.5, tones().sub);
}

fn first_rate(ceiling: Option<u32>) -> u32 {
    // Pick the highest preset below the PC ceiling, even on slower links.
    SPEEDS
        .iter()
        .copied()
        .rev()
        .find(|n| ceiling.is_none_or(|cap| n * 1000 < cap))
        .unwrap_or(SPEEDS[0])
}

fn rate(
    ui: &Ui,
    r: Rect,
    choice: &mut Choices,
    view: Option<&View>,
    status: peer_rooms::upload::Status,
) {
    let active = view.filter(|view| {
        view.links
            .iter()
            .any(|l| l.video == Some(peer_rooms::VideoEdge::ToViewer))
            && view
                .gauges
                .video
                .is_some_and(|v| v.role != peer_rooms::metrics::VideoRole::Source)
    });
    let manual = choice.mbps != Choices::FOLLOW_PC;
    let detail = if let Some(view) = active {
        interpolate(
            "Repassando {}",
            &[&paths::upload_label(view.video_upload_kbps)],
        )
    } else if !manual {
        tr("Compartilha o limite do PC.").into()
    } else if let Some(cap) = status.allowance_kbps.filter(|v| *v < choice.mbps * 1000) {
        interpolate("O PC permite até {} agora.", &[&speed(cap)])
    } else {
        tr("Limite adicional para o repasse.").into()
    };
    let title = if view.is_some() {
        tr("Velocidade neste servidor")
    } else {
        tr("Velocidade por servidor")
    };
    let (value, toggle) = controls(ui, r, title, &detail, tones().sub);
    if manual {
        let label = format!("{} Mbps", choice.mbps);
        limit(ui, value, "rate", SPEEDS, &mut choice.mbps, label);
        if button(
            ui,
            toggle,
            "follow-pc",
            ic::DESKTOP,
            tr("Seguir o PC"),
            Btn::Sub,
        ) {
            choice.mbps = Choices::FOLLOW_PC;
        }
    } else {
        automatic(ui, value, ic::DESKTOP, tr("Seguir o PC"));
        let mbps = first_rate(status.ceiling_kbps);
        if button(
            ui,
            toggle,
            "limit-rate",
            "",
            &interpolate("Usar {mbps} Mbps", &[&mbps]),
            Btn::Sub,
        ) {
            choice.mbps = mbps;
        }
    }
}

fn quota(ui: &Ui, r: Rect, choice: &mut Choices, view: Option<&View>, last: &mut u32) {
    let paused = view.is_some_and(View::quota_paused);
    let color = if paused { GOLD } else { tones().sub };
    let detail = match view {
        Some(view) => {
            let total = bytes(view.contributed);
            if paused {
                interpolate("Pausado · {total} repassados", &[&total])
            } else {
                interpolate("{total} repassados nesta sessão", &[&total])
            }
        }
        None => tr("Total de dados que você pode repassar.").into(),
    };
    let (value, toggle) = controls(ui, r, tr("Cota por sessão"), &detail, color);
    if let Some(cap) = choice.session_limit_bytes() {
        let label = quota_label(choice.limit_mib);
        limit(ui, value, "quota", QUOTAS, &mut choice.limit_mib, label);
        if button(
            ui,
            toggle,
            "uncap-quota",
            ic::INFINITY,
            tr("Sem limite"),
            Btn::Sub,
        ) {
            *last = choice.limit_mib;
            choice.limit_mib = Choices::UNLIMITED_MIB;
        }
        if let Some(view) = view {
            let track = rect(
                r.left(),
                r.center().y + 27.,
                value.left() - r.left() - 24.,
                4.,
            );
            bg(ui, track, 2, tones().base);
            let fraction = (view.contributed as f32 / cap.max(1) as f32).min(1.);
            if fraction > 0. {
                bg(
                    ui,
                    rect(
                        track.left(),
                        track.top(),
                        track.width() * fraction,
                        track.height(),
                    ),
                    2,
                    if paused { GOLD } else { accent_ink() },
                );
            }
        }
    } else {
        automatic(ui, value, ic::INFINITY, tr("Sem limite"));
        if button(
            ui,
            toggle,
            "limit-quota",
            "",
            &interpolate("Usar {}", &[&quota_label(*last)]),
            Btn::Sub,
        ) {
            choice.limit_mib = *last;
        }
    }
}

impl App {
    pub(super) fn network_preferences(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        next: &mut Settings,
        panel: &mut Network,
    ) {
        let server = self.mesh.clone();
        let view = server.as_ref().map(|c| c.view());
        let policy = view.as_ref().map(|v| v.info.policy);
        if policy == Some(Policy::Isolated) {
            let area = rect(r.left(), r.top(), r.width(), 80.);
            bg(ui, area, 11, tones().field);
            glyph(
                ui,
                area.left_center() + vec2(28., 0.),
                ic::LOCK_KEY,
                23.,
                accent_ink(),
            );
            strong(
                ui,
                area.min + vec2(54., 25.),
                tr("Repasse desativado no modo isolado"),
                15.,
                tones().fg,
            );
            label(
                ui,
                area.min + vec2(54., 52.),
                tr("Cada pessoa recebe o vídeo diretamente de quem transmite."),
                13.,
                tones().sub,
            );
            let rest = Rect::from_min_max(area.left_bottom() + vec2(0., SECTION_GAP), r.max);
            self.diagnostics(ui, rest, view.as_ref());
            return;
        }
        let (mut content, body) = panel.tabs(ui, r);
        let ui = &mut content;
        if panel.tab == 1 {
            self.diagnostics(ui, body, view.as_ref());
            return;
        }
        let desktop = self.upload.status();
        let mut chosen = view
            .as_ref()
            .map_or_else(|| next.network_choices(), |v| v.info.choices);
        let (x, y, w) = (body.left(), body.top(), body.width());
        let gap = ((body.height() - 282.) * 0.25).clamp(12., 24.);
        computer(ui, rect(x, y, w, 72.), desktop, &mut next.forward_percent);
        let scope = rect(x, y + 72. + gap, w, 100.);
        contribution(ui, scope, policy, &mut chosen);
        let limits = Rect::from_min_max(scope.left_bottom() + vec2(0., gap), body.max);
        line(ui, limits.left_top(), limits.right_top(), tones().line);
        line(
            ui,
            limits.left_center(),
            limits.right_center(),
            tones().line,
        );
        let row = |y| rect(x + 14., y, w - 28., limits.height() * 0.5);
        rate(ui, row(limits.top()), &mut chosen, view.as_ref(), desktop);
        quota(
            ui,
            row(limits.center().y),
            &mut chosen,
            view.as_ref(),
            &mut panel.last_quota,
        );

        if let (Some(controller), Some(view)) = (server, view) {
            // Send only the edited field. Earlier edits may still be queued.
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
        } else {
            next.help_while_viewing = chosen.help == Help::Viewing;
            next.forward_mbps = chosen.mbps;
            next.forward_mib = chosen.limit_mib;
        }
    }

    fn diagnostics(&mut self, ui: &Ui, r: Rect, view: Option<&View>) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let recording = rect(x, y, w, 80.);
        bg(ui, recording, 11, tones().field);
        glyph(
            ui,
            recording.left_center() + vec2(28., 0.),
            ic::CHART_LINE_UP,
            22.,
            accent_ink(),
        );
        let (title, hint) = match view {
            Some(v) if v.info.choices.metrics => (
                tr("Salvar métricas deste servidor"),
                tr("Ao desativar, a coleta em andamento será descartada."),
            ),
            Some(_) => (
                tr("Salvar métricas deste servidor"),
                tr("O histórico fica só neste PC. O proprietário não recebe os dados."),
            ),
            None => (
                tr("Métricas desativadas por padrão"),
                tr("Escolha em cada servidor se quer registrar a conexão neste PC."),
            ),
        };
        strong(ui, pos2(x + 54., y + 26.), title, 14., tones().fg);
        label(ui, pos2(x + 54., y + 52.), hint, 13., tones().sub);
        if let (Some(controller), Some(view)) = (self.mesh.clone(), view) {
            let mut enabled = view.info.choices.metrics;
            if switch(
                ui,
                square(recording.right_center() - vec2(37., 0.), 42.),
                "local-metrics",
                &mut enabled,
            ) {
                self.set_metrics(&controller, enabled);
            }
        }
        let row = |top, heading, detail| {
            strong(ui, pos2(x, top + 13.), heading, 14., tones().fg);
            paragraph(
                ui,
                rect(x, top + 30., w - 200., 42.),
                detail,
                13.,
                tones().sub,
            );
            rect(r.right() - 176., top + 9., 176., CONTROL_HEIGHT)
        };
        let reports = row(
            y + 108.,
            tr("Histórico de conexão"),
            tr("Consulte as sessões salvas neste computador."),
        );
        if button(
            ui,
            reports,
            "my-reports",
            ic::CHART_LINE_UP,
            tr("Métricas locais"),
            Btn::Soft,
        ) {
            self.reports();
        }
        if view.is_some() {
            line(
                ui,
                pos2(x, y + 186.),
                pos2(r.right(), y + 186.),
                tones().line,
            );
            let reconnect = row(
                y + 207.,
                tr("Recuperar conexão"),
                tr("Use o código de outra pessoa deste servidor para tentar se reconectar."),
            );
            if button(
                ui,
                reconnect,
                "recover-member",
                ic::ARROWS_CLOCKWISE,
                tr("Reconectar"),
                Btn::Sub,
            ) {
                self.reconnect_dialog();
            }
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
