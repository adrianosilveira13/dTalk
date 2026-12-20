use super::*;
use peer_rooms::{Command as PeerCmd, metrics::Issue};

mod picker;
use picker::{Picker, Scope};

pub(crate) struct Reports {
    saved: Vec<platform::SavedReport>,
    refreshed: Instant,
    confirm: bool,
    picker: Picker,
}

impl Reports {
    pub(super) fn new(dir: PathBuf) -> Self {
        Self {
            saved: LocalVault(dir).saved_reports().unwrap_or_default(),
            refreshed: Instant::now(),
            confirm: false,
            picker: Picker::default(),
        }
    }
}

impl App {
    pub(in crate::ui) fn poll_report_export(&mut self, ctx: &Context) {
        match self.report_export.poll() {
            Some(Ok((path, count))) => {
                if !self.qa
                    && let Err(err) = platform::show_folder(&path)
                {
                    self.notify(err.to_string());
                } else {
                    self.notify(if count == 1 {
                        tr("Uma sessão exportada.").to_owned()
                    } else {
                        interpolate("{count} sessões exportadas.", &[&count])
                    });
                }
            }
            Some(Err(e)) => self.notify(e.to_string()),
            None if self.report_export.busy() => {
                ctx.request_repaint_after(Duration::from_millis(60))
            }
            None => {}
        }
    }

    pub(in crate::ui::dialogs) fn set_metrics(
        &mut self,
        c: &peer_rooms::Controller,
        enabled: bool,
    ) {
        if let Err(e) = c.request(PeerCmd::Metrics(enabled)) {
            self.notify(e.to_string());
        } else {
            self.notify(if enabled {
                tr("Coleta local ativada. Primeira amostra em 10 segundos.")
            } else {
                tr("Coleta interrompida. O registro em andamento foi descartado.")
            });
        }
    }

    pub(in crate::ui) fn peer_reports(&mut self, ui: &mut Ui, r: Rect, f: &mut Reports) -> bool {
        let vault = LocalVault(self.dir.clone());
        let (x, y, w) = (r.left(), r.top(), r.width());
        let offset = if self.mesh.is_some() { 0. } else { -36. };
        let y = y + offset;
        if f.refreshed.elapsed() >= Duration::from_secs(3) {
            f.refreshed = Instant::now();
            if let Ok(n) = vault.saved_reports() {
                f.saved = n;
            }
        }
        let top = rect(x, y + 104., w, 91.);
        bg(ui, top, 10, tones().field);
        glyph(
            ui,
            pos2(x + 27., top.center().y),
            ic::CHART_LINE_UP,
            25.,
            accent_ink(),
        );
        if let Some(c) = self.mesh.clone() {
            if button(
                ui,
                rect(x, y + 46., 163., 36.),
                "back-network",
                ic::CARET_LEFT,
                tr("Minha rede"),
                Btn::Ghost,
            ) {
                self.diagnostics_dialog();
                return true;
            }
            label(
                ui,
                pos2(x + 180., y + 64.),
                &fit(ui, &c.view().info.name, w - 182., BOLD, 14.),
                14.,
                accent_ink(),
            );
            let mut enabled = c.view().info.choices.metrics;
            strong(
                ui,
                pos2(x + 54., y + 132.),
                tr("Salvar métricas deste servidor"),
                14.,
                tones().fg,
            );
            label(
                ui,
                pos2(x + 54., y + 160.),
                tr("Desativar descarta a coleta em andamento."),
                12.6,
                tones().sub,
            );
            if switch(
                ui,
                square(top.right_center() - vec2(37., 0.), 42.),
                "toggle-metrics",
                &mut enabled,
            ) {
                self.set_metrics(&c, enabled);
            }
        } else {
            strong(
                ui,
                pos2(x + 54., y + 132.),
                tr("As métricas são opcionais"),
                14.,
                tones().fg,
            );
            label(
                ui,
                pos2(x + 54., y + 160.),
                tr("Ative a coleta em Rede e contribuição nos servidores que quiser medir."),
                12.6,
                tones().sub,
            );
        }
        let active = self.mesh.as_ref().and_then(|c| c.view().current_recording);
        if !f.confirm
            && f.picker
                .show(ui, rect(x, y + 208., w, 287.), &f.saved, active)
        {
            return false;
        }
        caption(ui, x, y + 221., tr("O QUE É REGISTRADO"));
        paragraph(
            ui,
            rect(x, y + 237., w, 55.),
            tr(
                "A cada 10 segundos, conexão, tráfego, falhas, FPS, resolução, espectadores, CPU e memória. Sem nomes, IPs, chaves, mensagens, imagens ou áudio.",
            ),
            13.,
            tones().sub,
        );
        if f.confirm {
            paragraph(
                ui,
                rect(x, y + 357., w, 65.),
                tr(
                    "Apagar todas as métricas protegidas deste PC e parar a coleta nos servidores abertos? As cópias exportadas serão preservadas.",
                ),
                13.,
                GOLD,
            );
            if button(
                ui,
                rect(x, y + 454., 110., 41.),
                "cancel-purge",
                "",
                tr("Cancelar"),
                Btn::Ghost,
            ) {
                f.confirm = false;
            }
            if button(
                ui,
                rect(r.right() - 203., y + 454., 203., 41.),
                "confirm-purge",
                ic::TRASH,
                tr("Apagar registros"),
                Btn::Danger,
            ) {
                self.nav = Some(Nav::EraseReports);
                return true;
            }
        } else {
            if let Some(control) = &self.mesh
                && control.view().info.choices.metrics
            {
                let prompt = tr("Marcar falha agora");
                let lead = (width(ui, prompt, BOLD, 13.2) + 16.).max(161.).min(w * 0.4);
                strong(
                    ui,
                    pos2(x, y + 375.),
                    &fit(ui, prompt, lead - 10., BOLD, 13.2),
                    13.2,
                    tones().fg,
                );
                let marks = [
                    (Issue::Voice, tr("Voz"), ic::MICROPHONE),
                    (Issue::Video, tr("Vídeo"), ic::MONITOR_PLAY),
                    (Issue::Connection, tr("Conexão"), ic::WIFI_HIGH),
                ];
                let step = (w - lead + 8.) / 3.;
                for (i, (issue, title, ico)) in marks.into_iter().enumerate() {
                    if button(
                        ui,
                        rect(x + lead + i as f32 * step, y + 357., step - 8., 36.),
                        &format!("issue-{i}"),
                        ico,
                        title,
                        Btn::Sub,
                    ) && let Err(error) = control.request(PeerCmd::Mark(issue))
                    {
                        self.notify(error.to_string());
                        break;
                    }
                }
                label(
                    ui,
                    pos2(x, y + 420.),
                    if f.picker.scope != Scope::All {
                        tr("O JSON e o CSV incluem as amostras salvas da sessão selecionada.")
                    } else {
                        tr("A exportação inclui medições de todos os servidores deste PC.")
                    },
                    12.6,
                    if f.picker.scope != Scope::All {
                        tones().sub
                    } else {
                        GOLD
                    },
                );
            } else {
                paragraph(
                    ui,
                    rect(x, y + 362., w, 66.),
                    if f.picker.scope == Scope::All {
                        tr(
                            "A exportação inclui medições de todos os servidores deste PC. Confira os arquivos JSON e CSV antes de compartilhar.",
                        )
                    } else {
                        tr(
                            "Escolha a sessão pela última gravação e pelo código de seis caracteres. O JSON e o CSV são legíveis. Confira o conteúdo antes de compartilhar.",
                        )
                    },
                    13.,
                    if f.picker.scope == Scope::All {
                        GOLD
                    } else {
                        tones().sub
                    },
                );
            }
            if self.report_export.busy() {
                middle(
                    ui,
                    pos2(r.center().x, y + 475.),
                    tr("Exportando JSON e CSV neste PC…"),
                    BOLD,
                    14.,
                    accent_ink(),
                );
                return false;
            }
            let clear = tr("Apagar dados");
            let clear_width = (width(ui, clear, BOLD, 14.) + 40.).max(144.).min(w - 401.);
            if button(
                ui,
                rect(x, y + 454., clear_width, 41.),
                "clear-reports",
                ic::TRASH,
                clear,
                Btn::Ghost,
            ) {
                f.confirm = true;
            }
            if button(
                ui,
                rect(r.right() - 389., y + 454., 165., 41.),
                "review-reports",
                ic::CHART_LINE_UP,
                tr("Abrir painel"),
                Btn::Sub,
            ) && let Err(err) = platform::open_guide(platform::Guide::Metrics)
            {
                self.notify(err.to_string());
            }
            if button(
                ui,
                rect(r.right() - 213., y + 454., 213., 41.),
                "export-reports",
                ic::FILE_CSV,
                tr("Exportar JSON e CSV"),
                Btn::Main,
            ) {
                let run = match &f.picker.scope {
                    Scope::One(run) => Some(run.clone()),
                    Scope::All => None,
                    Scope::Empty => {
                        self.notify(tr("Ainda não há medições salvas neste computador."));
                        return false;
                    }
                };
                if let Err(err) = self.report_export.start(vault, run) {
                    self.notify(err.to_string());
                } else {
                    ui.ctx().request_repaint();
                }
            }
        }
        if self.mesh.is_none()
            && button(
                ui,
                rect(r.right() - 174., r.top(), 126., 33.),
                "back-reports",
                ic::CARET_LEFT,
                tr("Servidores"),
                Btn::Ghost,
            )
        {
            self.peer_panel(false);
            return true;
        }
        false
    }
}
