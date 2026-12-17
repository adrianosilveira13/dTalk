use super::*;

impl App {
    pub(in crate::ui) fn show_picker(&mut self) {
        let mut sources = if self.qa { vec![] } else { sources::list() };
        let replace = self.live().filter(|l| l.user == self.me).map(|l| l.stream);
        let active = replace.and(self.capture);
        let target = active.map(|c| c.source);
        let rate = active.map(|c| c.rate).unwrap_or_else(|| {
            if self
                .mesh
                .as_ref()
                .is_some_and(|m| m.view().info.policy != peer_rooms::Policy::Isolated)
            {
                Rate::Adaptive(0)
            } else {
                Rate::High
            }
        });
        sources.sort_by_key(|s| Some(s.target) != target);
        let form = Picker {
            room: self.voice,
            rate: rate.choice(),
            replace,
            sources,
            tab: match target {
                Some(Target::Demo) => 2,
                Some(Target::Monitor { .. }) => 1,
                _ => 0,
            },
            target,
            quality: active.map_or(self.prefs.quality, |c| c.quality),
            cursor: active.map_or(self.prefs.cursor, |c| c.cursor),
            audio: active.is_some_and(|c| c.audio) && self.live().is_some_and(|l| l.audio),
            filter: String::new(),
        };
        self.dialog = Some(Dialog::Share(form));
    }
    pub(super) fn share_form(&mut self, ui: &mut Ui, r: Rect, form: &mut Picker) -> bool {
        if self.voice == 0
            || form.room != self.voice
            || form.replace != self.live().map(|l| l.stream)
        {
            self.notify("O canal ou a transmissão mudou. Abra o seletor de novo.");
            return true;
        }
        let (x, t, w) = (r.left(), r.top(), r.width());
        let voice = self
            .channel(self.voice)
            .map(|r| r.name.as_str())
            .unwrap_or("canal de voz");
        label(
            ui,
            pos2(x, t + 48.),
            &format!("Escolha o que compartilhar em {voice}."),
            13.,
            MUTED,
        );
        let old = form.tab;
        tabs(
            ui,
            rect(x, t + 70., w, 40.),
            "source",
            &["Janelas", "Telas", "Vídeo de teste"],
            &mut form.tab,
        );
        if old != form.tab {
            form.target = if form.tab == 2 {
                Some(Target::Demo)
            } else {
                None
            };
            form.audio = false;
            form.filter.clear();
        }
        if form.tab == 2 {
            let display = rect(x, t + 125., w, 147.);
            bg(ui, display, 11, BODY);
            let boxx = rect(x + 18., t + 159., 151., 84.);
            for (i, col) in [
                0xebecfa, 0xf4d37b, 0x57d9cc, 0x59c17f, 0xcb77fa, 0xf46b83, 0x5164cb,
            ]
            .iter()
            .enumerate()
            {
                let w = boxx.width() / 7.;
                bg(
                    ui,
                    rect(
                        boxx.left() + i as f32 * w,
                        boxx.top(),
                        w + 0.2,
                        boxx.height() - 16.,
                    ),
                    0,
                    rgb(*col),
                );
            }
            bg(
                ui,
                rect(boxx.left(), boxx.bottom() - 16., boxx.width(), 16.),
                0,
                BASE,
            );
            strong(ui, pos2(x + 190., t + 163.), "Padrão em movimento", 15., FG);
            paragraph(
                ui,
                rect(x + 190., t + 182., w - 211., 73.),
                "Teste imagem e fluidez com outro participante sem capturar a área de trabalho.",
                13.,
                SUB,
            );
        } else {
            let window = form.tab == 0;
            if window {
                input(
                    ui,
                    rect(x, t + 122., w - 47., 34.),
                    "source-filter",
                    &mut form.filter,
                    "Buscar jogo ou aplicativo",
                    70,
                );
            } else {
                glyph(ui, pos2(x + 10., t + 139.), ic::WARNING, 18., GOLD);
                label(
                    ui,
                    pos2(x + 28., t + 139.),
                    "Tudo que aparecer na tela ficará visível, inclusive notificações.",
                    12.5,
                    GOLD,
                );
            }
            if icon_btn(
                ui,
                square(pos2(r.right() - 17., t + 139.), 33.),
                "refresh",
                ic::ARROWS_CLOCKWISE,
                "Atualizar fontes",
                SUB,
            ) {
                if !self.qa {
                    form.sources = sources::list();
                }
                form.target = None;
                form.audio = false;
            }
            let region = rect(x, t + 165., w, 108.);
            let mut list = ui.new_child(UiBuilder::new().id_salt("source-list").max_rect(region));
            list.set_clip_rect(region);
            let filter = form.filter.to_lowercase();
            let choices: Vec<_> = form
                .sources
                .iter()
                .filter(|s| {
                    matches!(s.target, Target::Window { .. }) == window
                        && s.label.to_lowercase().contains(&filter)
                })
                .collect();
            if form.target.is_some() && !choices.iter().any(|s| Some(s.target) == form.target) {
                form.target = None;
                form.audio = false;
            }
            if choices.is_empty() {
                let c = region.center();
                middle(
                    &list,
                    c - vec2(0., 10.),
                    if window {
                        "Nenhuma janela encontrada"
                    } else {
                        "Nenhuma tela disponível"
                    },
                    BOLD,
                    14.,
                    SUB,
                );
                middle(
                    &list,
                    c + vec2(0., 13.),
                    "Restaure o jogo e atualize a lista.",
                    NORMAL,
                    12.5,
                    MUTED,
                );
            } else {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt(form.tab)
                    .show(&mut list, |ui| {
                        let start = ui.max_rect().top();
                        let mut y = start;
                        for (i, source) in choices.iter().enumerate() {
                            let row = rect(x, y, w - 6., 48.);
                            let a = action(ui, row, ("fonte", i));
                            let chosen = Some(source.target) == form.target;
                            bg(
                                ui,
                                row,
                                9,
                                if chosen {
                                    SELECT
                                } else if a.hovered() {
                                    OVER
                                } else {
                                    FIELD
                                },
                            );
                            if chosen {
                                border(ui, row, 9, VIOLET);
                            }
                            glyph(
                                ui,
                                pos2(x + 24., y + 24.),
                                if window { ic::APP_WINDOW } else { ic::MONITOR },
                                22.,
                                if chosen { LILAC } else { SUB },
                            );
                            let name = fit(ui, &source.label, w - 192., BOLD, 13.);
                            strong(ui, pos2(x + 48., y + 24.), &name, 13., FG);
                            let dimensions = format!("{} × {}", source.width, source.height);
                            text(
                                ui,
                                pos2(row.right() - 39., y + 24.),
                                Align2::RIGHT_CENTER,
                                &dimensions,
                                NORMAL,
                                12.,
                                MUTED,
                            );
                            glyph(
                                ui,
                                pos2(row.right() - 20., y + 24.),
                                if chosen { ic::CHECK_CIRCLE } else { ic::CIRCLE },
                                18.,
                                if chosen { LILAC } else { DIM },
                            );
                            if a.clicked() && !chosen {
                                form.audio = false;
                                form.target = Some(source.target);
                            }
                            y += 54.;
                        }
                        ui.set_min_height(y - start);
                    });
            }
        }
        caption(ui, x, t + 296., "RESOLUÇÃO");
        caption(ui, x + 323., t + 296., "QUADROS POR SEGUNDO");
        let mut res = match form.quality.height {
            720 => 0,
            1440 => 2,
            _ => 1,
        };
        let mut speed = usize::from(form.quality.fps == 60);
        tabs(
            ui,
            rect(x, t + 312., 304., 40.),
            "res",
            &["720p", "1080p", "1440p"],
            &mut res,
        );
        tabs(
            ui,
            rect(x + 323., t + 312., w - 323., 40.),
            "speed",
            &["30 FPS", "60 FPS"],
            &mut speed,
        );
        form.quality = Quality {
            height: [720, 1080, 1440][res],
            fps: [30, 60][speed],
        };
        if form.tab != 2 {
            row_switch(
                ui,
                rect(x, t + 364., w, 31.),
                if form.tab == 1 {
                    "Incluir áudio do computador"
                } else {
                    "Incluir som do aplicativo"
                },
                &mut form.audio,
            );
            row_switch(
                ui,
                rect(x, t + 399., w, 31.),
                "Mostrar cursor do mouse",
                &mut form.cursor,
            );
        } else {
            label(
                ui,
                pos2(x, t + 394.),
                "O teste transmite somente vídeo, sem som ou microfone.",
                13.,
                SUB,
            );
        }
        if matches!(Rate::ALL[form.rate], Rate::Adaptive(_)) {
            label(
                ui,
                pos2(x, t + 438.),
                "Se faltar upload, o Fluxo pode reduzir a qualidade até 720p a 30 FPS.",
                12.,
                SUB,
            );
        }
        line(ui, pos2(x, t + 450.), pos2(r.right(), t + 450.), LINE);
        let target = Rate::ALL[form.rate].title(form.quality);
        cycle(
            ui,
            rect(x, t + 471., 245., 39.),
            "taxa",
            &target,
            Rate::ALL.len() - usize::from(self.mesh.is_none()),
            &mut form.rate,
        );
        let (cancel, submit) = footer(
            ui,
            r,
            if form.replace.is_some() {
                "Aplicar"
            } else if form.tab == 2 {
                "Iniciar teste"
            } else {
                "Transmitir"
            },
        );
        if submit {
            let Some(source) = form.target else {
                self.notify("Selecione uma janela ou uma tela antes de transmitir.");
                return false;
            };
            if !source.available() {
                self.notify("A fonte foi fechada. Atualize a lista.");
                return false;
            }
            let c = Capture {
                source,
                rate: Rate::ALL[form.rate],
                quality: form.quality,
                audio: form.audio,
                cursor: form.cursor,
                codec: self.prefs.codec,
            };
            self.prefs.cursor = c.cursor;
            self.prefs.quality = c.quality;
            self.save_prefs();
            self.picker_label = if source == Target::Demo {
                "Vídeo de teste".into()
            } else {
                form.sources
                    .iter()
                    .find(|s| s.target == source)
                    .map(|s| s.label.clone())
                    .unwrap_or_default()
            };
            self.preview_on = !matches!(source, Target::Monitor { .. });
            self.capture = Some(c);
            if self.focus != self.voice || self.inbox.open.is_some() {
                self.choose(self.voice);
            }
            self.act(Action::Go {
                room: form.room,
                capture: c,
                replace: form.replace,
            });
            return true;
        }
        cancel
    }
}
