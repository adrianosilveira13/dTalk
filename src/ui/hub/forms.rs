use super::*;
use crate::platform::peers;
use peer_rooms::hub::{Selection, free_space};
use std::thread::{self, JoinHandle};

type Pick<T> = JoinHandle<Result<Option<T>>>;
pub(in crate::ui) struct Picker<T> {
    selected: Option<T>,
    pending: Option<Pick<T>>,
    error: Option<&'static str>,
}
impl<T: Send + 'static> Picker<T> {
    fn start(&mut self, work: impl FnOnce() -> Result<Option<T>> + Send + 'static) {
        if self.pending.is_some() {
            return;
        }
        self.error = None;
        match thread::Builder::new()
            .name("manga-hub-picker".into())
            .spawn(work)
        {
            Ok(job) => self.pending = Some(job),
            Err(_) => {
                self.error = Some(tr(
                    "Não foi possível abrir o seletor de arquivos do sistema.",
                ))
            }
        }
    }
    fn poll(&mut self, ui: &Ui) {
        if self.pending.as_ref().is_some_and(|p| p.is_finished()) {
            match self.pending.take().unwrap().join() {
                Ok(Ok(Some(value))) => self.selected = Some(value),
                Ok(Ok(None)) => (),
                Ok(Err(err)) => self.error = Some(error(&err.to_string())),
                Err(_) => {
                    self.error = Some(tr(
                        "Não foi possível abrir o seletor de arquivos do sistema.",
                    ))
                }
            }
        } else if self.pending.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(45));
        }
    }
}
impl<T> Default for Picker<T> {
    fn default() -> Self {
        Self {
            selected: None,
            pending: None,
            error: None,
        }
    }
}

type Destination = Picker<(PathBuf, u64)>;
pub(in crate::ui) enum Form {
    Publish(Picker<Selection>),
    Download {
        id: FileId,
        wait: bool,
        picker: Destination,
        seed: bool,
    },
    Sources(FileId),
    Cancel(FileId),
    Stop(FileId),
    Withdraw(FileId),
    Forget(FileId),
}

fn suggested_directory() -> Option<PathBuf> {
    let home = std::env::home_dir()?;
    #[cfg(target_os = "linux")]
    {
        let config =
            std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
        if let Ok(text) = std::fs::read_to_string(config.join("user-dirs.dirs"))
            && let Some(raw) = text
                .lines()
                .find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR="))
        {
            let path = raw.trim().trim_matches('"');
            let dir = path
                .strip_prefix("$HOME/")
                .map_or_else(|| PathBuf::from(path), |s| home.join(s));
            if dir.is_absolute() && dir.is_dir() && dir != home {
                return Some(dir);
            }
        }
    }
    let path = home.join("Downloads");
    path.is_dir().then_some(path)
}
fn destination(path: PathBuf) -> Result<Option<(PathBuf, u64)>> {
    let n = free_space(&path)
        .map_err(|_| anyhow::anyhow!("Não foi possível conferir o espaço livre."))?;
    Ok(Some((path, n)))
}

impl Panel {
    fn file_picker(&self, picker: &mut Picker<Selection>) {
        #[cfg(debug_assertions)]
        let test = self.test.clone();
        picker.start(move || {
            #[cfg(debug_assertions)]
            if let Some(dir) = test {
                return Ok(Some(Selection::inspect(&dir.join("Manga-hub.zip"))?));
            }
            let Some(path) = peers::choose_hub_file()? else {
                return Ok(None);
            };
            Ok(Some(Selection::inspect(&path)?))
        });
    }
    pub(super) fn choose(&mut self) {
        let mut picker = Picker::default();
        self.file_picker(&mut picker);
        self.next = Some(Form::Publish(picker));
    }
    pub(super) fn download(&mut self, file: &File) {
        let mut picker = Destination::default();
        let default = self.folder.clone();
        #[cfg(debug_assertions)]
        let test = self.test.clone();
        picker.start(move || {
            #[cfg(debug_assertions)]
            if let Some(dir) = test {
                if let Some(default) = default {
                    return destination(default);
                }
                // Test the insufficient-space branch without filling a disk.
                return Ok(Some((dir, 0)));
            }
            match default.or_else(suggested_directory) {
                Some(path) => destination(path),
                None => Ok(None),
            }
        });
        self.next = Some(Form::Download {
            id: file.id,
            wait: !file.available,
            picker,
            seed: false,
        });
    }
}

impl Form {
    pub fn frame(&self) -> (&'static str, &'static str, f32, f32) {
        match self {
            Self::Publish(_) => ("hub-publish", tr("Disponibilizar no hub"), 517., 329.),
            Self::Download { wait, .. } => (
                "hub-download",
                if *wait {
                    tr("Entrar na fila")
                } else {
                    tr("Baixar arquivo")
                },
                526.,
                431.,
            ),
            Self::Sources(_) => ("hub-sources", tr("Detalhes do arquivo"), 566., 427.),
            Self::Cancel(_) => ("hub-cancel", tr("Cancelar download?"), 484., 277.),
            Self::Stop(_) => ("hub-stop", tr("Parar de enviar?"), 484., 310.),
            Self::Withdraw(_) => ("hub-withdraw", tr("Retirar do hub?"), 484., 277.),
            Self::Forget(_) => ("hub-forget", tr("Remover da lista?"), 484., 277.),
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        let Some(ctrl) = &app.mesh else { return true };
        let v = ctrl.view();
        let panel = &mut app.hub;
        let id = match self {
            Self::Publish(picker) => return publish(ui, r, &v, ctrl, panel, picker),
            Self::Download { id, .. }
            | Self::Sources(id)
            | Self::Stop(id)
            | Self::Cancel(id)
            | Self::Withdraw(id)
            | Self::Forget(id) => *id,
        };
        let Some(f) = v.hub.file(id) else {
            panel.notice = Some((tr("Este anúncio já não está disponível."), true));
            return true;
        };
        let close = match self {
            Self::Sources(_) => sources(ui, r, &v, panel, f),
            Self::Download {
                wait, picker, seed, ..
            } => {
                *wait = !f.available;
                download(ui, r, &v, ctrl, panel, f, picker, seed)
            }
            _ => self.confirm(ui, r, &v, ctrl, panel, f),
        };
        if let Some(form) = panel.next.take() {
            app.dialog = Some(Dialog::Hub(Box::new(form)));
            return true;
        }
        close
    }

    fn confirm(
        &self,
        ui: &Ui,
        r: Rect,
        v: &View,
        ctrl: &Controller,
        panel: &mut Panel,
        f: &File,
    ) -> bool {
        let id = f.id;
        let mut extra = false;
        let mut counts_row = false;
        let (caption, info, symbol, color, back, cta, action, tab) = match self {
            Self::Cancel(_) => {
                let Some(d) = &f.download else { return true };
                if d.status == Status::Complete {
                    return true;
                }
                extra = d.status == Status::Downloading;
                (
                    tr("As partes recebidas deste arquivo serão descartadas."),
                    if d.status == Status::Waiting {
                        tr("Escolha Voltar para continuar na fila.")
                    } else {
                        tr("Se quiser manter o progresso, deixe o download pausado.")
                    },
                    ic::PAUSE_CIRCLE,
                    accent_ink(),
                    tr("Voltar"),
                    tr("Cancelar download"),
                    Request::Cancel(id),
                    Tab::Downloads,
                )
            }
            Self::Stop(_) => {
                if !f.seeding {
                    return true;
                }
                counts_row = true;
                let last = f.seeds() <= 1;
                (
                    tr("Sua cópia permanece neste computador."),
                    if last {
                        tr(
                            "Você é o último seed. Quem precisar de partes que faltam terá de esperar outra fonte. O anúncio ficará no hub.",
                        )
                    } else {
                        tr("Os outros seeds continuarão oferecendo o arquivo aos membros.")
                    },
                    if last { ic::WARNING_CIRCLE } else { ic::USERS },
                    if last { GOLD } else { accent_ink() },
                    tr("Continuar enviando"),
                    tr("Parar de enviar"),
                    Request::Seed { id, enabled: false },
                    Tab::Mine,
                )
            }
            Self::Withdraw(_) => {
                if id.author != v.device {
                    return true;
                }
                (
                    tr("Os membros deste servidor deixarão de ver o anúncio."),
                    tr(
                        "Esta ação encerra o envio. As cópias que você e outras pessoas já salvaram continuam nos respectivos dispositivos.",
                    ),
                    ic::INFO,
                    accent_ink(),
                    tr("Cancelar"),
                    tr("Retirar do hub"),
                    Request::Withdraw(id),
                    Tab::Mine,
                )
            }
            Self::Forget(_) => (
                tr("O arquivo baixado continuará na pasta escolhida."),
                tr(
                    "O Manga deixará de enviar esta cópia e removerá o download da lista. O anúncio continua no servidor.",
                ),
                ic::INFO,
                accent_ink(),
                tr("Cancelar"),
                tr("Remover da lista"),
                Request::Forget(id),
                Tab::Downloads,
            ),
            _ => return true,
        };
        subtitle(ui, r, caption);
        card(
            ui,
            r,
            &f.name,
            &format!("{}  ·  {}", size(f.size), v.info.name),
        );
        if counts_row {
            total(ui, r, f);
        }
        let y = r.bottom() - 40.;
        hint(
            ui,
            rect(r.left(), y - 87., r.width(), 67.),
            symbol,
            info,
            color,
        );
        if button(
            ui,
            rect(r.left(), y, if extra { 110. } else { 210. }, 40.),
            "hub-confirm-back",
            "",
            back,
            Btn::Ghost,
        ) {
            return true;
        }
        if extra
            && button(
                ui,
                rect(r.right() - 306., y, 113., 40.),
                "hub-confirm-pause",
                ic::PAUSE,
                tr("Pausar"),
                Btn::Sub,
            )
        {
            panel.send(ctrl, Request::Pause(id), tab, None);
            return true;
        }
        if button(
            ui,
            rect(r.right() - 182., y, 182., 40.),
            "hub-confirm",
            "",
            cta,
            Btn::Danger,
        ) {
            panel.send(ctrl, action, tab, None);
            return true;
        }
        false
    }
}

fn subtitle(ui: &Ui, r: Rect, text: &str) {
    caption(
        ui,
        rect(r.left(), r.top() + 36., r.width(), 24.),
        text,
        13.5,
        tones().sub,
    );
}
fn card(ui: &Ui, r: Rect, name: &str, sub: &str) {
    let area = rect(r.left(), r.top() + 70., r.width(), 64.);
    bg(ui, area, 11, glass(tones().base, 157));
    border(ui, area, 11, rim());
    file_row(ui, area.shrink2(vec2(12., 9.)), name, sub);
    tip(
        ui.interact(area, ui.scope_id().with("hub-file-card"), Sense::hover()),
        name,
    );
}
fn total(ui: &Ui, r: Rect, f: &File) {
    let (seeds, peers) = totals(f);
    let y = r.top() + 155.;
    glyph(ui, pos2(r.left() + 8., y), ic::ARROW_UP, 16., GREEN);
    strong(ui, pos2(r.left() + 21., y), &seeds, 13., GREEN);
    glyph(ui, pos2(r.left() + 105., y), ic::ARROW_DOWN, 16., BLUE);
    strong(ui, pos2(r.left() + 119., y), &peers, 13., BLUE);
}

fn publish(
    ui: &mut Ui,
    r: Rect,
    v: &View,
    ctrl: &Controller,
    panel: &mut Panel,
    picker: &mut Picker<Selection>,
) -> bool {
    picker.poll(ui);
    let x = r.left();
    let y = r.top();
    subtitle(
        ui,
        r,
        tr("Confira o arquivo e o servidor antes de publicar."),
    );
    let submit = picker.pending.is_none() && picker.selected.is_some();
    if let Some(file) = &picker.selected {
        card(ui, r, file.name(), &size(file.size()));
    } else {
        card(
            ui,
            r,
            if picker.pending.is_some() {
                tr("Escolhendo arquivo…")
            } else {
                tr("Escolher arquivo")
            },
            tr("P2P · Sem limite de tamanho"),
        );
    }
    glyph(
        ui,
        pos2(x + 15., y + 172.),
        ic::USERS_THREE,
        26.,
        accent_ink(),
    );
    strong(
        ui,
        pos2(x + 42., y + 161.),
        &fit(ui, &v.info.name, r.width() - 46., BOLD, 15.),
        15.,
        tones().fg,
    );
    caption(
        ui,
        rect(x + 42., y + 171., r.width() - 42., 23.),
        tr("Membros com acesso poderão ver o nome e baixar o arquivo."),
        13.,
        tones().sub,
    );
    let notice = picker.error.unwrap_or_else(|| tr(
        "Você será o primeiro seed. Mantenha o Manga aberto e o arquivo no mesmo lugar até alguém concluir o download.",
    ));
    hint(
        ui,
        rect(x, y + 207., r.width(), 65.),
        ic::UPLOAD_SIMPLE,
        notice,
        if picker.error.is_some() {
            GOLD
        } else {
            accent_ink()
        },
    );
    let bottom = r.bottom() - 40.;
    if picker.pending.is_none()
        && button(
            ui,
            rect(x, bottom, 161., 40.),
            "hub-pick",
            "",
            if submit {
                tr("Trocar arquivo")
            } else {
                tr("Escolher arquivo")
            },
            Btn::Ghost,
        )
    {
        panel.file_picker(picker);
        return false;
    }
    if button(
        ui,
        rect(r.right() - 305., bottom, 113., 40.),
        "hub-publish-back",
        "",
        tr("Cancelar"),
        Btn::Sub,
    ) {
        return true;
    }
    let mut child = ui.new_child(UiBuilder::new().id_salt("hub-commit"));
    if !submit {
        child.disable();
    }
    if button(
        &child,
        rect(r.right() - 181., bottom, 181., 40.),
        "hub-publish",
        ic::UPLOAD_SIMPLE,
        tr("Disponibilizar"),
        Btn::Main,
    ) && submit
    {
        panel.send(
            ctrl,
            Request::Publish(picker.selected.take().unwrap()),
            Tab::Mine,
            None,
        );
        return true;
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn download(
    ui: &mut Ui,
    r: Rect,
    v: &View,
    ctrl: &Controller,
    panel: &mut Panel,
    f: &File,
    picker: &mut Destination,
    seed: &mut bool,
) -> bool {
    if f.download.is_some() {
        panel.track(f.id);
        return true;
    }
    picker.poll(ui);
    let x = r.left();
    let y = r.top();
    subtitle(
        ui,
        r,
        &format!(
            "{}  ·  {}",
            v.info.name,
            interpolate("Compartilhado por {}", &[&author(v, f)])
        ),
    );
    card(ui, r, &f.name, &size(f.size));
    total(ui, r, f);
    let title = tr("Salvar em");
    strong(ui, pos2(x, y + 187.), title, 13., tones().fg);
    let dest = rect(x, y + 201., r.width(), 57.);
    bg(ui, dest, 10, glass(tones().field, 159));
    border(ui, dest, 10, rim());
    glyph(
        ui,
        pos2(x + 22., dest.center().y),
        ic::FOLDER,
        24.,
        accent_ink(),
    );
    let insufficient = picker.selected.as_ref().is_some_and(|(_, n)| *n < f.size);
    let change = rect(r.right() - 156., dest.top() + 11., 145., 35.);
    if let Some((dir, free)) = &picker.selected {
        let available = interpolate("{} livres", &[&size(*free)]);
        let area = rect(x + 45., dest.top() + 4., change.left() - x - 57., 25.);
        let folder = display_path(dir);
        caption(ui, area, &folder, 13.5, tones().fg);
        label(
            ui,
            pos2(area.left(), dest.bottom() - 16.),
            &available,
            12.5,
            if insufficient { CORAL } else { tones().sub },
        );
    } else {
        label(
            ui,
            pos2(x + 44., dest.center().y),
            if picker.pending.is_some() {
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
        change,
        "hub-folder",
        ic::FOLDER_OPEN,
        tr("Trocar pasta"),
        Btn::Sub,
    ) {
        #[cfg(debug_assertions)]
        let test = panel.test.clone();
        picker.start(move || {
            #[cfg(debug_assertions)]
            if let Some(path) = test {
                let path = path.join("Disk");
                std::fs::create_dir_all(&path)?;
                return destination(path);
            }
            let Some(dir) = peers::choose_download_directory()? else {
                return Ok(None);
            };
            destination(dir)
        });
    }
    let info = if let Some(error) = picker.error {
        Some(error.to_owned())
    } else if insufficient {
        Some(interpolate(
            "O arquivo de {} não cabe neste disco. Troque a pasta para continuar.",
            &[&size(f.size)],
        ))
    } else if !f.available {
        Some(
            tr("O Manga tentará baixar as partes que faltam assim que surgir uma fonte.")
                .to_owned(),
        )
    } else {
        None
    };
    if let Some(warning) = info {
        hint(
            ui,
            rect(x, y + 266., r.width(), 44.),
            if insufficient {
                ic::WARNING_CIRCLE
            } else {
                ic::CLOCK_COUNTDOWN
            },
            &warning,
            GOLD,
        );
    }
    let check = rect(x, y + 316., r.width(), 42.);
    let a = action(ui, check, "hub-seed-after");
    let title = tr("Continuar enviando depois de baixar");
    if a.clicked() {
        *seed = !*seed;
    }
    a.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *seed, title));
    let box_r = rect(x + 1., check.top() + 2., 19., 19.);
    bg(
        ui,
        box_r,
        5,
        if *seed { accent_fill() } else { tones().base },
    );
    border(
        ui,
        box_r,
        5,
        if a.hovered() || a.has_focus() || *seed {
            accent_ink()
        } else {
            tones().muted
        },
    );
    if *seed {
        glyph(ui, box_r.center(), ic::CHECK, 16., Color32::WHITE);
    }
    strong(
        ui,
        pos2(x + 31., check.top() + 11.),
        &fit(ui, title, check.width() - 31., BOLD, 13.5),
        13.5,
        tones().fg,
    );
    caption(
        ui,
        rect(x + 31., check.top() + 19., r.width() - 31., 22.),
        tr("Como seed, você oferece a cópia completa aos membros deste servidor."),
        12.,
        tones().sub,
    );
    caption(
        ui,
        rect(x, y + 359., r.width(), 20.),
        tr("Durante o download, você pode enviar as partes já recebidas."),
        12.,
        tones().sub,
    );
    let bottom = r.bottom() - 39.;
    if button(
        ui,
        rect(x, bottom, 117., 39.),
        "hub-download-back",
        "",
        tr("Cancelar"),
        Btn::Ghost,
    ) {
        return true;
    }
    let ready = picker.pending.is_none()
        && picker.selected.is_some()
        && !insufficient
        && picker.error.is_none();
    let mut child = ui.new_child(UiBuilder::new().id_salt("hub-begin"));
    if !ready {
        child.disable();
    }
    let title = if f.available {
        tr("Iniciar download")
    } else {
        tr("Entrar na fila")
    };
    if button(
        &child,
        rect(r.right() - 212., bottom, 212., 39.),
        "hub-start",
        ic::DOWNLOAD_SIMPLE,
        title,
        Btn::Main,
    ) && ready
    {
        let (dir, _) = picker.selected.take().unwrap();
        panel.folder = Some(dir.clone());
        panel.selected = Some(f.id);
        panel.send(
            ctrl,
            Request::Download {
                id: f.id,
                directory: dir,
                seed: *seed,
            },
            Tab::Downloads,
            None,
        );
        return true;
    }
    false
}

fn sources(ui: &mut Ui, r: Rect, v: &View, panel: &mut Panel, f: &File) -> bool {
    let x = r.left();
    let y = r.top();
    subtitle(
        ui,
        r,
        &interpolate("Publicado por {} em {}", &[&author(v, f), &v.info.name]),
    );
    card(ui, r, &f.name, &size(f.size));
    let half = (r.width() - 12.) / 2.;
    for (i, seed) in [true, false].into_iter().enumerate() {
        let box_r = rect(x + (half + 12.) * i as f32, y + 145., half, 153.);
        bg(ui, box_r, 12, glass(tones().field, 103));
        border(ui, box_r, 12, rim());
        let x = box_r.left() + 12.;
        let color = if seed { GREEN } else { BLUE };
        let title = if seed {
            format!("Seeds · {}", f.seeds())
        } else {
            format!("Peers · {}", f.peers())
        };
        let desc = if seed {
            tr("Cópias completas")
        } else {
            tr("Cópias parciais")
        };
        glyph(
            ui,
            pos2(x + 7., box_r.top() + 19.),
            if seed { ic::ARROW_UP } else { ic::ARROW_DOWN },
            17.,
            color,
        );
        strong(ui, pos2(x + 22., box_r.top() + 19.), &title, 14., color);
        label(ui, pos2(x, box_r.top() + 39.), desc, 12., tones().sub);
        let list = box_r.shrink2(vec2(11., 9.)).with_min_y(box_r.top() + 54.);
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(("hub-providers", i))
                .max_rect(list),
        );
        child.shrink_clip_rect(list);
        if (if seed { f.seeds() } else { f.peers() }) == 0 {
            let empty = if seed {
                tr("Nenhuma cópia completa online.")
            } else {
                tr("Ninguém baixando agora.")
            };
            paragraph(
                &child,
                list.with_min_y(list.top() + 9.),
                empty,
                13.,
                tones().sub,
            );
        } else {
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(&mut child, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    for src in f.sources.iter().filter(|s| s.complete == seed) {
                        let (row, _) =
                            ui.allocate_exact_size(vec2(list.width() - 4., 32.), Sense::hover());
                        let cy = row.center().y;
                        let name =
                            source_name(v, src.device).unwrap_or(if src.device == f.id.author {
                                &f.author_name
                            } else {
                                tr("Membro")
                            });
                        let picture = v
                            .roster
                            .iter()
                            .find(|m| m.device == src.device)
                            .map_or(v.info.profile.avatar, |m| m.profile.avatar);
                        avatar(ui, pos2(row.left() + 13., cy), 25., picture);
                        let label = if src.device == v.device {
                            format!("{name} ({})", tr("você"))
                        } else {
                            name.to_owned()
                        };
                        strong(
                            ui,
                            pos2(row.left() + 33., cy),
                            &fit(
                                ui,
                                &label,
                                row.width() - if seed { 99. } else { 134. },
                                BOLD,
                                13.,
                            ),
                            13.,
                            tones().fg,
                        );
                        let fraction = if seed {
                            1.
                        } else if f.size == 0 {
                            0.
                        } else {
                            ratio(src.bytes, f.size)
                        };
                        let right = row.right() - 4.;
                        if seed {
                            glyph(ui, pos2(right - 49., cy), ic::CHECK_CIRCLE, 15., color);
                        } else {
                            meter(ui, rect(right - 93., cy - 2.5, 52., 5.), fraction, color);
                        }
                        text(
                            ui,
                            pos2(right, cy),
                            Align2::RIGHT_CENTER,
                            &format!("{:.0}%", 100. * fraction),
                            BOLD,
                            12.,
                            color,
                        );
                    }
                });
        }
    }
    let own = v.device == f.id.author;
    let line = if f.seeds() > 0 {
        tr("O download pode continuar com outros membros se quem publicou sair.")
    } else if f.available {
        tr("Juntos, os peers online oferecem todas as partes deste arquivo.")
    } else if own {
        tr("Para voltar a disponibilizar sua cópia, abra Meus envios.")
    } else if f.download.is_some() {
        tr("Ainda faltam partes. O Manga aguarda o retorno de uma fonte.")
    } else {
        tr(
            "Faltam partes do arquivo entre os peers online. Entre na fila para continuar quando uma fonte voltar.",
        )
    };
    hint(
        ui,
        rect(x, y + 311., r.width(), 58.),
        if f.available {
            ic::SHARE_NETWORK
        } else {
            ic::CLOCK
        },
        line,
        if f.available { accent_ink() } else { GOLD },
    );
    let bottom = r.bottom() - 39.;
    if button(
        ui,
        rect(x, bottom, 110., 39.),
        "hub-back",
        "",
        tr("Voltar"),
        Btn::Ghost,
    ) {
        return true;
    }
    let title = if own {
        tr("Meus envios")
    } else if f.download.is_some() {
        tr("Ver transferência")
    } else if f.available {
        tr("Baixar arquivo")
    } else {
        tr("Entrar na fila")
    };
    if button(
        ui,
        rect(r.right() - 208., bottom, 208., 39.),
        "hub-next",
        if own {
            ic::UPLOAD_SIMPLE
        } else {
            ic::DOWNLOAD_SIMPLE
        },
        title,
        Btn::Main,
    ) {
        if own {
            panel.tab = Tab::Mine;
        } else if f.download.is_some() {
            panel.track(f.id);
        } else {
            panel.download(f);
        }
        return true;
    }
    false
}

#[cfg(debug_assertions)]
impl Form {
    pub fn record(&self, state: &mut serde_json::Value) {
        state["hubModal"] = self.frame().0.into();
        if let Self::Download { picker, seed, .. } = self {
            state["hubConsent"] = (*seed).into();
            state["hubHasSpace"] = picker.selected.as_ref().is_some_and(|(_, n)| *n > 0).into();
        }
    }
}
