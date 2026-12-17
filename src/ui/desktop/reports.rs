//! A protected report can outlive its tab. Wait for every open writer to
//! discard its checkpoint before removing the local report directory's data.
use super::*;
use peer_rooms::Controller;

pub(super) struct Purge {
    since: Instant,
    waiting: Vec<(Controller, bool)>,
}

impl Desktop {
    pub(super) fn erase_reports(&mut self, ctx: &Context) {
        if self.home.report_export.busy() || self.open.values().any(|p| p.report_export.busy()) {
            self.current_mut()
                .notify("Aguarde a exportação e tente novamente.");
            return;
        }
        if self.opening.is_some() {
            self.current_mut()
                .notify("Aguarde a abertura do servidor e tente novamente.");
            return;
        }
        let waiting = self
            .open
            .values()
            .filter_map(|page| {
                let control = page.mesh.as_ref()?;
                control
                    .view()
                    .info
                    .choices
                    .metrics
                    .then(|| (control.clone(), false))
            })
            .collect();
        self.purge = Some(Purge {
            since: Instant::now(),
            waiting,
        });
        self.poll_purge(ctx);
    }

    pub(super) fn poll_purge(&mut self, ctx: &Context) {
        let Some(purge) = &mut self.purge else { return };
        purge.waiting.retain_mut(|(control, sent)| {
            if control.is_stopped() {
                return false;
            }
            let view = control.view();
            let mut choices = view.info.choices;
            if !choices.metrics && view.current_recording.is_none() {
                return false;
            }
            if view.ready && !*sent {
                choices.metrics = false;
                *sent = control.request(Command::Configure(choices)).is_ok();
            }
            true
        });
        if purge.waiting.is_empty() {
            self.purge = None;
            let result = self.vault().erase_reports();
            self.current_mut().notify(match result {
                Ok(()) => "Registros protegidos apagados.".to_owned(),
                Err(_) => "Alguns registros não puderam ser apagados. Tente novamente.".to_owned(),
            });
        } else if purge.since.elapsed() > Duration::from_secs(8) {
            self.purge = None;
            self.current_mut().notify("Não foi possível parar todas as coletas. Aguarde a conexão e tente apagar os dados novamente.");
        } else {
            ctx.request_repaint_after(Duration::from_millis(35));
        }
    }
}
