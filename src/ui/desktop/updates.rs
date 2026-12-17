//! One download worker per desktop. Only an explicit preference can schedule checks.
use super::*;
use fluxo::updates::{CURRENT, Channel, Staged};
use std::sync::{
    atomic::{AtomicBool, AtomicU8, Ordering},
    mpsc,
};

const PERIOD: Duration = Duration::from_secs(6 * 60 * 60);

struct Worker {
    cancel: Arc<AtomicBool>,
    percent: Arc<AtomicU8>,
    result: mpsc::Receiver<Result<Option<Staged>>>,
}

enum State {
    Idle,
    Checking(Worker),
    Current,
    Failed,
    Ready(Box<Staged>),
}

pub(super) struct Updates {
    channel: Option<Channel>,
    directory: PathBuf,
    disabled: Option<&'static str>,
    automatic: bool,
    first_run: bool,
    state: State,
    next: Instant,
    open: bool,
    on_exit: bool,
    restart: bool,
    attempted: bool,
    error: Option<&'static str>,
}

impl Updates {
    pub(super) fn new(dir: &std::path::Path, unattended: bool) -> Self {
        let directory = dir.join("Updates");
        let channel = Channel::embedded().ok().flatten();
        let disabled = if unattended || !platform::updates::installed() {
            Some(
                "As atualizações automáticas estão disponíveis na instalação pelo assistente do Windows.",
            )
        } else if channel.is_none() {
            Some(
                "Esta compilação não possui uma chave de atualização configurada. Nenhum contato com o GitHub foi feito.",
            )
        } else {
            None
        };
        let preference = storage::read::<bool>(&directory.join("automatic.json")).ok();
        let enabled = disabled.is_none();
        Self {
            channel,
            directory,
            disabled,
            automatic: enabled && preference == Some(true),
            first_run: enabled && preference.is_none(),
            state: State::Idle,
            next: Instant::now(),
            open: false,
            on_exit: false,
            restart: false,
            attempted: false,
            error: None,
        }
    }

    fn preference(&mut self, enabled: bool) {
        if self.disabled.is_some() {
            return;
        }
        if storage::save(&self.directory.join("automatic.json"), &enabled).is_err() {
            self.error = Some("Não foi possível salvar a preferência neste PC.");
            self.first_run = false;
            self.open = true;
            if !enabled {
                self.automatic = false;
                self.on_exit = false;
                self.cancel();
            }
            return;
        }
        self.error = None;
        self.automatic = enabled;
        self.first_run = false;
        if enabled {
            if matches!(self.state, State::Ready(_)) {
                self.on_exit = !self.attempted;
            }
            if matches!(self.state, State::Idle | State::Failed) {
                self.next = Instant::now();
            }
        } else {
            self.on_exit = false;
            self.cancel();
        }
    }

    fn start(&mut self) {
        if self.disabled.is_some() || matches!(self.state, State::Checking(_)) {
            return;
        }
        let Some(channel) = self.channel.clone() else {
            return;
        };
        self.error = None;
        let directory = self.directory.clone();
        let (send, result) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let percent = Arc::new(AtomicU8::new(0));
        let worker = Worker {
            cancel: cancel.clone(),
            percent: percent.clone(),
            result,
        };
        self.next = Instant::now() + PERIOD;
        let job = std::thread::Builder::new()
            .name("desktop-update".into())
            .spawn(move || {
                let result = channel.check(&directory, |done, total| {
                    percent.store((done * 100 / total) as u8, Ordering::Relaxed);
                    !cancel.load(Ordering::Relaxed)
                });
                let _ = send.send(result);
            });
        self.state = if job.is_ok() {
            State::Checking(worker)
        } else {
            State::Failed
        };
    }

    fn cancel(&self) {
        if let State::Checking(w) = &self.state {
            w.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn due(&self, idle: bool) -> bool {
        self.automatic
            && idle
            && Instant::now() >= self.next
            && matches!(self.state, State::Idle | State::Failed | State::Current)
    }

    pub(super) fn poll(&mut self, idle: bool) -> bool {
        if self.due(idle) {
            self.start();
        }
        if let State::Checking(w) = &self.state {
            let result = match w.result.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => None,
                Ok(r) => r.ok(),
            };
            if w.cancel.load(Ordering::Relaxed) {
                self.state = State::Idle;
                return false;
            }
            self.state = match result {
                Some(Some(update)) => {
                    self.attempted = update.attempted();
                    self.on_exit = self.automatic && !self.attempted;
                    State::Ready(Box::new(update))
                }
                Some(None) => State::Current,
                None => State::Failed,
            };
            return matches!(self.state, State::Ready(_));
        }
        false
    }

    pub(super) fn button(&mut self, ui: &Ui, r: Rect) {
        let ready = matches!(self.state, State::Ready(_));
        if button(
            ui,
            r,
            "desktop-updates",
            ic::ARROWS_CLOCKWISE,
            if ready { "Atualizar" } else { "Atualizações" },
            if ready { Btn::Soft } else { Btn::Ghost },
        ) {
            self.open = true;
        }
    }

    pub(super) fn show(&mut self, ctx: &Context, busy: bool) {
        if !self.open && !self.first_run {
            return;
        }
        let modal = Modal::new(Id::unique("desktop-updates-dialog"))
            .backdrop_color(Color32::from_black_alpha(165))
            .frame(
                egui::Frame::NONE
                    .fill(PANEL)
                    .corner_radius(17)
                    .inner_margin(24)
                    .stroke(Stroke::new(1., rgb(0x41424d))),
            );
        let response = modal.show(ctx, |ui| self.dialog(ctx, ui, busy));
        if response.should_close() && !self.first_run {
            self.open = false;
        }
    }

    fn dialog(&mut self, ctx: &Context, ui: &mut Ui, busy: bool) {
        let (r, _) = ui.allocate_exact_size(vec2(480., 282.), Sense::hover());
        let (x, y, w) = (r.left(), r.top(), r.width());
        text(
            ui,
            pos2(x, y + 16.),
            Align2::LEFT_CENTER,
            "Atualizações",
            HEAVY,
            21.,
            FG,
        );
        text(
            ui,
            pos2(x + w - 45., y + 16.),
            Align2::RIGHT_CENTER,
            &format!("Versão {CURRENT}"),
            BOLD,
            13.,
            MUTED,
        );
        if !self.first_run
            && icon_btn(
                ui,
                square(pos2(x + w - 12., y + 16.), 29.),
                "close-updates",
                ic::X,
                "Fechar   Esc",
                SUB,
            )
        {
            self.open = false;
        }
        if let Some(reason) = self.disabled {
            paragraph(ui, rect(x, y + 68., w, 90.), reason, 15., SUB);
            if button(
                ui,
                rect(x + w - 120., y + 238., 120., 40.),
                "ok",
                "",
                "Entendi",
                Btn::Main,
            ) {
                self.open = false;
            }
            return;
        }
        let description = "O aplicativo consulta o GitHub e baixa versões assinadas em segundo plano. O GitHub recebe seu IP. Nenhuma informação das salas é enviada.";
        if self.first_run {
            strong(
                ui,
                pos2(x, y + 65.),
                "Receber atualizações automáticas neste PC?",
                16.,
                FG,
            );
            paragraph(ui, rect(x, y + 91., w, 70.), description, 14., SUB);
            paragraph(
                ui,
                rect(x, y + 163., w, 54.),
                "A instalação acontece quando você sai, sem interromper chamadas. Altere esta escolha em Início → Atualizações.",
                13.,
                MUTED,
            );
            if button(
                ui,
                rect(x, y + 238., 210., 40.),
                "manual",
                "",
                "Verificar manualmente",
                Btn::Sub,
            ) {
                self.preference(false);
            }
            if button(
                ui,
                rect(x + w - 203., y + 238., 203., 40.),
                "enable",
                "",
                "Ativar atualizações",
                Btn::Main,
            ) {
                self.preference(true);
            }
        } else {
            strong(ui, pos2(x, y + 62.), "Baixar e instalar ao sair", 15., FG);
            let mut automatic = self.automatic;
            if switch(
                ui,
                rect(x + w - 47., y + 47., 47., 30.),
                "automatic",
                &mut automatic,
            ) {
                self.preference(automatic);
            }
            paragraph(ui, rect(x, y + 83., w, 60.), description, 13., MUTED);
            self.status(ctx, ui, r, busy);
        }
        if let Some(message) = self.error {
            label(ui, pos2(x, y + 220.), message, 12.5, LILAC);
        }
    }

    // Exercise the consent UI without configuring any network or installer access.
    #[cfg(debug_assertions)]
    pub(super) fn preview_consent(&mut self) {
        self.channel = None;
        self.disabled = None;
        self.first_run = true;
    }

    fn status(&mut self, ctx: &Context, ui: &Ui, r: Rect, busy: bool) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let summary = match &self.state {
            State::Idle => "Verifique se há uma versão nova.".to_owned(),
            State::Current => "Você já usa a versão mais recente.".into(),
            State::Failed => {
                "Não foi possível obter uma atualização válida. Tente novamente mais tarde.".into()
            }
            State::Checking(worker) => {
                let p = worker.percent.load(Ordering::Relaxed);
                ctx.request_repaint_after(Duration::from_millis(200));
                if worker.cancel.load(Ordering::Relaxed) {
                    "Cancelando…".into()
                } else if p == 0 {
                    "Verificando a versão…".into()
                } else {
                    format!("Baixando atualização · {p}%")
                }
            }
            State::Ready(staged) => {
                let status = if self.on_exit {
                    "Instalação agendada para quando você sair."
                } else if self.attempted {
                    "A instalação anterior não foi concluída. Feche o guia e tente de novo."
                } else {
                    "Pronta para instalar."
                };
                format!("Versão {} · {status}", staged.version())
            }
        };
        paragraph(ui, rect(x, y + 151., w, 44.), &summary, 14., FG);
        let right = rect(x + w - 207., y + 238., 207., 40.);
        match &self.state {
            State::Checking(_) => {
                if button(ui, right, "cancel", "", "Cancelar", Btn::Sub) {
                    self.cancel();
                }
            }
            State::Ready(_) => {
                if button(
                    ui,
                    rect(x, y + 238., 207., 40.),
                    "on-exit",
                    "",
                    if self.on_exit {
                        "Adiar instalação"
                    } else {
                        "Atualizar ao sair"
                    },
                    Btn::Sub,
                ) {
                    self.on_exit = !self.on_exit;
                    self.error = None;
                }
                if busy {
                    label(
                        ui,
                        pos2(x, y + 202.),
                        "Encerre a chamada antes de reiniciar.",
                        13.,
                        MUTED,
                    );
                } else if button(ui, right, "restart", "", "Reiniciar e atualizar", Btn::Main) {
                    if platform::updates::guide_available() {
                        self.restart = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    } else {
                        self.error = Some("Feche o guia local antes de instalar a atualização.");
                    }
                }
            }
            _ => {
                if button(ui, right, "check", "", "Verificar e baixar", Btn::Main) {
                    self.start();
                }
            }
        }
    }

    pub(super) fn exit(&self) {
        self.cancel();
        if let State::Ready(staged) = &self.state
            && (self.on_exit || self.restart)
            && (!platform::updates::installed()
                || !platform::updates::guide_available()
                || staged.launch(self.restart).is_err())
        {
            platform::report(
                "A atualização não foi iniciada. Feche o guia local e tente de novo em Início → Atualizações.",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn unattended_launch_ignores_a_saved_opt_in() -> Result<()> {
        let root =
            std::env::temp_dir().join(format!("dtalk-unattended-{}", fluxo::core::random_id()));
        let preference = root.join("Updates/automatic.json");
        storage::save(&preference, &true)?;
        let mut ui = Updates::new(&root, true);
        assert!(!ui.first_run && !ui.automatic && !ui.due(true));
        ui.start();
        ui.preference(false);
        assert!(matches!(ui.state, State::Idle));
        assert!(storage::read::<bool>(&preference)?);
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn checks_wait_for_consent_and_an_idle_desktop_and_can_be_cancelled() -> Result<()> {
        let root = std::env::temp_dir().join(format!("dtalk-choice-{}", fluxo::core::random_id()));
        let mut ui = Updates::new(&root, true);
        ui.disabled = None;
        ui.channel = None;
        ui.first_run = true;
        assert!(!ui.due(true));
        ui.preference(true);
        assert!(!ui.first_run && !ui.due(false) && ui.due(true));
        ui.next = Instant::now() + PERIOD;
        assert!(!ui.due(true));
        ui.next = Instant::now();
        let cancel = Arc::new(AtomicBool::new(false));
        let (send, result) = mpsc::channel();
        ui.state = State::Checking(Worker {
            cancel: cancel.clone(),
            percent: Arc::new(AtomicU8::new(0)),
            result,
        });
        assert!(!ui.due(true));
        ui.on_exit = true;
        ui.preference(false);
        assert!(cancel.load(Ordering::Relaxed));
        assert!(!ui.on_exit && !ui.due(true));
        assert!(!storage::read::<bool>(
            &root.join("Updates/automatic.json")
        )?);
        assert!(send.send(Ok(None)).is_ok());
        assert!(!ui.poll(true) && matches!(ui.state, State::Idle));
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
