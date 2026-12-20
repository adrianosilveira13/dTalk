//! One download worker per desktop. Installed clients check automatically unless the user opts out.
use super::*;
use moxim::updates::{CURRENT, Channel, Staged, UpdateIssue};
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
    fn one_click(self) -> bool {
        cfg!(target_os = "linux") && self == Self::Idle
    }

    // Desktop::on_exit stops voice and capture before handing off to the installer.
    fn can_restart(self) -> bool {
        self != Self::Connecting
    }

    fn restart_hint(self) -> Option<&'static str> {
        match self {
            Self::Idle => None,
            Self::Connecting => Some(tr("Aguarde a conexão terminar para reiniciar.")),
            Self::Calling => Some(tr("Ao reiniciar, o Manga encerrará a chamada.")),
            Self::Sharing => Some(tr(
                "Ao reiniciar, o Manga encerrará a chamada e a transmissão.",
            )),
        }
    }
}

fn issue_message(issue: UpdateIssue) -> &'static str {
    match issue {
        UpdateIssue::Check => {
            tr("Não foi possível consultar o GitHub. Confira a conexão e tente de novo.")
        }
        UpdateIssue::Download => tr("O download falhou ou ficou incompleto. Tente baixar de novo."),
        UpdateIssue::Verification => {
            tr("Falha ao verificar a assinatura ou o arquivo. A instalação foi bloqueada.")
        }
        UpdateIssue::History => tr(
            "Não foi possível validar o histórico local de atualizações. O perfil foi preservado.",
        ),
        UpdateIssue::Validity => {
            tr("Atualização fora do prazo de validade. Confira a data e a hora do computador.")
        }
        UpdateIssue::Version => {
            tr("A versão recebida é anterior ou diverge do histórico. Instalação bloqueada.")
        }
        UpdateIssue::Storage => {
            tr("Não foi possível salvar a atualização. Confira o espaço livre e as permissões.")
        }
        UpdateIssue::Other => {
            tr("Não foi possível obter uma atualização válida. Tente novamente mais tarde.")
        }
    }
}

struct Worker {
    restart_when_ready: bool,
    cancel: Arc<AtomicBool>,
    percent: Arc<AtomicU8>,
    result: mpsc::Receiver<std::result::Result<Option<Staged>, UpdateIssue>>,
}

enum State {
    Idle,
    Checking(Worker),
    Current,
    Failed(UpdateIssue),
    Ready(Box<Staged>),
    // A preview can only describe what to paint. It owns neither a worker
    // nor an installable payload, even when rendering the ready screen.
    #[cfg(debug_assertions)]
    Preview(Status<'static>),
}

#[derive(Clone, Copy)]
enum Status<'a> {
    Idle,
    Checking(u8),
    Cancelling,
    Current,
    Failed(UpdateIssue),
    Ready(&'a str),
}

impl State {
    fn status(&self) -> Status<'_> {
        match self {
            Self::Idle => Status::Idle,
            Self::Checking(w) if w.cancel.load(Ordering::Relaxed) => Status::Cancelling,
            Self::Checking(w) => Status::Checking(w.percent.load(Ordering::Relaxed)),
            Self::Current => Status::Current,
            Self::Failed(issue) => Status::Failed(*issue),
            Self::Ready(staged) => Status::Ready(staged.version()),
            #[cfg(debug_assertions)]
            Self::Preview(status) => *status,
        }
    }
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
    #[cfg(debug_assertions)]
    pub(super) fn phase(&self) -> &'static str {
        if self.disabled.is_some() {
            return "offline";
        }
        match self.state.status() {
            Status::Idle if self.automatic => "automatic",
            Status::Idle => "manual",
            Status::Checking(0) => "checking",
            Status::Checking(_) => "downloading",
            Status::Cancelling => "cancelling",
            Status::Current => "current",
            Status::Failed(_) => "failed",
            Status::Ready(_) if self.on_exit => "on-exit",
            Status::Ready(_) => "ready",
        }
    }

    pub(super) fn new(dir: &std::path::Path, unattended: bool) -> Self {
        let channel = if cfg!(target_os = "macos") {
            None
        } else {
            Channel::embedded().ok().flatten()
        };
        let disabled = if unattended || !platform::updates::installed() {
            Some(if cfg!(target_os = "macos") {
                "Esta versão para macOS usa atualizações manuais. Substitua o Manga na pasta Aplicativos. O perfil fica na Biblioteca do usuário."
            } else if cfg!(target_os = "linux") {
                "Para atualizar pelo aplicativo, execute bash instalar.sh na pasta extraída e abra o Manga pelo menu de aplicativos."
            } else {
                "As atualizações automáticas estão disponíveis na instalação pelo assistente do Windows."
            })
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
        #[cfg(debug_assertions)]
        if let State::Preview(status) = self.state {
            self.automatic = enabled;
            self.on_exit = enabled && matches!(status, Status::Ready(_));
            if !enabled {
                self.cancel();
            }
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
            if matches!(self.state, State::Idle | State::Failed(_)) {
                self.next = Instant::now();
            }
        } else {
            self.on_exit = false;
            self.cancel();
        }
    }

    fn start(&mut self) {
        if self.disabled.is_some() || self.busy() {
            return;
        }
        #[cfg(debug_assertions)]
        if matches!(self.state, State::Preview(_)) {
            self.state = State::Preview(Status::Checking(0));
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
            restart_when_ready: false,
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
                let _ = send.send(result.map_err(|err| UpdateIssue::classify(&err)));
            });
        self.state = if job.is_ok() {
            State::Checking(worker)
        } else {
            State::Failed(UpdateIssue::Other)
        };
    }

    pub(super) fn busy(&self) -> bool {
        matches!(
            self.state.status(),
            Status::Checking(_) | Status::Cancelling
        )
    }

    fn cancel(&mut self) {
        #[cfg(debug_assertions)]
        if matches!(self.state, State::Preview(Status::Checking(_))) {
            self.state = State::Preview(Status::Idle);
        }
        if let State::Checking(w) = &self.state {
            w.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn due(&self, idle: bool) -> bool {
        self.automatic
            && idle
            && Instant::now() >= self.next
            && matches!(self.state, State::Idle | State::Failed(_) | State::Current)
    }

    // Only an explicit Linux button press in an idle desktop may restart
    // automatically. A background download can install on exit, never restart.
    fn check_now(&mut self, activity: Activity) {
        if self.busy() {
            return;
        }
        self.start();
        if let State::Checking(worker) = &mut self.state {
            worker.restart_when_ready = activity.one_click();
        }
    }

    pub(super) fn tick(&mut self, ctx: &Context, idle: bool, viewing_updates: bool) -> bool {
        let restart = if let State::Checking(worker) = &mut self.state {
            // Leaving this page or starting a call permanently revokes the
            // request for an immediate restart, even if the user returns.
            worker.restart_when_ready &= idle && viewing_updates;
            worker.restart_when_ready
        } else {
            false
        };
        let notify = self.poll(idle);
        if restart && !self.attempted && matches!(self.state, State::Ready(_)) {
            self.request_restart(ctx);
            return false;
        }
        notify
    }

    fn request_restart(&mut self, ctx: &Context) {
        if platform::updates::guide_available() {
            self.restart = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else {
            self.error = Some("Feche o guia local antes de instalar a atualização.");
        }
    }

    pub(super) fn poll(&mut self, idle: bool) -> bool {
        if self.due(idle) {
            self.start();
        }
        if let State::Checking(w) = &self.state {
            let result = match w.result.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => Err(UpdateIssue::Other),
                Ok(r) => r,
            };
            if w.cancel.load(Ordering::Relaxed) {
                self.state = State::Idle;
                return false;
            }
            self.state = match result {
                Ok(Some(update)) => {
                    self.attempted = update.attempted();
                    self.on_exit = self.automatic && !self.attempted;
                    State::Ready(Box::new(update))
                }
                Ok(None) => State::Current,
                Err(issue) => State::Failed(issue),
            };
            return !self.on_exit && matches!(self.state, State::Ready(_));
        }
        false
    }

    pub(super) fn button(&self, ui: &Ui, r: Rect) -> bool {
        let ready = matches!(self.state.status(), Status::Ready(_));
        button(
            ui,
            r,
            "desktop-updates",
            ic::ARROWS_CLOCKWISE,
            if ready {
                tr("Atualizar")
            } else {
                tr("Atualizações")
            },
            if ready { Btn::Soft } else { Btn::Ghost },
        )
    }

    pub(super) fn panel(&mut self, ui: &mut Ui, r: Rect, activity: Activity) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let ctx = ui.ctx().clone();
        #[cfg(debug_assertions)]
        if matches!(self.state, State::Preview(_))
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::PageDown))
        {
            self.advance_preview();
        }

        let linux = cfg!(target_os = "linux");
        let header = rect(x, y, w, 54.);
        bg(ui, header, 12, accent_surface().gamma_multiply(0.6));
        border(ui, header, 12, rim());
        glyph(ui, pos2(x + 27., y + 27.), ic::PACKAGE, 23., accent_ink());
        strong(
            ui,
            pos2(x + 51., y + 27.),
            &format!("Manga {CURRENT}"),
            16.,
            tones().fg,
        );
        let (platform, icon) = if cfg!(target_os = "macos") {
            ("macOS  ·  Apple Silicon", ic::APPLE_LOGO)
        } else if linux {
            ("Linux  ·  x64", ic::LINUX_LOGO)
        } else {
            ("Windows  ·  x64", ic::WINDOWS_LOGO)
        };
        let system = text(
            ui,
            pos2(r.right() - 16., y + 27.),
            Align2::RIGHT_CENTER,
            platform,
            BOLD,
            13.,
            tones().sub,
        );
        glyph(
            ui,
            system.left_center() - vec2(17., 0.),
            icon,
            19.,
            tones().sub,
        );
        spoken_text(ui, system, platform);

        let options = rect(x, y + 66., w, 108.);
        bg(ui, options, 12, tones().body);
        border(ui, options, 12, rim());
        if let Some(reason) = self.disabled {
            glyph(
                ui,
                options.left_center() + vec2(28., 0.),
                ic::INFO,
                23.,
                accent_ink(),
            );
            paragraph(
                ui,
                rect(x + 53., options.top() + 19., w - 72., 70.),
                tr(reason),
                14.,
                tones().sub,
            );
            return;
        }
        glyph(
            ui,
            pos2(x + 26., y + 92.),
            ic::CLOUD_ARROW_DOWN,
            22.,
            accent_ink(),
        );
        strong(
            ui,
            pos2(x + 49., y + 92.),
            tr("Atualizações automáticas"),
            15.,
            tones().fg,
        );
        let mut automatic = self.automatic;
        if switch(
            ui,
            rect(x + w - 60., y + 77., 47., 30.),
            "automatic",
            &mut automatic,
        ) {
            self.preference(automatic);
        }
        let description = if linux && self.automatic {
            tr(
                "O Manga verifica ao abrir e a cada 6 horas. A instalação ocorre ao sair. O GitHub recebe seu IP, sem dados das salas.",
            )
        } else if linux {
            tr(
                "A busca é manual. O Manga confere a assinatura antes de instalar. O GitHub recebe seu IP, sem dados das salas.",
            )
        } else if self.automatic {
            tr(
                "O Manga busca atualizações ao abrir e a cada 6 horas. Para instalar, escolha Sair do Manga na bandeja. O GitHub recebe seu IP, sem dados das salas.",
            )
        } else {
            tr(
                "Use Verificar e baixar para buscar uma versão assinada. Você decide quando instalar. O GitHub recebe seu IP, sem dados das salas.",
            )
        };
        paragraph(
            ui,
            rect(x + 16., y + 114., w - 32., 55.),
            description,
            13.,
            tones().sub,
        );
        self.status(&ctx, ui, rect(x, y + 186., w, 147.), activity);
        if let Some(message) = self.error {
            paragraph(ui, rect(x, y + 344., w, 40.), tr(message), 13., GOLD);
        }
    }

    // Exercise the installed UI in an isolated QA profile, without a download channel.
    #[cfg(debug_assertions)]
    pub(super) fn preview(dir: &std::path::Path) -> Self {
        let mut demo = Self::configured(dir, None, None);
        demo.automatic = true;
        demo.state = State::Preview(Status::Idle);
        demo
    }

    // The QA input sequence advances the worker between screenshots rather
    // than waiting on wall-clock timers, network responses or disk writes.
    #[cfg(debug_assertions)]
    fn advance_preview(&mut self) {
        if let State::Preview(status) = &mut self.state {
            *status = match *status {
                Status::Checking(0) => Status::Checking(64),
                Status::Checking(_) => {
                    self.on_exit = self.automatic;
                    Status::Ready("2.0.3-qa")
                }
                _ => return,
            };
        }
    }

    fn status(&mut self, ctx: &Context, ui: &Ui, r: Rect, activity: Activity) {
        let (x, y, w) = (r.left() + 16., r.top() + 16., r.width() - 32.);
        bg(ui, r, 12, tones().body);
        border(ui, r, 12, rim());
        let state = self.state.status();
        let (icon, tint, summary) = match state {
            Status::Idle if activity.one_click() => (
                ic::ARROWS_CLOCKWISE,
                accent_ink(),
                tr("Se houver uma nova versão, o Manga vai instalá-la e reiniciar.").into(),
            ),
            Status::Idle => (
                ic::ARROWS_CLOCKWISE,
                accent_ink(),
                tr("Verifique se há uma versão nova.").to_owned(),
            ),
            Status::Current => (
                ic::CHECK_CIRCLE,
                GREEN,
                tr("Você já usa a versão mais recente.").into(),
            ),
            Status::Failed(issue) => (ic::WARNING_CIRCLE, GOLD, issue_message(issue).into()),
            Status::Cancelling => (
                ic::ARROWS_CLOCKWISE,
                tones().muted,
                tr("Cancelando…").into(),
            ),
            Status::Checking(0) => (
                ic::ARROWS_CLOCKWISE,
                accent_ink(),
                tr("Verificando a versão…").into(),
            ),
            Status::Checking(p) => (
                ic::CLOUD_ARROW_DOWN,
                accent_ink(),
                interpolate("Baixando atualização · {p}%", &[&p]),
            ),
            Status::Ready(version) => {
                let status = if self.on_exit && cfg!(target_os = "linux") {
                    tr("Instalação agendada ao sair do Manga.")
                } else if self.on_exit {
                    tr("Na bandeja, escolha Sair do Manga para instalar.")
                } else if self.attempted && cfg!(target_os = "linux") {
                    tr("A instalação anterior não foi concluída. Tente novamente.")
                } else if self.attempted {
                    tr("A instalação anterior não foi concluída. Feche o guia e tente de novo.")
                } else {
                    tr("Pronta para instalar.")
                };
                (
                    ic::CHECK_CIRCLE,
                    GREEN,
                    interpolate("Versão {} · {status}", &[&version, &status]),
                )
            }
        };
        glyph(ui, pos2(x + 12., y + 14.), icon, 24., tint);
        paragraph(
            ui,
            rect(x + 35., y + 4., w - 35., 42.),
            &summary,
            14.,
            tones().fg,
        );
        let right = rect(x + w - 225., r.bottom() - 56., 225., 40.);
        match state {
            Status::Checking(_) | Status::Cancelling => {
                ctx.request_repaint_after(Duration::from_millis(200));
                if let Status::Checking(p) = state
                    && p != 0
                {
                    let track = rect(x, y + 50., w, 6.);
                    bg(ui, track, 3, tones().field);
                    bg(
                        ui,
                        rect(x, track.top(), w * f32::from(p.min(100)) / 100., 6.),
                        3,
                        accent(),
                    );
                }
                if button(ui, right, "cancel", "", tr("Cancelar"), Btn::Sub) {
                    self.cancel();
                }
            }
            Status::Ready(_) => {
                if button(
                    ui,
                    rect(x, right.top(), 225., 40.),
                    "on-exit",
                    "",
                    if self.on_exit {
                        tr("Adiar instalação")
                    } else {
                        tr("Atualizar ao sair")
                    },
                    Btn::Sub,
                ) {
                    self.on_exit = !self.on_exit;
                    self.error = None;
                }
                if let Some(hint) = activity.restart_hint() {
                    paragraph(ui, rect(x, y + 43., w, 32.), hint, 12.5, GOLD);
                }
                if activity.can_restart()
                    && button(
                        ui,
                        right,
                        "restart",
                        "",
                        tr("Reiniciar e atualizar"),
                        Btn::Main,
                    )
                {
                    #[cfg(debug_assertions)]
                    if matches!(self.state, State::Preview(_)) {
                        return;
                    }
                    self.request_restart(ctx);
                }
            }
            _ => {
                if matches!(state, Status::Failed(_))
                    && button(
                        ui,
                        rect(x, right.top(), (right.left() - x - 12.).min(205.), 40.),
                        "update-releases",
                        "",
                        tr("Versões no GitHub"),
                        Btn::Sub,
                    )
                    && platform::PackageLink::Latest.open().is_err()
                {
                    self.error = Some("Não foi possível abrir o navegador padrão.");
                }
                let label = if activity.one_click() {
                    if !matches!(state, Status::Idle) {
                        paragraph(
                            ui,
                            rect(x, y + 45., w, 32.),
                            tr("Se houver uma nova versão, o Manga vai instalá-la e reiniciar."),
                            12.5,
                            tones().sub,
                        );
                    }
                    tr("Verificar e atualizar")
                } else {
                    tr("Verificar e baixar")
                };
                if button(ui, right, "check", "", label, Btn::Main) {
                    self.check_now(activity);
                }
            }
        }
    }

    pub(super) fn exit(&mut self) {
        // Collect a completed download even if the window closed between frames.
        self.poll(false);
        self.cancel();
        #[cfg(target_os = "linux")]
        if (self.on_exit || self.restart)
            && matches!(self.state, State::Ready(_))
            && let State::Ready(staged) = std::mem::replace(&mut self.state, State::Idle)
        {
            platform::updates::schedule(staged, self.restart);
        }
        #[cfg(windows)]
        if let State::Ready(staged) = &self.state
            && (self.on_exit || self.restart)
            && (!platform::updates::installed()
                || !platform::updates::guide_available()
                || staged.launch(self.restart).is_err())
        {
            platform::report(tr(
                "A atualização não foi iniciada. Feche o guia local e tente de novo em Início → Atualizações.",
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    #[cfg(debug_assertions)]
    fn preview_exercises_the_real_controls_without_files_or_a_worker() {
        let root = std::env::temp_dir().join(format!("dtalk-preview-{}", moxim::core::random_id()));
        let mut ui = Updates::preview(&root);
        assert_eq!(ui.phase(), "automatic");
        assert!(!ui.due(true));
        ui.preference(false);
        ui.start();
        assert_eq!(ui.phase(), "checking");
        ui.cancel();
        assert_eq!(ui.phase(), "manual");
        ui.start();
        ui.advance_preview();
        assert!(matches!(ui.state.status(), Status::Checking(64)));
        ui.advance_preview();
        assert_eq!(ui.phase(), "ready");
        ui.preference(true);
        assert_eq!(ui.phase(), "on-exit");
        ui.exit();
        assert!(ui.channel.is_none() && !ui.restart && !root.exists());
        assert!(matches!(ui.state, State::Preview(_)));
    }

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
    fn worker_reports_the_cause_and_allows_retry_without_restarting() {
        let root = std::env::temp_dir().join(format!("dtalk-failed-{}", moxim::core::random_id()));
        let mut ui = Updates::configured(&root, None, None);
        ui.automatic = false;
        for issue in [
            UpdateIssue::History,
            UpdateIssue::Verification,
            UpdateIssue::Check,
            UpdateIssue::Download,
            UpdateIssue::Validity,
            UpdateIssue::Version,
            UpdateIssue::Storage,
        ] {
            let (send, result) = mpsc::channel();
            ui.state = State::Checking(Worker {
                restart_when_ready: true,
                cancel: Arc::new(AtomicBool::new(false)),
                percent: Arc::new(AtomicU8::new(0)),
                result,
            });
            assert!(send.send(Err(issue)).is_ok());
            assert!(!ui.tick(&Context::default(), true, true));
            assert!(matches!(ui.state.status(), Status::Failed(reason) if reason == issue));
            assert!(!ui.busy() && !ui.restart && !ui.on_exit);
            assert_ne!(issue_message(issue), issue_message(UpdateIssue::Other));
        }
        assert!(!root.exists());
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
            restart_when_ready: false,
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

    #[test]
    fn only_explicit_idle_checks_can_restart_and_the_request_can_be_revoked() {
        assert_eq!(Activity::Idle.one_click(), cfg!(target_os = "linux"));
        for activity in [Activity::Connecting, Activity::Calling, Activity::Sharing] {
            assert!(!activity.one_click());
        }
        let root = std::env::temp_dir().join(format!("dtalk-restart-{}", moxim::core::random_id()));
        for (idle, viewing) in [(false, true), (true, false), (false, false)] {
            let mut ui = Updates::configured(&root, None, None);
            let (send, result) = mpsc::channel();
            ui.state = State::Checking(Worker {
                restart_when_ready: true,
                cancel: Arc::new(AtomicBool::new(false)),
                percent: Arc::new(AtomicU8::new(25)),
                result,
            });
            let ctx = Context::default();
            assert!(!ui.tick(&ctx, idle, viewing));
            assert!(!ui.tick(&ctx, true, true));
            assert!(matches!(&ui.state, State::Checking(w) if !w.restart_when_ready));
            assert!(send.send(Ok(None)).is_ok());
            assert!(!ui.tick(&ctx, true, true));
            assert!(!ui.restart && matches!(ui.state, State::Current));
        }
        assert!(!root.exists());
    }
}
