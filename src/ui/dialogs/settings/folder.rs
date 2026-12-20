use super::*;
use crate::platform::peers::{
    self, LocalVault,
    files::{Change, Policy, Report},
};
use std::{
    path::Path,
    thread::{self, JoinHandle},
};

enum Outcome {
    Selected(Option<PathBuf>),
    Moved(usize),
    Usage(Report, &'static str),
}

#[derive(Default)]
pub(in crate::ui) struct Folder {
    current: Option<Result<PathBuf, String>>,
    tab: usize,
    report: Option<Report>,
    confirm: bool,
    proposed: Option<PathBuf>,
    job: Option<JoinHandle<Result<Outcome>>>,
    status: Option<(String, Color32)>,
}

fn path_row(ui: &Ui, r: Rect, title: &str, path: &Path) {
    bg(ui, r, 10, tones().body);
    glyph(
        ui,
        r.left_top() + vec2(26., r.height() / 2.),
        ic::FOLDER_OPEN,
        23.,
        GOLD,
    );
    let x = r.left() + 49.;
    strong(ui, pos2(x, r.top() + 22.), title, 14., tones().fg);
    let full = path.to_string_lossy();
    label(
        ui,
        pos2(x, r.top() + 47.),
        &fit(ui, &full, r.width() - 65., NORMAL, 13.),
        13.,
        tones().sub,
    );
    ui.interact(r, ui.scope_id().with(title), Sense::hover())
        .on_hover_text(full.as_ref());
}

impl Folder {
    /// The location is shared across open servers. Resolve it on entry and
    /// explicit retry, not on every frame when a drive is disconnected.
    pub(in crate::ui) fn refresh(&mut self) {
        if self.job.is_none() {
            *self = Self::default();
        }
    }

    fn run(&mut self, task: impl FnOnce() -> Result<Outcome> + Send + 'static, status: &str) {
        self.status = Some((status.to_owned(), accent_ink()));
        match thread::Builder::new()
            .name("manga-storage".into())
            .spawn(task)
        {
            Ok(job) => self.job = Some(job),
            Err(_) => {
                self.status = Some((tr("Não foi possível iniciar a operação.").into(), CORAL))
            }
        }
    }

    fn poll(&mut self, ui: &Ui) {
        let Some(job) = &self.job else { return };
        if !job.is_finished() {
            ui.ctx().request_repaint_after(Duration::from_millis(80));
            return;
        }
        let result = self
            .job
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|_| Err(anyhow::anyhow!(tr("Falha ao acessar a pasta."))));
        self.status = match result {
            Ok(Outcome::Selected(chosen)) => {
                self.proposed = chosen.map(|p| p.join("Servidores"));
                None
            }
            Ok(Outcome::Moved(left)) => {
                self.report = None;
                self.current = None;
                self.proposed = None;
                Some(if left == 0 {
                    (
                        tr("Pasta alterada. Os dados foram conferidos e já estão em uso.").into(),
                        GREEN,
                    )
                } else {
                    (
                        interpolate(
                            "Pasta alterada. Alguns arquivos antigos ({left}) continuam na origem.",
                            &[&left],
                        ),
                        GOLD,
                    )
                })
            }
            Ok(Outcome::Usage(report, message)) => {
                self.report = Some(report);
                (!message.is_empty()).then_some((message.into(), GREEN))
            }
            Err(error) => Some((tr(&error.to_string()).to_owned(), CORAL)),
        };
    }

    pub(super) fn show(&mut self, ui: &mut Ui, r: Rect, root: &Path, qa: bool) {
        self.poll(ui);
        let vault = LocalVault(root.to_owned());
        let width = (r.width() - 12.) / 3.;
        for (tab, (id, title)) in [
            ("location", tr("Pasta")),
            ("cache", tr("Cache")),
            ("usage", tr("Por servidor")),
        ]
        .into_iter()
        .enumerate()
        {
            let tab_rect = rect(r.left() + tab as f32 * (width + 6.), r.top(), width, 35.);
            if button(
                ui,
                tab_rect,
                id,
                "",
                title,
                if self.tab == tab {
                    Btn::Soft
                } else {
                    Btn::Ghost
                },
            ) && self.job.is_none()
                && self.tab != tab
            {
                self.tab = tab;
                self.confirm = false;
                self.status = None;
                if tab != 0 {
                    self.inspect(vault.clone(), Change::Inspect, "");
                }
            }
        }
        let r = Rect::from_min_max(r.min + vec2(0., 50.), r.max);
        if self.tab != 0 {
            self.storage(ui, r, vault);
            return;
        }
        let (x, y, w) = (r.left(), r.top(), r.width());
        let current = match self
            .current
            .get_or_insert_with(|| vault.servers().map_err(|e| e.to_string()))
        {
            Ok(path) => path.as_path(),
            Err(message) => {
                paragraph(ui, rect(x, y + 16., w, 75.), message, 14., CORAL);
                if button(
                    ui,
                    rect(x, y + 100., 180., 38.),
                    "retry-folder",
                    ic::ARROWS_CLOCKWISE,
                    tr("Tentar de novo"),
                    Btn::Sub,
                ) {
                    self.refresh();
                    ui.ctx().request_repaint();
                }
                return;
            }
        };
        let default = vault.default_servers();
        let is_default = current == default;
        path_row(
            ui,
            rect(x, y, w, 68.),
            if is_default {
                tr("Pasta dos servidores · Padrão")
            } else {
                tr("Pasta dos servidores")
            },
            current,
        );
        paragraph(
            ui,
            rect(x, y + 79., w, 45.),
            tr(
                "Sua conta do sistema protege acessos, históricos, fotos e arquivos. O Manga cria a subpasta Servidores no local escolhido.",
            ),
            13.5,
            tones().sub,
        );
        let busy = self.job.is_some();
        if let Some(path) = &self.proposed {
            path_row(ui, rect(x, y + 116., w, 68.), tr("Novo local"), path);
            paragraph(
                ui,
                rect(x, y + 190., w, 38.),
                tr(
                    "O Manga confere a cópia antes de remover os arquivos da origem. Mantenha a unidade conectada.",
                ),
                13.,
                tones().sub,
            );
            if !busy {
                if button(
                    ui,
                    rect(x, y + 231., 164., 37.),
                    "move-servers",
                    ic::FOLDER_OPEN,
                    tr("Mover agora"),
                    Btn::Main,
                ) {
                    let next = path.clone();
                    self.run(
                        move || Ok(Outcome::Moved(vault.relocate(&next)?)),
                        tr("Copiando e conferindo os arquivos…"),
                    );
                } else if button(
                    ui,
                    rect(x + 176., y + 231., 110., 37.),
                    "cancel-move",
                    "",
                    tr("Cancelar"),
                    Btn::Sub,
                ) {
                    self.proposed = None;
                    self.status = None;
                }
            }
        } else {
            paragraph(
                ui,
                rect(x, y + 120., w, 35.),
                tr("As atualizações e as métricas continuam na pasta do aplicativo."),
                13.,
                tones().sub,
            );
            if !busy {
                if button(
                    ui,
                    rect(x, y + 153., 183., 38.),
                    "choose-folder",
                    ic::FOLDER_OPEN,
                    tr("Escolher pasta"),
                    Btn::Main,
                ) {
                    #[cfg(debug_assertions)]
                    let base = root.to_path_buf();
                    let _ = qa;
                    self.run(
                        move || {
                            #[cfg(debug_assertions)]
                            if qa {
                                let parent = base.join("Teste local");
                                std::fs::create_dir_all(&parent)?;
                                return Ok(Outcome::Selected(Some(parent)));
                            }
                            Ok(Outcome::Selected(peers::choose_parent()?))
                        },
                        tr("Escolha o local no sistema…"),
                    );
                } else if !is_default
                    && button(
                        ui,
                        rect(x + 193., y + 153., 184., 38.),
                        "default-folder",
                        ic::ARROW_COUNTER_CLOCKWISE,
                        tr("Voltar ao padrão"),
                        Btn::Sub,
                    )
                {
                    self.status = None;
                    self.proposed = Some(default);
                }
            }
        }
        if let Some((message, color)) = &self.status {
            let top = if self.proposed.is_some() {
                y + 280.
            } else {
                y + 205.
            };
            paragraph(ui, rect(x, top, w, 55.), message, 13., *color);
        }
    }
}

fn bytes(n: u64) -> String {
    moxim::i18n::decimal(match n {
        0..=1023 => format!("{n} B"),
        1024..=1_048_575 => format!("{:.1} KiB", n as f64 / 1024.),
        _ => format!("{:.1} MiB", n as f64 / 1_048_576.),
    })
}

impl Folder {
    fn inspect(&mut self, vault: LocalVault, change: Change, message: &'static str) {
        self.run(
            move || Ok(Outcome::Usage(vault.files(change)?, message)),
            tr("Atualizando espaço usado…"),
        );
    }

    fn storage(&mut self, ui: &mut Ui, r: Rect, vault: LocalVault) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let busy = self.job.is_some();
        if let Some((message, color)) = &self.status {
            paragraph(ui, rect(x, r.bottom() - 34., w, 32.), message, 12.5, *color);
        }
        let Some(report) = &self.report else {
            if !busy
                && button(
                    ui,
                    rect(x, y + 10., 160., 36.),
                    "retry-files",
                    ic::ARROWS_CLOCKWISE,
                    tr("Tentar de novo"),
                    Btn::Sub,
                )
            {
                self.inspect(vault, Change::Inspect, "");
            }
            return;
        };
        if self.tab == 2 {
            usage(ui, r, report);
            return;
        }

        let policy = report.policy;
        let max = u64::from(policy.mib) * 1024 * 1024;
        bg(ui, rect(x, y, w, 88.), 11, tones().body);
        strong(
            ui,
            pos2(x + 18., y + 24.),
            tr("Cópias temporárias"),
            15.,
            tones().fg,
        );
        text(
            ui,
            pos2(r.right() - 18., y + 24.),
            Align2::RIGHT_CENTER,
            &interpolate("{} de {} MiB", &[&bytes(report.cached), &policy.mib]),
            BOLD,
            14.,
            accent_ink(),
        );
        let bar = rect(x + 18., y + 44., w - 36., 7.);
        bg(ui, bar, 4, tones().field);
        if report.cached != 0 {
            let fraction = (report.cached as f32 / max as f32).clamp(0., 1.);
            bg(
                ui,
                rect(bar.left(), bar.top(), (bar.width() * fraction).max(5.), 7.),
                4,
                accent_ink(),
            );
        }
        label(
            ui,
            pos2(x + 18., y + 67.),
            tr("Arquivos idênticos ocupam espaço uma única vez."),
            12.5,
            tones().muted,
        );
        let width = (w - 18.) * 0.5;
        let right = x + width + 18.;
        caption(ui, x, y + 113., tr("LIMITE DE ESPAÇO"));
        caption(ui, right, y + 113., tr("MANTER APÓS O ÚLTIMO USO"));
        let mut size = Policy::SIZES.iter().position(|n| *n == policy.mib).unwrap();
        let mut age = Policy::PERIODS
            .iter()
            .position(|n| *n == policy.days)
            .unwrap();
        cycle(
            ui,
            rect(x, y + 129., width, 39.),
            "cache-size",
            &format!("{} MiB", policy.mib),
            Policy::SIZES.len(),
            &mut size,
        );
        cycle(
            ui,
            rect(right, y + 129., width, 39.),
            "cache-age",
            &format!(
                "{} {}",
                policy.days,
                if policy.days == 1 {
                    tr("dia")
                } else {
                    tr("dias")
                }
            ),
            Policy::PERIODS.len(),
            &mut age,
        );
        let next = Policy {
            mib: Policy::SIZES[size],
            days: Policy::PERIODS[age],
        };
        paragraph(
            ui,
            rect(x, y + 180., w, 45.),
            tr(
                "O Manga apaga primeiro as cópias usadas há mais tempo. Suas fotos, fundos, sons enviados, acessos e conversas ficam guardados.",
            ),
            13.,
            tones().sub,
        );
        if busy {
            return;
        }
        if next != policy {
            self.confirm = false;
            self.inspect(
                vault,
                Change::Configure(next),
                tr("Preferências de cache salvas."),
            );
        } else if self.confirm {
            if button(
                ui,
                rect(x, y + 239., 192., 37.),
                "confirm-clear-cache",
                ic::TRASH,
                tr("Confirmar limpeza"),
                Btn::Danger,
            ) {
                self.confirm = false;
                self.inspect(
                    vault,
                    Change::Clear,
                    tr("Cache limpo. Seus perfis e históricos foram preservados."),
                );
            } else if button(
                ui,
                rect(x + 200., y + 239., 105., 37.),
                "cancel-clear-cache",
                "",
                tr("Cancelar"),
                Btn::Sub,
            ) {
                self.confirm = false;
            }
        } else if report.cached == 0 {
            label(
                ui,
                pos2(x, y + 256.),
                tr("O cache está vazio."),
                13.,
                tones().muted,
            );
        } else if button(
            ui,
            rect(x, y + 239., 176., 37.),
            "clear-cache",
            ic::TRASH,
            tr("Limpar cache"),
            Btn::Sub,
        ) {
            self.confirm = true;
            self.status = None;
        }
    }
}

fn usage(ui: &mut Ui, r: Rect, report: &Report) {
    let (x, y, w) = (r.left(), r.top(), r.width());
    strong(
        ui,
        pos2(x, y + 16.),
        tr("Espaço usado por arquivos"),
        16.,
        tones().fg,
    );
    text(
        ui,
        pos2(r.right(), y + 16.),
        Align2::RIGHT_CENTER,
        &bytes(report.total),
        HEAVY,
        17.,
        accent_ink(),
    );
    paragraph(
        ui,
        rect(x, y + 36., w, 44.),
        tr(
            "Cada linha mostra os arquivos daquele perfil. O total em disco conta somente uma cópia de cada arquivo e inclui as fotos escolhidas.",
        ),
        13.,
        tones().sub,
    );
    let columns = [0.55, 0.76, 0.96];
    for (f, name) in columns
        .into_iter()
        .zip([tr("IMAGENS"), tr("SONS"), tr("OUTROS")])
    {
        text(
            ui,
            pos2(x + f * w, y + 96.),
            Align2::RIGHT_CENTER,
            name,
            BOLD,
            11.,
            tones().muted,
        );
    }
    let list = rect(x, y + 110., w, r.height() - 146.);
    let mut child = ui.new_child(UiBuilder::new().max_rect(list).id_salt("file-usage"));
    child.shrink_clip_rect(list);
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            for usage in &report.servers {
                let (row, resp) = ui.allocate_exact_size(vec2(w - 10., 42.), Sense::hover());
                if !ui.is_rect_visible(row) {
                    continue;
                }
                bg(
                    ui,
                    row,
                    8,
                    if resp.hovered() {
                        tones().field
                    } else {
                        tones().body
                    },
                );
                resp.on_hover_text(&usage.name);
                let y = row.center().y;
                strong(
                    ui,
                    pos2(x + 12., y),
                    &fit(ui, &usage.name, w * 0.35 - 12., BOLD, 13.),
                    13.,
                    tones().fg,
                );
                for (f, count) in columns
                    .into_iter()
                    .zip([usage.images, usage.sounds, usage.other])
                {
                    text(
                        ui,
                        pos2(x + f * w, y),
                        Align2::RIGHT_CENTER,
                        &bytes(count),
                        NORMAL,
                        13.,
                        if count == 0 {
                            tones().muted
                        } else {
                            tones().sub
                        },
                    );
                }
            }
        });
}

#[cfg(debug_assertions)]
impl Folder {
    pub(in crate::ui) fn observation(&self) -> Option<(u32, u32, u64, usize)> {
        self.report.as_ref().map(|report| {
            (
                report.policy.mib,
                report.policy.days,
                report.cached,
                report.servers.len(),
            )
        })
    }
}
