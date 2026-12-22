use super::*;

pub(super) fn details(
    ui: &mut Ui,
    r: Rect,
    v: &View,
    panel: &mut Panel,
    p: &Publication,
    sources: bool,
) -> bool {
    let files = p.files(&v.hub);
    let (x, y, w, end, bottom) = (r.left(), r.top(), r.width(), r.right(), r.bottom() - 39.);
    package_header(ui, r, p, v);
    let Some(meta) = &p.details else { return true };
    let counts = {
        let (seed, peer) = source_counts(p.seeds(), p.peers());
        format!("↑ {seed}     ↓ {peer}")
    };
    if sources {
        strong(ui, pos2(x, y + 136.), &counts, 14., tones().fg);
        if button(
            ui,
            rect(end - 172., y + 119., 172., 34.),
            "pkg-view-files",
            ic::FILES,
            tr("Ver arquivos"),
            Btn::Soft,
        ) {
            panel.open_publication(p, false);
            return true;
        }
        let area = r.with_min_y(y + 166.).with_max_y(bottom - 86.);
        bg(ui, area, 11, glass(tones().field, 94));
        if p.sources.is_empty() {
            middle(ui, area.center(), tr("Aguardando fonte"), NORMAL, 14., GOLD);
        }
        rows(
            ui,
            area.shrink(8.),
            "pkg-peer-list",
            51.,
            p.sources.len(),
            |ui, row, i| {
                let s = &p.sources[i];
                let name = source_name(v, s.device).unwrap_or(if s.device == p.id.author {
                    &p.author_name
                } else {
                    tr("Membro")
                });
                let profile = v
                    .roster
                    .iter()
                    .find(|m| m.device == s.device)
                    .map_or(v.info.profile.avatar, |m| m.profile.avatar);
                let label = if s.device == v.device {
                    format!("{name} ({})", tr("você"))
                } else {
                    name.to_owned()
                };
                avatar(ui, pos2(row.left() + 22., row.center().y), 32., profile);
                let complete = files
                    .iter()
                    .filter(|f| {
                        f.sources
                            .iter()
                            .any(|src| src.device == s.device && src.complete)
                    })
                    .count();
                let color = if s.complete { GREEN } else { BLUE };
                let symbol = if s.complete { "Seed" } else { "Peer" };
                strong(
                    ui,
                    pos2(row.left() + 48., row.center().y - 9.),
                    &fit(ui, &label, row.width() - 330., BOLD, 14.),
                    14.,
                    tones().fg,
                );
                caption(
                    ui,
                    rect(
                        row.left() + 48.,
                        row.center().y + 1.,
                        row.width() - 325.,
                        19.,
                    ),
                    &format!("{complete} / {}  ·  {}", p.count(), size(s.bytes)),
                    12.,
                    tones().sub,
                );
                tag(
                    ui,
                    rect(row.right() - 260., row.top(), 74., row.height()),
                    symbol,
                    color,
                );
                let pct = if s.complete {
                    1.
                } else if p.size == 0 {
                    0.
                } else {
                    ratio(s.bytes, p.size)
                };
                meter(
                    ui,
                    rect(row.right() - 173., row.center().y - 3., 106., 6.),
                    pct,
                    color,
                );
                text(
                    ui,
                    row.right_center() - vec2(7., 0.),
                    Align2::RIGHT_CENTER,
                    &format!("{:.0}%", pct * 100.),
                    BOLD,
                    12.5,
                    color,
                );
            },
        );
        hint(
            ui,
            rect(x, bottom - 74., w, 60.),
            ic::USERS_THREE,
            if p.seeds() == 0 && p.complete() {
                tr("Os peers oferecem todas as partes, mesmo sem um seed completo.")
            } else {
                tr("Seeds oferecem tudo. Peers podem completar um pacote juntos.")
            },
            accent_ink(),
        );
    } else {
        let badges = format!(
            "{}  ·  {}  {}",
            category_name(meta.category),
            catalog::stamp(p.published_ms),
            meta.tags
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| format!("  #{s}"))
                .collect::<String>()
        );
        caption(ui, rect(x, y + 119., w, 24.), &badges, 13., accent_ink());
        description(ui, rect(x, y + 152., w, 66.), &meta.description);
        strong(ui, pos2(x, y + 245.), tr("Arquivos"), 14., tones().fg);
        if button(
            ui,
            rect(end - 225., y + 228., 225., 34.),
            "pkg-view-sources",
            ic::USERS_THREE,
            &counts,
            Btn::Soft,
        ) {
            panel.open_publication(p, true);
            return true;
        }
        let items = files
            .iter()
            .map(|f| (f.name.as_str(), f.size, Some(coverage(f))))
            .collect::<Vec<_>>();
        item_list(ui, r.with_min_y(y + 272.).with_max_y(bottom - 15.), &items);
    }
    if button(
        ui,
        rect(x, bottom, 108., 39.),
        "pkg-back",
        "",
        tr("Voltar"),
        Btn::Ghost,
    ) {
        return true;
    }
    let own = p.id.author == v.device;
    let active = files.iter().any(|f| f.download.is_some());
    let done = files.iter().all(|f| {
        f.download
            .as_ref()
            .is_some_and(|d| d.status == Status::Complete)
    });
    if own
        && button(
            ui,
            rect(end - 397., bottom, 175., 39.),
            "pkg-edit",
            ic::PENCIL_SIMPLE,
            tr("Editar detalhes"),
            Btn::Sub,
        )
    {
        panel.edit_package(v, p);
        return true;
    }
    if !own
        && active
        && !done
        && button(
            ui,
            rect(end - 397., bottom, 175., 39.),
            "pkg-to-queue",
            ic::LIST_BULLETS,
            tr("Ver na fila"),
            Btn::Sub,
        )
    {
        panel.track(p.id);
        return true;
    }
    let label = if own {
        tr("Meus envios")
    } else if done {
        tr("Ver transferência")
    } else {
        tr("Escolher arquivos")
    };
    if button(
        ui,
        rect(end - 211., bottom, 211., 39.),
        "pkg-main",
        if own {
            ic::UPLOAD_SIMPLE
        } else {
            ic::DOWNLOAD_SIMPLE
        },
        label,
        Btn::Main,
    ) {
        if own {
            panel.tab = Tab::Mine;
            panel.selected = Some(p.id);
        } else if done {
            panel.track(p.id);
        } else {
            panel.choose_package(p, files);
        }
        return true;
    }
    false
}

pub(super) fn files(
    ui: &mut Ui,
    r: Rect,
    v: &View,
    ctrl: &Controller,
    panel: &mut Panel,
    p: &Publication,
    uploads: bool,
) -> bool {
    let all = p.files(&v.hub);
    let owned = p.id.author == v.device;
    let files = all
        .iter()
        .filter(|f| owned || f.download.is_some())
        .collect::<Vec<_>>();
    if files.is_empty() {
        return true;
    }
    let (x, y, w, end, bottom) = (r.left(), r.top(), r.width(), r.right(), r.bottom() - 39.);
    package_header(ui, r, p, v);
    let info = if uploads {
        tr("Stop interrompe o envio de um arquivo até você reativá-lo. A cópia local é mantida.")
    } else {
        tr("Use a bandeira para baixar primeiro. Arquivos verificados viram seed automaticamente.")
    };
    caption(ui, rect(x, y + 116., w, 25.), info, 13., tones().sub);
    let body = r.with_min_y(y + 150.).with_max_y(bottom - 15.);
    bg(ui, body, 11, glass(tones().field, 72));
    rows(
        ui,
        body.shrink(7.),
        ("pkg-queue", p.id, uploads),
        63.,
        files.len(),
        |ui, row, i| {
            let f = files[i];
            let id = f.id;
            let item = row.shrink2(vec2(5., 5.));
            let (left, right, y) = (item.left(), item.right(), item.center().y);
            let d = f.download.as_ref();
            let full = owned || d.is_some_and(|t| t.status == Status::Complete);
            let name = rect(left, y - 23., item.width() - 312., 21.);
            caption(ui, name, &f.name, 13.5, tones().fg);
            let (label, color) = if uploads || full {
                if f.seeding {
                    if f.seeds() == 1 {
                        (tr("Último seed"), GOLD)
                    } else {
                        (tr("Enviando"), GREEN)
                    }
                } else if !full && d.is_some_and(|d| d.seed_after) {
                    status(d.unwrap().status)
                } else {
                    (tr("Envio parado"), tones().sub)
                }
            } else {
                status(d.unwrap().status)
            };
            tag(
                ui,
                rect(right - 304., item.top(), 119., item.height()),
                label,
                color,
            );
            if full || uploads {
                let mut sub = if let Some(err) = &f.error {
                    error(err).to_owned()
                } else {
                    format!(
                        "{}  ·  ↑ {}  ·  {}",
                        size(f.size),
                        size(f.sent),
                        totals(f).0
                    )
                };
                if let Some(t) = d {
                    sub.push_str(&format!("  ·  {}", display_path(&t.path)));
                }
                caption(ui, name.translate(vec2(0., 24.)), &sub, 12., tones().sub);
                if let Some(t) = d
                    && full
                    && icon_btn(
                        ui,
                        square(pos2(right - 160., y), 31.),
                        &format!("pkg-open-{i}"),
                        ic::FOLDER_OPEN,
                        tr("Abrir pasta"),
                        tones().sub,
                    )
                    && let Some(dir) = t.path.parent()
                    && platform::show_folder(dir).is_err()
                {
                    panel.notice = Some((tr("Não foi possível abrir a pasta."), true));
                }
                let on = f.seeding || (!full && d.is_some_and(|d| d.seed_after));
                let (symbol, title) = if on {
                    (ic::STOP, tr("Stop · Parar envio"))
                } else {
                    (ic::UPLOAD_SIMPLE, tr("Voltar a enviar"))
                };
                if button(
                    ui,
                    rect(right - 139., y - 17., 139., 34.),
                    &format!("pkg-seed-file-{i}"),
                    symbol,
                    title,
                    if on { Btn::Sub } else { Btn::Soft },
                ) {
                    if on && f.seeding && f.seeds() <= 1 {
                        panel.next = Some(Form::Stop(id));
                    } else {
                        panel.send(ctrl, Request::Seed { id, enabled: !on }, panel.tab, None);
                    }
                }
            } else if let Some(task) = d {
                let detail = format!(
                    "{} / {}   ·   {}/s",
                    size(task.received),
                    size(f.size),
                    size(task.speed)
                );
                caption(
                    ui,
                    rect(left, y - 1., name.width(), 17.),
                    &detail,
                    12.,
                    tones().sub,
                );
                meter(
                    ui,
                    rect(left, y + 20., name.width(), 4.),
                    if f.size == 0 {
                        0.
                    } else {
                        ratio(task.received, f.size)
                    },
                    color,
                );
                if icon_btn(
                    ui,
                    square(pos2(right - 145., y), 33.),
                    &format!("pkg-priority-{i}"),
                    if task.priority {
                        egui_phosphor::fill::FLAG
                    } else {
                        ic::FLAG
                    },
                    if task.priority {
                        tr("Remover prioridade")
                    } else {
                        tr("Baixar primeiro")
                    },
                    if task.priority { GOLD } else { tones().sub },
                ) {
                    panel.send(
                        ctrl,
                        Request::Priority {
                            id,
                            enabled: !task.priority,
                        },
                        Tab::Downloads,
                        None,
                    );
                }
                let resume = matches!(task.status, Status::Paused | Status::Failed);
                if icon_btn(
                    ui,
                    square(pos2(right - 91., y), 33.),
                    &format!("pkg-file-pause-{i}"),
                    if resume { ic::PLAY } else { ic::PAUSE },
                    if resume { tr("Retomar") } else { tr("Pausar") },
                    accent_ink(),
                ) {
                    panel.send(
                        ctrl,
                        if resume {
                            Request::Resume(id)
                        } else {
                            Request::Pause(id)
                        },
                        Tab::Downloads,
                        None,
                    );
                }
                if icon_btn(
                    ui,
                    square(pos2(right - 33., y), 33.),
                    &format!("pkg-file-cancel-{i}"),
                    ic::X,
                    tr("Cancelar download"),
                    tones().sub,
                ) {
                    panel.next = Some(Form::Cancel(id));
                }
            }
            describe_row(
                ui,
                i,
                &[
                    "pkg-open",
                    "pkg-seed-file",
                    "pkg-priority",
                    "pkg-file-pause",
                    "pkg-file-cancel",
                ],
                &f.name,
            );
            line(ui, row.left_bottom(), row.right_bottom(), rim());
        },
    );
    if button(
        ui,
        rect(x, bottom, 112., 39.),
        "pkg-close",
        "",
        tr("Fechar"),
        Btn::Ghost,
    ) {
        return true;
    }
    if !owned
        && all.iter().any(|f| {
            f.download
                .as_ref()
                .is_none_or(|d| d.status != Status::Complete)
        })
        && button(
            ui,
            rect(end - 205., bottom, 205., 39.),
            "pkg-add-more",
            ic::PLUS,
            tr("Editar seleção"),
            Btn::Sub,
        )
    {
        panel.choose_package(p, all);
        return true;
    }
    false
}

pub(super) fn confirm(
    ui: &mut Ui,
    r: Rect,
    v: &View,
    ctrl: &Controller,
    panel: &mut Panel,
    p: &Publication,
    action: &Confirm,
) -> bool {
    let id = p.id;
    let (symbol, warning, cta, request, tab) = match action {
        Confirm::Stop => {
            let last = p.files(&v.hub).iter().any(|f| f.seeding && f.seeds() == 1);
            (
                ic::STOP,
                if last {
                    tr(
                        "Você é a última fonte completa de alguns arquivos. Outras pessoas poderão ter de esperar. Suas cópias serão mantidas.",
                    )
                } else {
                    tr(
                        "O anúncio continuará no catálogo. Suas cópias serão mantidas e só voltarão a ser enviadas quando você reativar o envio.",
                    )
                },
                tr("Stop · Parar envio"),
                Request::Group {
                    id,
                    action: GroupAction::Seed(false),
                },
                Tab::Mine,
            )
        }
        Confirm::Cancel => (
            ic::WARNING_CIRCLE,
            tr(
                "As partes dos arquivos incompletos serão descartadas. Os arquivos já verificados continuarão salvos e em envio, salvo se você deu Stop.",
            ),
            tr("Cancelar download"),
            Request::Group {
                id,
                action: GroupAction::Cancel,
            },
            Tab::Downloads,
        ),
        Confirm::Withdraw => {
            if id.author != v.device {
                return true;
            }
            (
                ic::WARNING_CIRCLE,
                if id.is_private() {
                    tr(
                        "O envio sairá desta conversa e os downloads incompletos serão cancelados. Todos manterão os arquivos já salvos.",
                    )
                } else {
                    tr(
                        "O anúncio sairá do servidor e os downloads incompletos serão cancelados. Todos manterão os arquivos já salvos.",
                    )
                },
                if id.is_private() {
                    tr("Retirar envio")
                } else {
                    tr("Retirar do hub")
                },
                Request::Withdraw(id),
                Tab::Mine,
            )
        }
        Confirm::Forget => (
            ic::INFO,
            tr(
                "O Manga deixará de enviar as cópias concluídas e removerá a seleção da lista. Seus arquivos ficarão no disco.",
            ),
            tr("Remover da lista"),
            Request::Group {
                id,
                action: GroupAction::Forget,
            },
            Tab::Downloads,
        ),
    };
    package_header(ui, r, p, v);
    hint(
        ui,
        rect(r.left(), r.top() + 124., r.width(), 98.),
        symbol,
        warning,
        GOLD,
    );
    let bottom = r.bottom() - 39.;
    if button(
        ui,
        rect(r.left(), bottom, 127., 39.),
        "pkg-no",
        "",
        tr("Voltar"),
        Btn::Ghost,
    ) {
        return true;
    }
    if button(
        ui,
        rect(r.right() - 207., bottom, 207., 39.),
        "pkg-yes",
        "",
        cta,
        if matches!(action, Confirm::Stop) {
            Btn::Main
        } else {
            Btn::Danger
        },
    ) {
        panel.send(ctrl, request, tab, None);
        return true;
    }
    false
}
