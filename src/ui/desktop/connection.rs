use super::*;

pub(super) struct Opening {
    pub(super) job: std::thread::JoinHandle<Result<Prepared>>,
    pub(super) id: Option<KeyId>,
    pub(super) foreground: bool,
}

impl Desktop {
    pub(super) fn vault(&self) -> LocalVault {
        LocalVault(self.home.dir.clone())
    }

    pub(super) fn refresh(&mut self) {
        match self.vault().saved() {
            Ok((list, failed)) => {
                self.saved = list;
                self.unreadable = failed;
            }
            Err(_) => {
                self.unreadable = self.unreadable.max(1);
                self.current_mut()
                    .notify(tr("Não foi possível atualizar a lista de servidores."));
            }
        }
    }

    pub(super) fn select(&mut self, ctx: &Context, id: KeyId) {
        if let Some(opening) = &mut self.opening
            && opening.id == Some(id)
        {
            opening.foreground = true;
            return;
        }
        if self.closing.contains_key(&id) {
            self.current_mut()
                .notify(tr("Salvando este servidor. Aguarde um instante."));
        } else if let Some(page) = self.open.get(&id) {
            if page.connected || self.active != Some(id) {
                self.focus(ctx, Some(id));
            } else {
                self.retry(ctx, id);
            }
        } else if let Some(info) = self.saved.iter().find(|info| info.server == id) {
            self.begin(ctx, Request::saved(info));
        } else {
            self.refresh();
            self.current_mut()
                .notify(tr("Este servidor não está mais salvo neste PC."));
        }
    }

    pub(super) fn begin(&mut self, ctx: &Context, request: Request) {
        self.begin_route(ctx, request, None);
    }

    pub(super) fn begin_route(&mut self, ctx: &Context, request: Request, route: Option<bool>) {
        if self.opening.is_some() || self.reroute.is_some() {
            self.current_mut()
                .notify(tr("Aguarde a abertura do servidor."));
            return;
        }
        let id = match &request.action {
            Open::Saved { server } => Some(*server),
            Open::Create { .. } => None,
            Open::Join { code } => self
                .vault()
                .preview(code)
                .ok()
                .map(|(invite, _)| invite.server()),
        };
        if let Some(key) = id
            && self.open.contains_key(&key)
        {
            self.select(ctx, key);
            return;
        }
        // DPAPI, signature checks and a large chat history must not block a call.
        self.quality.cancel();
        let vault = self.vault();
        let qa = self.home.qa;
        let wake = ctx.clone();
        let task = std::thread::Builder::new()
            .name("moxim-abrir".into())
            .spawn(move || {
                let ready = match route {
                    Some(only) => request.prepare_route(vault, qa, only),
                    None => request.prepare(vault, qa),
                };
                wake.request_repaint();
                ready
            });
        match task {
            Ok(job) => {
                self.opening = Some(Opening {
                    id,
                    job,
                    foreground: true,
                })
            }
            Err(_) => self
                .current_mut()
                .notify(tr("Não foi possível iniciar a abertura do servidor.")),
        }
    }

    pub(super) fn attach(
        &mut self,
        ctx: &Context,
        device: Prepared,
        foreground: bool,
    ) -> Result<()> {
        let server = device.0.summary().server;
        let mut page = self.home.server(ctx, device)?;
        page.foreground = foreground;
        self.open.insert(server, page);
        self.refresh();
        if foreground {
            self.focus(ctx, Some(server));
        }
        Ok(())
    }

    pub(super) fn close(&mut self, ctx: &Context, id: KeyId) {
        if self.active == Some(id) {
            self.focus(ctx, None);
        }
        if self.open.contains_key(&id) {
            self.closing.insert(id, false);
        }
    }

    pub(super) fn retry(&mut self, ctx: &Context, id: KeyId) {
        if self
            .open
            .get(&id)
            .and_then(|app| app.mesh.as_ref())
            .is_some_and(|control| !control.is_stopped())
        {
            self.current_mut()
                .notify(tr("Aguarde o encerramento da conexão."));
            return;
        }
        if self.active == Some(id) {
            self.focus(ctx, None);
        }
        if let Some(mut page) = self.open.remove(&id) {
            page.finish_chat();
        }
        self.refresh();
        if self.saved.iter().any(|s| s.server == id) {
            self.select(ctx, id);
        } else {
            self.current_mut().join_dialog();
        }
    }

    pub(super) fn poll_connections(&mut self, ctx: &Context) {
        if let Some(opening) = &self.opening {
            if opening.job.is_finished() {
                let task = self.opening.take().expect("completed opening");
                let foreground = task.foreground && self.current().dialog.is_none();
                let outcome = task
                    .job
                    .join()
                    .map_err(|_| anyhow::anyhow!(tr("A abertura do servidor foi interrompida.")))
                    .and_then(|ready| ready)
                    .and_then(|device| self.attach(ctx, device, foreground));
                if let Err(e) = outcome {
                    self.refresh();
                    self.current_mut().notify(e.to_string());
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
        }
        let mut done = Vec::new();
        for (&key, sent) in &mut self.closing {
            if let Some(mesh) = self.open.get(&key).and_then(|page| page.mesh.as_ref())
                && !mesh.is_stopped()
            {
                if !*sent {
                    *sent = mesh.request(Command::Shutdown).is_ok();
                }
            } else {
                done.push(key);
            }
        }
        if !done.is_empty() {
            for id in done {
                self.closing.remove(&id);
                if let Some(mut page) = self.open.remove(&id) {
                    page.finish_chat();
                }
            }
            self.refresh();
        }
        if self.opening.is_none()
            && let Some(pending) = self.reroute.take_if(|r| !self.open.contains_key(&r.id))
        {
            if let Some(info) = self.saved.iter().find(|info| info.server == pending.id) {
                // Keep the edited nickname and network preferences across the
                // orderly shutdown. Only explicit route changes authorize one.
                let mut request = pending
                    .edits
                    .map_or_else(|| Request::saved(info), |edits| *edits);
                if let Some(only) = pending.route {
                    request.choices.relay_only = only;
                }
                self.begin_route(ctx, request, pending.route);
            } else {
                self.current_mut().notify(tr(
                    "Não foi possível reabrir o servidor. Confira o acesso salvo.",
                ));
            }
        }
        if !self.closing.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        if self.last_update.elapsed() >= Duration::from_millis(200) {
            self.last_update = Instant::now();
            let mut sort = false;
            for (&key, page) in &self.open {
                let Some(mesh) = &page.mesh else {
                    continue;
                };
                let view = mesh.view();
                if !view.ready {
                    continue;
                }
                if let Some(saved) = self.saved.iter_mut().find(|s| s.server == key) {
                    sort |= view.info.name != saved.name;
                    *saved = view.info;
                } else if self.vault().exists(key) {
                    // Membership becomes persistent only after the owner's grant.
                    self.saved.push(view.info);
                    if self.active == Some(key) {
                        self.recent = Some(key);
                        self.reveal = Some(key);
                    }
                    sort = true;
                }
            }
            let mut failure = None;
            self.open.retain(|key, page| {
                if Some(*key) != self.active
                    && !page.connected
                    && !self.closing.contains_key(key)
                    && page.mesh.as_ref().is_some_and(|m| m.is_stopped())
                    && !self.saved.iter().any(|s| s.server == *key)
                    && !page.report_export.busy()
                {
                    failure = page
                        .connection_error
                        .clone()
                        .or_else(|| Some(tr("A entrada no servidor foi interrompida.").to_owned()));
                    return false;
                }
                true
            });
            if let Some(reason) = failure {
                self.current_mut().notify(reason);
            }
            if sort {
                self.saved
                    .sort_by_cached_key(|s| (s.name.to_lowercase(), s.server));
            }
        }
    }
}
