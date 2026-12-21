//! Media runs independently of the UI refresh rate. Minimizing or changing
//! the text channel keeps the call running. Send the latest frame and
//! metrics to the UI without queuing stale textures.
mod adaptive;
#[cfg(test)]
mod adaptive_test;
mod alerts;
#[cfg(test)]
mod alerts_test;
mod output;
mod playback;
mod preferences;
mod talk;
#[cfg(test)]
mod talk_test;
use super::{
    audio::{self, Input, Output, Recorder, Volume},
    sources::Target,
    video::{self, Capture, Codec, Encoder, Latest, Wake},
};
use crate::core::*;
use crossbeam_channel::{Receiver, Sender, bounded, never, select, tick, unbounded};
use playback::Player;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
pub use talk::TalkKey;

pub enum Action {
    #[cfg(target_os = "linux")]
    ShortcutsUnavailable,
    #[cfg(test)]
    DemoCapacity(u32),
    #[cfg(any(test, debug_assertions))]
    TestButton(bool),
    #[cfg(test)]
    TestSounds(Sender<audio::Sound>),
    Send(Client),
    /// An explicit request to enter voice. Browsing text, returning to a call
    /// and unattended sessions use Client::Join without arming the microphone.
    JoinVoice(Id),
    ToggleMic,
    ToggleSound,
    StopOwnStream,
    InputDevice(String),
    InputVolume(f32),
    Processing(audio::Processing),
    PushToTalk(Option<TalkKey>),
    OutputDevice(String),
    Sounds(audio::SoundSettings),
    MuteConversation(Id, bool, Vec<u64>),
    MuteGroup([u8; 32], bool, Vec<u64>),
    LocalSound(audio::Sound),
    Audition(audio::Playback),
    VideoPreferences {
        stream: u64,
        quality: Option<Quality>,
        codec: Option<Codec>,
        cursor: Option<bool>,
    },
    SpeakerVolume(Id, f32),
    SpeakerWind(Id, bool),
    Deafen(bool),
    Go {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        grant: Option<super::sources::Grant>,
        room: Id,
        capture: Capture,
        replace: Option<u64>,
    },
    Preview(bool),
    Volume(Volume),
    Quit,
}

#[derive(Default, Clone, Debug)]
pub struct Stats {
    pub fps: f32,
    pub decoded: f32,
    pub mbps: f32,
    pub codec: Option<Codec>,
    pub adaptive_kbps: Option<u32>,
    pub received: u64,
    pub frames: u64,
    pub decoded_total: u64,
}

pub enum Update {
    Server(Server),
    Capture(Option<Capture>),
    Notice(String),
    Stats(Stats),
    Speaking(Id),
    TalkPaused(bool),
    Closed,
}

pub struct Session {
    actions: Sender<Action>,
    pub updates: Receiver<Update>,
    pub latest: Latest,
    pub reference: audio::Reference,
    input_peak: Arc<AtomicU32>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Session {
    pub fn peer(link: peer_rooms::Node, wake: Wake, vol: Volume) -> (Self, peer_rooms::Controller) {
        let control = link.control.clone();
        let (actions, rx) = unbounded();
        let (tx, updates) = unbounded();
        let latest = Latest::default();
        let (audio_tx, audio_rx) = bounded(96);
        let frames = latest.clone();
        let reference = audio::Reference::default();
        let input_peak = Arc::new(AtomicU32::new(0));
        let meter = input_peak.clone();
        let filters = audio::VoiceControl::new(audio::Processing::FOCUSED, reference.clone());
        let worker = thread::Builder::new()
            .name("moxim-midia".into())
            .spawn(move || {
                let engine = Worker {
                    link,
                    rx,
                    tx,
                    wake,
                    latest: frames,
                    audio_tx,
                    audio_rx,
                    me: 0,
                    voice: 0,
                    requested_voice: None,
                    deaf: false,
                    mic: Microphone::muted(),
                    talk: talk::Talk::default(),
                    #[cfg(any(test, debug_assertions))]
                    test_button: None,
                    out: output::Speakers::new(filters.reference.clone()),
                    alerts: alerts::Alerts::default(),
                    filters,
                    input_peak: meter,
                    game: None,
                    vol,
                    speaking: HashMap::new(),
                    voice_gains: HashMap::new(),
                    wind: HashMap::new(),
                    ffmpeg: video::ffmpeg(),
                    #[cfg(any(target_os = "linux", target_os = "macos"))]
                    grant: None,
                    capture: None,
                    pending: None,
                    video_edit: None,
                    live: None,
                    encoder: None,
                    preparing: None,
                    decoder: None,
                    watching: None,
                    sent_frames: 0,
                    preview: true,
                    frames: 0,
                    bytes: 0,
                    sample: Sample::default(),
                    video_error: false,
                    last_source: Instant::now(),
                };
                engine.run();
            })
            .expect("thread de mídia");
        (
            Self {
                actions,
                updates,
                latest,
                reference,
                input_peak,
                worker: Some(worker),
            },
            control,
        )
    }
    pub fn act(&self, a: Action) {
        let _ = self.actions.send(a);
    }
    /// Peak of the active microphone since the previous read, without a
    /// second capture stream or retaining audio in the UI.
    pub fn take_input_peak(&self) -> f32 {
        f32::from_bits(self.input_peak.swap(0, Ordering::Relaxed))
    }
    pub fn control(&self) -> impl Fn(Action) + Send + 'static {
        let tx = self.actions.clone();
        move |a| {
            let _ = tx.send(a);
        }
    }
    pub fn send(&self, c: Client) {
        self.act(Action::Send(c));
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.act(Action::Quit);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
struct Sample {
    start: Instant,
    count: u64,
    bytes: u64,
    decoded: u64,
}
impl Default for Sample {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            count: 0,
            bytes: 0,
            decoded: 0,
        }
    }
}
// The media thread owns the input and resume intent. A delayed server
// update must never turn on a muted microphone.
struct Microphone<T> {
    input: String,
    live: Option<T>,
    resume_after_deafen: bool,
}
impl<T> Microphone<T> {
    fn muted() -> Self {
        Self {
            input: String::new(),
            live: None,
            resume_after_deafen: false,
        }
    }
    fn select(&mut self, input: String, open: impl FnOnce(&str) -> T) {
        if self.input != input {
            self.input = input;
            if self.live.take().is_some() {
                self.live = Some(open(&self.input));
            }
        }
    }
    fn mute(&mut self) {
        self.live = None;
        self.resume_after_deafen = false;
    }
    fn suspend(&mut self) {
        self.resume_after_deafen = self.live.take().is_some();
    }
    fn resume(&mut self, open: impl FnOnce(&str) -> T) {
        if std::mem::take(&mut self.resume_after_deafen) {
            self.live = Some(open(&self.input));
        }
    }
}
fn start_mic(id: &str, filters: &audio::VoiceControl, tx: &Sender<audio::Event>) -> Recorder {
    Recorder::start(Input::Mic(id.to_owned(), filters.clone()), 0, tx.clone())
}
impl Microphone<Recorder> {
    fn enable(&mut self, filters: &audio::VoiceControl, tx: &Sender<audio::Event>) {
        self.resume_after_deafen = false;
        self.live = Some(start_mic(&self.input, filters, tx));
    }
}

struct Preparing {
    ready: Receiver<anyhow::Result<Encoder>>,
    cancelled: Arc<AtomicBool>,
    stream: u64,
    since: Instant,
}
impl Drop for Preparing {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

struct PendingCapture {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    grant: Option<super::sources::Grant>,
    stream: u64,
    config: Capture,
    keep_preview: bool,
}

struct Worker {
    link: peer_rooms::Node,
    rx: Receiver<Action>,
    tx: Sender<Update>,
    wake: Wake,
    latest: Latest,
    audio_tx: Sender<audio::Event>,
    audio_rx: Receiver<audio::Event>,
    me: Id,
    voice: Id,
    requested_voice: Option<Id>,
    deaf: bool,
    mic: Microphone<Recorder>,
    talk: talk::Talk,
    #[cfg(any(test, debug_assertions))]
    test_button: Option<bool>,
    filters: audio::VoiceControl,
    input_peak: Arc<AtomicU32>,
    game: Option<Recorder>,
    vol: Volume,
    out: output::Speakers,
    alerts: alerts::Alerts,
    speaking: HashMap<Id, Instant>,
    voice_gains: HashMap<Id, f32>,
    wind: HashMap<Id, audio::Listening>,
    ffmpeg: Option<PathBuf>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    grant: Option<super::sources::Grant>,
    capture: Option<Capture>,
    pending: Option<PendingCapture>,
    video_edit: Option<(Instant, Capture)>,
    live: Option<Broadcast>,
    encoder: Option<Encoder>,
    preparing: Option<Preparing>,
    decoder: Option<Player>,
    // Only the selected remote screen is decoded. Our own capture may
    // continue in parallel; previews use the player only when it is free.
    watching: Option<Broadcast>,
    sent_frames: u64,
    preview: bool,
    frames: u64,
    bytes: u64,
    sample: Sample,
    video_error: bool,
    last_source: Instant,
}
impl Worker {
    fn emit(&self, u: Update) {
        let _ = self.tx.send(u);
        (self.wake)();
    }
    fn notice(&self, s: impl Into<String>) {
        self.emit(Update::Notice(s.into()));
    }
    fn send(&self, cmd: Client) {
        if self
            .link
            .tx
            .send_timeout(cmd.into(), Duration::from_millis(250))
            .is_err()
        {
            self.notice(crate::i18n::tr("A conexão não está respondendo."));
        }
    }
    fn run(mut self) {
        let check = tick(Duration::from_millis(250));
        let ping = tick(Duration::from_secs(2));
        let no_frames = never();
        let no_start = never();
        let keys = tick(Duration::from_millis(8));
        let no_keys = never();
        loop {
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            if self.grant.as_ref().is_some_and(|g| g.closed()) {
                self.fail(crate::i18n::tr("O compartilhamento foi encerrado pelo sistema.").into());
            }
            let key_events = if self.talk.listening(self.voice != 0, self.deaf) {
                &keys
            } else {
                &no_keys
            };
            let opening = self
                .preparing
                .as_ref()
                .map(|p| &p.ready)
                .unwrap_or(&no_start);
            let video = self
                .encoder
                .as_ref()
                .map(|e| &e.frames)
                .unwrap_or(&no_frames);
            select! {
                recv(self.rx)->action=>match action{
                    Err(_)|Ok(Action::Quit)=>break,
                    Ok(a)=>self.act(a),
                },
                recv(self.link.rx)->event=>match event{
                    Ok(Packet::Control(s))=>self.control(s),
                    Ok(Packet::Audio(a))=>self.hear(a),
                    Ok(Packet::Video(v))=>self.view(v),
                    Err(_)=>break,
                },
                recv(opening)->result=>self.encoder_ready(result),
                recv(video)->event=>match event{
                    Ok(v)=>self.publish(v),
                    Err(_)=>self.encoder_failed(),
                },
                recv(self.audio_rx)->event=>if let Ok(e)=event{self.sound(e);},
                recv(key_events)->_=>self.poll_talk(),
                recv(check)->_=>self.update(),
                recv(ping)->_=>self.send(Client::Ping{time:now()}),
            }
        }
        self.watching = None;
        self.reset_capture();
        self.mic.mute();
        self.out.stop();
        self.emit(Update::Closed);
    }

    fn poll_talk(&mut self) {
        #[cfg(any(test, debug_assertions))]
        let pressed = |key: TalkKey| self.test_button.unwrap_or_else(|| key.pressed());
        #[cfg(not(any(test, debug_assertions)))]
        let pressed = TalkKey::pressed;
        if let Some(open) = self.talk.poll(audio::testing(), pressed) {
            if open {
                self.mic.enable(&self.filters, &self.audio_tx);
            } else {
                self.mic.mute();
            }
            self.set_status();
        }
    }

    fn act(&mut self, action: Action) {
        match action {
            #[cfg(target_os = "linux")]
            Action::ShortcutsUnavailable => self.notice(crate::i18n::tr(
                "O sistema não autorizou os atalhos globais. Confira as permissões do Manga.",
            )),
            #[cfg(any(test, debug_assertions))]
            Action::TestButton(down) => self.test_button = Some(down),
            #[cfg(test)]
            Action::TestSounds(tap) => self.out.test_sounds = Some(tap),
            #[cfg(test)]
            Action::DemoCapacity(admitted_kbps) => {
                if let Some(live) = self.live.as_ref().filter(|b| b.demo) {
                    self.apply_pressure(peer_rooms::VideoPressure {
                        stream: live.stream,
                        admitted_kbps,
                    });
                }
            }
            Action::JoinVoice(room) => {
                self.requested_voice = (room != 0 && room != self.voice).then_some(room);
                self.send(Client::Join { room });
                // A zero timestamp produces an ordered acknowledgement even
                // when a channel was deleted between the click and the join.
                self.send(Client::Ping { time: 0 });
            }
            Action::Send(Client::LeaveVoice) => {
                self.requested_voice = None;
                self.send(Client::LeaveVoice);
            }
            Action::ToggleMic => {
                if self.voice == 0 {
                    self.notice(crate::i18n::tr(
                        "Entre em um canal de voz para usar o microfone.",
                    ));
                    return;
                }
                if self.talk.key.is_some() {
                    self.talk.toggle_pause();
                    self.mic.mute();
                    self.emit(Update::TalkPaused(self.talk.paused));
                } else if self.mic.live.is_some() {
                    self.mic.mute();
                } else if audio::testing() {
                    self.notice(crate::i18n::tr(
                        "Encerre o teste de microfone antes de falar na chamada.",
                    ));
                    return;
                } else {
                    self.deaf = false;
                    self.mic.enable(&self.filters, &self.audio_tx);
                }
                self.set_status();
            }
            Action::ToggleSound => self.act(Action::Deafen(!self.deaf)),
            Action::StopOwnStream => {
                // Cancel a pending replacement as well. A late confirmation
                // can no longer start a new capture after a local stop.
                self.video_edit = None;
                if let Some(pending) = self.pending.take() {
                    self.send(Client::Stop {
                        stream: pending.stream,
                    });
                }
                if let Some(s) = &self.live
                    && s.user == self.me
                {
                    self.act(Action::Send(Client::Stop { stream: s.stream }));
                }
            }
            Action::Processing(settings) => self.filters.set(settings),
            Action::InputVolume(gain) => self.filters.set_volume(gain),
            Action::PushToTalk(key) => {
                if key != self.talk.key {
                    let was_live = self.mic.live.is_some();
                    self.mic.mute();
                    self.talk.configure(key);
                    self.emit(Update::TalkPaused(self.talk.paused));
                    if was_live {
                        self.set_status();
                    }
                }
            }
            Action::InputDevice(device) => {
                if self.talk.key.is_some() && self.mic.input != device {
                    self.talk.reset();
                    if self.mic.live.is_some() {
                        self.mic.mute();
                        self.set_status();
                    }
                }
                let source = &self.audio_tx;
                self.mic
                    .select(device, |id| start_mic(id, &self.filters, source));
            }
            Action::OutputDevice(id) => self.out.select(id),
            Action::Sounds(prefs) => self.out.configure_alerts(prefs),
            Action::MuteConversation(id, on, topics) => self.alerts.mute(id, on, topics),
            Action::MuteGroup(id, on, topics) => self.alerts.mute_group(id, on, topics),
            Action::Audition(playback) => {
                if !self.deaf {
                    self.out.audition(playback, self.vol, &self.audio_tx);
                }
            }
            Action::LocalSound(cue) => {
                if !self.deaf {
                    self.out.alert(cue, self.vol, &self.audio_tx);
                }
            }
            Action::VideoPreferences {
                stream,
                quality,
                codec,
                cursor,
            } => {
                self.edit_video(stream, quality, codec, cursor);
            }
            Action::SpeakerVolume(id, gain) => {
                self.voice_gains.insert(id, gain.clamp(0., 1.));
                if gain == 0.
                    && let Some(filter) = self.wind.get_mut(&id)
                {
                    filter.reset();
                }
            }
            Action::SpeakerWind(id, enabled) => {
                if enabled {
                    self.wind.entry(id).or_default();
                } else {
                    self.wind.remove(&id);
                }
            }
            Action::Send(Client::Stop { stream }) => {
                self.pending = None;
                if self
                    .live
                    .as_ref()
                    .is_some_and(|b| b.user == self.me && b.stream == stream)
                {
                    self.reset_capture();
                }
                self.send(Client::Stop { stream });
            }
            Action::Send(cmd) => self.send(cmd),
            Action::Deafen(on) => {
                if !self.deaf && on {
                    self.out.stop();
                    self.wind.values_mut().for_each(audio::Listening::reset);
                    if self.talk.key.is_some() {
                        self.talk.reset();
                        self.mic.mute();
                    } else {
                        self.mic.suspend();
                    }
                } else if !on && self.voice != 0 {
                    let source = &self.audio_tx;
                    self.mic.resume(|id| start_mic(id, &self.filters, source));
                }
                self.deaf = on;
                self.set_status();
            }
            Action::Go {
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                grant,
                room,
                capture: c,
                replace,
            } => {
                if self.voice == 0 || self.voice != room {
                    self.notice(crate::i18n::tr("Entre no canal de voz primeiro."));
                    return;
                }
                if self.ffmpeg.is_none() {
                    self.notice(crate::i18n::tr(
                        "FFmpeg não encontrado. Consulte a ajuda do Manga.",
                    ));
                    return;
                }
                if !c.source.available() {
                    self.notice(crate::i18n::tr("A janela selecionada foi fechada."));
                    return;
                }
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                if c.source != Target::Demo
                    && grant
                        .as_ref()
                        .is_none_or(|g| g.target != c.source || g.closed())
                {
                    self.notice(crate::i18n::tr(
                        "Escolha novamente a fonte no seletor do sistema.",
                    ));
                    return;
                }
                if self.pending.is_some() || self.live.as_ref().map(|l| l.stream) != replace {
                    self.notice(crate::i18n::tr(
                        "A transmissão do canal mudou. Selecione a fonte novamente.",
                    ));
                    return;
                }
                let stream = random_id();
                self.video_edit = None;
                self.pending = Some(PendingCapture {
                    #[cfg(any(target_os = "linux", target_os = "macos"))]
                    grant,
                    stream,
                    config: c,
                    keep_preview: false,
                });
                self.send(Client::Start {
                    room,
                    replace,
                    stream,
                    quality: c.quality,
                    demo: c.source == Target::Demo,
                    audio: c.audio && c.source != Target::Demo,
                });
            }
            Action::Preview(on) => {
                self.preview = on;
                if !on && self.watching.is_none() {
                    self.drop_player();
                }
            }
            Action::Volume(v) => {
                self.vol = v;
                self.out.volume(v);
            }
            Action::Quit => {}
        }
    }
    fn set_status(&self) {
        self.send(Client::Status {
            room: self.voice,
            mic: self.mic.live.is_some(),
            deaf: self.deaf,
        });
    }
    fn control(&mut self, s: Server) {
        match &s {
            Server::Welcome { id, .. } => {
                self.me = *id;
                if self.deaf {
                    self.set_status();
                }
                self.send(Client::Ping { time: now() });
            }
            Server::Pong { time: 0 } => self.requested_voice = None,
            Server::State {
                room,
                rooms,
                contacts,
                online,
                ..
            } => {
                self.voice_gains
                    .retain(|k, _| contacts.iter().any(|(id, _)| id == k));
                self.wind.retain(|id, filter| {
                    if self.voice != *room
                        || !online
                            .iter()
                            .any(|p| p.id == *id && p.room == *room && p.mic)
                    {
                        filter.reset();
                    }
                    contacts.iter().any(|(k, _)| k == id)
                });
                let previous = playback::source(self.voice, self.watching.as_ref());
                let capture = playback::source(self.voice, self.live.as_ref());
                let channel = rooms.iter().find(|r| r.id == *room);
                if self.voice != *room {
                    self.pending = None;
                    self.voice = *room;
                    self.talk.reset();
                    self.mic.mute();
                    self.out.stop();
                    self.speaking.clear();
                    self.input_peak.store(0, Ordering::Relaxed);
                    // Consume the local request exactly once. Roster updates and
                    // same-room navigation must never undo a manual mute.
                    if self.requested_voice.take() == Some(*room)
                        && channel.is_some_and(|r| {
                            r.kind == Kind::Voice && r.members.iter().any(|p| p.id == self.me)
                        })
                        && self.talk.key.is_none()
                        && !self.deaf
                    {
                        if audio::testing() {
                            self.notice(crate::i18n::tr("Microfone silenciado. Encerre o teste e ative o microfone para falar."));
                        } else {
                            self.mic.enable(&self.filters, &self.audio_tx);
                            self.set_status();
                        }
                    }
                }
                for sound in self.alerts.state(
                    self.me,
                    channel,
                    online,
                    self.mic.live.is_some(),
                    Instant::now(),
                ) {
                    if !self.deaf {
                        self.out.alert(sound, self.vol, &self.audio_tx);
                    }
                }
                let watching = channel.and_then(Room::selected).cloned();
                let live = channel.and_then(|r| r.broadcast(self.me)).cloned();
                if previous != playback::source(*room, watching.as_ref()) {
                    self.reset_player();
                    self.out.clear_game();
                } else if self.watching.as_ref().is_some_and(|s| s.audio)
                    && watching.as_ref().is_none_or(|s| !s.audio)
                {
                    self.out.clear_game();
                }
                self.watching = watching;
                if capture != playback::source(*room, live.as_ref()) {
                    self.reset_capture();
                    self.live = live;
                    if let Some(l) = self.live.clone() {
                        if let Some(pending) = self.pending.take()
                            && pending.stream == l.stream
                        {
                            let cfg = pending.config;
                            #[cfg(any(target_os = "linux", target_os = "macos"))]
                            {
                                self.grant = pending.grant;
                            }
                            self.capture = Some(cfg);
                            self.emit(Update::Capture(Some(cfg)));
                            if !pending.keep_preview {
                                if let video::Rate::Adaptive(target @ 1..) = cfg.rate {
                                    self.notice(crate::i18n::interpolate("Upload limitado. Vídeo ajustado para {}p a {} FPS e {target} kbps.", &[&cfg.quality.height, &cfg.quality.fps, &target]));
                                } else {
                                    self.preview = !matches!(cfg.source, Target::Monitor { .. });
                                }
                            }
                            self.start_capture(cfg, l.stream);
                        } else {
                            self.send(Client::Stop { stream: l.stream });
                        }
                    }
                } else {
                    self.live = live;
                }
            }
            Server::Group {
                id, author, update, ..
            } => {
                if let Some(sound) = self.alerts.group(self.me, *id, *author, update) {
                    self.out.alert(sound, self.vol, &self.audio_tx);
                }
            }
            Server::Direct { peer, update } => {
                if let Some(sound) = self.alerts.direct(self.me, *peer, update) {
                    self.out.alert(sound, self.vol, &self.audio_tx);
                }
            }
            Server::OffAir { stream, .. } => {
                if self.pending.as_ref().is_some_and(|p| p.stream == *stream) {
                    self.pending = None;
                }
                if self
                    .live
                    .as_ref()
                    .is_some_and(|l| l.user == self.me && l.stream == *stream)
                {
                    self.reset_capture();
                }
            }
            _ => {}
        }
        self.emit(Update::Server(s));
    }
    fn start_capture(&mut self, cfg: Capture, stream: u64) {
        let Some(path) = self.ffmpeg.clone() else {
            self.fail(crate::i18n::tr("FFmpeg indisponível.").into());
            return;
        };
        let (tx, ready) = bounded(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let grant = self.grant.clone();
        if thread::Builder::new()
            .name("moxim-captura".into())
            .spawn(move || {
                if !stop.load(Ordering::Acquire) {
                    let result = Encoder::prepare(
                        &path,
                        cfg,
                        stream,
                        &stop,
                        #[cfg(any(target_os = "linux", target_os = "macos"))]
                        grant,
                    );
                    let _ = tx.send(result);
                }
            })
            .is_err()
        {
            self.fail(crate::i18n::tr("Não foi possível preparar a transmissão.").into());
            return;
        }
        self.preparing = Some(Preparing {
            ready,
            cancelled,
            stream,
            since: Instant::now(),
        });
    }
    fn encoder_ready(
        &mut self,
        answer: Result<anyhow::Result<Encoder>, crossbeam_channel::RecvError>,
    ) {
        let Some(opening) = self.preparing.take() else {
            return;
        };
        let stream = opening.stream;
        let Some(cfg) = self.capture else { return };
        if !self
            .live
            .as_ref()
            .is_some_and(|l| l.user == self.me && l.stream == stream)
        {
            return;
        }
        if !cfg.source.available() {
            self.fail(crate::i18n::tr("A fonte foi fechada.").into());
            return;
        }
        match answer.unwrap_or_else(|_| {
            Err(anyhow::anyhow!(crate::i18n::tr(
                "Inicialização da transmissão interrompida."
            )))
        }) {
            Ok(enc) => {
                self.encoder = Some(enc);
                if cfg.audio && cfg.source != Target::Demo {
                    self.game = Some(Recorder::start(
                        #[cfg(not(target_os = "macos"))]
                        Input::Game(cfg.source),
                        #[cfg(target_os = "macos")]
                        self.encoder
                            .as_ref()
                            .and_then(|e| e.pump.as_ref())
                            .map_or(Input::Game(cfg.source), |p| Input::Screen(p.sound.clone())),
                        stream,
                        self.audio_tx.clone(),
                    ));
                }
            }
            Err(e) => {
                self.fail(e.to_string());
            }
        }
    }
    fn fail(&mut self, reason: String) {
        self.pending = None;
        if let Some(live) = &self.live {
            self.send(Client::Stop {
                stream: live.stream,
            });
        }
        self.reset_capture();
        self.notice(reason);
    }
    fn encoder_failed(&mut self) {
        let Some((live, config)) = self.live.clone().zip(self.capture) else {
            self.encoder = None;
            return;
        };
        self.encoder = None;
        if !cfg!(target_os = "macos")
            && self.sent_frames == 0
            && config.codec.resolve() != Codec::Cpu
            && config.source.available()
        {
            self.notice(crate::i18n::tr(
                "O codificador de vídeo não iniciou. Tentando pela CPU.",
            ));
            let fallback = Capture {
                codec: Codec::Cpu,
                ..config
            };
            self.capture = Some(fallback);
            self.game = None;
            self.start_capture(fallback, live.stream);
            return;
        }
        let message = if !config.source.available() {
            crate::i18n::tr("A janela compartilhada foi fechada.")
        } else if cfg!(target_os = "linux")
            && self.sent_frames == 0
            && config.source != Target::Demo
        {
            crate::i18n::tr(
                "Sem imagem. Confira o PipeWire, o GStreamer e o FFmpeg e selecione a fonte novamente.",
            )
        } else if self.sent_frames == 0 {
            match config.source {
                Target::Window { .. } => crate::i18n::tr(
                    "Sem imagem. Confira se a tela está ligada, restaure a janela e tente o modo sem bordas.",
                ),
                Target::Monitor { .. } => crate::i18n::tr(
                    "Sem imagem. Confira se a tela selecionada está ligada e em uso.",
                ),
                Target::Demo => crate::i18n::tr(
                    "Não foi possível iniciar o vídeo de teste. Confira o FFmpeg e tente 720p.",
                ),
            }
        } else {
            crate::i18n::tr("A captura foi interrompida. Selecione a fonte novamente.")
        };
        self.fail(message.into());
    }
    fn drop_player(&mut self) {
        self.decoder = None;
        *self.latest.lock() = None;
    }
    fn reset_capture(&mut self) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            self.grant = None;
        }
        self.video_edit = None;
        self.preparing = None;
        self.game = None;
        self.encoder = None;
        if self.capture.take().is_some() {
            self.emit(Update::Capture(None));
        }
        self.live = None;
        self.sent_frames = 0;
        if self.watching.is_none() {
            self.reset_player();
        }
    }
    fn reset_player(&mut self) {
        self.drop_player();
        self.frames = 0;
        self.bytes = 0;
        self.sample = Sample::default();
        self.video_error = false;
        self.emit(Update::Stats(Stats::default()));
    }
    fn publish(&mut self, v: Video) {
        if !self
            .live
            .as_ref()
            .is_some_and(|l| l.user == self.me && v.stream == l.stream)
        {
            return;
        }
        self.sent_frames += 1;
        if self.watching.is_none() {
            self.frames += 1;
            self.bytes += (v.frame.len() + v.init.len()) as u64;
            if self.preview {
                self.decode(v.clone(), true);
            }
        }
        if self.link.tx.try_send(Packet::Video(v)).is_err() {
            self.fail(
                crate::i18n::tr("Rede congestionada. Tente reduzir a resolução ou os FPS.").into(),
            );
        }
    }
    fn view(&mut self, v: Video) {
        if self.watching.as_ref().is_some_and(|l| l.stream == v.stream) && flv_valid(&v) {
            self.frames += 1;
            self.bytes += (v.frame.len() + v.init.len()) as u64;
            self.decode(v, false);
        }
    }
    fn decode(&mut self, v: Video, preview: bool) {
        if self.video_error {
            return;
        }
        if self.decoder.is_none() {
            if !v.key {
                return;
            }
            let Some(path) = self.ffmpeg.as_ref() else {
                self.notice(crate::i18n::tr(
                    "Para assistir, disponibilize o FFmpeg no computador.",
                ));
                self.video_error = true;
                return;
            };
            let Some(l) = self.watching.as_ref().or(self.live.as_ref()) else {
                return;
            };
            match Player::start(
                path.clone(),
                l.quality,
                preview,
                self.latest.clone(),
                if !preview {
                    let observer = self.link.control.decoded_frames();
                    // Each decoder owns one source-specific callback. Old
                    // completions cannot shorten the next source's startup.
                    let remote = observer.for_stream(self.voice, l.user, l.stream);
                    let notify = self.wake.clone();
                    Arc::new(move || {
                        remote.completed();
                        notify();
                    })
                } else {
                    self.wake.clone()
                },
            ) {
                Ok(decoder) => self.decoder = Some(decoder),
                Err(_) => {
                    self.notice(crate::i18n::tr(
                        "Não foi possível iniciar o decodificador de vídeo.",
                    ));
                    self.video_error = true;
                    return;
                }
            }
        }
        if let Some(dec) = &mut self.decoder
            && let Err(err) = dec.push(v)
        {
            self.video_error = true;
            self.drop_player();
            self.notice(err.to_string());
        }
    }
    fn update(&mut self) {
        for sound in self.alerts.expire(Instant::now()) {
            if !self.deaf {
                self.out.alert(sound, self.vol, &self.audio_tx);
            }
        }
        self.out.release_if_idle();
        if self.live.is_none() && self.watching.is_none() {
            return;
        }
        self.apply_video_edit();
        if self.last_source.elapsed() >= Duration::from_millis(600) {
            self.last_source = Instant::now();
            if let Some(cfg) = self.capture
                && !cfg.source.available()
            {
                self.fail(crate::i18n::tr("A fonte foi fechada.").into());
                return;
            }
        }
        if self
            .preparing
            .as_ref()
            .is_some_and(|p| p.since.elapsed() > Duration::from_secs(10))
        {
            self.fail(
                crate::i18n::tr("O codificador demorou demais para abrir. Tente novamente.").into(),
            );
            return;
        }
        if let Some(enc) = &self.encoder
            && self.sent_frames == 0
            && enc.started.elapsed() > Duration::from_secs(7)
        {
            self.encoder_failed();
            return;
        }
        if let Some(dec) = &mut self.decoder
            && let Err(err) = dec.check()
        {
            self.video_error = true;
            self.drop_player();
            self.notice(err.to_string());
        }
        let dt = self.sample.start.elapsed().as_secs_f32();
        if dt >= 0.90 {
            let done = self.decoder.as_ref().map(Player::count).unwrap_or(0);
            let stats = Stats {
                fps: (self.frames - self.sample.count) as f32 / dt,
                decoded: done.saturating_sub(self.sample.decoded) as f32 / dt,
                mbps: ((self.bytes - self.sample.bytes) * 8) as f32 / (dt * 1e6),
                codec: self.encoder.as_ref().map(|e| e.codec),
                adaptive_kbps: self
                    .capture
                    .filter(|c| matches!(c.rate, video::Rate::Adaptive(_)))
                    .map(|c| c.rate.kbps(c.quality)),
                frames: self.frames,
                received: self.bytes,
                decoded_total: done,
            };
            self.sample = Sample {
                start: Instant::now(),
                count: self.frames,
                bytes: self.bytes,
                decoded: done,
            };
            self.emit(Update::Stats(stats));
            self.adapt();
        }
    }
    fn level(&mut self, id: Id, p: &Audio) {
        if p.stream != 0 {
            return;
        }
        let peak = audio::peak(p);
        if id == self.me {
            self.input_peak.fetch_max(peak.to_bits(), Ordering::Relaxed);
        }
        if peak > 0.023
            && self
                .speaking
                .get(&id)
                .is_none_or(|t| t.elapsed() > Duration::from_millis(140))
        {
            self.speaking.insert(id, Instant::now());
            self.emit(Update::Speaking(id));
        }
    }
    fn hear(&mut self, mut a: Audio) {
        if self.deaf || self.voice == 0 {
            return;
        }
        if a.stream != 0
            && !self
                .watching
                .as_ref()
                .is_some_and(|l| l.user == a.user && l.stream == a.stream && l.audio)
        {
            return;
        }
        let gain = if a.stream == 0 {
            self.voice_gains.get(&a.user).copied().unwrap_or(1.)
        } else {
            1.
        };
        if gain == 0. {
            return;
        }
        if a.stream == 0
            && let Some(filter) = self.wind.get_mut(&a.user)
        {
            filter.clean(&mut a);
        }
        self.level(a.user, &a);
        self.out.play(a, gain, self.vol, &self.audio_tx);
    }
    fn sound(&mut self, e: audio::Event) {
        match e {
            audio::Event::Data { generation, packet } => {
                // A queued audio event may win select! just after key-up.
                // Re-check before forwarding any microphone packet.
                if packet.stream == 0 && self.mic.live.is_some() && self.talk.key.is_some() {
                    self.poll_talk();
                }
                let source = if packet.stream == 0 {
                    &self.mic.live
                } else {
                    &self.game
                };
                if source.as_ref().is_some_and(|s| s.generation == generation) {
                    // Drop already queued microphone packets on a move to zero.
                    if packet.stream == 0 && self.filters.volume() == 0. {
                        return;
                    }
                    self.level(self.me, &packet);
                    let _ = self.link.tx.try_send(Packet::Audio(packet));
                }
            }
            audio::Event::Error {
                generation, stream, ..
            } if stream == 0
                && self
                    .mic
                    .live
                    .as_ref()
                    .is_some_and(|r| r.generation == generation) =>
            {
                self.mic.mute();
                self.talk.reset();
                self.set_status();
                let retry = if let Some(key) = self.talk.key {
                    crate::i18n::interpolate("Solte e pressione {} de novo.", &[&key.name()])
                } else {
                    crate::i18n::tr("Pressione Ctrl+Shift+M para tentar de novo.").into()
                };
                self.notice(crate::i18n::interpolate(
                    "Microfone silenciado. Confira a entrada e as permissões do sistema. {retry}",
                    &[&retry],
                ));
            }
            audio::Event::Error {
                generation, stream, ..
            } if self
                .game
                .as_ref()
                .is_some_and(|r| r.generation == generation) =>
            {
                self.game = None;
                self.send(Client::NoAudio { stream });
                self.notice(crate::i18n::tr(
                    "Som da fonte indisponível. A transmissão continua sem áudio do jogo.",
                ));
            }
            audio::Event::OutputReady { generation } if self.out.ready(generation) => {
                self.notice(crate::i18n::tr("Saída de áudio reconectada."));
            }
            audio::Event::OutputError { generation } if self.out.failure(generation) => {
                self.notice(crate::i18n::tr(
                    "Saída indisponível. Reconecte o dispositivo ou escolha outra saída.",
                ));
            }
            _ => {}
        }
    }
}
fn flv_valid(v: &Video) -> bool {
    super::flv::valid(v)
}

#[cfg(test)]
mod microphone_tests {
    use super::Microphone;

    #[test]
    fn troca_apenas_quando_ativo_e_preserva_mudo() {
        let mut m = Microphone::<String>::muted();
        m.select("a".into(), |_| panic!("não deve capturar"));
        assert!(m.live.is_none());
        m.live = Some(m.input.clone());
        m.select("b".into(), str::to_owned);
        assert_eq!(m.live.as_deref(), Some("b"));
        m.select("b".into(), |_| panic!("não deve reabrir"));
        m.mute();
        m.select("c".into(), |_| panic!("não deve religar"));
        m.suspend();
        m.resume(|_| panic!("não estava transmitindo"));
        assert!(m.live.is_none());
    }

    #[test]
    fn volta_do_ensurdecer_usa_selecao_nova_sem_reabrir_apos_sair() {
        let mut m = Microphone::<String>::muted();
        m.live = Some("dispositivo anterior".into());
        m.suspend();
        m.select("novo".into(), |_| panic!("som pausado"));
        assert!(m.live.is_none());
        m.resume(str::to_owned);
        assert_eq!(m.live.as_deref(), Some("novo"));
        m.suspend();
        m.mute();
        m.resume(|_| panic!("saiu do canal"));
        assert!(m.live.is_none());
    }
}
