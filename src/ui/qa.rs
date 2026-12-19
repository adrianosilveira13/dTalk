//! Debug builds exercise the interface without moving the system pointer,
//! capturing other applications or activating the microphone. Each scenario
//! uses a test profile and synthetic participants.
use super::*;
use std::io::Write;
mod background;
pub(super) mod gallery;
mod invitation;
mod navigation;
mod network;
mod quick;
mod screens;
mod settings;
mod sidebar;
mod soundboard;
mod wall;
#[derive(Clone, Copy, Debug)]
enum Await {
    Ready,
    Invite,
    Three,
    Wall(usize, usize),
    WallEditor,
    WallGallery(usize, usize, bool),
    Sounds(usize),
    Playing,
    Effect,
    Triggered(usize),
    PlayingEffects(usize),
    Copy(peer_rooms::soundboard::Availability),
    Helper,
    Import,
    Party,
    Whispers,
    Alone,
    Multiple,
    GuestScreen,
    Video,
    Receiver,
    OwnerLeft,
    Restored,
    BothRestored,
    Handover,
}

enum Step {
    Await(Await),
    Click(f32, f32),
    ClickSoundboard,
    EditWall,
    ApproveWall,
    BatchImages,
    SwitchVoice,
    Slide(f32),
    FirstSound,
    PauseFirstSound,
    PreviewSound(usize),
    GuestSound(usize, &'static str),
    HelpSounds(bool),
    RightClick(f32, f32),
    Press(f32, f32),
    Release(f32, f32),
    Hover(f32, f32),
    Shot(&'static str),
    Type(&'static str),
    PasteNetwork,
    PasteOffer(Option<bool>),
    CheckNetwork,
    EnrollPair,
    OpenPair,
    JoinVoice,
    StartDemo,
    EndDemo,
    EndGuest,
    OpenGroup(usize, usize),
    ShareGuest,
    Whisper,
    DropGuests,
    Wheel(f32),
    Scroll(f32),
    Resize(f32, f32),
    Maximize(bool),
    PickVideo,
    Close,
    Hit(Key),
    Modified(Key, Modifiers),
    Minimize,
    Log(&'static str),
    Hide,
}
use Step::*;
pub struct Checks {
    start: Instant,
    step: usize,
    plan: Vec<(f32, Step)>,
    test: String,
    active: Option<Step>,
    waiting: Option<(Await, Instant)>,
    cross_joined: bool,
    cross_before: Option<u64>,
    cross_sent: bool,
    background: background::Background,
    owner: Option<invitation::Owner>,
    guests: Vec<Session>,
    sound_guests: Vec<peer_rooms::Controller>,
    pub(super) triggers: usize,
    pub(super) sound_button: Pos2,
    pub(super) wall_button: Pos2,
    pub(super) wall_batch: bool,
    pub(super) stage: Rect,
    pub(super) dock: Rect,
    pub(super) cards: Rect,
    pub(super) channel_scroll: f32,
    pub(super) member_scroll: f32,
    pub(super) settings_moved: bool,
}
impl Checks {
    pub(super) fn synthetic_mic(&self) -> bool {
        matches!(
            self.test.as_str(),
            "p2p-quick" | "p2p-voice" | "p2p-filters" | "p2p-nav"
        )
    }

    pub fn new() -> Self {
        let test = std::env::args()
            .find_map(|a| a.strip_prefix("--test=").map(String::from))
            .unwrap_or_default();
        let mut plan = match test.as_str() {
            "p2p-soundboard" => soundboard::library(),
            "p2p-soundboard-saved" => soundboard::reopened(),
            "p2p-soundboard-recovery" => soundboard::recovery(),
            "p2p-wall" => wall::customize(),
            "p2p-wall-saved" => wall::restored(),
            "p2p-wall-gallery" => wall::shared(),
            "p2p-wall-member" => wall::member(),
            "p2p-screens" => screens::call(),
            "p2p-centered" => screens::centered(),
            "p2p-personal" => network::personal(),
            "p2p-personal-saved" => network::restored(),
            "p2p-upload" | "p2p-upload-saved" | "p2p-upload-reset" => network::upload(&test),
            "p2p-storage" => screens::storage(),
            "p2p-photos" => screens::photos(),
            "p2p-photos-saved" => screens::photos_saved(),
            "p2p-tour" | "p2p-tour-still" => settings::tour(test == "p2p-tour-still"),
            "p2p-preferences" => settings::personal(),
            "p2p-preferences-small" => settings::compact(),
            "p2p-sounds" => settings::sounds(),
            "p2p-sounds-saved" => settings::sounds_saved(),
            "p2p-live-edit" => settings::live(),
            "p2p-live-saved" => settings::saved(),
            "update-default" => vec![
                (0.70, Shot("updates-home")),
                (1.15, Click(904., 84.)),
                (1.65, Shot("updates-automatic")),
                (2.05, Click(1102., 287.)),
                (2.40, Shot("manual-check")),
                (2.85, Hit(Key::Escape)),
                (3.30, Close),
            ],
            "update-compact" => vec![
                (0.85, Shot("updates-small")),
                (1.2, Click(565., 69.)),
                (1.68, Shot("offline-build")),
                (2.05, Close),
            ],
            "p2p-tray" => {
                let mut steps = navigation::create_and_switch();
                steps.truncate(15);
                steps.extend([
                    (6.0, StartDemo),
                    (8.2, Shot("tray-live")),
                    (8.7, Click(1358., 16.)),
                    (10.1, Log("hidden")),
                    (12.0, Shot("tray-return")),
                    (13.1, Close),
                ]);
                steps
            }
            "p2p-motion" => navigation::motion(),
            "p2p-gallery" => gallery::plan(),
            "p2p-quality" => network::quality(),
            "p2p-quality-saved" => vec![
                (0.7, Click(628., 708.)),
                (1.2, Shot("quality-saved")),
                (1.55, Close),
            ],
            "p2p-nav" => navigation::create_and_switch(),
            "p2p-rail" => navigation::rail(),
            "p2p-sidebar" => sidebar::conversations(),
            "p2p-sidebar-saved" => sidebar::saved(),
            "p2p-sidebar-overflow" => sidebar::overflow(),
            "p2p-quick" => quick::menus(),
            "p2p-quick-saved" => quick::saved(),
            "p2p-filters" => settings::filters(),
            "p2p-talk" => settings::talk(),
            "p2p-talk-saved" => settings::talk_saved(),
            "p2p-filters-saved" => settings::filters_saved(),
            "p2p-resume" => navigation::resume(),
            "p2p-voice" => navigation::voice(),
            "p2p-voice-saved" => navigation::voice_saved(),
            "p2p-clear" => navigation::clear_reports(),
            "p2p-join" => navigation::join(),
            "p2p-manage" => navigation::manage(),
            "p2p-small" => navigation::compact(),
            "p2p" => navigation::create_and_switch(),
            "p2p-summary" => vec![
                (1.10, Click(294., 708.)),
                (1.5, Click(738., 462.)),
                (1.95, Click(882., 619.)),
                (2.9, Close),
            ],
            "p2p-saved" => vec![
                (1.10, Click(294., 708.)),
                (1.50, Shot("p2p-registros")),
                (1.80, Click(738., 462.)),
                (2.15, Shot("p2p-todas")),
                (2.45, Click(971., 462.)),
                (2.79, Click(971., 462.)),
                (3.15, Shot("p2p-anterior")),
                (3.5, Click(882., 619.)),
                (4.05, Shot("p2p-anterior-exportada")),
                (4.45, Close),
            ],
            "p2p-child" => vec![
                (0.8, Shot("p2p-sala")),
                (1.05, Log("aberto")),
                (1.3, Click(1305., 64.)),
                (1.7, Shot("p2p-convites")),
                (1.9, Click(531., 469.)),
                (2.5, Shot("p2p-gerado")),
                (2.75, Click(927., 246.)),
                (3.15, Shot("p2p-acessos")),
                (3.38, Click(453., 246.)),
                (3.7, Shot("p2p-painel")),
                (3.93, Click(919., 651.)),
                (4.22, Shot("p2p-ajuda")),
                (4.52, Click(1058., 423.)),
                (4.88, Click(957., 328.)),
                (5.35, Shot("p2p-metricas")),
                (5.83, Click(613., 554.)),
                (7.25, Click(765., 554.)),
                (8.65, Click(915., 554.)),
                (16.25, Click(882., 656.)),
                (16.74, Shot("p2p-exportar")),
                (17.1, Click(475., 246.)),
                (17.45, Click(1054., 485.)),
                (17.9, Shot("p2p-reconectar")),
                (18.25, Hit(Key::Escape)),
                (18.58, Hit(Key::Escape)),
                (18.91, RightClick(216., 826.)),
                (19.09, Click(207., 766.)),
                (19.31, Click(610., 385.)),
                (19.71, Shot("p2p-mic-troca")),
                (20.05, Click(876., 647.)),
                (20.4, RightClick(216., 826.)),
                (20.58, Click(207., 766.)),
                (20.8, Shot("p2p-mic-salvo")),
                (21.2, Click(739., 316.)),
                (21.64, Shot("p2p-mic-herdado")),
                (22.0, Click(610., 385.)),
                (22.33, Click(590., 312.)),
                (22.7, Click(610., 385.)),
                (23.06, Shot("p2p-saida-escolha")),
                (23.4, Click(876., 647.)),
                (23.79, RightClick(216., 826.)),
                (23.97, Click(207., 766.)),
                (24.15, Shot("p2p-mic-preservado")),
                (24.45, Click(590., 312.)),
                (24.87, Shot("p2p-saida-salva")),
                (25.19, Click(739., 316.)),
                (25.55, Shot("p2p-saida-principal")),
                (25.92, Click(876., 647.)),
                (26.45, Close),
            ],
            "p2p-cross" => vec![
                (6., Shot("before")),
                (8., Log("first")),
                (12., Shot("receiving")),
                (15., Log("second")),
                (26., Log("third")),
                (75., Close),
            ],
            "p2p-rate" => vec![
                (0.65, JoinVoice),
                (1.45, PickVideo),
                (1.85, Click(495., 174.)),
                (2., Click(1040., 373.)),
                (2.28, Click(1015., 420.)),
                (2.6, Shot("adaptive")),
                (2.94, Click(1040., 373.)),
                (3.13, Click(1015., 574.)),
                (3.4, Shot("fixed")),
                (3.7, Hit(Key::Escape)),
                (4.0, Close),
            ],
            "p2p-network" => vec![
                (0.6, Shot("networks-home")),
                (0.97, Click(458., 708.)),
                (1.39, Shot("networks-empty")),
                (1.72, PasteNetwork),
                (2.13, Click(902., 661.)),
                (2.53, Shot("networks-check")),
                (2.91, Click(902., 661.)),
                (3.42, Click(458., 708.)),
                (3.82, Shot("networks-saved")),
                (4.15, Click(798., 663.)),
                (4.38, Click(36., 678.)),
                (4.65, Type("Noite de teste")),
                (4.92, Click(475., 515.)),
                (5.22, Click(971., 399.)),
                (5.57, Click(964., 450.)),
                (6.1, Shot("networks-choose")),
                (6.52, CheckNetwork),
                (6.9, Close),
            ],
            "p2p-host" => vec![
                (0.30, Await(Await::Ready)),
                (0.55, JoinVoice),
                (0.85, EnrollPair),
                (1.20, Await(Await::Invite)),
                (1.55, OpenPair),
                (6.30, Await(Await::Receiver)),
                (6.5, Log("group")),
                (6.65, Shot("host-live")),
                (6.92, Click(154., 665.)),
                (7.27, Click(752., 650.)),
                (7.65, Click(903., 328.)),
                (8.84, Shot("host-links")),
                (9.1, Log("before-close")),
                (10., Close),
            ],
            "p2p-source" => vec![
                (0.30, Await(Await::Ready)),
                (0.65, JoinVoice),
                (1.35, Await(Await::Three)),
                (1.85, StartDemo),
                (3.95, Await(Await::Video)),
                (4.1, Click(408., 582.)),
                (4.75, Shot("source-stats")),
                (5.18, Hit(Key::Escape)),
                (5.75, Log("before-drop")),
                (8.70, Await(Await::Handover)),
                (9.6, Log("after-drop")),
                (13.6, Log("stable")),
                (24., Close),
            ],
            "p2p-sink" => vec![
                (0.34, Await(Await::Ready)),
                (0.7, JoinVoice),
                (5.05, Await(Await::Video)),
                (5.4, Log("before-drop")),
                (6., Shot("received")),
                (6.26, Click(36., 65.)),
                (6.72, Shot("vendo-inicio")),
                (7.20, Await(Await::OwnerLeft)),
                (7.91, Shot("video-em-segundo-plano")),
                (8.23, Click(365., 346.)),
                (8.7, Await(Await::Handover)),
                (9.95, Log("after-drop")),
                (11., Shot("continued")),
                (11.25, Click(408., 582.)),
                (11.75, Shot("viewer-stats")),
                (12.07, Hit(Key::Escape)),
                (12.5, Click(154., 665.)),
                (12.9, Shot("member-network")),
                (13.15, Click(865., 520.)),
                (13.41, Click(865., 620.)),
                (13.70, Click(571., 393.)),
                (14.1, Shot("member-limit")),
                (14.44, Click(971., 393.)),
                (14.86, Shot("member-viewing")),
                (15.08, Click(1080., 620.)),
                (15.47, Shot("member-uncapped")),
                (15.68, Log("stable")),
                (22., Close),
            ],
            "p2p-sink-saved" => vec![
                (0.55, Click(36., 129.)),
                (1.19, Await(Await::Ready)),
                (1.44, Click(153., 762.)),
                (1.92, Shot("member-reopened")),
                (2.18, Close),
            ],
            "manual" => vec![],
            _ => vec![(0.55, Shot("")), (1., Close)],
        };
        if test == "p2p-host" && std::env::var("MOXIM_QA_LOCAL_RELAY").as_deref() == Ok("1") {
            for step in &mut plan {
                step.0 += 2.;
            }
        }
        Self {
            start: Instant::now(),
            step: 0,
            owner: None,
            guests: vec![],
            sound_guests: vec![],
            triggers: 0,
            sound_button: Pos2::ZERO,
            wall_button: Pos2::ZERO,
            wall_batch: false,
            stage: Rect::ZERO,
            dock: Rect::ZERO,
            cards: Rect::ZERO,
            channel_scroll: 0.,
            member_scroll: 0.,
            settings_moved: false,
            background: background::Background::extend(&test, &mut plan),
            plan,
            test,
            active: None,
            waiting: None,
            cross_joined: false,
            cross_before: None,
            cross_sent: false,
        }
    }
    pub(super) fn checkpoint(&self) -> Option<&'static str> {
        match self.active {
            Some(Shot(tag)) if !tag.is_empty() => Some(tag),
            _ => None,
        }
    }
    pub(super) fn events(&mut self, raw: &mut RawInput) {
        // Ignore real pointer movements during the test.
        if self.test != "manual" {
            raw.events.clear();
        }
        if self.waiting.is_some()
            || self.step >= self.plan.len()
            || self.start.elapsed().as_secs_f32() < self.plan[self.step].0
        {
            return;
        }
        let (_, step) = std::mem::replace(&mut self.plan[self.step], (0., Hide));
        self.step += 1;
        let step = match step {
            EditWall => Click(self.wall_button.x, self.wall_button.y),
            Slide(x) => Click(self.stage.left() + 16. + x, self.stage.top() + 33.),
            ClickSoundboard => Click(self.sound_button.x, self.sound_button.y),
            FirstSound => Click(self.sound_button.x - 149., self.sound_button.y - 358.),
            PauseFirstSound => Click(self.sound_button.x - 182., self.sound_button.y - 378.),
            PreviewSound(index) => Click(
                self.sound_button.x - 117. + 99.75 * (index % 4) as f32,
                self.sound_button.y - 378. + 75. * (index / 4) as f32,
            ),
            other => other,
        };
        match step {
            Wheel(delta) | Scroll(delta) => raw.events.push(Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: if matches!(step, Scroll(_)) {
                    vec2(0., delta)
                } else {
                    vec2(delta, 0.)
                },
                phase: TouchPhase::Move,
                source: MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            }),
            Hover(x, y) => raw.events.push(Event::PointerMoved(pos2(x, y))),
            Click(x, y) | RightClick(x, y) | Press(x, y) | Release(x, y) => {
                let pos = pos2(x, y);
                raw.events.push(Event::PointerMoved(pos));
                let events: &[bool] = match step {
                    Press(..) => &[true],
                    Release(..) => &[false],
                    _ => &[true, false],
                };
                for &pressed in events {
                    raw.events.push(Event::PointerButton {
                        pos,
                        button: if matches!(step, RightClick(..)) {
                            PointerButton::Secondary
                        } else {
                            PointerButton::Primary
                        },
                        pressed,
                        modifiers: Modifiers::NONE,
                    });
                }
            }
            Hit(key) | Modified(key, _) => {
                let modifiers = if let Modified(_, m) = step {
                    m
                } else {
                    Modifiers::NONE
                };
                for pressed in [true, false] {
                    raw.events.push(Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed,
                        repeat: false,
                        modifiers,
                    });
                }
            }
            Type(s) => raw.events.push(Event::Text(s.to_owned())),
            PasteOffer(online) => {
                if let Some(online) = online {
                    self.owner = Some(
                        invitation::Owner::new(online)
                            .expect("Could not start the local invitation fixture"),
                    );
                }
                if let Some(owner) = &self.owner {
                    raw.events.push(Event::Paste(owner.code.clone()));
                }
            }
            PasteNetwork => {
                if std::env::var("MOXIM_QA_LOCAL_RELAY").as_deref() == Ok("1") {
                    use std::io::Read;
                    let mut code = String::new();
                    if std::io::stdin()
                        .take(8193)
                        .read_to_string(&mut code)
                        .is_ok()
                        && peer_rooms::RelayCredential::parse(&code)
                            .is_ok_and(|c| c.url().starts_with("https://127.0.0.1:"))
                    {
                        raw.events.push(Event::Paste(code));
                    }
                }
            }
            action => self.active = Some(action),
        }
    }
}
impl App {
    // Synthetic receiver for examples/windows_peer.rs. The two signed chat
    // replies contain only counters. No desktop capture or microphone input.
    fn watch_test_screen(&self) {
        if let Some(call) = self.channel(self.voice)
            && call.watching.is_none()
            && let Some(live) = call.broadcasts.iter().find(|b| b.user != self.me)
        {
            self.send(Client::SelectScreen {
                room: self.voice,
                screen: Some(live.screen()),
            });
        }
    }

    fn qa_cross(&mut self, ctx: &Context) {
        self.watch_test_screen();
        if self.messages.iter().any(|m| m.text == "trial-finish") {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if !self.checks.cross_joined
            && let Some(r) = self.rooms.iter().find(|r| r.kind == Kind::Voice)
        {
            self.send(Client::Join { room: r.id });
            self.checks.cross_joined = true;
        }
        let Some(mesh) = &self.mesh else {
            return;
        };
        let view = mesh.view();
        let n = view.gauges.voice;
        let total = self.stats.decoded_total;
        if !view.ready || view.gauges.direct + 1 != n || self.stats.decoded < 45. {
            return;
        }
        match (n, self.checks.cross_before) {
            (3, None) if total >= 240 => self.checks.cross_before = Some(total),
            (2, Some(before)) if !self.checks.cross_sent && total >= before + 360 => {
                self.checks.cross_sent = true;
                self.qa_shot(ctx, "after-owner-exit");
            }
            _ => return,
        }
        self.send(Client::Say {
            text: format!("trial-decoded {n} {total} {:.2}", self.stats.decoded),
        });
    }
    pub(super) fn qa_logic(&mut self, ctx: &Context) {
        // Exercise both motion settings without changing Windows preferences.
        if matches!(self.checks.test.as_str(), "p2p-tour" | "p2p-tour-still") {
            let duration = if self.checks.test == "p2p-tour" {
                0.15
            } else {
                0.
            };
            if ctx.global_style().animation_time != duration {
                ctx.global_style_mut(|s| s.animation_time = duration);
            }
        }
        if let Some((condition, since)) = self.checks.waiting {
            let people = self.channel(self.voice).map_or(0, |r| r.members.len());
            let mut timeout = Duration::from_secs(15);
            let ok = match condition {
                Await::Ready => !self.rooms.is_empty(),
                Await::Invite => self.peer_code.is_some(),
                Await::Three => people == 3,
                Await::Wall(n, i) => self.dialog.is_none() && self.wall.visible(n, i),
                Await::WallEditor => matches!(&self.dialog,Some(Dialog::Wallpaper(e)) if e.ready()),
                Await::WallGallery(images, pending, active) => {
                    wall::converged(self, images, pending, active)
                }
                Await::Playing => {
                    matches!(&self.dialog,Some(Dialog::Soundboard(b)) if b.rendering())
                }
                Await::Effect => self.effects.playing() != 0,
                Await::PlayingEffects(count) => self.effects.playing() == count,
                Await::Triggered(n) => self.checks.triggers >= n,
                Await::Copy(state) => self
                    .mesh
                    .as_ref()
                    .is_some_and(|mesh| soundboard::copy_state(mesh) == Some(state)),
                Await::Helper => {
                    soundboard::copy_state(&self.checks.sound_guests[1])
                        == Some(peer_rooms::soundboard::Availability::Local)
                }
                Await::Sounds(n) => self
                    .mesh
                    .as_ref()
                    .is_some_and(|m| m.view().soundboard.sounds.len() == n),
                Await::Import => matches!(&self.dialog,Some(Dialog::Soundboard(b)) if b.imported()),
                Await::Party => people == self.checks.guests.len() + 1,
                Await::Whispers => self.direct_unread() as usize == self.checks.guests.len(),
                Await::Alone => self.online.len() == 1,
                Await::GuestScreen => self
                    .channel(self.voice)
                    .is_some_and(|r| r.broadcasts.len() == 1),
                Await::Multiple => {
                    people == 5
                        && self
                            .channel(self.voice)
                            .is_some_and(|r| r.broadcasts.len() == 2)
                }
                Await::Video => {
                    self.watch_test_screen();
                    people == 3 && self.stats.decoded_total >= 30 && self.stats.decoded > 0.
                }
                Await::Receiver => self
                    .dir
                    .parent()
                    .is_some_and(|parent| parent.join("p2p-sink/receiving").is_file()),
                Await::OwnerLeft => self
                    .dir
                    .parent()
                    .is_some_and(|parent| parent.join("p2p-host/qa-server-closed").is_file()),
                Await::Restored => {
                    timeout += Duration::from_secs(u64::from(self.checks.background.seconds));
                    if let Some(mesh) = &self.mesh {
                        self.checks
                            .background
                            .sample(ctx, mesh, self.checks.test == "p2p-source");
                    }
                    self.checks.background.restored
                }
                Await::BothRestored => self.dir.parent().is_some_and(|root| {
                    root.join("p2p-source/restored").is_file()
                        && root.join("p2p-sink/restored").is_file()
                }),
                Await::Handover => people == 2 && self.stats.decoded_total >= 30,
            };
            if ok || since.elapsed() > timeout {
                self.checks.waiting = None;
                self.checks.start += since.elapsed();
                if !ok {
                    let screens = self.channel(self.voice).map_or(0, |r| r.broadcasts.len());
                    let _ = std::fs::write(
                        self.dir.join("qa-timeout"),
                        format!("{condition:?} people={people} screens={screens}"),
                    );
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
        if self.checks.test == "p2p-host" {
            self.watch_test_screen();
        }
        if self.checks.test == "p2p-cross" {
            self.qa_cross(ctx);
        }
    }
    pub fn qa_frame(&mut self, ctx: &Context) {
        ctx.request_repaint_after(Duration::from_millis(40));
        let Some(step) = self.checks.active.take() else {
            return;
        };
        match step {
            Await(condition) => self.checks.waiting = Some((condition, Instant::now())),
            Shot(name) => {
                let tag = if name.is_empty() {
                    format!("moxim-{}", self.checks.test)
                } else {
                    name.into()
                };
                self.qa_shot(ctx, &tag);
            }
            JoinVoice | SwitchVoice => {
                if let Some(room) = self.rooms.iter().find(|r| {
                    r.kind == Kind::Voice && (matches!(step, JoinVoice) || self.voice != r.id)
                }) {
                    self.send(Client::Join { room: room.id });
                }
            }
            CheckNetwork => {
                if let Some(Dialog::PeerSetup(form)) = &self.dialog
                    && let Some(id) = form.selected_network()
                    && platform::peers::LocalVault(self.dir.clone())
                        .relay(&id)
                        .is_ok_and(|r| r.url().starts_with("https://127.0.0.1:"))
                {
                    let _ = std::fs::write(self.dir.join("relay-id.txt"), id);
                }
            }
            EnrollPair => {
                if let Some(mesh) = &self.mesh {
                    let _ = mesh.request(peer_rooms::Command::Invite {
                        scope: 0,
                        single: false,
                        lifetime_secs: 90,
                    });
                }
            }
            OpenPair => {
                if let Some(code) = self.peer_code.take() {
                    for (avatar, name) in [(1, "Marina"), (3, "Caio")] {
                        let network = self.mesh.as_ref().and_then(|m| m.view().info.network);
                        let relay_only = network.is_some();
                        let request = platform::entry::Request {
                            network,
                            action: platform::entry::Open::Join { code: code.clone() },
                            profile: Profile {
                                name: name.into(),
                                avatar,
                            },
                            choices: peer_rooms::Choices {
                                relay_only,
                                metrics: true,
                                // Exercise an existing 1.12 membership limit.
                                mbps: 20,
                                limit_mib: 1024,
                                ..platform::peers::desktop_choices()
                            },
                            local: Default::default(),
                        };
                        let _ = request.launch_test_client();
                    }
                }
            }
            Whisper => {
                for guest in &self.checks.guests {
                    guest.send(Client::Direct {
                        peer: self.me,
                        action: DirectAction::Say {
                            text: "Oi, Alex! Tudo pronto para jogar?".into(),
                        },
                    });
                }
            }
            DropGuests => {
                self.checks.guests.clear();
                self.checks.sound_guests.clear();
            }
            HelpSounds(enable) => {
                let guests = &self.checks.sound_guests;
                guests[1]
                    .request(peer_rooms::Command::ShareCachedSounds(enable))
                    .unwrap();
                if !enable {
                    guests[0].shutdown();
                }
            }
            BatchImages => self.checks.wall_batch = true,
            GuestSound(index, name) => {
                let guest = &self.checks.sound_guests[index];
                let id = guest
                    .view()
                    .soundboard
                    .sounds
                    .iter()
                    .find(|s| s.labels.name == name)
                    .unwrap()
                    .id;
                guest
                    .soundboard(peer_rooms::soundboard::Request::Play(id))
                    .unwrap()
                    .recv_timeout(Duration::from_secs(2))
                    .unwrap()
                    .unwrap();
            }
            ApproveWall => wall::approve(self).expect("Approve test wallpaper"),
            ShareGuest => screens::share(&self.checks.guests[0], self.voice, 720),
            OpenGroup(count, streams) => {
                if let Some(code) = self.peer_code.take() {
                    self.checks.guests = screens::group(
                        &code,
                        self.voice,
                        count,
                        streams,
                        self.checks.test == "p2p-sidebar",
                        &mut self.checks.sound_guests,
                    )
                    .expect("Loopback test");
                }
            }
            EndDemo => self.act(Action::StopOwnStream),
            EndGuest => self.checks.guests[0].act(Action::StopOwnStream),
            Maximize(on) => ctx.send_viewport_cmd(ViewportCommand::Maximized(on)),
            Resize(w, h) => ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(w, h))),
            PickVideo => self.show_picker(),
            StartDemo => {
                if self.mesh.is_some() && self.voice != 0 {
                    self.act(Action::Go {
                        #[cfg(target_os = "linux")]
                        grant: None,
                        room: self.voice,
                        replace: None,
                        capture: Capture {
                            source: Target::Demo,
                            rate: Rate::High,
                            quality: Quality::default(),
                            audio: false,
                            cursor: false,
                            codec: Codec::Auto,
                        },
                    });
                }
            }
            Minimize => {
                self.checks.waiting = Some((Await::Restored, Instant::now()));
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            Log(tag) => {
                if self.checks.test == "p2p-sink"
                    && tag == "before-drop"
                    && self.stats.decoded_total > 0
                {
                    let _ = std::fs::write(self.dir.join("receiving"), []);
                }
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(self.dir.join("ui-events.log"))
                {
                    if tag == "restored" {
                        self.checks.background.log(&mut f);
                        let _ = std::fs::write(self.dir.join("restored"), []);
                    }
                    if let Some(controller) = &self.mesh {
                        let v = controller.view();
                        if let Some(check) = v.check {
                            let _ = writeln!(f, "mutual={} pairs={}", check.mutual, check.pairs);
                        }
                        let _ = writeln!(
                            f,
                            "routes direct={} relay={} voice={} video={} dropped={}",
                            v.gauges.direct,
                            v.gauges.relay,
                            v.gauges.voice,
                            v.totals.video_received,
                            v.totals.video_dropped
                        );
                    }
                    let people = self.channel(self.voice).map_or(0, |r| r.members.len());
                    let _ = writeln!(
                        f,
                        "{} {tag} voice={} focus={} people={people} connected={} live={:?} messages={} {:?}",
                        self.checks.test,
                        self.voice,
                        self.focus,
                        self.connected,
                        self.live().map(|l| l.quality),
                        self.messages.len(),
                        self.stats
                    );
                }
            }
            Close => ctx.send_viewport_cmd(ViewportCommand::Close),
            _ => {}
        }
    }
    fn qa_shot(&self, ctx: &Context, tag: &str) {
        let path = self.dir.join(format!("{tag}.png"));
        ctx.request_screenshot(move |img| {
            let mut px = Vec::with_capacity(img.width() * img.height() * 4);
            for pixel in img.pixels() {
                px.extend(pixel.to_array());
            }
            image::save_buffer(
                path,
                &px,
                img.width() as u32,
                img.height() as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
        });
    }
}
