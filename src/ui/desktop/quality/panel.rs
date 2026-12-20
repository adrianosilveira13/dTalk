use super::*;

fn amount(value: Option<f64>, unit: &str) -> String {
    match value {
        None => "—".into(),
        Some(n) if n > 0. && n < 0.1 => moxim::i18n::decimal(format!("< 0.1 {unit}")),
        Some(n) if n >= 100. || n.fract().abs() < 0.05 => format!("{n:.0} {unit}"),
        Some(n) => moxim::i18n::decimal(format!("{n:.1} {unit}")),
    }
}

impl Check {
    fn status(&self, scope: Scope, pause: Pause) -> (&'static str, Color32) {
        if self.job.is_some() {
            return (self.stage, accent_ink());
        }
        if scope == Scope::Local {
            return (
                tr("Somente neste PC. O modo de conexão atual impede testes externos."),
                tones().sub,
            );
        }
        if let Some(note) = self.notice {
            return (note, GOLD);
        }
        match pause {
            Pause::Busy => {
                return (
                    tr("Teste externo em pausa durante a conexão, chamada ou transmissão."),
                    tones().sub,
                );
            }
            Pause::Update => {
                return (
                    tr("Aguardando a verificação de atualizações terminar."),
                    tones().sub,
                );
            }
            Pause::None => {}
        }
        match self.local.access {
            Access::Offline => (
                tr("Sem acesso à internet. Confira a conexão e tente novamente."),
                GOLD,
            ),
            Access::Metered => (
                tr("Rede com limite de dados ou em roaming. O teste externo exige um clique."),
                GOLD,
            ),
            Access::Unknown => (
                tr("O sistema não informou o custo desta rede. O teste externo exige um clique."),
                tones().sub,
            ),
            Access::Online if self.result.is_some() => (
                tr("Teste concluído. As condições podem mudar durante uma chamada."),
                GREEN,
            ),
            Access::Online => (
                tr("Você pode medir a conexão agora, sem entrar em uma chamada."),
                tones().sub,
            ),
        }
    }

    pub(in crate::ui::desktop) fn panel(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        scope: Scope,
        pause: Pause,
    ) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let (status, color) = self.status(scope, pause);
        ui.painter().circle_filled(pos2(x + 5., y + 50.), 4., color);
        let available = w - 24.;
        let size = if width(ui, status, NORMAL, 13.) > available {
            12.
        } else {
            13.
        };
        let shown = fit(ui, status, available, NORMAL, size);
        label(ui, pos2(x + 19., y + 50.), &shown, size, color);
        if shown != status {
            tip(
                ui.interact(
                    rect(x, y + 37., w, 24.),
                    ui.scope_id().with("probe-status"),
                    Sense::hover(),
                ),
                status,
            );
        }
        if self.job.is_some() {
            // The system and external probes have no reliable percentage.
            // Indicate activity without implying an amount remaining.
            let track = rect(x, y + 65., w, 3.);
            bg(ui, track, 2, tones().field);
            let phase = if ui.ctx().global_style().animation_time == 0. {
                0.5
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(33));
                ui.input(|i| (i.time * 3.).sin() as f32 * 0.5 + 0.5)
            };
            bg(
                ui,
                rect(x + phase * w * 0.72, track.top(), w * 0.28, 3.),
                2,
                accent_ink(),
            );
        }
        let sample = self.result.unwrap_or(Sample {
            down: self.local.down,
            up: self.local.up,
            ..Default::default()
        });
        let (level, tint) = match sample.congestion {
            None => ("—", tones().muted),
            Some(Congestion::Low) => (tr("Baixo"), GREEN),
            Some(Congestion::Possible) => (tr("Possível"), GOLD),
            Some(Congestion::High) => (tr("Alto"), CORAL),
        };
        let cells = [
            (
                if self.result.is_none() {
                    tr("Download local")
                } else {
                    tr("Download")
                },
                ic::CLOUD_ARROW_DOWN,
                amount(sample.down, tr("Mbps")),
                tr("Velocidade estimada para receber dados."),
            ),
            (
                if self.result.is_none() {
                    tr("Upload local")
                } else {
                    tr("Upload")
                },
                ic::CLOUD_ARROW_UP,
                amount(sample.up, tr("Mbps")),
                tr("Velocidade estimada para enviar dados."),
            ),
            (
                tr("Latência"),
                ic::TIMER,
                amount(sample.latency, "ms"),
                tr("Tempo típico de ida e volta até o serviço de teste."),
            ),
            (
                tr("Variação"),
                ic::WAVE_SINE,
                amount(sample.jitter, "ms"),
                tr("Quanto a latência muda entre respostas consecutivas."),
            ),
            (
                tr("Perda de pacotes"),
                ic::PLUGS,
                amount(sample.loss, "%"),
                tr("Porcentagem dos pings sem resposta nesta amostra curta."),
            ),
            (
                tr("Congestionamento"),
                ic::GAUGE,
                level.to_owned(),
                tr("Estimativa pelo aumento da latência durante as transferências."),
            ),
        ];
        let width = (w - 24.) / 3.;
        for (i, (title, icon, value, help)) in cells.into_iter().enumerate() {
            let dx = x + (width + 12.) * (i % 3) as f32;
            let dy = y + 75. + 91. * (i / 3) as f32;
            let tile = rect(dx, dy, width, 80.);
            bg(ui, tile, 11, tones().field);
            glyph(ui, pos2(dx + 23., dy + 23.), icon, 18., accent_ink());
            let tile_title = fit(ui, title, width - 47., BOLD, 12.5);
            strong(ui, pos2(dx + 39., dy + 23.), &tile_title, 12.5, tones().sub);
            let col = if i == 5 {
                tint
            } else if value == "—" {
                tones().muted
            } else {
                tones().fg
            };
            text(
                ui,
                pos2(dx + 15., dy + 53.),
                Align2::LEFT_CENTER,
                &value,
                HEAVY,
                20.,
                col,
            );
            let explanation = if tile_title == title {
                help.to_owned()
            } else {
                format!("{title}\n{help}")
            };
            tip(
                ui.interact(tile, ui.scope_id().with(("metric", i)), Sense::hover()),
                &explanation,
            );
        }
        let note = if let Some(result) = self.result {
            let source = if result.https {
                tr("HTTPS")
            } else {
                tr("HTTPS e ping")
            };
            interpolate(
                "Cloudflare às {} · {source}. Os traços indicam que faltaram amostras. As estimativas valem para esta rota e não alteram seus limites de envio.",
                &[&self.measured_at, &source],
            )
        } else {
            tr("Estimativas locais do sistema. Podem incluir tráfego da rede local. Os traços indicam medições indisponíveis.").to_owned()
        };
        paragraph(ui, rect(x, y + 258., w, 39.), &note, 12.5, tones().sub);
        line(ui, pos2(x, y + 303.), pos2(x + w, y + 303.), tones().line);
        let mut automatic = self.automatic;
        row(ui, rect(x, y + 313., w, 29.), &mut automatic);
        if automatic != self.automatic {
            self.preference(automatic);
        }
        let disclosure = if self.error {
            tr("Não foi possível salvar a preferência neste PC. Tente novamente.")
        } else if scope == Scope::Local {
            tr(
                "O sistema fornece a verificação local. Testes externos ficam desativados em modo isolado, com relay exclusivo ou em redes privadas do Manga.",
            )
        } else {
            tr(
                "Teste externo com a Cloudflare. Usa até 4 MiB de dados de teste, além do tráfego de conexão. O teste automático exige servidores com internet e rede sem limite de dados.",
            )
        };
        paragraph(
            ui,
            rect(x, y + 345., w, 40.),
            disclosure,
            12.5,
            if self.error { GOLD } else { tones().sub },
        );
        let local = scope == Scope::Local || self.local.access == Access::Offline;
        let running = self.testing && self.job.is_some();
        let (symbol, title) = if running {
            (ic::STOP, tr("Parar teste"))
        } else if local {
            (ic::ARROWS_CLOCKWISE, tr("Verificar rede"))
        } else {
            (ic::GAUGE, tr("Testar agora"))
        };
        let area = rect(r.right() - 160., r.bottom() - 39., 160., 39.);
        let mut control = ui.new_child(UiBuilder::new().max_rect(area));
        if !running && (self.job.is_some() || (!local && pause != Pause::None)) {
            control.disable();
        }
        if button(
            &control,
            area,
            "quality-run",
            symbol,
            title,
            if running { Btn::Sub } else { Btn::Main },
        ) {
            if running {
                self.cancel();
            } else {
                self.start(ui.ctx(), (!local).then_some(true));
            }
        }
        glyph(
            ui,
            pos2(x + 9., r.bottom() - 20.),
            ic::LOCK_SIMPLE,
            16.,
            tones().muted,
        );
        label(
            ui,
            pos2(x + 26., r.bottom() - 20.),
            tr("Resultados só nesta sessão. Sem histórico."),
            12.,
            tones().muted,
        );
    }
}

fn row(ui: &Ui, r: Rect, automatic: &mut bool) {
    strong(
        ui,
        pos2(r.left(), r.center().y),
        tr("Testar a internet ao abrir o Manga"),
        13.5,
        tones().fg,
    );
    switch(
        ui,
        Rect::from_center_size(pos2(r.right() - 20., r.center().y), vec2(44., 29.)),
        "quality-auto",
        automatic,
    );
}
