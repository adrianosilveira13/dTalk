use super::*;
use crate::platform::peers::{self, LocalVault};
use std::{
    path::Path,
    thread::{self, JoinHandle},
};

enum Outcome {
    Selected(Option<PathBuf>),
    Moved(usize),
}

#[derive(Default)]
pub(in crate::ui) struct Folder {
    current: Option<Result<PathBuf, String>>,
    proposed: Option<PathBuf>,
    job: Option<JoinHandle<Result<Outcome>>>,
    status: Option<(String, Color32)>,
}

fn path_row(ui: &Ui, r: Rect, title: &str, path: &Path) {
    bg(ui, r, 10, BODY);
    glyph(
        ui,
        r.left_top() + vec2(26., r.height() / 2.),
        ic::FOLDER_OPEN,
        23.,
        GOLD,
    );
    let x = r.left() + 49.;
    strong(ui, pos2(x, r.top() + 22.), title, 14., FG);
    let full = path.to_string_lossy();
    label(
        ui,
        pos2(x, r.top() + 47.),
        &fit(ui, &full, r.width() - 65., NORMAL, 13.),
        13.,
        SUB,
    );
    ui.interact(r, ui.scope_id().with(title), Sense::hover())
        .on_hover_text(full.as_ref());
}

impl Folder {
    /// The location is shared across open servers. Resolve it on entry and
    /// explicit retry, not on every frame when a drive is disconnected.
    pub(super) fn refresh(&mut self) {
        if self.job.is_none() {
            *self = Self::default();
        }
    }

    fn run(&mut self, task: impl FnOnce() -> Result<Outcome> + Send + 'static, status: &str) {
        self.status = Some((status.to_owned(), LILAC));
        match thread::Builder::new()
            .name("manga-storage".into())
            .spawn(task)
        {
            Ok(job) => self.job = Some(job),
            Err(_) => self.status = Some(("Não foi possível iniciar a operação.".into(), CORAL)),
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
            .unwrap_or_else(|_| Err(anyhow::anyhow!("Falha ao acessar a pasta.")));
        self.status = match result {
            Ok(Outcome::Selected(chosen)) => {
                self.proposed = chosen.map(|p| p.join("Servidores"));
                None
            }
            Ok(Outcome::Moved(left)) => {
                self.current = None;
                self.proposed = None;
                Some(if left == 0 {
                    (
                        "Pasta alterada. Os dados foram conferidos e já estão em uso.".into(),
                        GREEN,
                    )
                } else {
                    (
                        format!(
                            "Pasta alterada. Alguns arquivos antigos ({left}) continuam na origem."
                        ),
                        GOLD,
                    )
                })
            }
            Err(error) => Some((format!("A pasta atual foi mantida. {error}"), CORAL)),
        };
    }

    pub(super) fn show(&mut self, ui: &Ui, r: Rect, root: &Path, qa: bool) {
        self.poll(ui);
        let vault = LocalVault(root.to_owned());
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
                    "Tentar de novo",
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
                "Pasta dos servidores · Padrão"
            } else {
                "Pasta dos servidores"
            },
            current,
        );
        paragraph(
            ui,
            rect(x, y + 83., w, 52.),
            "Identidades, conversas, convites e preferências de cada servidor continuam protegidos pela sua conta do Windows.",
            13.5,
            SUB,
        );
        let busy = self.job.is_some();
        if let Some(path) = &self.proposed {
            path_row(ui, rect(x, y + 140., w, 68.), "Novo local", path);
            paragraph(
                ui,
                rect(x, y + 220., w, 45.),
                "O Manga confere a cópia antes de remover os arquivos da origem. Mantenha a unidade conectada.",
                13.,
                SUB,
            );
            if !busy {
                if button(
                    ui,
                    rect(x, y + 276., 164., 37.),
                    "move-servers",
                    ic::FOLDER_OPEN,
                    "Mover agora",
                    Btn::Main,
                ) {
                    let next = path.clone();
                    self.run(
                        move || Ok(Outcome::Moved(vault.relocate(&next)?)),
                        "Copiando e conferindo os arquivos…",
                    );
                } else if button(
                    ui,
                    rect(x + 176., y + 276., 110., 37.),
                    "cancel-move",
                    "",
                    "Cancelar",
                    Btn::Sub,
                ) {
                    self.proposed = None;
                    self.status = None;
                }
            }
        } else {
            paragraph(
                ui,
                rect(x, y + 139., w, 49.),
                "Escolha um local para a subpasta Servidores. O perfil geral, as atualizações e as métricas ficam neste PC.",
                13.,
                SUB,
            );
            if !busy {
                if button(
                    ui,
                    rect(x, y + 203., 183., 38.),
                    "choose-folder",
                    ic::FOLDER_OPEN,
                    "Escolher pasta",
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
                        "Escolha o local no Windows…",
                    );
                } else if !is_default
                    && button(
                        ui,
                        rect(x + 193., y + 203., 184., 38.),
                        "default-folder",
                        ic::ARROW_COUNTER_CLOCKWISE,
                        "Voltar ao padrão",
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
                y + 329.
            } else {
                y + 260.
            };
            paragraph(ui, rect(x, top, w, 55.), message, 13., *color);
        }
    }
}
