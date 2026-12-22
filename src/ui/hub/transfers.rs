mod groups;
use super::*;

fn eta(left: u64, speed: u64) -> String {
    if speed == 0 {
        return tr("Calculando…").to_owned();
    }
    let seconds = left.div_ceil(speed);
    if seconds >= 3600 {
        format!("{} h {} min", seconds / 3600, seconds % 3600 / 60)
    } else if seconds >= 60 {
        format!("{} min {} s", seconds / 60, seconds % 60)
    } else {
        format!("{seconds} s")
    }
}
fn progress(d: &Transfer, size: u64) -> f32 {
    if d.status == Status::Complete {
        1.
    } else if size == 0 {
        0.
    } else {
        ratio(d.received, size)
    }
}
fn relative(d: &Transfer) -> String {
    display_path(d.path.parent().unwrap_or(&d.path))
}
fn hint_for(d: &Transfer) -> (&'static str, &'static str, Color32) {
    match d.status {
        Status::Complete if d.seed_after => (
            ic::CHECK_CIRCLE,
            tr("Sua cópia completa está disponível aos membros deste servidor."),
            GREEN,
        ),
        Status::Complete => (
            ic::CHECK_CIRCLE,
            tr("Só você tem acesso à sua cópia local. Você pode se tornar seed quando quiser."),
            GREEN,
        ),
        Status::Waiting => (
            ic::CLOCK_COUNTDOWN,
            tr(
                "Ainda faltam partes. O download será retomado quando uma fonte voltar a oferecê-las.",
            ),
            GOLD,
        ),
        Status::Paused => (
            ic::PAUSE_CIRCLE,
            tr("As partes recebidas ficam neste computador. Retome quando quiser."),
            accent_ink(),
        ),
        Status::Verifying => (
            ic::SHIELD_CHECK,
            tr("Verificando o arquivo completo antes de salvá-lo na pasta escolhida."),
            accent_ink(),
        ),
        Status::Failed => (
            ic::WARNING_CIRCLE,
            error(d.error.as_deref().unwrap_or("")),
            CORAL,
        ),
        Status::Downloading if d.resumed => (
            ic::ARROWS_CLOCKWISE,
            tr("Uma fonte voltou. O download foi retomado sem perder as partes que você já tinha."),
            GREEN,
        ),
        Status::Downloading => (
            ic::INFO,
            tr(
                "Você pode voltar à conversa. O download continua enquanto o servidor estiver aberto.",
            ),
            accent_ink(),
        ),
    }
}

impl Panel {
    fn heading(&mut self, ui: &Ui, r: Rect, title: &str, count: usize) -> Rect {
        let h = r.with_max_y(r.top() + 35.);
        let end = strong(ui, h.left_center(), title, 18., tones().fg);
        tag(
            ui,
            rect(end.right() + 8., r.top() + 4., 40., 27.),
            &count.to_string(),
            accent_ink(),
        );
        if button(
            ui,
            rect(r.right() - 157., r.top(), 157., 35.),
            "hub-see-files",
            ic::FOLDER_OPEN,
            tr("Ver arquivos"),
            Btn::Ghost,
        ) {
            self.tab = Tab::Files;
        }
        r.with_min_y(h.bottom() + 12.)
    }

    pub(super) fn transfers(&mut self, ui: &mut Ui, r: Rect, v: &View, ctrl: &Controller) {
        if v.hub
            .files
            .iter()
            .any(|f| f.id.file != 0 && f.download.is_some())
        {
            self.grouped_queue(ui, r, v, ctrl);
            return;
        }
        let tasks: Vec<_> = v
            .hub
            .files
            .iter()
            .filter_map(|f| Some((f, f.download.as_ref()?)))
            .collect();
        if tasks.is_empty() {
            if empty(
                ui,
                r,
                ic::ARROWS_DOWN_UP,
                tr("Nenhuma transferência"),
                tr("Escolha um arquivo do servidor para começar."),
                tr("Ver arquivos"),
            ) {
                self.tab = Tab::Files;
            }
            return;
        }
        let r = self.heading(ui, r, tr("Downloads"), tasks.len());
        let (file, d) = tasks
            .iter()
            .find(|(file, _)| Some(file.id) == self.selected)
            .or_else(|| tasks.iter().find(|(_, d)| d.status != Status::Complete))
            .copied()
            .unwrap_or(tasks[0]);
        self.selected = Some(file.id);
        let mut list = ui.new_child(UiBuilder::new().id_salt("hub-downloads").max_rect(r));
        list.shrink_clip_rect(r);
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(("hub-tasks", file.id))
            .show(&mut list, |ui| {
                let width = ui.available_width() - 5.;
                let (card, _) = ui.allocate_exact_size(vec2(width, 193.), Sense::hover());
                self.job(ui, card, v, ctrl, file, d);
                ui.add_space(8.);
                let (box_r, _) = ui.allocate_exact_size(vec2(width, 52.), Sense::hover());
                let (symbol, note, color) = hint_for(d);
                hint(ui, box_r, symbol, note, color);
                for (index, (other, task)) in
                    tasks.iter().filter(|(f, _)| f.id != file.id).enumerate()
                {
                    ui.add_space(7.);
                    let (row, _) = ui.allocate_exact_size(vec2(width, 66.), Sense::hover());
                    if !ui.is_rect_visible(row) {
                        continue;
                    }
                    let hit = action(ui, row, format!("hub-job-{index}"));
                    hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, &other.name));
                    bg(
                        ui,
                        row,
                        12,
                        if hit.hovered() || hit.has_focus() {
                            tones().over
                        } else {
                            glass(tones().field, 82)
                        },
                    );
                    border(ui, row, 12, rim());
                    let inner = row.shrink2(vec2(14., 8.));
                    file_row(
                        ui,
                        inner.with_max_x(inner.right() - 227.),
                        &other.name,
                        &format!("{}  ·  {}", author(v, other), size(other.size)),
                    );
                    let (title, c) = status(task.status);
                    tag(
                        ui,
                        inner
                            .with_min_x(inner.right() - 220.)
                            .with_max_x(inner.right() - 82.),
                        title,
                        c,
                    );
                    let y = row.center().y;
                    middle(
                        ui,
                        pos2(inner.right() - 51., y),
                        &format!("{:.0}%", progress(task, other.size) * 100.),
                        BOLD,
                        13.,
                        tones().fg,
                    );
                    glyph(
                        ui,
                        pos2(inner.right() - 6., y),
                        ic::CARET_RIGHT,
                        16.,
                        tones().sub,
                    );
                    if tip(hit, &other.name).clicked() {
                        self.selected = Some(other.id);
                    }
                }
            });
    }

    fn job(&mut self, ui: &Ui, r: Rect, v: &View, ctrl: &Controller, f: &File, d: &Transfer) {
        bg(ui, r, 15, glass(tones().field, 112));
        border(ui, r, 15, rim());
        let (x, right, y) = (r.left() + 18., r.right() - 18., r.top() + 15.);
        let w = right - x;
        let full = d.status == Status::Complete;
        let (title, color) = status(d.status);
        let row = rect(x, y, w - 157., 47.);
        let name = if full {
            d.path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&f.name)
        } else {
            &f.name
        };
        file_row(
            ui,
            row,
            name,
            &format!("{}  ·  {}  ·  {}", author(v, f), size(f.size), relative(d)),
        );
        tip(
            ui.interact(row, ui.scope_id().with("hub-path"), Sense::hover()),
            &display_path(&d.path),
        );
        tag(ui, rect(right - 145., y, 145., 47.), title, color);
        let pct = progress(d, f.size);
        let stats = pos2(x, y + 74.);
        let end = strong(ui, stats, &format!("{:.0}%", pct * 100.), 17., tones().fg);
        let amount = if full {
            size(f.size)
        } else {
            interpolate("{} de {}", &[&size(d.received), &size(f.size)])
        };
        label(
            ui,
            pos2(end.right() + 15., stats.y),
            &amount,
            13.5,
            tones().sub,
        );
        let remaining = if full {
            tr("Arquivo verificado").to_owned()
        } else if d.status == Status::Downloading && d.speed > 0 {
            format!(
                "{}/s  ·  {}",
                size(d.speed),
                interpolate(
                    "Cerca de {}",
                    &[&eta(f.size.saturating_sub(d.received), d.speed)]
                )
            )
        } else if d.status == Status::Downloading {
            tr("Calculando…").into()
        } else {
            "—".into()
        };
        text(
            ui,
            pos2(right, stats.y),
            Align2::RIGHT_CENTER,
            &fit(ui, &remaining, w * 0.55, BOLD, 13.5),
            BOLD,
            13.5,
            if full { GREEN } else { tones().fg },
        );
        meter(
            ui,
            rect(x, y + 96., w, 9.),
            pct,
            if d.status == Status::Downloading {
                accent_fill()
            } else {
                color
            },
        );
        let y = y + 126.;
        if counts(ui, rect(x, y, 185., 36.), f, "hub-job-sources") {
            self.sources(f);
        }
        if full {
            if icon_btn(
                ui,
                rect(right - 251., y, 34., 35.),
                "hub-forget",
                ic::X,
                tr("Remover da lista"),
                tones().sub,
            ) {
                self.next = Some(Form::Forget(f.id));
            }
            if icon_btn(
                ui,
                rect(right - 211., y, 35., 35.),
                "hub-open-folder",
                ic::FOLDER_OPEN,
                tr("Abrir pasta"),
                tones().fg,
            ) && let Some(dir) = d.path.parent()
                && platform::show_folder(dir).is_err()
            {
                self.notice = Some((tr("Não foi possível abrir a pasta."), true));
            }
            let title = if f.seeding {
                tr("Gerenciar envio")
            } else {
                tr("Ser seed")
            };
            if button(
                ui,
                rect(right - 168., y, 168., 36.),
                "hub-become-seed",
                ic::UPLOAD_SIMPLE,
                title,
                if f.seeding { Btn::Sub } else { Btn::Main },
            ) {
                if f.seeding {
                    self.tab = Tab::Mine;
                } else {
                    self.send(
                        ctrl,
                        Request::Seed {
                            id: f.id,
                            enabled: true,
                        },
                        Tab::Downloads,
                        None,
                    );
                }
            }
        } else {
            let can_pause = d.status != Status::Waiting;
            let right_cancel = if can_pause { right - 131. } else { right };
            if button(
                ui,
                rect(right_cancel - 166., y, 166., 36.),
                "hub-cancel",
                "",
                tr("Cancelar download"),
                Btn::Ghost,
            ) {
                self.next = Some(Form::Cancel(f.id));
            }
            let resume = matches!(d.status, Status::Paused | Status::Failed);
            if can_pause
                && button(
                    ui,
                    rect(right - 123., y, 123., 36.),
                    "hub-pause",
                    if resume { ic::PLAY } else { ic::PAUSE },
                    if resume { tr("Retomar") } else { tr("Pausar") },
                    Btn::Sub,
                )
            {
                self.send(
                    ctrl,
                    if resume {
                        Request::Resume(f.id)
                    } else {
                        Request::Pause(f.id)
                    },
                    Tab::Downloads,
                    None,
                );
            }
        }
        for key in [
            "hub-job-sources",
            "hub-forget",
            "hub-open-folder",
            "hub-become-seed",
            "hub-cancel",
            "hub-pause",
        ] {
            describe_action(ui, key, &f.name);
        }
    }

    pub(super) fn mine(&mut self, ui: &mut Ui, r: Rect, v: &View, ctrl: &Controller) {
        let mut items: Vec<_> = v
            .hub
            .catalog
            .iter()
            .filter(|p| {
                p.id.author == v.device
                    || p.files(&v.hub).iter().any(|f| {
                        f.download
                            .as_ref()
                            .is_some_and(|d| d.status == Status::Complete)
                    })
            })
            .collect();
        if items.is_empty() {
            if v.hub.preparing.is_none()
                && empty(
                    ui,
                    r,
                    ic::UPLOAD_SIMPLE,
                    tr("Você ainda não está enviando"),
                    tr("Seus arquivos publicados e suas cópias baixadas aparecerão aqui."),
                    if self.is_private() {
                        tr("Enviar arquivos")
                    } else {
                        tr("Nova publicação")
                    },
                )
            {
                self.new_draft(v);
            }
            return;
        }
        items.sort_by_key(|p| (Some(p.id) != self.selected, p.id.author != v.device));
        let body = self.heading(ui, r, tr("Minhas cópias"), items.len());
        let footer = body.with_min_y(body.bottom() - 52.);
        rows(
            ui,
            body.with_max_y(footer.top() - 6.),
            "hub-copies",
            144.,
            items.len(),
            |ui, row, i| {
                let outer = row.shrink2(vec2(1., 5.));
                let p = items[i];
                if p.details.is_some() {
                    self.package_copy(ui, outer, v, ctrl, p, i);
                } else {
                    let file = &p.files(&v.hub)[0];
                    let owner = (file.id.author != v.device).then(|| author(v, file));
                    self.copy_row(ui, outer, ctrl, file, i, owner);
                }
            },
        );
        hint(
            ui,
            footer,
            ic::INFO,
            if self.is_private() {
                tr(
                    "Stop mantém os arquivos neste computador. Só o autor pode retirar o envio privado.",
                )
            } else {
                tr(
                    "Parar o envio mantém o arquivo neste computador. Só quem publicou pode retirar o anúncio do hub.",
                )
            },
            accent_ink(),
        );
    }

    fn copy_row(
        &mut self,
        ui: &Ui,
        outer: Rect,
        ctrl: &Controller,
        file: &File,
        i: usize,
        owner: Option<&str>,
    ) {
        bg(ui, outer, 14, glass(tones().field, 112));
        border(ui, outer, 14, rim());
        let row = outer.shrink2(vec2(17., 12.));
        let (x, y, end) = (row.left(), row.top(), row.right());
        let by = owner.map_or_else(
            || tr("Publicado por você").to_owned(),
            |name| interpolate("Baixado de {}", &[&name]),
        );
        let sub = if let Some(message) = &file.error {
            error(message).to_owned()
        } else {
            let mut line = format!("{}  ·  {}", by, size(file.size));
            if file.sent > 0 {
                line.push_str(&format!("  ·  ↑ {}", size(file.sent)));
            }
            line
        };
        file_row(ui, rect(x, y, row.width() - 163., 47.), &file.name, &sub);
        let (state, color) = if !file.seeding {
            (tr("Envio parado"), GOLD)
        } else if file.seeds() == 1 {
            (tr("Último seed"), GOLD)
        } else {
            (tr("Você é seed"), GREEN)
        };
        tag(ui, rect(end - 149., y, 149., 47.), state, color);
        if counts(
            ui,
            rect(x, y + 65., 180., 34.),
            file,
            &format!("hub-mine-sources-{i}"),
        ) {
            self.sources(file);
        }
        if owner.is_none()
            && button(
                ui,
                rect(end - 317., y + 64., 141., 36.),
                &format!("hub-withdraw-{i}"),
                "",
                tr("Retirar do hub"),
                Btn::Ghost,
            )
        {
            self.next = Some(Form::Withdraw(file.id));
        }
        let (title, symbol, style) = if file.seeding {
            (tr("Stop · Parar envio"), ic::STOP, Btn::Sub)
        } else {
            (tr("Voltar a enviar"), ic::UPLOAD_SIMPLE, Btn::Main)
        };
        if button(
            ui,
            rect(end - 168., y + 64., 168., 36.),
            &format!("hub-seed-{i}"),
            symbol,
            title,
            style,
        ) {
            if file.seeding {
                self.next = Some(Form::Stop(file.id));
            } else {
                self.send(
                    ctrl,
                    Request::Seed {
                        id: file.id,
                        enabled: true,
                    },
                    Tab::Mine,
                    None,
                );
            }
        }
        describe_row(
            ui,
            i,
            &["hub-mine-sources", "hub-withdraw", "hub-seed"],
            &file.name,
        );
    }
}
