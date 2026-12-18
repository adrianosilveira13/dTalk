use super::*;

fn amount(value: Option<f64>, unit: &str) -> String {
    match value {
        None => "—".into(),
        Some(n) if n > 0. && n < 0.1 => format!("< 0,1 {unit}"),
        Some(n) if n >= 100. || n.fract().abs() < 0.05 => format!("{n:.0} {unit}"),
        Some(n) => format!("{n:.1} {unit}").replace('.', ","),
    }
}

impl Check {
    fn status(&self, scope: Scope, pause: Pause) -> (&'static str, Color32) {
        if self.job.is_some() {
            return (self.stage, LILAC);
        }
        if scope == Scope::Local {
            return (
                "Somente neste PC. O modo de conexão atual impede testes externos.",
                SUB,
            );
        }
        if let Some(note) = self.notice {
            return (note, GOLD);
        }
        match pause {
            Pause::Busy => {
                return (
                    "Teste externo em pausa durante a conexão, chamada ou transmissão.",
                    SUB,
                );
            }
            Pause::Update => return ("Aguardando a verificação de atualizações terminar.", SUB),
            Pause::None => {}
        }
        match self.local.access {
            Access::Offline => (
                "Sem acesso à internet. Confira a conexão e tente novamente.",
                GOLD,
            ),
            Access::Metered => (
                "Rede com limite de dados ou em roaming. O teste externo exige um clique.",
                GOLD,
            ),
            Access::Unknown => (
                "O Windows não informou o custo desta rede. O teste externo exige um clique.",
                SUB,
            ),
            Access::Online if self.result.is_some() => (
                "Teste concluído. As condições podem mudar durante uma chamada.",
                GREEN,
            ),
            Access::Online => (
                "Você pode medir a conexão agora, sem entrar em uma chamada.",
                SUB,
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
        label(ui, pos2(x + 19., y + 50.), status, 13., color);
        let sample = self.result.unwrap_or(Sample {
            down: self.local.down,
            up: self.local.up,
            ..Default::default()
        });
        let (level, tint) = match sample.congestion {
            None => ("—", MUTED),
            Some(Congestion::Low) => ("Baixo", GREEN),
            Some(Congestion::Possible) => ("Possível", GOLD),
            Some(Congestion::High) => ("Alto", CORAL),
        };
        let cells = [
            (
                if self.result.is_none() {
                    "Download local"
                } else {
                    "Download"
                },
                ic::CLOUD_ARROW_DOWN,
                amount(sample.down, "Mbps"),
                "Velocidade estimada para receber dados.",
            ),
            (
                if self.result.is_none() {
                    "Upload local"
                } else {
                    "Upload"
                },
                ic::CLOUD_ARROW_UP,
                amount(sample.up, "Mbps"),
                "Velocidade estimada para enviar dados.",
            ),
            (
                "Latência",
                ic::TIMER,
                amount(sample.latency, "ms"),
                "Tempo típico de ida e volta até o serviço de teste.",
            ),
            (
                "Variação",
                ic::WAVE_SINE,
                amount(sample.jitter, "ms"),
                "Quanto a latência muda entre respostas consecutivas.",
            ),
            (
                "Perda de pacotes",
                ic::PLUGS,
                amount(sample.loss, "%"),
                "Porcentagem dos pings sem resposta nesta amostra curta.",
            ),
            (
                "Congestionamento",
                ic::GAUGE,
                level.to_owned(),
                "Estimativa pelo aumento da latência durante as transferências.",
            ),
        ];
        let width = (w - 24.) / 3.;
        for (i, (title, icon, value, help)) in cells.into_iter().enumerate() {
            let dx = x + (width + 12.) * (i % 3) as f32;
            let dy = y + 75. + 91. * (i / 3) as f32;
            let tile = rect(dx, dy, width, 80.);
            bg(ui, tile, 11, FIELD);
            glyph(ui, pos2(dx + 23., dy + 23.), icon, 18., LILAC);
            strong(ui, pos2(dx + 39., dy + 23.), title, 12.5, SUB);
            let col = if i == 5 {
                tint
            } else if value == "—" {
                MUTED
            } else {
                FG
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
            tip(
                ui.interact(tile, ui.scope_id().with(("metric", i)), Sense::hover()),
                help,
            );
        }
        let note = if let Some(result) = self.result {
            let source = if result.https {
                "HTTPS"
            } else {
                "HTTPS e ping"
            };
            format!(
                "Cloudflare às {} · {source}. Os traços indicam que faltaram amostras. As estimativas valem para esta rota e não alteram seus limites de envio.",
                self.measured_at
            )
        } else {
            "Estimativas locais do Windows. Podem incluir tráfego da rede local. Os traços indicam medições indisponíveis.".to_owned()
        };
        paragraph(ui, rect(x, y + 258., w, 39.), &note, 12.5, SUB);
        line(ui, pos2(x, y + 303.), pos2(x + w, y + 303.), LINE);
        let mut automatic = self.automatic;
        row(ui, rect(x, y + 313., w, 29.), &mut automatic);
        if automatic != self.automatic {
            self.preference(automatic);
        }
        let disclosure = if self.error {
            "Não foi possível salvar a preferência neste PC. Tente novamente."
        } else if scope == Scope::Local {
            "O Windows fornece a verificação local. Testes externos ficam desativados em modo isolado, com relay exclusivo ou em redes privadas do Manga."
        } else {
            "Teste externo com a Cloudflare. Usa até 4 MiB de dados de teste, além do tráfego de conexão. O teste automático exige servidores com internet e rede sem limite de dados."
        };
        paragraph(
            ui,
            rect(x, y + 345., w, 40.),
            disclosure,
            12.5,
            if self.error { GOLD } else { SUB },
        );
        let local = scope == Scope::Local || self.local.access == Access::Offline;
        let running = self.testing && self.job.is_some();
        let (symbol, title) = if running {
            (ic::STOP, "Parar teste")
        } else if local {
            (ic::ARROWS_CLOCKWISE, "Verificar rede")
        } else {
            (ic::GAUGE, "Testar agora")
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
            MUTED,
        );
        label(
            ui,
            pos2(x + 26., r.bottom() - 20.),
            "Resultados só nesta sessão. Sem histórico.",
            12.,
            MUTED,
        );
    }
}

fn row(ui: &Ui, r: Rect, automatic: &mut bool) {
    strong(
        ui,
        pos2(r.left(), r.center().y),
        "Testar a internet ao abrir o Manga",
        13.5,
        FG,
    );
    switch(
        ui,
        Rect::from_center_size(pos2(r.right() - 20., r.center().y), vec2(44., 29.)),
        "quality-auto",
        automatic,
    );
}
