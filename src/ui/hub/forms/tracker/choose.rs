use super::*;

#[derive(PartialEq, Eq)]
enum Step {
    Files,
    Destination,
    Remove,
}

pub(super) struct Choice {
    tree: Tree,
    step: Step,
    picker: Destination,
    available_only: bool,
}
impl Choice {
    pub fn new(files: &[File]) -> Self {
        Self {
            tree: Tree::for_download(files),
            step: Step::Files,
            picker: Destination::default(),
            available_only: false,
        }
    }
    pub fn frame(&self) -> (&'static str, &'static str, f32, f32) {
        match self.step {
            Step::Files => ("pkg-select", tr("Escolher arquivos"), 670., 560.),
            Step::Destination => ("pkg-destination", tr("Destino do download"), 670., 548.),
            Step::Remove => ("pkg-remove", tr("Remover da fila?"), 560., 390.),
        }
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        v: &View,
        ctrl: &Controller,
        panel: &mut Panel,
        p: &Publication,
    ) -> bool {
        if p.id.author == v.device {
            return true;
        }
        let files = p.files(&v.hub);
        self.tree.sync(files);
        self.picker.poll(ui);
        let (x, y, w, end, bottom) = (r.left(), r.top(), r.width(), r.right(), r.bottom() - 39.);
        if self.step == Step::Files {
            package_header(ui, r, p, v);
            self.tree
                .show(ui, r.with_min_y(y + 120.).with_max_y(bottom - 58.));
            summary(ui, rect(x, bottom - 49., w, 36.), &self.tree);
            let t = self.tree.totals();
            if button(
                ui,
                rect(x, bottom, 117., 39.),
                "pkg-close",
                "",
                tr("Cancelar"),
                Btn::Ghost,
            ) {
                return true;
            }
            let remain = interpolate("{} a baixar", &[&size(t.remaining)]);
            caption(
                ui,
                rect(x + 133., bottom, w - 348., 39.),
                &remain,
                13.,
                tones().sub,
            );
            if proceed(
                ui,
                rect(end - 204., bottom, 204., 39.),
                "pkg-continue",
                ic::ARROW_RIGHT,
                tr("Escolher destino"),
                t.count > 0,
                &remain,
            ) {
                self.picker = panel.destination_picker();
                self.step = Step::Destination;
            }
            return false;
        }

        let t = self.tree.totals();
        if t.count == 0 {
            panel.track(p.id);
            return true;
        }
        let missing = self
            .tree
            .selected()
            .filter(|&i| !files[i].available)
            .count();
        let mut start = false;
        let selected = self
            .tree
            .selected()
            .filter(|&i| !self.available_only || files[i].available)
            .collect::<Vec<_>>();
        let removed = files
            .iter()
            .enumerate()
            .filter(|(i, f)| {
                f.download
                    .as_ref()
                    .is_some_and(|d| d.status != Status::Complete)
                    && (!self.tree.contains(*i) || (self.available_only && !f.available))
            })
            .map(|(_, f)| (f.name.as_str(), f.download.as_ref().unwrap().received, None))
            .collect::<Vec<_>>();
        let remaining = |i: usize| {
            files[i]
                .size
                .saturating_sub(files[i].download.as_ref().map_or(0, |d| d.received))
        };
        let amount = selected.iter().map(|&i| remaining(i)).sum::<u64>();
        let needed = selected
            .iter()
            .filter(|&&i| {
                files[i].download.as_ref().is_none_or(|d| {
                    self.picker
                        .selected
                        .as_ref()
                        .is_some_and(|(dir, _)| d.path.starts_with(dir))
                })
            })
            .map(|&i| remaining(i))
            .sum::<u64>();
        let new_files = selected.iter().any(|&i| files[i].download.is_none());
        let space = self
            .picker
            .selected
            .as_ref()
            .is_some_and(|(_, free)| *free >= needed);
        let ready = !selected.is_empty()
            && self.picker.pending.is_none()
            && (space || (!new_files && needed == 0))
            && self.picker.error.is_none();
        if self.step == Step::Remove {
            hint(
                ui,
                rect(x, y + 47., w, 63.),
                ic::WARNING_CIRCLE,
                tr(
                    "Os arquivos desmarcados sairão da fila e perderão as partes recebidas. Os já concluídos serão mantidos.",
                ),
                GOLD,
            );
            item_list(
                ui,
                r.with_min_y(y + 124.).with_max_y(bottom - 15.),
                &removed,
            );
            if button(
                ui,
                rect(x, bottom, 112., 39.),
                "pkg-remove-back",
                "",
                tr("Voltar"),
                Btn::Ghost,
            ) {
                self.step = Step::Destination;
                return false;
            }
            if button(
                ui,
                rect(end - 211., bottom, 211., 39.),
                "pkg-remove-yes",
                ic::CHECK,
                tr("Aplicar seleção"),
                Btn::Danger,
            ) {
                if !ready {
                    self.step = Step::Destination;
                    return false;
                }
                start = true;
            }
        } else {
            let h = rect(x, y + 45., w, 30.);
            strong(
                ui,
                h.left_center(),
                &fit(ui, &p.title, w - 278., BOLD, 15.),
                15.,
                tones().fg,
            );
            let count = format!(
                "{}  ·  {}",
                file_count(selected.len()),
                interpolate("{} a baixar", &[&size(amount)])
            );
            let count_rect = text(
                ui,
                h.right_center(),
                Align2::RIGHT_CENTER,
                &fit(ui, &count, 273., BOLD, 13.),
                BOLD,
                13.,
                accent_ink(),
            );
            spoken_text(ui, count_rect, &count);
            let summary = selected
                .iter()
                .map(|&i| {
                    (
                        files[i].name.as_str(),
                        remaining(i),
                        Some(coverage(&files[i])),
                    )
                })
                .collect::<Vec<_>>();
            let gap = if missing > 0 || self.available_only {
                66.
            } else {
                0.
            };
            let list = r.with_min_y(y + 84.).with_max_y(bottom - 211. - gap);
            item_list(ui, list, &summary);
            if gap > 0. {
                let cy = list.bottom() + 8.;
                let note = interpolate("{} sem fonte completa", &[&missing]);
                caption(ui, rect(x, cy, w - 218., 25.), &note, 13., GOLD);
                if self.available_only {
                    if button(
                        ui,
                        rect(end - 210., cy, 210., 32.),
                        "pkg-all-again",
                        "",
                        tr("Incluir os que faltam"),
                        Btn::Sub,
                    ) {
                        self.available_only = false;
                        return false;
                    }
                } else if proceed(
                    ui,
                    rect(end - 210., cy, 210., 32.),
                    "pkg-available",
                    "",
                    tr("Só os disponíveis"),
                    missing < t.count,
                    &note,
                ) {
                    self.available_only = true;
                    return false;
                }
                caption(
                    ui,
                    rect(x, cy + 30., w, 23.),
                    if self.available_only {
                        tr("Os demais ficarão fora desta seleção.")
                    } else {
                        tr(
                            "O que estiver disponível será baixado agora. O restante ficará na fila.",
                        )
                    },
                    12.5,
                    tones().sub,
                );
            }
            let dest = rect(x, bottom - 201., w, 68.);
            bg(ui, dest, 11, glass(tones().field, 170));
            border(ui, dest, 11, rim());
            glyph(
                ui,
                pos2(x + 23., dest.center().y),
                ic::FOLDER,
                23.,
                accent_ink(),
            );
            let folder = rect(x + 47., dest.top() + 10., w - 223., 23.);
            if let Some((path, free)) = &self.picker.selected {
                caption(ui, folder, &display_path(path), 13.5, tones().fg);
                let line =
                    interpolate("{} livres · {} necessários", &[&size(*free), &size(needed)]);
                caption(
                    ui,
                    folder.translate(vec2(0., 24.)),
                    &line,
                    12.5,
                    if space { tones().sub } else { CORAL },
                );
            } else {
                caption(
                    ui,
                    folder.translate(vec2(0., 11.)),
                    if self.picker.pending.is_some() {
                        tr("Verificando…")
                    } else {
                        tr("Escolha uma pasta")
                    },
                    13.,
                    tones().sub,
                );
            }
            if button(
                ui,
                rect(end - 160., dest.center().y - 18., 149., 36.),
                "pkg-change-folder",
                ic::FOLDER_OPEN,
                tr("Trocar pasta"),
                Btn::Sub,
            ) {
                panel.change_destination(&mut self.picker);
                return false;
            }
            let (msg, color) = if let Some(e) = self.picker.error {
                (e, CORAL)
            } else if self.picker.selected.is_some() && !space {
                (
                    tr("Espaço insuficiente. Reduza a seleção ou troque a pasta."),
                    CORAL,
                )
            } else if files.iter().any(|f| f.download.is_some()) {
                (
                    tr(
                        "A nova pasta vale só para os arquivos adicionados. Os demais ficam onde estão.",
                    ),
                    tones().sub,
                )
            } else {
                (
                    tr("As subpastas serão mantidas. Nomes repetidos recebem um número."),
                    tones().sub,
                )
            };
            caption(ui, rect(x, bottom - 124., w, 25.), msg, 12.5, color);
            hint(
                ui,
                rect(x, bottom - 88., w, 69.),
                ic::UPLOAD_SIMPLE,
                seed_notice(),
                accent_ink(),
            );
            if button(
                ui,
                rect(x, bottom, 184., 39.),
                "pkg-back-selection",
                ic::ARROW_LEFT,
                tr("Editar seleção"),
                Btn::Ghost,
            ) {
                self.step = Step::Files;
                self.available_only = false;
                return false;
            }
            let action = if missing > 0 && !self.available_only {
                tr("Baixar e aguardar")
            } else if !new_files {
                tr("Aplicar seleção")
            } else {
                tr("Iniciar download")
            };
            if proceed(
                ui,
                rect(end - 221., bottom, 221., 39.),
                "pkg-start",
                ic::DOWNLOAD_SIMPLE,
                action,
                ready,
                if ready { seed_notice() } else { msg },
            ) {
                if !removed.is_empty() {
                    self.step = Step::Remove;
                    return false;
                }
                start = true;
            }
        }
        if start {
            let directory = self
                .picker
                .selected
                .take()
                .map(|(dir, _)| dir)
                .unwrap_or_default();
            if new_files {
                panel.folder = Some(directory.clone());
            }
            panel.selected = Some(p.id);
            panel.send(
                ctrl,
                Request::Choose {
                    id: p.id,
                    files: selected.into_iter().map(|i| files[i].id).collect(),
                    directory,
                },
                Tab::Downloads,
                None,
            );
            return true;
        }
        false
    }
}
