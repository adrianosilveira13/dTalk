//! Package-level controls operate on the visible selection. File-level
//! controls are also available from both transfer and upload cards.
use super::*;

struct Progress {
    count: usize,
    done: usize,
    total: u64,
    received: u64,
    speed: u64,
    status: Status,
}
impl Progress {
    fn new(files: &[File]) -> Self {
        let mut p = Self {
            count: 0,
            done: 0,
            total: 0,
            received: 0,
            speed: 0,
            status: Status::Complete,
        };
        let mut has = vec![];
        for f in files {
            if let Some(d) = &f.download {
                p.count += 1;
                p.done += usize::from(d.status == Status::Complete);
                p.total += f.size;
                p.received += d.received;
                p.speed = p.speed.saturating_add(d.speed);
                has.push(d.status);
            }
        }
        for status in [
            Status::Downloading,
            Status::Verifying,
            Status::Failed,
            Status::Waiting,
            Status::Paused,
        ] {
            if has.contains(&status) {
                p.status = status;
                break;
            }
        }
        p
    }
    fn fraction(&self) -> f32 {
        if self.done == self.count {
            1.
        } else if self.total == 0 {
            ratio(self.done as u64, self.count as u64)
        } else {
            ratio(self.received, self.total)
        }
    }
}

impl Panel {
    pub(super) fn grouped_queue(&mut self, ui: &mut Ui, r: Rect, v: &View, ctrl: &Controller) {
        let mut tasks: Vec<_> = v
            .hub
            .catalog
            .iter()
            .filter(|p| p.files(&v.hub).iter().any(|f| f.download.is_some()))
            .collect();
        tasks.sort_by_key(|p| {
            (
                Some(p.id) != self.selected,
                p.files(&v.hub).iter().all(|f| {
                    f.download
                        .as_ref()
                        .is_none_or(|d| d.status == Status::Complete)
                }),
            )
        });
        let body = self.heading(ui, r, tr("Downloads"), tasks.len());
        rows(ui, body, "group-queue", 208., tasks.len(), |ui, row, i| {
            let p = tasks[i];
            let card = row.shrink2(vec2(1., 6.));
            let mut child = ui.new_child(UiBuilder::new().id_salt(p.id).max_rect(card));
            if p.details.is_some() {
                self.queue_card(&mut child, card, v, ctrl, p);
            } else {
                let file = &p.files(&v.hub)[0];
                self.job(&child, card, v, ctrl, file, file.download.as_ref().unwrap());
            }
        });
    }
    fn queue_card(
        &mut self,
        ui: &mut Ui,
        card: Rect,
        v: &View,
        ctrl: &Controller,
        p: &Publication,
    ) {
        let files = p.files(&v.hub);
        let progress = Progress::new(files);
        let complete = progress.done == progress.count;
        let remaining = progress.total.saturating_sub(progress.received);
        let extra = progress.count < p.count();
        let (state, color) = if complete {
            (
                if extra {
                    tr("Seleção concluída")
                } else {
                    tr("Pacote completo")
                },
                GREEN,
            )
        } else {
            status(progress.status)
        };
        bg(ui, card, 14, glass(tones().field, 112));
        border(ui, card, 14, rim());
        let r = card.shrink2(vec2(16., 15.));
        let (x, y, w, end) = (r.left(), r.top(), r.width(), r.right());
        let sub = format!(
            "{}  ·  {} / {}  ·  {}",
            publication_author(v, p),
            progress.count,
            file_count(p.count()),
            moxim::i18n::count(progress.done, "{} verificado", "{} verificados")
        );
        let body = rect(x, y, w - 180., 46.);
        file_row(ui, body, &p.title, &sub);
        let link = action(ui, body, "pkg-queue-details");
        link.widget_info(|| WidgetInfo::labeled(Role::Button, true, &p.title));
        if tip(link, &p.title).clicked() {
            self.open_publication(p, false);
        }
        tag(ui, rect(end - 176., y, 176., 46.), state, color);
        let fraction = progress.fraction();
        let pct = format!(
            "{:.1}%   ·   {} / {}",
            100. * fraction,
            size(progress.received),
            size(progress.total)
        );
        strong(
            ui,
            pos2(x, y + 73.),
            &fit(ui, &pct, w * 0.5, BOLD, 13.5),
            13.5,
            tones().fg,
        );
        let detail = if complete {
            let sending = files.iter().filter(|f| f.seeding).count();
            if sending == 0 {
                tr("Envio parado").to_owned()
            } else {
                interpolate("Enviando {} de {}", &[&sending, &p.count()])
            }
        } else if progress.speed > 0 {
            format!(
                "{}/s   ·   {}",
                size(progress.speed),
                interpolate("Cerca de {}", &[&eta(remaining, progress.speed)])
            )
        } else if progress.status == Status::Waiting {
            tr("Retoma quando surgir uma fonte").to_owned()
        } else {
            state.to_owned()
        };
        let detail_rect = text(
            ui,
            pos2(end, y + 73.),
            Align2::RIGHT_CENTER,
            &fit(ui, &detail, w * 0.47, NORMAL, 13.),
            NORMAL,
            13.,
            color,
        );
        spoken_text(ui, detail_rect, &detail);
        meter(ui, rect(x, y + 93., w, 8.), fraction, color);
        let bottom = r.bottom() - 36.;
        let a = rect(x, bottom, 141., 36.);
        if button(
            ui,
            a,
            "pkg-files-progress",
            ic::LIST_BULLETS,
            tr("Por arquivo"),
            Btn::Soft,
        ) {
            self.manage_files(p, false);
        }
        if icon_btn(
            ui,
            rect(a.right() + 7., bottom, 35., 36.),
            "pkg-job-remove",
            ic::X,
            if complete {
                tr("Remover da lista")
            } else {
                tr("Cancelar download")
            },
            tones().sub,
        ) {
            self.confirm_package(
                p.id,
                if complete {
                    Confirm::Forget
                } else {
                    Confirm::Cancel
                },
            );
        }
        if complete {
            if button(
                ui,
                rect(end - 161., bottom, 161., 36.),
                "pkg-manage-seed",
                ic::UPLOAD_SIMPLE,
                tr("Meus envios"),
                Btn::Sub,
            ) {
                self.selected = Some(p.id);
                self.tab = Tab::Mine;
            }
        } else {
            let resume = matches!(progress.status, Status::Failed | Status::Paused);
            if button(
                ui,
                rect(end - 161., bottom, 161., 36.),
                "pkg-pause",
                if resume { ic::PLAY } else { ic::PAUSE },
                if resume { tr("Retomar") } else { tr("Pausar") },
                Btn::Main,
            ) {
                let action = if resume {
                    GroupAction::Resume
                } else {
                    GroupAction::Pause
                };
                self.send(
                    ctrl,
                    Request::Group { id: p.id, action },
                    Tab::Downloads,
                    None,
                );
            }
        }
        if (!complete || extra)
            && button(
                ui,
                rect(end - 353., bottom, 183., 36.),
                "pkg-more",
                if complete {
                    ic::PLUS
                } else {
                    ic::PENCIL_SIMPLE
                },
                if complete {
                    tr("Baixar mais arquivos")
                } else {
                    tr("Editar seleção")
                },
                Btn::Sub,
            )
        {
            self.choose_package(p, files);
        }
        for key in [
            "pkg-files-progress",
            "pkg-job-remove",
            "pkg-manage-seed",
            "pkg-pause",
            "pkg-more",
        ] {
            describe_action(ui, key, &p.title);
        }
    }

    pub(super) fn package_copy(
        &mut self,
        ui: &mut Ui,
        outer: Rect,
        v: &View,
        ctrl: &Controller,
        p: &Publication,
        i: usize,
    ) {
        let files = p.files(&v.hub);
        let own = p.id.author == v.device;
        let n = files.iter().filter(|f| f.seeding).count();
        let total = files
            .iter()
            .fold(0_u64, |acc, f| acc.saturating_add(f.sent));
        let (title, color) = if n == 0 {
            (tr("Envio parado"), tones().sub)
        } else if n < p.count() {
            (tr("Envio parcial"), BLUE)
        } else if p.seeds() == 1 {
            (tr("Último seed"), GOLD)
        } else {
            (tr("Você é seed"), GREEN)
        };
        let by = if own {
            tr("Publicado por você").to_owned()
        } else {
            interpolate("Baixado de {}", &[&publication_author(v, p)])
        };
        // Stop changes availability, never how many copies the user kept.
        let (copies, bytes) = if own {
            (p.count(), p.size)
        } else {
            files
                .iter()
                .filter(|f| {
                    f.download
                        .as_ref()
                        .is_some_and(|d| d.status == Status::Complete)
                })
                .fold((0, 0_u64), |(count, size), f| {
                    (count + 1, size.saturating_add(f.size))
                })
        };
        let mut sub = format!("{by}  ·  {}  ·  {}", file_count(copies), size(bytes));
        if n > 0 && n < p.count() {
            sub.push_str("  ·  ");
            sub.push_str(&interpolate("Enviando {} de {}", &[&n, &p.count()]));
        }
        if total > 0 {
            sub.push_str(&format!("  ·  ↑ {}", size(total)));
        }
        bg(ui, outer, 14, glass(tones().field, 112));
        border(ui, outer, 14, rim());
        let r = outer.shrink2(vec2(15., 13.));
        let (x, y, w, end) = (r.left(), r.top(), r.width(), r.right());
        let body = rect(x, y, w - 165., 47.);
        file_row(ui, body, &p.title, &sub);
        let hit = action(ui, body, format!("pkg-details-{i}"));
        hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{} · {sub}", p.title)));
        if tip(hit, &format!("{} · {sub}", p.title)).clicked() {
            self.open_publication(p, false);
        }
        tag(ui, rect(end - 157., y, 157., 47.), title, color);
        let bottom = r.bottom() - 36.;
        if button(
            ui,
            rect(x, bottom, 134., 36.),
            &format!("pkg-manage-{i}"),
            ic::FILES,
            tr("Arquivos"),
            Btn::Soft,
        ) {
            self.manage_files(p, true);
        }
        if icon_btn(
            ui,
            rect(x + 143., bottom, 35., 36.),
            &format!("pkg-network-{i}"),
            ic::USERS_THREE,
            tr("Fontes"),
            tones().sub,
        ) {
            self.open_publication(p, true);
        }
        if own {
            if icon_btn(
                ui,
                rect(x + 184., bottom, 35., 36.),
                &format!("pkg-edit-{i}"),
                ic::PENCIL_SIMPLE,
                tr("Editar detalhes"),
                tones().sub,
            ) {
                self.edit_package(v, p);
            }
            if button(
                ui,
                rect(end - 322., bottom, 143., 36.),
                &format!("pkg-withdraw-{i}"),
                "",
                if p.id.is_private() {
                    tr("Retirar envio")
                } else {
                    tr("Retirar do hub")
                },
                Btn::Ghost,
            ) {
                self.confirm_package(p.id, Confirm::Withdraw);
            }
        }
        let sharing = n > 0;
        if button(
            ui,
            rect(end - 170., bottom, 170., 36.),
            &format!("pkg-share-{i}"),
            if sharing { ic::STOP } else { ic::UPLOAD_SIMPLE },
            if sharing {
                tr("Stop · Parar envio")
            } else {
                tr("Voltar a enviar")
            },
            if sharing { Btn::Sub } else { Btn::Main },
        ) {
            if sharing {
                self.confirm_package(p.id, Confirm::Stop);
            } else {
                self.send(
                    ctrl,
                    Request::Group {
                        id: p.id,
                        action: GroupAction::Seed(true),
                    },
                    Tab::Mine,
                    None,
                );
            }
        }
        describe_row(
            ui,
            i,
            &[
                "pkg-manage",
                "pkg-network",
                "pkg-edit",
                "pkg-withdraw",
                "pkg-share",
            ],
            &p.title,
        );
    }
}
