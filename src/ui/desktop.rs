//! One native window owns the server list and the lifetime of its pages.
//! Only a user action attaches a local identity to a network.
use super::*;
use crate::platform::{
    Prepared,
    entry::{Open, Request},
    peers::LocalVault,
};
use peer_rooms::{Command, PublicKey as KeyId, Summary};
use std::collections::BTreeMap;

mod archive;
mod calls;
mod connection;
mod navigation;
mod notifications;
#[cfg(debug_assertions)]
mod observations;
mod quality;
mod reports;
mod scale;
mod tour;
mod updates;
use calls::Calls;
use connection::Opening;

pub(super) enum Nav {
    Hide,
    Home,
    Welcome,
    Select(KeyId),
    Open(Box<Request>),
    EditSaved(Box<Request>, Option<bool>),
    Route(KeyId, bool),
    Retry(KeyId),
    Close(KeyId),
    Refresh,
    EraseReports,
    Archive(privacy::Transfer),
    Preferences,
    Voice(Uid),
    Transfer(KeyId, Uid),
    ReturnToCall,
    CallAudio,
}

struct Reconnect {
    id: KeyId,
    route: Option<bool>,
    edits: Option<Box<Request>>,
}

pub struct Desktop {
    #[cfg(target_os = "macos")]
    _window: platform::WindowEvents,
    scale: scale::WindowScale,
    home: App,
    tour: Option<onboarding::Tour>,
    first_frame: bool,
    tray: Option<platform::Tray>,
    brand_color: Option<([u8; 3], bool)>,
    notifications: notifications::Alerts,
    #[cfg(target_os = "linux")]
    launcher: Option<platform::Launcher>,
    updates: updates::Updates,
    quality: quality::Check,
    saved: Vec<Summary>,
    server_icons: server_icon::Visible,
    unreadable: usize,
    open: BTreeMap<KeyId, App>,
    active: Option<KeyId>,
    recent: Option<KeyId>,
    reveal: Option<KeyId>,
    opening: Option<Opening>,
    reroute: Option<Reconnect>,
    closing: BTreeMap<KeyId, bool>,
    calls: Calls,
    purge: Option<reports::Purge>,
    archive: Option<archive::Running>,
    last_update: Instant,
    last_motion_check: Option<Instant>,
    last_cache_check: Instant,
}

impl Desktop {
    pub fn new(cc: &eframe::CreationContext<'_>, launch: Launch) -> Result<Self> {
        let Launch {
            dir,
            peer,
            qa,
            open_audio,
            zoom,
        } = launch;
        let mut app = Self {
            #[cfg(target_os = "macos")]
            _window: platform::WindowEvents::new(cc),
            scale: scale::WindowScale::new(zoom),
            quality: quality::Check::new(&cc.egui_ctx, &dir, qa || peer.is_some()),
            updates: updates::Updates::new(&dir, qa || peer.is_some()),
            home: App::home(cc, dir, qa, zoom)?,
            tray: None,
            brand_color: None,
            notifications: Default::default(),
            #[cfg(target_os = "linux")]
            launcher: (!qa && peer.is_none()).then(platform::Launcher::default),
            tour: None,
            first_frame: false,
            saved: Vec::new(),
            server_icons: Default::default(),
            unreadable: 0,
            open: Default::default(),
            active: None,
            recent: None,
            reveal: None,
            opening: None,
            reroute: None,
            closing: Default::default(),
            calls: Calls::default(),
            purge: None,
            archive: None,
            last_update: Instant::now(),
            last_motion_check: None,
            last_cache_check: Instant::now(),
        };
        match platform::quality::Monitor::start(app.home.upload.clone()) {
            Ok(monitor) => app.quality.monitor = Some(monitor),
            Err(_) => app
                .home
                .notify(tr("Não foi possível acompanhar o upload deste PC.")),
        }
        #[cfg(debug_assertions)]
        if qa
            && std::env::args().any(|a| {
                matches!(
                    a.as_str(),
                    "--test=update-default" | "--test=p2p-update-default"
                )
            })
        {
            app.updates = updates::Updates::preview(&app.home.dir);
        }
        #[cfg(debug_assertions)]
        let tray_trial = qa && std::env::args().any(|a| a == "--test=p2p-tray");
        #[cfg(not(debug_assertions))]
        let tray_trial = false;
        if !qa || tray_trial {
            app.tray = platform::install_tray(cc, &app.home.dir, peer.is_some());
        }
        app.refresh();
        app.recent = LocalVault(app.home.dir.clone()).recent();
        let new_install = peer.is_none()
            && !open_audio
            && !app.home.prefs.appearance.welcomed
            && app.saved.is_empty()
            && app.unreadable == 0;
        if new_install && (!qa || std::env::args().any(|a| a == "--qa-onboarding")) {
            app.begin_tour(true);
        }
        if let Some(device) = peer {
            app.attach(&cc.egui_ctx, device, true)?;
        }
        if open_audio {
            app.current_mut().microphone_dialog();
        }
        Ok(app)
    }

    fn current(&self) -> &App {
        self.active
            .and_then(|id| self.open.get(&id))
            .unwrap_or(&self.home)
    }
    fn current_mut(&mut self) -> &mut App {
        self.active
            .and_then(|id| self.open.get_mut(&id))
            .unwrap_or(&mut self.home)
    }

    fn focus(&mut self, ctx: &Context, target: Option<KeyId>) {
        if let Some(pending) = &mut self.opening {
            pending.foreground = pending.id.is_some() && pending.id == target;
        }
        if self.active == target {
            return;
        }
        let previous = self.current_mut();
        let follow_hub = previous.hub.open && !previous.hub.is_private() && target.is_some();
        previous.fullscreen(ctx, false);
        previous.foreground = false;
        previous.finish_preferences();
        previous.dialog = None;
        previous.crop = None;
        previous.peer_code = None;
        previous.toast = None;
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        #[cfg(debug_assertions)]
        let checks = if self.home.qa {
            Some(std::mem::replace(
                &mut self.current_mut().checks,
                qa::Checks::new(),
            ))
        } else {
            None
        };
        self.active = target;
        self.reveal = target;
        if target.is_some_and(|id| self.saved.iter().any(|s| s.server == id)) {
            self.recent = target;
        }
        let page = self.current_mut();
        #[cfg(debug_assertions)]
        if let Some(checks) = checks {
            page.checks = checks;
        }
        page.foreground = true;
        page.last_motion = Instant::now();
        // Switching servers inside the hub follows the user's current
        // task. The destination keeps its own queue, filter and tab.
        if follow_hub && !page.hub.open && !page.recording_note() {
            page.enter_hub();
        } else if let Some(peer) = page.inbox.open {
            page.open_private(peer);
        } else if page.chat_open
            || page
                .channel(page.focus)
                .is_some_and(|r| r.kind == Kind::Text)
        {
            page.activate_chat(Thread::Room(page.focus));
        }
        ctx.request_repaint();
    }

    fn navigate(&mut self, ctx: &Context, nav: Nav) {
        match nav {
            Nav::Hide => {
                if !self.tray.as_ref().is_some_and(platform::Tray::hide) {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
            }
            Nav::Home => self.focus(ctx, None),
            Nav::Welcome => {
                self.focus(ctx, None);
                self.begin_tour(false);
            }
            Nav::Select(id) => self.select(ctx, id),
            Nav::Open(request) => self.begin(ctx, *request),
            Nav::EditSaved(request, route) => {
                let Open::Saved { server } = request.action else {
                    return;
                };
                if !self.open.contains_key(&server) {
                    self.begin_route(ctx, *request, route);
                } else if self.call() == Some(server)
                    || self.open[&server].voice != 0
                    || self.open[&server].on_air()
                    || self.opening.is_some()
                    || self.reroute.is_some()
                {
                    self.current_mut().notify(tr(
                        "Saia da chamada e aguarde a conexão terminar para mudar de rota.",
                    ));
                } else {
                    self.reroute = Some(Reconnect {
                        id: server,
                        route,
                        edits: Some(request),
                    });
                    self.close(ctx, server);
                }
            }
            Nav::Route(key, only) => {
                if self.call() == Some(key)
                    || self.opening.is_some()
                    || self.reroute.is_some()
                    || self
                        .open
                        .get(&key)
                        .is_none_or(|p| p.voice != 0 || p.on_air())
                {
                    self.current_mut().notify(tr(
                        "Saia da chamada e aguarde a conexão terminar para mudar de rota.",
                    ));
                } else {
                    self.reroute = Some(Reconnect {
                        id: key,
                        route: Some(only),
                        edits: None,
                    });
                    self.close(ctx, key);
                }
            }
            Nav::Retry(id) => self.retry(ctx, id),
            Nav::Close(id) => self.close(ctx, id),
            Nav::Refresh => self.refresh(),
            Nav::EraseReports => self.erase_reports(ctx),
            Nav::Archive(task) => self.begin_archive(ctx, task),
            Nav::Preferences => {
                let prefs = &self.current().prefs;
                self.preferences(
                    prefs.game_keys,
                    prefs.talk,
                    prefs.forward_percent,
                    prefs.files,
                    prefs.appearance,
                );
            }
            Nav::Voice(room) => self.join_voice(room),
            Nav::Transfer(from, room) => self.transfer(from, room),
            Nav::ReturnToCall => self.show_call(ctx),
            Nav::CallAudio => {
                self.show_call(ctx);
                self.current_mut().microphone_dialog();
            }
        }
        ctx.request_repaint();
    }

    fn preferences(
        &mut self,
        keys: bool,
        talk: PushToTalk,
        percent: Option<u8>,
        files: platform::peers::FilePreferences,
        appearance: appearance::Appearance,
    ) {
        self.home.upload.set_percent(percent);
        if self.home.prefs.game_keys != keys
            || self.home.prefs.talk != talk
            || self.home.prefs.forward_percent != percent
            || self.home.prefs.files != files
            || self.home.prefs.appearance != appearance
        {
            self.home.prefs.talk = talk;
            self.home.prefs.game_keys = keys;
            self.home.prefs.forward_percent = percent;
            self.home.prefs.files = files;
            self.home.prefs.appearance = appearance;
            self.home.save_prefs();
        }
        self.last_motion_check = None;
        for page in self.open.values_mut() {
            page.prefs.game_keys = keys;
            page.prefs.forward_percent = percent;
            page.prefs.files = files;
            page.prefs.appearance = appearance;
            if let Some(base) = &mut page.media_defaults {
                base.relay_only = self.home.prefs.relay_only;
            }
            if page.prefs.talk != talk {
                page.prefs.talk = talk;
                page.apply_talk();
            }
            page.defaults_changed |= self.active.is_none();
        }
    }

    fn content(&mut self, ui: &mut Ui, root: Rect) {
        let ctx = ui.ctx().clone();
        let page = self.current_mut();
        page.hotkeys(&ctx);
        if page.fullscreen {
            page.video_panel(ui, root, true);
            return;
        }
        page.paint_wallpaper(ui, root);
        let height = if root.height() < 680. { 48. } else { 54. };
        let bar = page.titlebar(ui, rect(root.left(), root.top(), root.width(), height));
        let body = Rect::from_min_max(root.left_top() + vec2(0., height), root.max);
        let progress = transition(&ctx, page.scope.with("channels"), !page.compact, 0.19);
        self.navigation(ui, bar, body);
        if self.active.is_none() {
            self.welcome(ui, body);
        } else {
            let page = self.current_mut();
            let mut child = ui.new_child(UiBuilder::new().id_salt(page.scope).max_rect(body));
            child.set_clip_rect(body);
            if !page.connected {
                page.offline(&mut child, body);
            } else if page.guilds.is_empty() {
                page.connecting(&mut child, body);
                ctx.request_repaint_after(Duration::from_millis(60));
            } else {
                page.shell(&mut child, body, progress);
            }
        }
        self.current().resize(ui, root);
    }

    fn update_activity(&self) -> updates::Activity {
        use updates::Activity;
        if self.opening.is_some() || self.archive.is_some() || self.reroute.is_some() {
            Activity::Connecting
        } else if self
            .open
            .values()
            .any(|p| p.capture.is_some() || (p.voice != 0 && p.on_air()))
        {
            Activity::Sharing
        } else if self.call().is_some() {
            Activity::Calling
        } else {
            Activity::Idle
        }
    }
}

impl eframe::App for Desktop {
    #[cfg(debug_assertions)]
    fn raw_input_hook(&mut self, _: &Context, raw: &mut RawInput) {
        if self.home.qa {
            let page = self.current_mut();
            page.checks.events(raw, &page.dir);
            qa::frame();
        }
    }
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.scale.update(ctx);
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            let talk = self.home.prefs.talk;
            let pressed = talk.enabled
                && ctx.input(|i| {
                    i.focused
                        && match talk.key {
                            TalkKey::F2 => i.key_down(Key::F2),
                            TalkKey::F3 => i.key_down(Key::F3),
                            TalkKey::F5 => i.key_down(Key::F5),
                            TalkKey::F6 => i.key_down(Key::F6),
                            TalkKey::F7 => i.key_down(Key::F7),
                            TalkKey::F12 => i.key_down(Key::F12),
                            TalkKey::Mouse4 => i.pointer.button_down(PointerButton::Extra1),
                            TalkKey::Mouse5 => i.pointer.button_down(PointerButton::Extra2),
                        }
                });
            TalkKey::focus(pressed.then_some(talk.key));
            if pressed {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        }
        if self
            .last_motion_check
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            self.last_motion_check = Some(Instant::now());
            let duration = if !self.home.prefs.appearance.reduced && platform::animations_enabled()
            {
                0.15
            } else {
                0.0
            };
            if ctx.global_style().animation_time != duration {
                ctx.global_style_mut(|s| s.animation_time = duration);
            }
        }
        if self.last_cache_check.elapsed() >= Duration::from_secs(3600) {
            self.last_cache_check = Instant::now();
            let vault = self.vault();
            let _ = std::thread::Builder::new()
                .name("manga-cache".into())
                .spawn(move || {
                    // Retry on the next pass if a removable drive is offline.
                    let _ = vault.expire_files();
                });
        }
        self.home.pump(ctx);
        self.home.poll_report_export(ctx);
        if std::mem::take(&mut self.home.photo.changed) {
            for page in self.open.values_mut() {
                page.photo.invalidate_default();
            }
        }
        for page in self.open.values_mut() {
            page.pump(ctx);
            page.refresh_defaults(&self.home.prefs);
            page.poll_report_export(ctx);
        }
        self.update_chat_alerts(ctx);
        self.poll_connections(ctx);
        self.poll_purge(ctx);
        self.poll_archive(ctx);
        self.poll_calls(ctx);
        let idle = self.update_activity() == updates::Activity::Idle;
        let viewing_updates = self.current().viewing_updates();
        if self.updates.tick(ctx, idle, viewing_updates) && !viewing_updates {
            self.current_mut()
                .notify(tr("Atualização pronta. Veja Configurações → Atualizações."));
        }
        self.quality
            .poll(ctx, self.probe_scope(), self.probe_pause());
        #[cfg(debug_assertions)]
        if self.home.qa {
            self.current_mut().qa_logic(ctx);
        }
    }
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let root = ui.max_rect();
        self.home.prefs.appearance.activate(ui.ctx());
        let ctx = ui.ctx().clone();
        ctx.request_repaint_after(Duration::from_secs(1));
        if ctx.input(|i| i.pointer.delta() != Vec2::ZERO || i.pointer.any_click()) {
            self.current_mut().last_motion = Instant::now();
        }
        bg(ui, root, 0, tones().body);
        let in_call = self.call().is_some();
        let [red, green, blue, _] = logo_fill().to_array();
        let color = [red, green, blue];
        let dot = self.notifications.unread;
        if self.brand_color != Some((color, dot)) {
            let icon = platform::brand::icon(color);
            #[cfg(target_os = "linux")]
            if self.brand_color.is_none_or(|(old, _)| old != color)
                && let Some(launcher) = &mut self.launcher
            {
                // The on-disk launcher must never retain transient chat state.
                launcher.theme(self.home.prefs.appearance.palette, Arc::new(icon.clone()));
            }
            let icon = Arc::new(platform::brand::unread(icon, dot));
            ctx.send_viewport_cmd(ViewportCommand::Icon(Some(icon)));
            self.brand_color = Some((color, dot));
        }
        if let Some(tray) = self.tray.as_mut() {
            tray.update(in_call, color, dot);
        }
        if let Some(action) = platform::next_tray_request()
            && in_call
            && self.current().dialog.is_none()
            && self.tour.is_none()
            && self.purge.is_none()
            && self.archive.is_none()
        {
            self.show_call(&ctx);
            let page = self.current_mut();
            if page.fullscreen {
                page.fullscreen(&ctx, false);
            }
            match action {
                platform::TrayRequest::Leave => {
                    page.dialog = Some(Dialog::Confirm(dialogs::Confirm::Leave))
                }
                _ => {
                    let button = if action == platform::TrayRequest::Microphone {
                        dialogs::AudioButton::CallMic
                    } else {
                        dialogs::AudioButton::CallHeadphones
                    };
                    page.quick_audio = None;
                    page.audio_menu(button, root.center_bottom() - vec2(0., 50.), true);
                }
            }
        }
        #[cfg(target_os = "macos")]
        {
            let command = platform::take_menu_command();
            if self.tour.is_none() && self.archive.is_none() && self.purge.is_none() {
                let page = self.current_mut();
                if command == 11 {
                    ctx.input_mut(|i| {
                        i.events.push(egui::Event::Key {
                            key: Key::F,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: Modifiers {
                                command: true,
                                mac_cmd: true,
                                ..Default::default()
                            },
                        })
                    });
                } else if page.dialog.is_none() {
                    match command {
                        5 => page.settings_dialog(),
                        6 => page.updates_dialog(),
                        14 => page.dialog = Some(Dialog::Help),
                        _ => (),
                    }
                }
            }
        }
        self.call_shortcuts(&ctx);
        self.current_mut().other_call = self.call().is_some_and(|key| Some(key) != self.active);
        if self.tour.is_some() {
            self.show_tour(ui, root);
        } else {
            self.content(ui, root);
        }
        self.current_mut().show_quick_audio(&ctx);
        if self.archive.is_some() {
            self.archive_overlay(&ctx);
        } else if self.purge.is_some() {
            Modal::new(Id::unique("purging-reports")).show(&ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Parando as coletas e apagando os registros…"));
                });
            });
        } else {
            let activity = self.update_activity();
            let scope = self.probe_scope();
            let pause = self.probe_pause();
            let page = self
                .active
                .and_then(|id| self.open.get_mut(&id))
                .unwrap_or(&mut self.home);
            page.dialogs(
                &ctx,
                platform::previews::Host::new(frame),
                |ui, r| self.updates.panel(ui, r, activity),
                |ui, r| self.quality.panel(ui, r, scope, pause),
            );
        }
        self.current().overlay(&ctx, root);
        #[cfg(debug_assertions)]
        if self.home.qa {
            if let Some(tag) = self.current().checks.checkpoint() {
                self.observe(tag);
            }
            self.current_mut().qa_frame(&ctx);
        }
        if let Some(nav) = self.current_mut().nav.take() {
            self.navigate(&ctx, nav);
        }
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        self.quality.cancel();
        self.finish_archive();
        if let Some(pending) = self.opening.take() {
            let _ = pending.job.join();
        }
        self.calls.keys = None;
        self.home.finish_preferences();
        for page in self.open.values_mut() {
            page.finish_chat();
            page.finish_preferences();
        }
        for page in self.open.values() {
            if let Some(mesh) = &page.mesh {
                let _ = mesh.request(Command::Shutdown);
            }
        }
        for page in self.open.values() {
            if let Some(mesh) = &page.mesh {
                mesh.shutdown();
                #[cfg(debug_assertions)]
                if page.qa && mesh.is_stopped() {
                    let _ = std::fs::write(page.dir.join("qa-server-closed"), []);
                }
            }
        }
        if self.purge.is_some()
            && self
                .open
                .values()
                .all(|p| p.mesh.as_ref().is_none_or(|c| c.is_stopped()))
        {
            let _ = self.vault().erase_reports();
        }
        self.open.clear();
        if let Some(last) = self.recent
            && self.saved.iter().any(|s| s.server == last)
        {
            let vault = LocalVault(self.home.dir.clone());
            if vault.recent() != Some(last) {
                let _ = vault.remember(last);
            }
        }
        if let Some(gl) = gl {
            self.home.renderer.destroy(gl);
        }
        #[cfg(target_os = "linux")]
        drop(self.launcher.take());
        self.updates.exit();
    }
}
