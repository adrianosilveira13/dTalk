mod appearance;
mod board;
mod chat;
mod crop;
mod desktop;
mod dialogs;
pub use desktop::Desktop;
use desktop::Nav;
mod hub;
mod inbox;
mod media_preferences;
mod onboarding;
mod paths;
mod photo;
mod privacy;
#[cfg(debug_assertions)]
mod qa;
mod renderer;
mod server_icon;
mod shell;
mod theme;
mod voice;
mod wall;
mod waveform;

use crate::platform::{self, Launch};
use anyhow::Result;
use dialogs::Dialog;
use eframe::egui::{self, *};
use egui_phosphor::regular as ic;
use inbox::{Inbox, Thread};
use moxim::{
    core::{
        Chat, Client, DirectAction, DirectUpdate, Guild, Id as Uid, Kind, MAX_CHAT, MAX_NAME,
        MAX_TEXT, Person, Profile, Quality, Room, Screen, Server, clean_name, now, storage,
    },
    i18n::{interpolate, tr},
    media::{
        audio::{self, Volume},
        session::{Action, Session, Stats, TalkKey, Update},
        sources::{self, Target},
        video::{Capture, Codec, Rate},
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use theme::*;

#[cfg(test)]
pub(crate) fn test_logo_colors() -> Vec<[u8; 3]> {
    let ctx = Context::default();
    let colors = (0..PALETTES.len())
        .map(|i| {
            set_palette(&ctx, i as u8);
            let [r, g, b, _] = logo_fill().to_array();
            [r, g, b]
        })
        .collect();
    set_palette(&ctx, 0);
    colors
}

/// Errors surfaced by the peer worker can carry URLs, a decoder's input or
/// a remote reason. Only complete, known diagnostic literals may be echoed.
/// User content, chat and explicit local actions use their own paths.
fn peer_notice(source: &str) -> &'static str {
    if !source.contains(['{', '}'])
        && let Some(text) = moxim::i18n::known_message(source)
    {
        return text;
    }
    tr("Não foi possível concluir a ação. Confira a conexão e tente de novo.")
}

#[test]
fn peer_notices_keep_actionable_errors_but_never_echo_external_values() {
    let revoked = "O proprietário revogou seu acesso.";
    assert_eq!(peer_notice(revoked), tr(revoked));
    for secret in [
        "https://relay.invalid/?secret=fixture",
        "P2PN1-synthetic-network",
        "invalid type: string \"private chat text\"",
        "/private/home/profile.json",
        "203.0.113.9:9012",
        "device_01",
    ] {
        let raw = format!("{revoked}\n{secret}");
        assert_eq!(peer_notice(&raw), peer_notice(""));
        assert!(!peer_notice(&raw).contains(secret));
        assert!(!peer_notice(secret).contains(secret));
    }
}

fn qa_preferences(_dir: &std::path::Path) -> bool {
    #[cfg(debug_assertions)]
    {
        _dir.ends_with("MoximStudio-QA") && std::env::args().any(|a| a == "--qa-save-media")
    }
    #[cfg(not(debug_assertions))]
    {
        false
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct PushToTalk {
    enabled: bool,
    key: TalkKey,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    #[serde(default = "appearance::Appearance::migrated")]
    appearance: appearance::Appearance,
    profile: Profile,
    quality: Quality,
    codec: Codec,
    microphone: String,
    input_volume: f32,
    #[serde(alias = "noise_isolation")]
    voice: audio::VoiceProfile,
    output: String,
    output_volume: f32,
    game_volume: f32,
    voice_volume: f32,
    sounds: audio::SoundSettings,
    cursor: bool,
    chat: bool,
    game_keys: bool,
    talk: PushToTalk,
    // Shared by all open memberships, including those in the tray.
    // Only an explicit null removes the personal percentage limit.
    forward_percent: Option<u8>,
    #[serde(flatten)]
    files: platform::peers::FilePreferences,
    // Defaults for new memberships only. A saved server owns its local
    // Choices, including explicit opt-outs and recording consent.
    relay_only: bool,
    help_while_viewing: bool,
    forward_mbps: u32,
    forward_mib: u32,
}
impl Default for Settings {
    fn default() -> Self {
        let network = platform::peers::desktop_choices();
        Self {
            appearance: appearance::Appearance::default(),
            profile: Profile {
                name: tr("Jogador").into(),
                avatar: 0,
            },
            quality: Quality::default(),
            codec: Codec::Auto,
            microphone: String::new(),
            input_volume: 1.,
            voice: audio::VoiceProfile::default(),
            output: String::new(),
            output_volume: 1.,
            game_volume: 0.8,
            voice_volume: 1.,
            sounds: audio::SoundSettings::default(),
            cursor: true,
            chat: true,
            game_keys: false,
            talk: PushToTalk::default(),
            forward_percent: Some(peer_rooms::upload::DEFAULT_PERCENT),
            files: Default::default(),
            relay_only: false,
            help_while_viewing: network.help == peer_rooms::Help::Viewing,
            forward_mbps: network.mbps,
            forward_mib: network.limit_mib,
        }
    }
}
impl Settings {
    fn network_choices(&self) -> peer_rooms::Choices {
        use peer_rooms::{Choices, Help, Policy};
        Choices {
            relay_only: self.relay_only,
            help: if self.help_while_viewing {
                Help::Viewing
            } else {
                Help::Never
            },
            mbps: self.forward_mbps,
            limit_mib: self.forward_mib,
            ..Choices::default()
        }
        .effective(Policy::Hybrid)
    }

    fn volume(&self) -> Volume {
        Volume {
            preview: 1.,
            game: self.game_volume,
            voice: self.voice_volume,
        }
        .with_output(self.output_volume)
    }
}

pub struct App {
    dir: PathBuf,
    upload: peer_rooms::upload::Control,
    folder: dialogs::Folder,
    photo: photo::Photo,
    crop: Option<Box<crop::Editor>>,
    prefs: Settings,
    media_defaults: Option<Settings>,
    overrides: platform::peers::MediaOptions,
    wall: wall::Deck,
    effects: board::CallEffects,
    files_applied: platform::peers::FilePreferences,
    cache_generation: u64,
    defaults_changed: bool,
    save_pending: bool,
    save_failed: bool,
    qa: bool,
    art: wall::Picture,
    logo: TextureHandle,
    renderer: renderer::Renderer,
    nav: Option<Nav>,
    voice_gains: HashMap<Uid, f32>,
    wind: std::collections::HashSet<Uid>,
    archive: Option<platform::peers::chat::Archive>,
    hub: hub::Panel,
    chat_ui: chat::State,
    session: Option<Session>,
    scope: Id,
    foreground: bool,
    window_focused: bool,
    mesh: Option<peer_rooms::Controller>,
    peer_code: Option<String>,
    report_export: platform::ReportExport,
    sampler: platform::Sampler,
    connection_error: Option<String>,
    connected: bool,
    me: Uid,
    voice: Uid,
    joining: bool,
    other_call: bool,
    talk_paused: bool,
    focus: Uid,
    guilds: Vec<Guild>,
    rooms: Vec<Room>,
    online: Vec<Person>,
    messages: Vec<Chat>,
    inbox: Inbox,
    drafts: HashMap<chat::model::DraftKey, String>,
    search: Option<String>,
    search_focus: bool,
    editing: Option<u64>,
    typing: HashMap<Uid, Instant>,
    last_typing: Option<Instant>,
    speaking: HashMap<Uid, Instant>,
    unread: HashMap<Uid, u32>,
    chat_open: bool,
    members_open: bool,
    member_filter: String,
    compact: bool,
    collapsed: [bool; 2],
    fullscreen: bool,
    was_maximized: bool,
    picker_label: String,
    preview_on: bool,
    strip: voice::Strip,
    capture: Option<Capture>,
    stats: Stats,
    quick_audio: Option<Box<dialogs::QuickAudio>>,
    dialog: Option<Dialog>,
    toast: Option<(String, Instant)>,
    last_motion: Instant,
    #[cfg(debug_assertions)]
    checks: qa::Checks,
}
impl App {
    fn home(cc: &eframe::CreationContext<'_>, dir: PathBuf, qa: bool, zoom: f32) -> Result<Self> {
        let ctx = &cc.egui_ctx;
        fonts(ctx);
        if zoom < 1. {
            ctx.set_zoom_factor(zoom);
        }
        let profile = if qa && !qa_preferences(&dir) {
            None
        } else {
            platform::peers::LocalVault(dir.clone()).read_profile::<Settings>()?
        };
        let fresh = profile.is_none();
        let mut prefs = profile.unwrap_or_default();
        prefs.appearance.normalize();
        #[cfg(debug_assertions)]
        if qa {
            // An untouched preview has no saved preferences yet. Its launcher starts in Portuguese.
            if fresh && std::env::args().any(|arg| arg == "--test=p2p-chat-review") {
                prefs.appearance.language = Some(0);
            }
            prefs.appearance.fixture();
        }
        prefs.appearance.activate(ctx);
        if !prefs.quality.valid() {
            prefs.quality = Quality::default();
        }
        if qa && fresh {
            prefs.profile.name = "Alex".into();
        }
        prefs.profile.name =
            clean_name(&prefs.profile.name).unwrap_or_else(|| tr("Jogador").into());
        prefs.profile.avatar %= moxim::core::AVATARS;
        prefs.game_volume = prefs.game_volume.clamp(0., 1.);
        prefs.voice_volume = prefs.voice_volume.clamp(0., 1.);
        prefs.input_volume = prefs.input_volume.clamp(0., 2.);
        prefs.output_volume = prefs.output_volume.clamp(0., 2.);
        prefs.sounds.volume = prefs.sounds.volume.clamp(0., 1.);
        let renderer = renderer::Renderer::create(
            cc.gl
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!(tr("OpenGL indisponível.")))?,
        )
        .map_err(anyhow::Error::msg)?;
        let art = wall::Picture::manga(ctx);
        let logo = logo_texture(ctx);

        if matches!(prefs.forward_percent, Some(0 | 101..)) {
            prefs.forward_percent = Some(peer_rooms::upload::DEFAULT_PERCENT);
        }
        let upload = peer_rooms::upload::Control::default();
        upload.set_percent(prefs.forward_percent);
        Ok(Self::blank(dir, prefs, qa, art, logo, renderer, upload))
    }

    fn server(&self, ctx: &Context, (device, lock): platform::Prepared) -> Result<Self> {
        let mut prefs = self.prefs.clone();
        prefs.profile = device.summary().profile.clone();
        let vault = platform::peers::LocalVault(self.dir.clone());
        let options = vault.media_options(device.summary().server);
        let unreadable = options.is_err();
        let overrides = options.unwrap_or_default();
        prefs.apply_media(overrides.clone());
        let mut page = Self::blank(
            self.dir.clone(),
            prefs,
            self.qa,
            self.art.clone(),
            self.logo.clone(),
            self.renderer.clone(),
            self.upload.clone(),
        );
        page.media_defaults = Some(self.prefs.clone());
        page.overrides = overrides;
        page.files_applied = page.prefs.files;
        if unreadable {
            page.notify(tr(
                "Não foi possível ler as preferências deste servidor. Usando os padrões do Manga.",
            ));
        }
        let wake = ctx.clone();
        page.archive = Some(platform::peers::chat::Archive::new(
            &vault,
            device.summary().server,
            device.public_key(),
        ));
        let node = device.start_desktop(
            vault.session(lock, page.prefs.files),
            &self.upload,
            platform::away,
        )?;
        let (session, control) = Session::peer(
            node,
            Arc::new(move || wake.request_repaint()),
            page.prefs.volume(),
        );
        page.session = Some(session);
        page.mesh = Some(control);
        page.apply_media_changes(None);
        Ok(page)
    }

    fn refresh_defaults(&mut self, defaults: &Settings) {
        if !self.defaults_changed {
            return;
        }
        self.defaults_changed = false;
        if let Some(old) = self.media_defaults.as_mut() {
            let previous = self.prefs.clone();
            self.prefs.inherit_media(defaults, &self.overrides);
            old.clone_from(defaults);
            self.apply_media_changes(Some(&previous));
        }
    }

    fn apply_talk(&self) {
        #[cfg(debug_assertions)]
        if self.qa {
            // UI tests never poll a user's actual keyboard or mouse.
            self.act(Action::TestButton(false));
        }
        let talk = self.prefs.talk;
        self.act(Action::PushToTalk(talk.enabled.then_some(talk.key)));
    }

    fn apply_media_changes(&mut self, previous: Option<&Settings>) {
        let next = &self.prefs;
        if previous.is_none_or(|old| old.talk != next.talk) {
            self.apply_talk();
        }
        if previous.is_none_or(|old| old.voice.processing() != next.voice.processing()) {
            self.act(Action::Processing(next.voice.processing()));
        }
        if previous.is_none_or(|old| old.input_volume != next.input_volume) {
            self.act(Action::InputVolume(next.input_volume));
        }
        if previous.is_none_or(|old| old.microphone != next.microphone) {
            let device = next.microphone.clone();
            // Even the default input is synthetic in the isolated UI trials.
            #[cfg(debug_assertions)]
            let device = if self.qa {
                format!("moxim-test-tone:{device}")
            } else {
                device
            };
            self.act(Action::InputDevice(device));
        }
        if previous.is_none_or(|old| old.output != next.output) {
            self.act(Action::OutputDevice(next.output.clone()));
        }
        if !self.qa && previous.is_none_or(|old| old.sounds != next.sounds) {
            self.act(Action::Sounds(next.sounds.clone()));
        }
        if previous.is_none_or(|old| {
            old.output_volume != next.output_volume
                || old.voice_volume != next.voice_volume
                || old.game_volume != next.game_volume
        }) {
            let mut volume = next.volume();
            // Drive the real playback cursor without making test fixtures audible.
            let silent = self.qa;
            #[cfg(debug_assertions)]
            let silent = silent && !self.checks.interactive_preview();
            if silent {
                volume.preview = 0.;
            }
            self.act(Action::Volume(volume));
        }
        let Some(old) = previous else { return };
        // The system picker fixes cursor mode when it grants access.
        let cursor_changed = cfg!(windows) && old.cursor != next.cursor;
        if let Some(live) = self.own_screen()
            && (old.quality != next.quality || cursor_changed || old.codec != next.codec)
        {
            self.act(Action::VideoPreferences {
                stream: live.stream,
                quality: (old.quality != next.quality).then_some(next.quality),
                cursor: cursor_changed.then_some(next.cursor),
                codec: (old.codec != next.codec).then_some(next.codec),
            });
        }
        if old.chat != next.chat {
            self.chat_open = next.chat;
            if next.chat {
                self.activate_chat(Thread::Room(self.focus));
            } else {
                self.search = None;
            }
        }
    }

    fn blank(
        dir: PathBuf,
        prefs: Settings,
        qa: bool,
        art: wall::Picture,
        logo: TextureHandle,
        renderer: renderer::Renderer,
        upload: peer_rooms::upload::Control,
    ) -> Self {
        let chat_open = prefs.chat;
        Self {
            dir,
            upload,
            prefs,
            media_defaults: None,
            defaults_changed: false,
            overrides: Default::default(),
            effects: board::CallEffects::default(),
            wall: wall::Deck::default(),
            files_applied: Default::default(),
            cache_generation: platform::peers::files::sound_generation(),
            save_pending: false,
            save_failed: false,
            qa,
            art,
            logo,
            renderer,
            nav: None,
            voice_gains: HashMap::new(),
            wind: Default::default(),
            hub: hub::Panel::default(),
            chat_ui: chat::State::default(),
            archive: None,
            session: None,
            scope: Id::unique(("page", moxim::core::random_id())),
            foreground: true,
            window_focused: true,
            mesh: None,
            peer_code: None,
            report_export: Default::default(),
            sampler: Default::default(),
            connection_error: None,
            connected: true,
            me: 0,
            voice: 0,
            joining: false,
            other_call: false,
            talk_paused: false,
            focus: 0,
            guilds: vec![],
            rooms: vec![],
            online: vec![],
            messages: vec![],
            inbox: Inbox::default(),
            drafts: HashMap::new(),
            search: None,
            search_focus: false,
            editing: None,
            typing: HashMap::new(),
            last_typing: None,
            speaking: HashMap::new(),
            unread: HashMap::new(),
            chat_open,
            members_open: false,
            member_filter: String::new(),
            compact: false,
            collapsed: [false; 2],
            fullscreen: false,
            was_maximized: false,
            picker_label: String::new(),
            capture: None,
            preview_on: true,
            strip: voice::Strip::default(),
            folder: dialogs::Folder::default(),
            photo: photo::Photo::default(),
            crop: None,
            stats: Stats::default(),
            quick_audio: None,
            dialog: None,
            toast: None,
            last_motion: Instant::now(),
            #[cfg(debug_assertions)]
            checks: qa::Checks::new(),
        }
    }
    fn default_profile(&self) -> Profile {
        self.media_defaults
            .as_ref()
            .unwrap_or(&self.prefs)
            .profile
            .clone()
    }
    fn admin(&self) -> bool {
        self.mesh.as_ref().is_some_and(|m| m.view().is_owner())
    }
    fn save_prefs(&mut self) {
        self.save_pending = false;
        self.save_failed = false;
        if let Some(base) = &self.media_defaults {
            self.overrides = self.prefs.local_media(base, &self.overrides);
        }
        if self.qa && !qa_preferences(&self.dir) {
            return;
        }
        if let Some(mesh) = &self.mesh {
            if platform::peers::LocalVault(self.dir.clone())
                .save_media_options(mesh.view().info.server, &self.overrides)
                .is_err()
            {
                self.save_failed = true;
                self.notify(tr(
                    "Ajustes aplicados, mas não foi possível salvá-los neste servidor.",
                ));
            }
        } else if platform::peers::LocalVault(self.dir.clone())
            .save_profile(&self.prefs)
            .is_err()
        {
            self.save_failed = true;
            self.notify(tr("Não foi possível salvar as preferências."));
        }
    }
    fn flush_prefs(&mut self) {
        if self.save_pending {
            self.save_prefs();
        }
    }
    fn notify(&mut self, msg: impl Into<String>) {
        let message = msg.into();
        self.toast = Some((tr(&message).to_owned(), Instant::now()));
    }
    fn act(&self, action: Action) {
        if let Some(session) = &self.session {
            session.act(action);
        }
    }
    fn send(&self, c: Client) {
        self.act(Action::Send(c));
    }
    fn frame(&self) -> Option<Arc<moxim::media::video::Frame>> {
        self.session.as_ref()?.latest.lock().clone()
    }
    fn channel(&self, id: Uid) -> Option<&Room> {
        self.rooms.iter().find(|r| r.id == id)
    }
    fn guild(&self) -> Option<&Guild> {
        let gid = self.channel(self.focus)?.guild;
        self.guilds.iter().find(|g| g.id == gid)
    }
    fn person(&self, id: Uid) -> Option<&Person> {
        self.online.iter().find(|p| p.id == id).or_else(|| {
            self.rooms
                .iter()
                .flat_map(|r| &r.members)
                .find(|p| p.id == id)
        })
    }
    fn mic(&self) -> bool {
        self.person(self.me).is_some_and(|p| p.mic)
    }
    fn deaf(&self) -> bool {
        self.person(self.me).is_some_and(|p| p.deaf)
    }
    fn live(&self) -> Option<&moxim::core::Broadcast> {
        self.channel(self.voice)?
            .selected()
            .or_else(|| self.own_screen())
    }
    fn own_screen(&self) -> Option<&moxim::core::Broadcast> {
        self.channel(self.voice)?.broadcast(self.me)
    }
    fn on_air(&self) -> bool {
        self.own_screen().is_some()
    }
    fn speaker(&self, id: Uid) -> bool {
        self.speaking
            .get(&id)
            .is_some_and(|t| t.elapsed() < Duration::from_millis(370))
    }
    fn voice_entry_hint(&self) -> &'static str {
        if self.deaf() {
            tr("O som e o microfone continuarão desligados.")
        } else if self.prefs.talk.enabled && self.talk_paused {
            tr("A tecla de fala continuará pausada.")
        } else if self.prefs.talk.enabled {
            tr("A opção Apertar para falar continuará ativa.")
        } else if self.prefs.input_volume == 0. {
            tr("Seu volume de entrada está em 0%.")
        } else {
            tr("Você entrará com o microfone ligado.")
        }
    }
    fn mic_volume_warning(&self) -> bool {
        !self.deaf()
            && self.prefs.input_volume == 0.
            && (self.mic() || self.prefs.talk.enabled && !self.talk_paused)
    }
    fn mic_status(&self) -> (String, Color32) {
        if self.deaf() {
            (tr("Som e microfone desligados").into(), CORAL)
        } else if self.prefs.talk.enabled && self.talk_paused {
            (tr("Tecla de fala pausada").into(), CORAL)
        } else if self.mic_volume_warning() {
            (tr("Entrada em 0%").into(), GOLD)
        } else if self.mic() {
            (tr("Microfone ligado").into(), GREEN)
        } else if self.prefs.talk.enabled {
            (
                interpolate("Segure {} para falar", &[&self.prefs.talk.key.name()]),
                accent_ink(),
            )
        } else {
            (tr("Microfone silenciado").into(), CORAL)
        }
    }
    fn mic_tip(&self) -> String {
        if self.prefs.talk.enabled {
            let key = self.prefs.talk.key.name();
            if self.talk_paused {
                interpolate("Retomar a tecla {key}   Ctrl+Shift+M", &[&key])
            } else {
                interpolate(
                    "Segure {key} para falar · Clique para pausar   Ctrl+Shift+M",
                    &[&key],
                )
            }
        } else if self.mic() {
            tr("Silenciar   Ctrl+Shift+M").into()
        } else {
            tr("Ativar microfone   Ctrl+Shift+M").into()
        }
    }
    fn toggle_mic(&self) {
        #[cfg(debug_assertions)]
        if self.qa && !self.checks.synthetic_mic() {
            return;
        }
        self.act(Action::ToggleMic);
    }
    fn toggle_deaf(&self) {
        self.act(Action::Deafen(!self.deaf()));
    }
    fn toggle_chat(&mut self) {
        self.chat_open = !self.chat_open;
        self.prefs.chat = self.chat_open;
        if self.chat_open {
            self.activate_chat(Thread::Room(self.focus));
        } else {
            self.search = None;
        }
        self.save_prefs();
    }
    fn choose(&mut self, room: Uid) {
        self.hub.open = false;
        self.close_inbox();
        if self.on_air()
            && room != self.voice
            && self.channel(room).is_some_and(|r| r.kind == Kind::Voice)
        {
            self.dialog = Some(Dialog::Confirm(dialogs::Confirm::Switch(room)));
            return;
        }
        self.chat_ui.browse = None;
        self.chat_ui.expanded = None;
        if self.channel(room).is_some_and(|c| c.kind == Kind::Voice) {
            self.nav = Some(Nav::Voice(room));
        } else {
            self.send(Client::Join { room });
        }
    }
    fn disconnect(&mut self) {
        if self.on_air() {
            self.dialog = Some(Dialog::Confirm(dialogs::Confirm::Leave));
        } else {
            self.send(Client::LeaveVoice);
        }
    }
    fn fullscreen(&mut self, ctx: &Context, on: bool) {
        if self.fullscreen == on {
            return;
        }
        if on {
            self.was_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or_default());
        }
        self.fullscreen = on;
        if !on {
            if let Some(peer) = self.inbox.open {
                self.open_private(peer);
            } else if self.chat_open
                || self
                    .channel(self.focus)
                    .is_some_and(|r| r.kind == Kind::Text)
            {
                self.activate_chat(Thread::Room(self.focus));
            }
        }
        self.last_motion = Instant::now();
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on));
        if !on && self.was_maximized {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
    }
    fn server_event(&mut self, s: Server, ctx: &Context) {
        match s {
            Server::Welcome { id, .. } => self.me = id,
            Server::State {
                room,
                focus,
                rooms,
                guilds,
                online,
                contacts,
            } => {
                if focus != self.focus {
                    self.close_inbox();
                    self.change_conversation();
                    self.messages.clear();
                    self.search = None;
                    self.editing = None;
                    self.typing.clear();
                    if self.chat_ui.expanded != Some(focus) {
                        self.chat_ui.expanded = None;
                    }
                    if self.chat_open
                        || self.chat_ui.expanded == Some(focus)
                        || rooms.iter().any(|r| r.id == focus && r.kind == Kind::Text)
                    {
                        self.activate_chat(Thread::Room(focus));
                    }
                }
                self.rooms = rooms;
                self.guilds = guilds;
                self.online = online;
                self.online
                    .sort_by_cached_key(|p| (p.id == self.me, p.profile.name.to_lowercase()));
                self.voice = room;
                self.focus = focus;
                self.voice_gains
                    .retain(|id, _| contacts.iter().any(|(k, _)| k == id));
                self.wind.retain(|id| contacts.iter().any(|(k, _)| k == id));
                self.sync_contacts(contacts);
                if self.live().is_none() {
                    self.fullscreen(ctx, false);
                }
                if let Some(p) = self.person(self.me) {
                    self.prefs.profile = p.profile.clone();
                }
                if self.voice == 0 {
                    self.speaking.clear();
                }
            }
            Server::Group {
                members,
                author,
                update,
                ..
            } => self.receive_group(&members, author, update),
            Server::GroupEnded { id } => self.end_group(id),
            Server::Posted {
                room,
                author,
                message,
                mentioned,
                broadcast,
                silent,
                topic,
            } => {
                if self.focus == room {
                    self.typing.remove(&author);
                }
                let t = Thread::Room(room);
                if author != self.me && !self.reading_chat(t, topic) {
                    let marks = self.chat_ui.marks.entry(t).or_default();
                    let sound = marks.channel_sound && !silent;
                    let highlighted =
                        mentioned || broadcast && !self.prefs.appearance.reading.ignore_broadcast;
                    if (highlighted || !marks.mentions_only) && self.mark_inbox(t, message, topic) {
                        self.chat_ui.alert_pending |= highlighted && !silent;
                        if sound
                            && self
                                .chat_ui
                                .last_channel_sound
                                .is_none_or(|at| at.elapsed() >= Duration::from_millis(1500))
                        {
                            self.chat_ui.last_channel_sound = Some(Instant::now());
                            self.act(Action::LocalSound(audio::Sound::Message));
                        }
                    }
                }
            }
            Server::History { room, messages } if self.focus == room => {
                let t = Thread::Room(room);
                let marks = self.chat_ui.marks.entry(t).or_default();
                let mut pruned = false;
                for old in &self.messages {
                    match messages.iter().find(|m| m.id == old.id) {
                        Some(latest) if latest.text == old.text => {}
                        Some(_) => {
                            marks.revealed.remove(&old.id);
                        }
                        None => {
                            self.chat_ui.files.forget(t, Some(old.id));
                            marks.remove(old.id);
                            pruned = true;
                        }
                    }
                }
                let before = (
                    marks.pending.len(),
                    marks.saved.len(),
                    marks.pinned.len(),
                    marks.reminders.len(),
                );
                marks.prune(&messages);
                pruned |= before
                    != (
                        marks.pending.len(),
                        marks.saved.len(),
                        marks.pinned.len(),
                        marks.reminders.len(),
                    );
                self.messages = messages;
                self.sync_unread(t);
                self.chat_ui.revision = self.chat_ui.revision.wrapping_add(1);
                if let Some((target, destination, _)) = self.chat_ui.browse
                    && target == room
                    && self.inbox.open.is_none()
                {
                    self.chat_ui.browse = None;
                    self.finish_browse(destination);
                }
                if pruned {
                    if self.thread() == t
                        && self
                            .editing
                            .is_some_and(|id| !self.messages.iter().any(|m| m.id == id))
                    {
                        self.cancel_edit();
                    }
                    self.persist_chat(t);
                }
            }
            Server::Message { room, message } if self.focus == room => {
                self.typing.remove(&message.author);
                if message.author != self.me && !self.reading_chat(Thread::Room(room), None) {
                    self.mark_inbox(Thread::Room(room), message.id, None);
                }
                self.messages.push(message);
                if self.messages.len() > MAX_CHAT {
                    self.messages.remove(0);
                }
            }
            Server::Unread { room } => {
                if !self
                    .chat_ui
                    .marks
                    .entry(Thread::Room(room))
                    .or_default()
                    .muted
                {
                    self.add_unread(Thread::Room(room))
                }
            }
            Server::Direct { peer, update } => self.receive_direct(peer, update),
            Server::Typing { id } => {
                self.typing.insert(id, Instant::now());
            }
            Server::Denied { message } => {
                self.connection_error = Some(peer_notice(&message).to_owned())
            }
            Server::Warning { message } | Server::OffAir { message, .. } => {
                self.notify(peer_notice(&message))
            }
            Server::Pong { time: 0 } => self.joining = false,
            Server::Ending => self.end_session(),
            _ => {}
        }
    }
    fn pump(&mut self, ctx: &Context) {
        self.window_focused = self.qa || ctx.input(|i| i.focused);
        self.poll_files(ctx);
        self.poll_photo(ctx);
        while let Some(u) = self
            .session
            .as_ref()
            .and_then(|s| s.updates.try_recv().ok())
        {
            match u {
                Update::Server(s) => self.server_event(s, ctx),
                Update::Capture(capture) => self.capture = capture,
                Update::Stats(s) => self.stats = s,
                Update::Notice(msg) => self.notify(msg),
                Update::TalkPaused(paused) => self.talk_paused = paused,
                Update::Speaking(id) => {
                    self.speaking.insert(id, Instant::now());
                    ctx.request_repaint_after(Duration::from_millis(400));
                }
                Update::Closed => {
                    self.capture = None;
                    self.voice = 0;
                    self.joining = false;
                    self.end_session();
                    self.fullscreen(ctx, false);
                    self.dialog = None;
                }
            }
        }
        if let Some(mesh) = &self.mesh {
            if mesh.view().info.choices.metrics {
                let sending = self.on_air();
                if let Some(data) = self.sampler.sample(&self.stats, sending) {
                    let _ = mesh.request(peer_rooms::Command::Observe(data));
                }
            } else {
                self.sampler = Default::default();
            }
            let notices = mesh.notices.clone();
            for notice in notices.try_iter() {
                match notice {
                    peer_rooms::Notice::Invitation(code) => {
                        self.peer_code = Some(code);
                    }
                    peer_rooms::Notice::Info(msg) => self.notify(peer_notice(&msg)),
                    peer_rooms::Notice::Error(msg) => {
                        let msg = peer_notice(&msg);
                        if self.guilds.is_empty() {
                            self.connection_error = Some(msg.to_owned());
                        }
                        self.notify(msg);
                    }
                }
            }
        }
        self.poll_sent_text(ctx);
        self.poll_chat(ctx);
        self.poll_chat_files(ctx);
        self.poll_effects(ctx);
        self.typing
            .retain(|_, t| t.elapsed() < Duration::from_secs(3));
        self.speaking
            .retain(|_, t| t.elapsed() < Duration::from_millis(380));
        if self
            .toast
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed() > Duration::from_millis(4400))
        {
            self.toast = None;
        }
    }
}

impl App {
    fn overlay(&self, ctx: &Context, root: Rect) {
        if let Some((t, _)) = &self.toast {
            let p = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("toast")));
            let g = p.layout(
                t.clone(),
                font(BOLD, 13.),
                tones().fg,
                (root.width() - 60.).min(520.),
            );
            let size = g.size() + vec2(42., 24.);
            let in_call = self.voice != 0 && self.focus == self.voice && self.inbox.open.is_none();
            let chat = self.inbox.open.is_some()
                || self.chat_ui.expanded == Some(self.focus)
                || self
                    .channel(self.focus)
                    .is_some_and(|r| r.kind == Kind::Text);
            let center = if (in_call || chat) && self.dialog.is_none() && !self.hub.open {
                // Leave the title bar, channel header and call controls visible,
                // including when the encoder falls back during screen sharing.
                let top = if self.fullscreen { 60. } else { 116. };
                root.center_top() + vec2(0., top + size.y / 2.)
            } else {
                root.center_bottom() - vec2(0., 60.)
            };
            let r = Rect::from_center_size(center, size);
            p.rect_filled(r, 10, tones().panel);
            p.rect_stroke(r, 10, Stroke::new(1., tones().line), StrokeKind::Inside);
            p.galley(r.min + vec2(21., 12.), g, tones().fg);
        }
    }
}
