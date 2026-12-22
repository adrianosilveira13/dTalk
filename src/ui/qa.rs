//! Debug builds exercise the interface without moving the system pointer,
//! capturing other applications or activating the microphone. Each scenario
//! uses a test profile and synthetic participants.
use super::*;
use std::io::Write;
mod background;
mod conversations;
mod desktop_v2;
mod files;
pub(super) mod gallery;
mod invitation;
mod navigation;
mod network;
mod preview;
mod quick;
mod screens;
mod server_photo;
mod settings;
mod sidebar;
mod soundboard;
mod wall;
// Resolve the next input against the preceding frame. Store hit points in
// memory only while a synthetic scenario runs. Never record text or values.
thread_local! {
   static TARGETS:std::cell::RefCell<HashMap<String,Pos2>>=std::cell::RefCell::new(HashMap::new());
   static RECORDING:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}
pub(super) fn frame() {
    RECORDING.set(true);
    TARGETS.with_borrow_mut(|all| all.clear());
}
pub(super) fn target(name: impl std::fmt::Debug, point: Pos2) {
    if RECORDING.get() {
        let key = format!("{name:?}");
        let key = key.trim_matches('"');
        TARGETS.with_borrow_mut(|all| all.insert(key.to_owned(), point));
    }
}
#[derive(Clone, Copy, Debug)]
enum Await {
    Ready,
    Invite,
    Three,
    ChangedContact,
    RelayUnavailable,
    Wall(usize, usize),
    WallEditor,
    CropReady,
    CropError,
    ServerDraft,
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
    Hub(&'static str),
    Chat(usize),
    RoomUnread(u32),
    Due(u32),
    Feedback(usize),
    Attachments(usize),
    Retained(usize),
    LastDelivery(usize, usize),
    OneGuest,
    ToastGone,
    FilePicture,
    Movie,
    FileReady,
    ChatAudio,
    Stickers(usize, usize, bool),
    HistoryReady,
    Whispers,
    Alone,
    Multiple,
    GuestScreen,
    Video,
    Receiver,
    OwnerLeft,
    #[cfg(target_os = "macos")]
    DockRestore(u64),
    Restored,
    BothRestored,
    Handover,
}

enum Step {
    Await(Await),
    Click(f32, f32),
    Tap(&'static str),
    #[cfg(target_os = "macos")]
    DockClick(bool),
    Secondary(&'static str),
    PointAt(&'static str),
    HoldOn(&'static str),
    DropOn(&'static str),
    ClickSoundboard,
    ApproveWall,
    BatchImages,
    SwitchVoice,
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
    HubOnline,
    HubPackageOnline,
    GuestChat(usize),
    GuestFile(bool),
    LongChat,
    ExpireReminder,
    MissingReminder,
    Interactive,
    PreviewSession(bool),
    Introductions,
    PastePicture,
    PasteScene(usize),
    PasteLong,
    PastePrivateFile,
    DropSample(&'static str),
    PasteWeb,
    RememberLink,
    PasteMessageLink,
    Whisper,
    DropGuests,
    DropOneGuest,
    EndServer,
    MismatchedContact,
    TrayAction(platform::TrayRequest),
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
    pub(super) settle_pointer: bool,
    plan: Vec<(f32, Step)>,
    test: String,
    pub(super) demo: Option<preview::Demo>,
    sample_link: String,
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
    pub(super) wall_batch: bool,
    pub(super) stage: Rect,
    pub(super) dock: Rect,
    pub(super) cards: Rect,
    pub(super) channel_scroll: f32,
    pub(super) member_scroll: f32,
    pub(super) settings_moved: bool,
}
impl Checks {
    // Only a person using the disposable demo can pick and hear their own
    // recordings. Automated clicks keep using the silent QA fixture.
    pub(super) fn interactive_preview(&self) -> bool {
        matches!(self.test.as_str(), "p2p-chat-preview" | "p2p-chat-review")
            || (self.test == "manual" && self.demo.is_some())
    }

    pub(super) fn synthetic_mic(&self) -> bool {
        matches!(
            self.test.as_str(),
            "p2p-quick" | "p2p-voice" | "p2p-filters" | "p2p-nav" | "p2p-hub-switch"
        )
    }

    pub fn new() -> Self {
        let test = std::env::args()
            .find_map(|a| a.strip_prefix("--test=").map(String::from))
            .unwrap_or_default();
        let mut plan = match test.as_str() {
            "p2p-privacy" => desktop_v2::privacy(),
            "p2p-trust" => desktop_v2::trust(),
            "p2p-identity-change" => desktop_v2::change(),
            "p2p-relay-outage" => desktop_v2::outage(),
            "p2p-welcome" => desktop_v2::welcome(),
            #[cfg(target_os = "macos")]
            "p2p-dock" => vec![
                (0.45, Await(Await::Ready)),
                (0.7, Tap("channel-Voice-0")),
                (1.5, EnrollPair),
                (1.8, Await(Await::Invite)),
                (2.1, OpenGroup(2, 0)),
                (2.4, Await(Await::Three)),
                (2.7, Shot("dock-before")),
                (3.0, DockClick(false)),
                (4.0, Tap("members-tab")),
                (4.4, Shot("dock-members")),
                (4.8, DockClick(true)),
                (5.8, Tap("channels-tab")),
                (6.2, Shot("dock-channels")),
                (6.5, Close),
            ],
            "p2p-controls" => vec![
                (0.45, Await(Await::Ready)),
                (0.80, JoinVoice),
                (1.53, Tap("active-server")),
                (1.91, Shot("servers")),
                (2.17, Tap("active-options")),
                (2.58, Shot("actions")),
                (2.83, Hit(Key::Escape)),
                (3.12, Resize(930., 610.)),
                (3.54, Tap("(\"controle\", 3)")),
                (3.90, Shot("audio")),
                (4.12, Tap("input-gain-40")),
                (4.35, Tap("voice-volume-50")),
                (4.58, Tap("game-volume-25")),
                (4.84, Tap("call-isolation")),
                (5.12, Hit(Key::Escape)),
                (5.36, Shot("closed")),
                (5.61, Tap("(\"controle\", 3)")),
                (5.92, Shot("again")),
                (6.16, Tap("call-audio-settings")),
                (6.51, Shot("preferences")),
                (6.80, Close),
            ],
            "p2p-glass" => desktop_v2::room(),
            "p2p-guide" => desktop_v2::guide(),
            "p2p-tray-call" => desktop_v2::tray(),
            "p2p-themes" => desktop_v2::themes(),
            "p2p-theme-reset" => desktop_v2::reset_theme(),
            "p2p-actions" => desktop_v2::actions(),
            "p2p-chat" => conversations::messages(),
            "p2p-chat-filters" => conversations::filters(),
            "p2p-chat-broadcast" => conversations::broadcast(),
            "p2p-chat-forward" => conversations::forwarding(),
            "p2p-chat-details" => conversations::details(),
            "p2p-chat-web" => conversations::web(),
            "p2p-chat-spoilers" => conversations::spoilers(),
            "p2p-chat-travel" => conversations::travel(),
            "p2p-chat-links" => conversations::permalinks(),
            "p2p-chat-hide" => conversations::hidden(),
            "p2p-reopen-hidden" => conversations::restored_hidden(),
            "p2p-chat-find" => conversations::find(),
            "p2p-reopen-chat" => conversations::restored(),
            "p2p-erased-chat" => conversations::erased(),
            "p2p-hub" => files::exercise(),
            "p2p-packages" => files::packages(),
            "p2p-private-files" => files::private_files(),
            "p2p-hub-switch" => files::switch_servers(),
            "p2p-chat-preview" => conversations::preview(),
            "p2p-chat-review" => conversations::review(),
            "p2p-chat-welcome" => preview::exercise(),
            "p2p-chat-review-test" => preview::verify(),
            "p2p-chat-long" => conversations::long_history(),
            "p2p-chat-topics" => conversations::topics(),
            "p2p-chat-video" => conversations::video(),
            "p2p-chat-text" => conversations::text_attachment(),
            "p2p-chat-silent" => conversations::silent(),
            "p2p-chat-polls" => conversations::polls(),
            "p2p-chat-time" => conversations::schedule(),
            "p2p-chat-drafts" => conversations::draft_text(),
            "p2p-reopen-drafts" => conversations::reopened_drafts(),
            "p2p-erased-drafts" => conversations::erased_drafts(),
            "p2p-sent-drafts" => conversations::sent_drafts(),
            "p2p-chat-reminders" => conversations::reminders(),
            "p2p-reopen-reminders" => conversations::reopened_reminders(),
            "p2p-chat-reading" => conversations::reading(),
            "p2p-chat-lists" => conversations::list_topics(),
            "p2p-chat-attachments" => conversations::attachments(),
            "p2p-chat-gallery" => conversations::gallery(),
            "p2p-chat-rows" => conversations::keyboard_rows(),
            "p2p-chat-emoji" => conversations::emoji(),
            "p2p-chat-panes" => conversations::panes(),
            "p2p-chat-suggestions" => conversations::suggestions(),
            "p2p-chat-keys" => conversations::keys(),
            "p2p-chat-stickers" => conversations::stickers(),
            "p2p-chat-note" => conversations::record(),
            "p2p-chat-audio" => conversations::listen(),
            "p2p-chat-markup" => conversations::markup(),
            "p2p-chat-unread" => conversations::unread(),
            "p2p-chat-group" => conversations::group(),
            "p2p-reopen-group" => conversations::group_restore(),
            "p2p-server-photo" => server_photo::edit(),
            "p2p-server-photo-saved" => server_photo::reopen(),
            "p2p-server-symbol-saved" => vec![(0.65, Shot("server-symbol-saved")), (1., Close)],
            "p2p-profile-read" => vec![(0.65, Shot("profile-read")), (1., Close)],
            "p2p-home-v2" => desktop_v2::home(),
            "p2p-soundboard" => soundboard::library(),
            "p2p-board-trim" => soundboard::trim(),
            "p2p-board-sidebar" => soundboard::sidebar(),
            "p2p-soundboard-saved" => soundboard::reopened(),
            "p2p-soundboard-recovery" => soundboard::recovery(),
            "p2p-wall" => wall::customize(),
            "p2p-wall-saved" => wall::restored(),
            "p2p-wall-gallery" => wall::shared(),
            "p2p-wall-member" => wall::member(),
            "p2p-screens" => screens::call(),
            "p2p-video-controls" => screens::controls(),
            "p2p-centered" => screens::centered(),
            "p2p-personal" => network::personal(),
            "p2p-peers-v2" => network::peers(),
            "p2p-reports-v2" => network::reports(),
            "p2p-relay-v2" => network::relays(),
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
            "update-default" | "p2p-update-default" => vec![
                (0.70, Shot("updates-home")),
                (1.15, Tap("desktop-updates")),
                (1.65, Shot("updates-automatic")),
                (2.05, Tap("automatic")),
                (2.40, Shot("manual-check")),
                (2.80, Tap("check")),
                (3.20, Shot("updates-checking")),
                (3.50, Tap("cancel")),
                (3.85, Shot("updates-cancelled")),
                (4.20, Tap("check")),
                (4.55, Hit(Key::PageDown)),
                (4.92, Shot("updates-downloading")),
                (5.25, Hit(Key::PageDown)),
                (5.62, Shot("updates-ready")),
                (5.95, Tap("on-exit")),
                (6.32, Shot("updates-on-exit")),
                (6.65, Tap("on-exit")),
                (6.98, Shot("updates-deferred")),
                (7.32, Hit(Key::Escape)),
                (7.68, Shot("updates-closed")),
                (7.95, Close),
            ],
            "update-compact" | "p2p-update-compact" => vec![
                (0.85, Shot("updates-small")),
                (1.2, Tap("desktop-updates")),
                (1.68, Shot("offline-build")),
                (2.05, Close),
            ],
            "p2p-tray" => {
                let mut steps = navigation::create_and_switch();
                steps.truncate(15);
                steps.extend([
                    (6.0, StartDemo),
                    (8.2, Shot("tray-live")),
                    (8.7, Tap("(\"win\", 0)")),
                    (10.1, Log("hidden")),
                    (12.0, Shot("tray-return")),
                    (13.1, Close),
                ]);
                steps
            }
            "p2p-motion" => navigation::motion(),
            "p2p-gallery" => gallery::plan(),
            "p2p-quality" => network::quality(),
            "p2p-quality-saved" => network::quality_saved(),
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
                (0.7, Tap("reports")),
                (1.05, Tap("export-scope")),
                (1.34, Tap("report-all")),
                (1.65, Shot("p2p-summary")),
                (1.98, Tap("export-reports")),
                (3.2, Close),
            ],
            "p2p-saved" => vec![
                (0.7, Tap("reports")),
                (1.1, Shot("p2p-registros")),
                (1.43, Tap("export-scope")),
                (1.72, Tap("report-all")),
                (2.01, Shot("p2p-todas")),
                (2.33, Tap("export-scope")),
                (2.64, Tap(r#"("saved-report", 1)"#)),
                (3.01, Shot("p2p-anterior")),
                (3.32, Tap("export-reports")),
                (4.1, Shot("p2p-anterior-exportada")),
                (4.49, Close),
            ],
            "p2p-child" => vec![
                (0.5, Await(Await::Ready)),
                (0.8, Shot("p2p-sala")),
                (1.05, Log("aberto")),
                (1.3, Tap("invite-header")),
                (1.7, Shot("p2p-convites")),
                (1.9, Tap("generate-p2p")),
                (2.22, Await(Await::Invite)),
                (2.5, Shot("p2p-gerado")),
                (2.75, Tap(r#"("peer-tabs", 2)"#)),
                (3.15, Shot("p2p-acessos")),
                (3.38, Tap(r#"("peer-tabs", 0)"#)),
                (3.7, Shot("p2p-painel")),
                (3.93, Tap("peer-network")),
                (4.22, Shot("p2p-ajuda")),
                (4.52, Tap("my-reports")),
                (4.88, Tap("toggle-metrics")),
                (5.35, Shot("p2p-metricas")),
                (5.83, Tap("issue-0")),
                (7.25, Tap("issue-1")),
                (8.65, Tap("issue-2")),
                (16.25, Tap("export-reports")),
                (16.74, Shot("p2p-exportar")),
                (17.1, Tap("back-network")),
                (17.45, Tap("recover-member")),
                (17.9, Shot("p2p-reconectar")),
                (18.25, Hit(Key::Escape)),
                (18.91, Secondary(r#"("profile-audio", BarMic)"#)),
                (19.19, Tap("quick-settings")),
                (19.49, Tap(r#"("audio-device", false, "qa-0")"#)),
                (19.91, Shot("p2p-mic-troca")),
                (20.26, Hit(Key::Escape)),
                (20.61, Secondary(r#"("profile-audio", BarMic)"#)),
                (20.91, Tap("quick-settings")),
                (21.26, Shot("p2p-mic-salvo")),
                (21.58, Tap(r#"("audio-device", false, "")"#)),
                (21.93, Shot("p2p-mic-herdado")),
                (22.27, Tap(r#"("audio-device", false, "qa-0")"#)),
                (22.56, Tap("prefs-Output")),
                (22.93, Tap(r#"("audio-device", true, "out-0")"#)),
                (23.3, Shot("p2p-saida-escolha")),
                (23.61, Hit(Key::Escape)),
                (23.93, Secondary(r#"("profile-audio", BarMic)"#)),
                (24.22, Tap("quick-settings")),
                (24.55, Shot("p2p-mic-preservado")),
                (24.88, Tap("prefs-Output")),
                (25.24, Shot("p2p-saida-salva")),
                (25.55, Tap(r#"("audio-device", true, "")"#)),
                (25.91, Shot("p2p-saida-principal")),
                (26.3, Hit(Key::Escape)),
                (26.8, Close),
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
                (0.4, Await(Await::Ready)),
                (0.65, Tap("channel-Voice-0")),
                (1.45, PickVideo),
                (1.85, Tap(r#"("source", 2)"#)),
                (2.13, Tap("stream-preset")),
                (2.43, Tap(r#"("preset", 3)"#)),
                (2.8, Shot("adaptive")),
                (3.12, Tap("stream-preset")),
                (3.43, Tap(r#"("preset", 2)"#)),
                (3.8, Shot("fixed")),
                (4.1, Hit(Key::Escape)),
                (4.42, Close),
            ],
            "p2p-network" => vec![
                (0.6, Shot("networks-home")),
                (0.97, Tap("relays")),
                (1.39, Shot("networks-empty")),
                (1.63, Tap("private-network")),
                (1.91, PasteNetwork),
                (2.19, Tap("submit")),
                (2.53, Shot("networks-check")),
                (2.91, Tap("submit")),
                (3.42, Tap("relays")),
                (3.82, Shot("networks-saved")),
                (4.15, Hit(Key::Escape)),
                (4.47, Tap(r#"("welcome-add", 0)"#)),
                (4.77, Type("Noite de teste")),
                (5.06, Tap("more-policy")),
                (5.39, Tap("select-relay-next")),
                (5.76, Tap("peer-relay-only")),
                (6.1, Shot("networks-choose")),
                (6.52, CheckNetwork),
                (6.9, Close),
            ],
            "p2p-host" => vec![
                (0.30, Await(Await::Ready)),
                (0.55, Tap("channel-Voice-0")),
                (0.85, EnrollPair),
                (1.20, Await(Await::Invite)),
                (1.55, OpenPair),
                (6.30, Await(Await::Receiver)),
                (6.5, Log("group")),
                (6.65, Shot("host-live")),
                (6.92, Tap("peer-hub")),
                (7.27, Tap("peer-routes")),
                (7.65, Tap("survey")),
                (8.84, Shot("host-links")),
                (9.1, Log("before-close")),
                (10., Close),
            ],
            "p2p-source" => vec![
                (0.30, Await(Await::Ready)),
                (0.65, Tap("channel-Voice-0")),
                (1.35, Await(Await::Three)),
                (1.85, StartDemo),
                (3.95, Await(Await::Video)),
                (4.1, Tap("open-stats")),
                (4.75, Shot("source-stats")),
                (5.18, Hit(Key::Escape)),
                (5.75, Log("before-drop")),
                (8.70, Await(Await::Handover)),
                (9.6, Log("after-drop")),
                (13.6, Log("stable")),
                (24., Close),
            ],
            "p2p-sink" => {
                let mut steps = vec![
                    (0.34, Await(Await::Ready)),
                    (0.7, Tap("channel-Voice-0")),
                    (5.05, Await(Await::Video)),
                    (5.4, Log("before-drop")),
                    (6., Shot("received")),
                    (6.26, Tap("desktop-home")),
                    (6.72, Shot("vendo-inicio")),
                    (7.20, Await(Await::OwnerLeft)),
                    (7.91, Shot("video-em-segundo-plano")),
                    (8.23, Tap("resume-call")),
                    (8.7, Await(Await::Handover)),
                    (9.95, Log("after-drop")),
                    (11., Shot("continued")),
                    (11.25, Tap("open-stats")),
                    (11.75, Shot("viewer-stats")),
                    (12.07, Hit(Key::Escape)),
                    (12.5, Tap("peer-hub")),
                    (12.9, Shot("member-network")),
                ];
                // Isolated rooms deliberately omit forwarding controls.
                if std::env::var("MOXIM_QA_LOCAL_RELAY").as_deref() == Ok("1") {
                    steps.extend([
                        (13.15, Tap("rate-less")),
                        (13.41, Tap("quota-less")),
                        (13.70, Tap(r#"("forward-video", 0)"#)),
                        (14.1, Shot("member-limit")),
                        (14.44, Tap(r#"("forward-video", 1)"#)),
                        (14.86, Shot("member-viewing")),
                        (15.08, Tap("uncap-quota")),
                    ]);
                } else {
                    steps.extend([
                        (14.1, Shot("member-limit")),
                        (14.86, Shot("member-viewing")),
                    ]);
                }
                steps.extend([
                    (15.47, Shot("member-uncapped")),
                    (15.68, Log("stable")),
                    (22., Close),
                ]);
                steps
            }
            "p2p-sink-saved" => vec![
                (0.55, Tap("server-1")),
                (1.19, Await(Await::Ready)),
                (1.44, Tap("peer-hub")),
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
            settle_pointer: false,
            owner: None,
            guests: vec![],
            sound_guests: vec![],
            triggers: 0,
            sound_button: Pos2::ZERO,
            wall_batch: false,
            stage: Rect::ZERO,
            dock: Rect::ZERO,
            cards: Rect::ZERO,
            channel_scroll: 0.,
            member_scroll: 0.,
            settings_moved: false,
            background: background::Background::extend(&test, &mut plan),
            plan,
            demo: None,
            sample_link: String::new(),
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
    pub(super) fn events(&mut self, raw: &mut RawInput, profile: &std::path::Path) {
        // Ignore real pointer movements during the test.
        if self.test != "manual" {
            raw.events.clear();
        }
        // Closing a dialog or measuring a new one leaves controls disabled
        // for that frame. Give the next pointer action one visible layout
        // pass so it hits the same controls a person would see.
        let settle = std::mem::take(&mut self.settle_pointer);
        if self.waiting.is_some() || self.step >= self.plan.len() {
            return;
        }
        let (time, next) = &self.plan[self.step];
        let late = self.start.elapsed().as_secs_f32() - *time;
        if late < 0.
            || (settle
                && matches!(
                    next,
                    Tap(_)
                        | Secondary(_)
                        | PointAt(_)
                        | HoldOn(_)
                        | DropSample(_)
                        | DropOn(_)
                        | Click(..)
                        | RightClick(..)
                        | ClickSoundboard
                        | Press(..)
                ))
        {
            return;
        }
        // A replacement dialog can spend another frame measuring its layout.
        // Keep the action pending until a visible control supplies its hit point.
        let step = match next {
            Tap(target) | Secondary(target) | PointAt(target) | HoldOn(target) | DropOn(target) => {
                let Some(p) = TARGETS.with_borrow(|all| all.get(*target).copied()) else {
                    if late < 2. {
                        return;
                    }
                    panic!(
                        "QA control {target} is not visible at step {}",
                        self.step + 1
                    );
                };
                match next {
                    Secondary(_) => RightClick(p.x, p.y),
                    PointAt(_) => Hover(p.x, p.y),
                    HoldOn(_) => Press(p.x, p.y),
                    DropOn(_) => Release(p.x, p.y),
                    _ => Click(p.x, p.y),
                }
            }
            ClickSoundboard => Click(self.sound_button.x, self.sound_button.y),
            _ => std::mem::replace(&mut self.plan[self.step].1, Hide),
        };
        // Avoid compressing subsequent actions into consecutive frames
        // when rendering a large capture or loading a profile took longer.
        if late > 0.05 {
            self.start += Duration::from_secs_f32(late - 0.05);
        }
        self.settle_pointer = true;
        self.step += 1;
        #[cfg(target_os = "macos")]
        let step = if let DockClick(target) = step {
            let seconds = std::env::var("MOXIM_QA_MINIMIZED")
                .ok()
                .and_then(|s| s.parse().ok())
                .filter(|secs| (2..=3600).contains(secs))
                .unwrap_or(2);
            self.waiting = Some((Await::DockRestore(seconds), Instant::now()));
            DockClick(target)
        } else {
            step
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
                    // Native keyboard events set the cross-platform command flag.
                    if m.ctrl
                        && matches!(
                            key,
                            Key::F
                                | Key::K
                                | Key::L
                                | Key::I
                                | Key::R
                                | Key::Home
                                | Key::End
                                | Key::A
                                | Key::B
                                | Key::U
                                | Key::E
                                | Key::G
                                | Key::Slash
                                | Key::Enter
                                | Key::S
                        )
                    {
                        Modifiers {
                            command: true,
                            shift: m.shift,
                            ctrl: !cfg!(target_os = "macos"),
                            mac_cmd: cfg!(target_os = "macos"),
                            ..Default::default()
                        }
                    } else {
                        m
                    }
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
            PasteMessageLink => raw
                .events
                .push(Event::Paste(std::mem::take(&mut self.sample_link))),
            PasteWeb => raw
                .events
                .push(Event::Paste("https://example.org/Mapa_(Norte)".to_owned())),
            DropSample(file) => {
                raw.events.push(Event::PointerGone);
                raw.dropped_files
                    .push(Arc::new(files::SampleDrop(profile.join(file))));
            }
            PastePrivateFile => raw
                .events
                .push(Event::Paste("z".repeat(10 * 1024 * 1024 + 1))),
            PasteLong => raw
                .events
                .push(Event::Paste(conversations::long_clipboard())),
            PasteScene(n) => raw
                .events
                .push(Event::PasteImage(Arc::new(conversations::scene(n)))),
            PastePicture => raw
                .events
                .push(Event::PasteImage(Arc::new(conversations::sample()))),
            Interactive => {
                self.test = "manual".to_owned();
            }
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
                Await::Hub(stage) => {
                    if stage == "pv-complete" {
                        timeout = Duration::from_secs(40);
                    }
                    files::ready(self, stage)
                }
                Await::CropReady => self.crop.as_ref().is_some_and(|e| e.ready()),
                Await::CropError => self.crop.as_ref().is_some_and(|e| e.failed()),
                Await::ServerDraft => {
                    self.crop.is_none()
                        && matches!(&self.dialog, Some(Dialog::Create(form)) if form.preview_photo())
                }
                Await::Invite => self.peer_code.is_some(),
                Await::Three => people == 3,
                Await::RelayUnavailable => {
                    timeout = Duration::from_secs(44);
                    self.mesh.as_ref().is_some_and(|m| {
                        m.view().security.relay == peer_rooms::RelayStatus::Unavailable
                    })
                }
                Await::ChangedContact => self
                    .mesh
                    .as_ref()
                    .is_some_and(|m| !m.view().security.changes.is_empty()),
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
                Await::Chat(n) => self.thread_messages().len() == n,
                Await::Feedback(n) => {
                    self.thread_messages()
                        .iter()
                        .flat_map(|row| &row.reactions)
                        .map(|r| r.users.len())
                        .sum::<usize>()
                        == n
                }
                Await::Due(n) => self.due_reminders() == n,
                Await::RoomUnread(n) => self.unread.values().copied().sum::<u32>() == n,
                Await::Retained(n) => self
                    .chat_ui
                    .marks
                    .get(&self.thread())
                    .is_some_and(|m| m.kept.len() == n),
                Await::Attachments(n) => {
                    self.chat_ui.files.draft_count(self.draft_key()) == n
                        && !self.chat_ui.files.observation(self.draft_key()).3
                }
                Await::FileReady => self.chat_ui.files.observation(self.draft_key()).1 > 0,
                Await::Stickers(n, stars, editing) => {
                    matches!(&self.dialog,Some(Dialog::Conversation{panel,..}) if matches!(panel.as_ref(),chat::Panel::Collection(c) if c.observation()==(n,stars,editing,true)))
                }
                Await::ChatAudio => self.chat_ui.files.preview_state().0,
                Await::Movie => {
                    matches!(&self.dialog,Some(Dialog::Conversation{panel,..}) if matches!(panel.as_ref(),chat::Panel::Watch(player) if player.observation().0>0))
                }
                Await::FilePicture => self.chat_ui.files.observation(self.draft_key()).2 > 0,
                Await::HistoryReady => self.qa_history_ready(),
                Await::Party => people == self.checks.guests.len() + 1,
                Await::Whispers => self.direct_unread() as usize == self.checks.guests.len(),
                Await::OneGuest => self.online.len() == 2,
                Await::ToastGone => self.toast.is_none(),
                Await::LastDelivery(count, total) => {
                    self.thread_messages()
                        .last()
                        .and_then(|m| self.group_delivery(m.id))
                        == Some((count, total))
                }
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
                #[cfg(target_os = "macos")]
                Await::DockRestore(seconds) => {
                    timeout += Duration::from_secs(seconds);
                    ctx.request_repaint_after(Duration::from_millis(100));
                    since.elapsed() >= Duration::from_secs(seconds)
                        && platform::qa_restore_from_dock()
                }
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
                    let step = self.checks.step;
                    let rows = self.thread_messages().len();
                    let slot = self.draft_key();
                    let attached = self.chat_ui.files.draft_count(slot);
                    let busy = self.chat_ui.files.observation(slot).3;
                    let dialog = self.dialog.is_some();
                    let _ = std::fs::write(
                        self.dir.join("qa-timeout"),
                        format!(
                            "{condition:?} at step {step} people={people} screens={screens} messages={rows} attachments={attached} busy={busy} dialog={dialog}"
                        ),
                    );
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
        if self.preview_open()
            && let Some(demo) = &mut self.checks.demo
        {
            demo.reply(ctx, self.me, &self.checks.guests, &self.checks.sound_guests);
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
            PreviewSession(offline) => {
                self.checks.demo = Some(preview::Demo::new(
                    self.mesh.as_ref().expect("Local chat preview"),
                    offline,
                    &mut self.checks.sound_guests,
                ));
                if offline {
                    self.review_private_chat();
                }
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
            HubOnline => files::sample_online(self, false),
            HubPackageOnline => files::sample_online(self, true),
            GuestChat(n) => conversations::guest_chat(self, n),
            RememberLink => self.checks.sample_link = self.messages[0].text.clone(),
            LongChat => self.qa_long_history(),
            MissingReminder => {
                let t = self.thread();
                let id = u64::MAX;
                assert!(!self.thread_messages().iter().any(|m| m.id == id));
                self.chat_ui
                    .marks
                    .entry(t)
                    .or_default()
                    .set_reminder(id, Some(now() - 1));
                self.persist_chat(t);
            }
            ExpireReminder => {
                let t = self.thread();
                let marks = self.chat_ui.marks.get_mut(&t).expect("active chat");
                let id = *marks.reminders.keys().next().expect("scheduled reminder");
                marks.set_reminder(id, Some(now() + 120));
                self.persist_chat(t);
            }
            GuestFile(private) => conversations::guest_file(self, private),
            Introductions => {
                for (i, guest) in self.checks.guests.iter().enumerate() {
                    let text = [
                        "Ei, Alex! Hoje tem **mais uma partida**? 🎮",
                        "Reservei uma vaga para você! ||Vamos de Floresta|| 🌲",
                    ][i % 2];
                    guest.send(Client::Direct {
                        peer: self.me,
                        action: DirectAction::Say { text: text.into() },
                    });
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
            DropOneGuest => self.checks.sound_guests[1].shutdown(),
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
            EndServer => self.mesh.as_ref().expect("QA server").shutdown(),
            MismatchedContact => {
                let expected = self.checks.sound_guests[0].view().device;
                let code = self.checks.sound_guests[1].view().recovery_code().unwrap();
                self.mesh
                    .as_ref()
                    .unwrap()
                    .request(peer_rooms::Command::ReconnectDevice { expected, code })
                    .unwrap();
            }
            TrayAction(action) => platform::request_tray(action),
            EndGuest => self.checks.guests[0].act(Action::StopOwnStream),
            Maximize(on) => ctx.send_viewport_cmd(ViewportCommand::Maximized(on)),
            Resize(w, h) => ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(w, h))),
            PickVideo => self.show_picker(),
            StartDemo => {
                if self.mesh.is_some() && self.voice != 0 {
                    self.act(Action::Go {
                        #[cfg(any(target_os = "linux", target_os = "macos"))]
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
            #[cfg(target_os = "macos")]
            DockClick(close) => platform::qa_minimize(close),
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
        // Encoding a Retina PNG on the UI thread can consume the next
        // several input intervals. State-only suites read navigation.jsonl.
        if std::env::args().any(|arg| arg == "--qa-state-only") {
            return;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dialog_sizing_pass_keeps_the_click_until_the_control_is_visible() {
        let mut checks = Checks::new();
        checks.plan = vec![(0., Tap("choose-sound"))];
        let mut input = RawInput::default();
        frame();
        checks.events(&mut input, std::path::Path::new("."));
        assert_eq!(checks.step, 0);
        assert!(input.events.is_empty());

        frame();
        let point = pos2(80., 56.);
        target("choose-sound", point);
        checks.events(&mut input, std::path::Path::new("."));
        assert_eq!(checks.step, 1);
        assert!(matches!(
            input.events.as_slice(),
            [
                Event::PointerMoved(pos),
                Event::PointerButton { pressed: true, .. },
                Event::PointerButton { pressed: false, .. }
            ] if *pos == point
        ));
        checks.events(&mut input, std::path::Path::new("."));
        assert!(input.events.is_empty());
    }

    #[test]
    #[should_panic(expected = "QA control choose-sound is not visible at step 1")]
    fn a_missing_dialog_control_still_fails_the_scenario() {
        let mut checks = Checks::new();
        checks.plan = vec![(-3., Tap("choose-sound"))];
        frame();
        checks.events(&mut RawInput::default(), std::path::Path::new("."));
    }
}
