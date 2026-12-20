use super::*;
use platform::peers::{self, RecoverySummary};
use std::thread::JoinHandle;

pub(super) struct Running {
    restore: bool,
    worker: JoinHandle<Result<Option<RecoverySummary>>>,
}

impl Desktop {
    pub(super) fn begin_archive(&mut self, ctx: &Context, task: privacy::Transfer) {
        if self.archive.is_some()
            || self.opening.is_some()
            || !self.closing.is_empty()
            || self.purge.is_some()
        {
            self.current_mut()
                .notify(tr("Aguarde a operação em andamento."));
            return;
        }
        if task.restore && (!self.saved.is_empty() || self.unreadable > 0 || !self.open.is_empty())
        {
            self.current_mut().notify(tr(
                "Use um perfil sem servidores. Nenhum acesso existente foi substituído.",
            ));
            return;
        }
        let vault = self.vault();
        let wake = ctx.clone();
        let restore = task.restore;
        let worker = std::thread::Builder::new()
            .name("manga-archive".into())
            .spawn(move || {
                let work = || -> Result<Option<RecoverySummary>> {
                    let path = if restore {
                        peers::choose_backup_source()?
                    } else {
                        peers::choose_backup_destination()?
                    };
                    let Some(path) = path else {
                        return Ok(None);
                    };
                    let result = if restore {
                        vault.restore_backup(&path, &task.password)
                    } else {
                        vault.backup(&path, &task.password)
                    };
                    result.map(Some)
                };
                let result = work();
                wake.request_repaint();
                result
            });
        match worker {
            Ok(worker) => self.archive = Some(Running { restore, worker }),
            Err(_) => self
                .current_mut()
                .notify(tr("Não foi possível iniciar a operação.")),
        }
    }

    pub(super) fn poll_archive(&mut self, ctx: &Context) {
        if self
            .archive
            .as_ref()
            .is_some_and(|task| task.worker.is_finished())
        {
            let Some(task) = self.archive.take() else {
                return;
            };
            match task.worker.join() {
                Ok(Ok(Some(summary))) => {
                    if task.restore {
                        self.refresh();
                        self.home.folder.refresh();
                        self.home.photo.invalidate_default();
                    }
                    let title = if task.restore {
                        tr("Acessos restaurados")
                    } else {
                        tr("Cópia criada")
                    };
                    self.current_mut().notify(interpolate(
                        "{title} · Servidores {} · Arquivos {}",
                        &[&title, &summary.servers, &summary.files],
                    ));
                }
                Ok(Ok(None)) => {}
                Ok(Err(error)) => self.current_mut().notify(error.to_string()),
                Err(_) => self
                    .current_mut()
                    .notify(tr("A operação foi interrompida.")),
            }
            ctx.request_repaint();
        }
    }
    pub(super) fn archive_overlay(&self, ctx: &Context) {
        let Some(task) = &self.archive else {
            return;
        };
        Modal::new(Id::unique("local-archive"))
            .frame(frosted_frame(15).inner_margin(22))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.add_space(14.);
                    ui.label(if task.restore {
                        tr("Restaurando acessos…")
                    } else {
                        tr("Protegendo a cópia…")
                    });
                });
            });
        ctx.request_repaint_after(Duration::from_millis(100));
    }
    pub(super) fn finish_archive(&mut self) {
        if let Some(task) = self.archive.take() {
            let _ = task.worker.join();
        }
    }
}
