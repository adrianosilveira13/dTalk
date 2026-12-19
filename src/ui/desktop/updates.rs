//! One download worker per desktop. Installed clients check automatically unless the user opts out.
use super::*;
use moxim::updates::{CURRENT, Channel, Staged};
use std::sync::{
    atomic::{AtomicBool, AtomicU8, Ordering},
    mpsc,
};

const PERIOD: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Activity {
    Idle,
    Connecting,
    Calling,
    Sharing,
}

impl Activity {
    // Desktop::on_exit stops voice and capture before handing off to the installer.
    fn can_restart(self) -> bool {
        self != Self::Connecting
    }

    fn restart_hint(self) -> Option<&'static str> {
        match self {
            Self::Idle => None,
            Self::Connecting => Some("Aguarde a conexão terminar para reiniciar."),
            Self::Calling => Some("Ao reiniciar, o Manga encerrará a chamada."),
            Self::Sharing => Some("Ao reiniciar, o Manga encerrará a chamada e a transmissão."),
        }
    }
}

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
    state: State,
    next: Instant,
    on_exit: bool,
    restart: bool,
    attempted: bool,
    error: Option<&'static str>,
}

impl Updates {
    pub(super) fn new(dir: &std::path::Path, unattended: bool) -> Self {
        let channel = Channel::embedded().ok().flatten();
        let disabled = if cfg!(target_os = "linux") {
            Some(
                "Versão para Linux. Instale as próximas versões substituindo a pasta do aplicativo. Os dados do seu perfil ficam separados.",
            )
        } else if unattended || !platform::updates::installed() {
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
        Self::configured(dir, channel, disabled)
    }

    fn configured(
        dir: &std::path::Path,
        channel: Option<Channel>,
        disabled: Option<&'static str>,
    ) -> Self {
        let directory = dir.join("Updates");
        // A missing setting means a new installation. A damaged setting might be an opt-out.
        let automatic = disabled.is_none()
            && storage::read::<bool>(&directory.join("automatic.json")).unwrap_or_else(|error| {
                error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            });
        Self {
            channel,
            directory,
            disabled,
            automatic,
            state: State::Idle,
            next: Instant::now(),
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
            if !enabled {
                self.automatic = false;
                self.on_exit = false;
                self.cancel();
            }
            return;
        }
        self.error = None;
        self.automatic = enabled;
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

    pub(super) fn busy(&self) -> bool {
        matches!(self.state, State::Checking(_))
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
            return !self.on_exit && matches!(self.state, State::Ready(_));
        }
        false
    }

    pub(super) fn button(&self, ui: &Ui, r: Rect) -> bool {
        let ready = matches!(self.state, State::Ready(_));
        button(
            ui,
            r,
            "desktop-updates",
            ic::ARROWS_CLOCKWISE,
            if ready { "Atualizar" } else { "Atualizações" },
            if ready { Btn::Soft } else { Btn::Ghost },
        )
    }

    pub(super) fn panel(&mut self, ui: &mut Ui, r: Rect, activity: Activity) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let ctx = ui.ctx().clone();
        glyph(ui, pos2(x + 13., y + 15.), ic::ARROWS_CLOCKWISE, 22., LILAC);
        strong(
            ui,
            pos2(x + 37., y + 15.),
            &format!("Manga {CURRENT}"),
            16.,
            FG,
        );
        text(
            ui,
            pos2(r.right(), y + 15.),
            Align2::RIGHT_CENTER,
            if cfg!(target_os = "linux") {
                "Linux  ·  x64"
            } else {
                "Windows  ·  x64"
            },
            BOLD,
            13.,
            MUTED,
        );
        if let Some(reason) = self.disabled {
            paragraph(ui, rect(x, y + 58., w, 90.), reason, 15., SUB);
            return;
        }
        strong(ui, pos2(x, y + 62.), "Atualizações automáticas", 15., FG);
        let mut automatic = self.automatic;
        if switch(
            ui,
            rect(x + w - 47., y + 47., 47., 30.),
            "automatic",
            &mut automatic,
        ) {
            self.preference(automatic);
        }
        let description = if self.automatic {
            "O Manga busca atualizações ao abrir e a cada 6 horas. Para instalar, escolha Sair do Manga na bandeja. O GitHub recebe seu IP, sem dados das salas."
        } else {
            "Use Verificar e baixar para buscar uma versão assinada. Você decide quando instalar. O GitHub recebe seu IP, sem dados das salas."
        };
        paragraph(ui, rect(x, y + 83., w, 60.), description, 13., MUTED);
        self.status(&ctx, ui, r, activity);
        if let Some(message) = self.error {
            label(ui, pos2(x, y + 220.), message, 12.5, LILAC);
        }
    }

    // Exercise the installed UI in an isolated QA profile, without a download channel.
    #[cfg(debug_assertions)]
    pub(super) fn preview(dir: &std::path::Path) -> Self {
        Self::configured(dir, None, None)
    }

    fn status(&mut self, ctx: &Context, ui: &Ui, r: Rect, activity: Activity) {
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
                    "Na bandeja, escolha Sair do Manga para instalar."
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
                if let Some(hint) = activity.restart_hint() {
                    label(ui, pos2(x, y + 202.), hint, 13., MUTED);
                }
                if activity.can_restart()
                    && button(ui, right, "restart", "", "Reiniciar e atualizar", Btn::Main)
                {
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

    pub(super) fn exit(&mut self) {
        // Collect a completed download even if the window closed between frames.
        self.poll(false);
        self.cancel();
        #[cfg(windows)]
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
    fn ready_update_allows_explicit_restart_during_voice_and_screen_share() {
        assert!(Activity::Idle.can_restart());
        assert!(Activity::Idle.restart_hint().is_none());
        assert!(!Activity::Connecting.can_restart());
        for activity in [Activity::Calling, Activity::Sharing] {
            assert!(activity.can_restart());
            assert!(activity.restart_hint().unwrap().contains("chamada"));
        }
        assert!(
            Activity::Sharing
                .restart_hint()
                .unwrap()
                .contains("transmissão")
        );
    }

    #[test]
    fn unattended_launch_ignores_a_saved_opt_in() -> Result<()> {
        let root =
            std::env::temp_dir().join(format!("dtalk-unattended-{}", moxim::core::random_id()));
        let preference = root.join("Updates/automatic.json");
        storage::save(&preference, &true)?;
        let mut ui = Updates::new(&root, true);
        assert!(!ui.automatic && !ui.due(true));
        ui.start();
        ui.preference(false);
        assert!(matches!(ui.state, State::Idle));
        assert!(storage::read::<bool>(&preference)?);
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn first_run_is_silent_and_saved_choices_survive_relaunch() -> Result<()> {
        let root = std::env::temp_dir().join(format!("dtalk-choice-{}", moxim::core::random_id()));
        let load = || Updates::configured(&root, None, None);
        let mut ui = load();
        assert!(ui.automatic && ui.due(true));
        assert!(!ui.due(false) && !root.exists());
        ui.preference(false);
        let mut manual = load();
        assert!(!manual.automatic && !manual.due(true));
        manual.preference(true);
        let enabled = load();
        assert!(enabled.automatic && enabled.due(true));
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn broken_preference_never_reenables_background_requests() -> Result<()> {
        let root = std::env::temp_dir().join(format!("dtalk-invalid-{}", moxim::core::random_id()));
        let setting = root.join("Updates/automatic.json");
        fs::create_dir_all(setting.parent().unwrap())?;
        fs::write(&setting, "fals")?;
        let mut ui = Updates::configured(&root, None, None);
        assert!(!ui.automatic && !ui.due(true));
        assert_eq!(fs::read_to_string(&setting)?, "fals");
        ui.preference(true);
        assert!(storage::read::<bool>(&setting)?);
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn checks_wait_for_idle_and_can_be_cancelled() -> Result<()> {
        let root = std::env::temp_dir().join(format!("dtalk-idle-{}", moxim::core::random_id()));
        let mut ui = Updates::configured(&root, None, None);
        assert!(!ui.due(false) && ui.due(true));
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
