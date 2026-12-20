//! A single diagnostic belongs to the desktop. Check every open server,
//! including background tabs, before starting or continuing an Internet test.
use super::*;
use platform::quality::{Access, Congestion, Event, Local, Sample, Task};
mod panel;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    Local,
    Manual,
    Automatic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pause {
    Busy,
    Update,
    None,
}

fn public(info: &Summary) -> bool {
    info.policy != peer_rooms::Policy::Isolated
        && info.choices.internet
        && !info.choices.relay_only
        && info.network.is_none()
}

fn scope(blocked: bool, saved: &[Summary], open: impl Iterator<Item = KeyId>) -> Scope {
    if blocked {
        return Scope::Local;
    }
    let mut any_open = false;
    for key in open {
        if !saved.iter().any(|s| s.server == key && public(s)) {
            return Scope::Local;
        }
        any_open = true;
    }
    if saved.is_empty() {
        Scope::Manual
    } else if saved.iter().all(public) {
        Scope::Automatic
    } else if any_open {
        Scope::Manual
    } else {
        Scope::Local
    }
}

impl Desktop {
    pub(super) fn probe_scope(&self) -> Scope {
        scope(
            self.quality.local_only || self.unreadable > 0 || self.opening.is_some(),
            &self.saved,
            self.open.keys().copied(),
        )
    }

    pub(super) fn probe_pause(&self) -> Pause {
        if self.update_activity() != updates::Activity::Idle
            || self.open.values().any(|p| p.joining)
        {
            Pause::Busy
        } else if self.updates.busy() {
            Pause::Update
        } else {
            Pause::None
        }
    }
}

pub(super) struct Check {
    pub(super) monitor: Option<platform::quality::Monitor>,
    preference: PathBuf,
    local_only: bool,
    automatic: bool,
    pending: bool,
    error: bool,
    local: Local,
    job: Option<Task>,
    testing: bool,
    stage: &'static str,
    result: Option<Sample>,
    measured_at: String,
    notice: Option<&'static str>,
}

impl Check {
    pub fn new(ctx: &Context, dir: &std::path::Path, local_only: bool) -> Self {
        let preference = dir.join("teste-conexao.json");
        let automatic = storage::read::<bool>(&preference).unwrap_or_else(|e| {
            e.downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        });
        let mut check = Self {
            monitor: None,
            preference,
            local_only,
            automatic,
            pending: automatic,
            error: false,
            local: Local::default(),
            job: None,
            testing: false,
            stage: "",
            result: None,
            measured_at: String::new(),
            notice: None,
        };
        check.start(ctx, None);
        check
    }

    fn start(&mut self, ctx: &Context, online: Option<bool>) {
        if self.job.is_some() {
            return;
        }
        self.notice = None;
        self.testing = online.is_some();
        if self.testing {
            self.pending = false;
        }
        self.stage = tr("Verificando a rede local…");
        self.job = Task::start(ctx, online).ok();
        if self.job.is_none() {
            self.failed();
        }
    }

    fn failed(&mut self) {
        self.job = None;
        self.notice = Some(tr("Teste indisponível. Tente de novo mais tarde."));
    }

    pub fn cancel(&mut self) {
        if self.testing && self.job.take().is_some() {
            self.notice = Some(tr("Medição interrompida."));
        }
    }

    fn preference(&mut self, automatic: bool) {
        self.error = storage::save(&self.preference, &automatic).is_err();
        if self.error && automatic {
            return;
        }
        self.automatic = automatic;
        if !automatic {
            self.pending = false;
            self.cancel();
        }
    }

    pub fn poll(&mut self, ctx: &Context, scope: Scope, pause: Pause) {
        use std::sync::mpsc::TryRecvError;
        if scope == Scope::Local || pause != Pause::None {
            self.cancel();
        }
        if scope == Scope::Local && self.result.take().is_some() {
            // A prior Internet sample must not appear as an isolated measurement.
            if let Some(monitor) = &self.monitor {
                monitor.tested(None);
            }
        }
        while let Some(task) = self.job.as_ref() {
            match task.events.try_recv() {
                Ok(Event::Local(local)) => {
                    self.local = local;
                    if !self.testing {
                        self.job = None;
                        self.result = None;
                    }
                }
                Ok(Event::Progress(step)) => self.stage = step,
                Ok(Event::Result(sample)) => {
                    self.job = None;
                    if let Some(sample) = sample {
                        if let Some(monitor) = &self.monitor {
                            monitor.tested(sample.up);
                        }
                        self.result = Some(sample);
                        self.measured_at = platform::formatted_time(now());
                    } else {
                        self.failed();
                    }
                }
                Err(TryRecvError::Disconnected) => self.failed(),
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(150));
                    break;
                }
            }
        }
        if self.job.is_none()
            && self.pending
            && self.automatic
            && scope == Scope::Automatic
            && pause == Pause::None
            && self.local.access == Access::Online
        {
            self.start(ctx, Some(false));
        }
    }

    #[cfg(debug_assertions)]
    pub fn observation(&self) -> serde_json::Value {
        serde_json::json!({"automatic":self.automatic,"external":self.job.is_some() && self.testing,
            "sample":self.result.is_some(),"running":self.job.is_some()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peer_rooms::{Choices, Help, Policy};

    fn server(policy: Policy) -> Summary {
        let key = iroh::SecretKey::generate().public();
        Summary {
            server: key,
            name: String::new(),
            icon: 0,
            photo: None,
            policy,
            owner: true,
            scope: 0,
            profile: Profile {
                name: "QA".into(),
                avatar: 0,
            },
            choices: Choices::default(),
            local: Default::default(),
            network: None,
        }
    }

    #[test]
    fn only_public_profiles_allow_automatic_measurements() {
        let mut group = server(Policy::Hybrid);
        let local = server(Policy::Isolated);
        let choose = |s: &Summary| scope(false, std::slice::from_ref(s), std::iter::once(s.server));
        assert_eq!(choose(&group), Scope::Automatic);
        assert_eq!(choose(&local), Scope::Local);
        assert_eq!(scope(false, &[], std::iter::empty()), Scope::Manual);
        let all = vec![group.clone(), local.clone()];
        assert_eq!(scope(false, &all, std::iter::empty()), Scope::Local);
        assert_eq!(
            scope(false, &all, std::iter::once(group.server)),
            Scope::Manual
        );
        assert_eq!(
            scope(false, &all, [group.server, local.server].into_iter()),
            Scope::Local
        );
        assert_eq!(
            scope(true, &all, std::iter::once(group.server)),
            Scope::Local
        );
        group.choices.internet = false;
        assert_eq!(choose(&group), Scope::Local);
        group.choices.internet = true;
        group.choices.relay_only = true;
        assert_eq!(choose(&group), Scope::Local);
        group.choices.relay_only = false;
        group.network = Some("private".into());
        assert_eq!(choose(&group), Scope::Local);
        let mut choices = local.choices;
        choices.help = Help::Blind;
        let effective = choices.effective(Policy::Isolated);
        assert_eq!(effective.help, Help::Never);
        assert!(!effective.internet);
    }

    #[test]
    fn a_pending_transfer_never_blocks_ui_or_survives_a_call_or_an_isolated_room() {
        let ctx = Context::default();
        fonts(&ctx);
        let mut check = Check::new(&ctx, std::path::Path::new("network-test-unused"), true);
        check.pending = false;
        let (task, send, mut canceled) = Task::pending();
        check.job = Some(task);
        check.testing = true;
        send.send(Event::Local(Local {
            access: Access::Online,
            ..Default::default()
        }))
        .unwrap();
        send.send(Event::Progress("Medindo upload…")).unwrap();
        // No result is produced until after the UI has had time to render.
        for i in 0..5 {
            check.poll(&ctx, Scope::Automatic, Pause::None);
            let mut frame = ctx.run_ui(
                RawInput {
                    time: Some(i as f64),
                    ..Default::default()
                },
                |ui| {
                    check.panel(
                        ui,
                        rect(25., 25., 620., 436.),
                        Scope::Automatic,
                        Pause::None,
                    );
                },
            );
            assert!(!frame.shapes.is_empty());
            frame.textures_delta.clear();
            assert!(check.job.is_some());
        }
        check.poll(&ctx, Scope::Automatic, Pause::Busy);
        assert!(check.job.is_none() && canceled.try_recv().is_err());
        assert!(send.send(Event::Result(Some(Sample::default()))).is_err());
        for (scope, pause) in [
            (Scope::Local, Pause::None),
            (Scope::Automatic, Pause::Update),
        ] {
            let (task, send, mut canceled) = Task::pending();
            check.job = Some(task);
            check.poll(&ctx, scope, pause);
            assert!(matches!(
                canceled.try_recv(),
                Err(tokio::sync::oneshot::error::TryRecvError::Closed)
            ));
            assert!(send.send(Event::Result(None)).is_err());
        }
    }

    #[test]
    fn startup_renders_fast_slow_variable_and_unavailable_estimates() {
        let ctx = Context::default();
        fonts(&ctx);
        for (down, up, jitter, access) in [
            (200., 60., 1., Access::Online),
            (0.8, 0.1, 5., Access::Online),
            (8., 0.6, 135., Access::Online),
            (0., 0., 0., Access::Offline),
        ] {
            let mut check = Check::new(&ctx, std::path::Path::new("network-test-unused"), true);
            let (task, send, _stop) = Task::pending();
            check.job = Some(task);
            check.testing = access != Access::Offline;
            check.pending = false;
            send.send(Event::Local(Local {
                access,
                ..Default::default()
            }))
            .unwrap();
            if check.testing {
                send.send(Event::Result(Some(Sample {
                    down: Some(down),
                    up: Some(up),
                    jitter: Some(jitter),
                    ..Default::default()
                })))
                .unwrap();
            }
            check.poll(&ctx, Scope::Manual, Pause::None);
            assert!(check.job.is_none());
            let mut frame = ctx.run_ui(RawInput::default(), |ui| {
                check.panel(ui, rect(25., 25., 620., 436.), Scope::Manual, Pause::None);
            });
            assert!(!frame.shapes.is_empty());
            frame.textures_delta.clear();
            assert_eq!(
                check.result.and_then(|v| v.up),
                (access == Access::Online).then_some(up)
            );
        }
    }
}
