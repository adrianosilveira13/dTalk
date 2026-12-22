//! Public application boundary. Desktop and headless clients use the same actor.
use crate::{
    Choices, Summary, Ticket,
    metrics::{Counters, DecodedFrames, Gauges, ProcessSample, Report},
};
use anyhow::{Result, ensure};
use crossbeam_channel::{Receiver, Sender, bounded};
use room_model::{Client, Id, Packet, Server};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Store receives sensitive backup bytes. Implementations should protect the
/// data for the current OS account and replace the previous version atomically.
pub trait Vault: Send + 'static {
    fn store(&mut self, info: &Summary, private: &[u8]) -> Result<()>;
    /// Optional independent handle for ordinary, deferred snapshots. It must
    /// write to the same protected store. The engine orders all store calls
    /// and waits for pending work before grants, administrative commits and
    /// shutdown. Metrics methods can run concurrently on the original handle.
    fn background_writer(&self) -> Option<Box<dyn Vault>> {
        None
    }
    /// Applied before opening any photo-capable link. Change at runtime
    /// with [Command::DownloadPhotos]. Signed removals are always accepted.
    fn download_photos(&self) -> bool {
        true
    }
    /// Allow other authorized members of this server to fetch verified
    /// thumbnails. Applied before negotiation, independently of downloads.
    fn share_cached_photos(&self) -> bool {
        true
    }
    /// Disk access runs on an independent worker, never on the media path.
    fn photo_cache(&self) -> Option<Box<dyn crate::PhotoCache>> {
        None
    }
    /// Optional per-server storage for public backgrounds and private proposals.
    /// Disk work and image validation run on a dedicated file worker.
    fn wall_store(&self) -> Option<Box<dyn crate::wall::Store>> {
        None
    }
    /// Load missing sounds in the background. Explicit previews work either way.
    fn download_sounds(&self) -> bool {
        true
    }
    /// Permit eligible members to fetch cached sounds within the original scope.
    fn share_cached_sounds(&self) -> bool {
        true
    }
    /// Store the user's own sound uploads independently of temporary previews.
    fn sound_store(&self) -> Option<Box<dyn crate::soundboard::Store>> {
        None
    }
    /// Private group copies are independent of the membership snapshot.
    /// Clients without a store participate for the current session only.
    fn group_store(&self) -> Option<Box<dyn crate::GroupStore>> {
        None
    }
    /// Opt in to the file hub for this membership. No store means no offer.
    fn hub_store(&self) -> Option<Box<dyn crate::hub::Store>> {
        None
    }
    fn record(&mut self, _report: &Report) -> Result<()> {
        Ok(())
    }
    /// Periodic snapshots can be saved off the real-time path. Each report
    /// replaces its predecessor. A recorder must order this work before any
    /// final record or discard call, including on shutdown.
    fn checkpoint(&mut self, report: &Report) -> Result<()> {
        self.record(report)
    }
    fn discard_recording(&mut self, _run: &str) -> Result<()> {
        Ok(())
    }
}

/// Explicitly ephemeral, e.g. a temporary client or a simulation.
pub struct Ephemeral;
impl Vault for Ephemeral {
    fn store(&mut self, _: &Summary, _: &[u8]) -> Result<()> {
        Ok(())
    }
}

/// A point-in-time view of this member's channel feeds. The actor only
/// shares immutable records. Filtering and formatting can run off its thread.
pub struct ChannelSnapshot {
    pub(crate) feeds: Vec<(Id, crate::history::Feed)>,
    pub(crate) trust: crate::security::Trust,
}

impl ChannelSnapshot {
    pub fn messages(self) -> Vec<(Id, Vec<room_model::Chat>)> {
        self.feeds
            .into_iter()
            .map(|(room, feed)| (room, feed.visible_messages(&self.trust)))
            .collect()
    }
}

/// A private destination is identified by its full authorized device key.
#[derive(Clone, PartialEq, Eq)]
pub enum ChatTarget {
    Channel(Id),
    Direct(iroh::PublicKey),
    Group(crate::PrivateGroup),
}

pub enum Command {
    Group {
        group: crate::PrivateGroup,
        action: room_model::DirectAction,
    },
    SubmitText {
        to: ChatTarget,
        edit: Option<u64>,
        text: String,
        reply: Sender<Result<()>>,
    },
    /// Local records only. Never request or relay another device's history.
    ChatHistory(Sender<ChannelSnapshot>),
    Invite {
        scope: Id,
        single: bool,
        lifetime_secs: u32,
    },
    Revoke {
        ticket: u64,
    },
    /// Retry a signed address without granting membership.
    Reconnect {
        code: String,
    },
    /// Reconnect a specific contact. Never replace a pinned identity with a
    /// different device, even if the latter has a valid membership.
    ReconnectDevice {
        expected: iroh::PublicKey,
        code: String,
    },
    /// The user confirmed the whole pairwise verification code through
    /// another channel. A different device never inherits this decision.
    VerifyDevice {
        device: iroh::PublicKey,
    },
    /// Local, per-server veto. Only the server owner can revoke a grant.
    BlockDevice {
        device: iroh::PublicKey,
    },
    UnblockDevice {
        device: iroh::PublicKey,
    },
    /// Ask peers in the current voice channel for fresh contact reports.
    CheckLinks,
    /// Live settings. Change `relay_only` on the device before connecting.
    Configure(Choices),
    /// Change a single preference without overwriting other queued changes.
    Forwarding(crate::Help),
    /// Manual forwarding ceiling in decimal Mbps or [Choices::FOLLOW_PC].
    UploadLimit(u32),
    /// Total MiB to forward this session or [Choices::UNLIMITED_MIB].
    /// A change never resets the bytes already forwarded.
    SessionLimit(u32),
    /// Keep recording consent local and independent from forwarding.
    Metrics(bool),
    /// Apply a local alias on the same queue as shutdown, even if the user
    /// closes the window while editing their profile.
    UpdateProfile(room_model::Profile),
    /// Only the idle state leaves the desktop. Never forward input details.
    Away(bool),
    /// Authorize this thumbnail for the active membership. None revokes a
    /// previously published photo. Reapply the selection on each open.
    SetPhoto(Option<crate::Photo>),
    /// Whether to request missing photos, independently of serving them.
    DownloadPhotos(bool),
    /// Serve other members’ verified thumbnails within their original scope.
    ShareCachedPhotos(bool),
    Hub(crate::hub::Request, Sender<Result<()>>),
    Wall(crate::wall::Request, Sender<Result<()>>),
    Attachment(
        crate::attachment::Request,
        crate::attachment::Progress,
        Sender<Result<crate::attachment::Response>>,
    ),
    DownloadSounds(bool),
    ShareCachedSounds(bool),
    /// Refresh local availability after cache cleanup.
    RescanSounds,
    Soundboard(
        crate::soundboard::Request,
        Sender<Result<Option<crate::soundboard::Clip>>>,
    ),
    Observe(ProcessSample),
    Mark(crate::metrics::Issue),
    Shutdown,
}

pub enum Notice {
    Invitation(String),
    Info(String),
    Error(String),
}

#[derive(Clone)]
pub struct Member {
    pub device: iroh::PublicKey,
    pub id: Id,
    pub scope: Id,
    pub online: bool,
    pub name: Option<String>,
}
/// Display data only. A roster entry never authorizes a connection or chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RosterMember {
    /// Stable local preference key. Display IDs are only for live lookups.
    pub device: iroh::PublicKey,
    pub id: Id,
    pub profile: room_model::Profile,
    pub host: bool,
    pub status: Availability,
    /// The latest verified thumbnail, if available. Never part of presence.
    pub photo: Option<crate::Photo>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Online,
    Away,
    Offline,
}

/// The actual transport observed on one authenticated link to this device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathKind {
    Pending,
    Direct,
    Relay,
}

/// Current video assignment on one link, relative to this process. A helper
/// can receive over a direct link or a relay. This describes the plan, not
/// proof that any frames are currently arriving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoEdge {
    FromSource,
    FromHelper,
    ToViewer,
    ToHelper,
}

/// Volatile local view. No addresses, credentials or relay URLs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkInfo {
    pub id: Id,
    /// The peer offers the optional shared pins and expanded emoji set.
    pub feedback: bool,
    /// The authenticated connection has offered on-demand chat files.
    pub attachments: bool,
    pub groups: bool,
    pub group_delivery: bool,
    pub path: PathKind,
    pub video: Option<VideoEdge>,
    pub rtt_ms: Option<u32>,
    pub in_voice: bool,
}

/// Hint based on authenticated advertisements by other voice participants.
/// Both ends must report the current card. Peers can be mistaken or lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkCheck {
    pub age_secs: u8,
    pub pairs: u8,
    pub mutual: u8,
}

#[derive(Clone)]
pub struct View {
    pub device: iroh::PublicKey,
    pub security: Arc<crate::SecurityView>,
    pub(crate) card: Option<Arc<crate::contacts::Card>>,
    pub members: Arc<[Member]>,
    pub roster: Arc<[RosterMember]>,
    pub hub: Arc<crate::hub::View>,
    /// Authenticated messages in this device's private groups, never server history.
    pub(crate) group_grants: Arc<std::collections::BTreeMap<iroh::PublicKey, Id>>,
    pub group_logs: Arc<std::collections::HashMap<crate::GroupId, Arc<crate::GroupLog>>>,
    pub gallery: Arc<crate::wall::View>,
    pub soundboard: Arc<crate::soundboard::Library>,
    pub sound_status:
        Arc<std::collections::HashMap<crate::soundboard::Id, crate::soundboard::Availability>>,
    /// Current transfer source or preferred available provider. It may
    /// differ from the immutable author of a sound.
    pub sound_sources: Arc<std::collections::HashMap<crate::soundboard::Id, iroh::PublicKey>>,
    pub download_sounds: bool,
    pub share_cached_sounds: bool,
    pub download_photos: bool,
    pub share_cached_photos: bool,
    pub links: Arc<[LinkInfo]>,
    pub check: Option<LinkCheck>,
    pub info: Summary,
    pub ready: bool,
    pub tickets: Vec<Ticket>,
    pub coordinator: Id,
    pub online: u32,
    pub contacts: u32,
    pub rtt_ms: Option<u32>,
    pub gauges: Gauges,
    pub totals: Counters,
    /// Local diagnostics only. Never advertise this random run ID to peers.
    pub current_recording: Option<String>,
    /// Live queued video payload, including forwarding copies. Not serialized.
    pub video_upload_kbps: Option<u32>,
    /// Local recommendation after repeated queue stalls on most source paths.
    pub video_pressure: Option<crate::VideoPressure>,
    pub contributed: u64,
    /// Process-local time of the counter snapshot, independent of UI redraws.
    pub sampled_at: Instant,
    pub uptime_secs: u64,
    pub saving: bool,
}

impl View {
    /// Only a connected device holding this server's owner key may manage it.
    pub fn is_owner(&self) -> bool {
        self.ready && self.info.owned_by(self.device)
    }

    /// New forwarding assignments have stopped to preserve this session's cap.
    pub fn quota_paused(&self) -> bool {
        self.info.choices.help != crate::Help::Never
            && !crate::distribution::Budget::accepting(self.info.choices, self.contributed)
    }

    /// Share privately with an existing member of this server only.
    pub fn recovery_code(&self) -> Result<String> {
        ensure!(self.ready, "Aguarde a conexão.");
        self.card
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Aguarde a conexão."))?
            .recovery_code()
    }
}

#[derive(Clone)]
pub struct Controller {
    tx: Sender<Command>,
    pub notices: Receiver<Notice>,
    pub effects: Receiver<crate::soundboard::Effect>,
    view: Arc<Mutex<View>>,
    done: Receiver<()>,
    decoded: DecodedFrames,
}
impl View {
    /// UI hint only. The actor verifies each grant again at send time.
    pub fn group_available(&self, members: &[iroh::PublicKey]) -> bool {
        let Some(mut scope) = self.group_grants.get(&self.device).copied() else {
            return false;
        };
        members.iter().all(|k| {
            let Some(&grant) = self.group_grants.get(k) else {
                return false;
            };
            if scope == 0 {
                scope = grant;
            }
            grant == 0 || grant == scope
        })
    }
}

impl Controller {
    /// Give the decoder a counter independent of UI polling or repaint frequency.
    pub fn decoded_frames(&self) -> DecodedFrames {
        self.decoded.clone()
    }
    pub fn video_pressure(&self) -> Option<crate::VideoPressure> {
        self.view
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .video_pressure
    }
    pub fn view(&self) -> View {
        self.view.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    /// Only Preview and Local return audio. Play never carries audio bytes.
    pub fn soundboard(
        &self,
        request: crate::soundboard::Request,
    ) -> Result<Receiver<Result<Option<crate::soundboard::Clip>>>> {
        let (send, reply) = bounded(1);
        self.request(Command::Soundboard(request, send))?;
        Ok(reply)
    }
    /// Accept a local file operation. Progress and results live in View::hub.
    pub fn hub(&self, action: crate::hub::Request) -> Result<Receiver<Result<()>>> {
        let (send, reply) = bounded(1);
        self.request(Command::Hub(action, send))?;
        Ok(reply)
    }
    /// Wait for the local checkpoint before confirming a gallery change.
    pub fn wall(&self, action: crate::wall::Request) -> Result<Receiver<Result<()>>> {
        let (send, reply) = bounded(1);
        self.request(Command::Wall(action, send))?;
        Ok(reply)
    }
    /// Acknowledge acceptance by the local channel feed or the pairwise
    /// writer. This does not imply remote delivery or a read receipt.
    pub fn submit_text(
        &self,
        to: ChatTarget,
        edit: Option<u64>,
        text: String,
    ) -> Result<Receiver<Result<()>>> {
        let (reply, receipt) = bounded(1);
        self.request(Command::SubmitText {
            to,
            edit,
            text,
            reply,
        })?;
        Ok(receipt)
    }
    pub fn chat_history(&self) -> Result<Receiver<ChannelSnapshot>> {
        let (send, reply) = bounded(1);
        self.request(Command::ChatHistory(send))?;
        Ok(reply)
    }
    pub fn request(&self, cmd: Command) -> Result<()> {
        ensure!(
            self.tx.try_send(cmd).is_ok(),
            "Aguarde a conexão e tente de novo."
        );
        Ok(())
    }
    /// True once the worker has finished all writes and released the vault.
    /// GUI clients can request Command::Shutdown and poll this without
    /// blocking other calls or the application's event loop.
    pub fn is_stopped(&self) -> bool {
        matches!(
            self.done.try_recv(),
            Err(crossbeam_channel::TryRecvError::Disconnected)
        )
    }

    pub fn shutdown(&self) {
        let _ = self
            .tx
            .send_timeout(Command::Shutdown, Duration::from_millis(200));
        let _ = self.done.recv_timeout(Duration::from_secs(3));
    }
}

pub struct Node {
    pub tx: Sender<Packet<Client>>,
    pub rx: Receiver<Packet<Server>>,
    pub control: Controller,
}

pub(crate) struct App {
    pub contribution: Option<crate::upload::Session>,
    pub idle: Option<fn() -> Option<bool>>,
    pub commands: Receiver<Command>,
    pub notices: Sender<Notice>,
    pub effects: Sender<crate::soundboard::Effect>,
    pub view: Arc<Mutex<View>>,
    pub input: Receiver<Packet<Client>>,
    pub output: Sender<Packet<Server>>,
    pub decoded: DecodedFrames,
    _done: Sender<()>,
}

impl App {
    pub fn channels(info: Summary, device: iroh::PublicKey) -> (Self, Node) {
        let (tx, input) = bounded(128);
        let (output, rx) = bounded(192);
        let (requests, commands) = bounded(64);
        let (notices, events) = bounded(32);
        // Cache references only. Leave room for bursts between UI frames
        // without letting a stalled renderer block voice or grow indefinitely.
        let (effects, playback) = bounded(256);
        let (stop, done) = bounded(1);
        let view = Arc::new(Mutex::new(View {
            device,
            security: Arc::new(crate::SecurityView::starting(info.choices)),
            card: None,
            info,
            ready: false,
            tickets: Vec::new(),
            members: Arc::from([]),
            roster: Arc::from([]),
            hub: Default::default(),
            group_logs: Default::default(),
            group_grants: Default::default(),
            gallery: Arc::default(),
            soundboard: Arc::default(),
            sound_status: Arc::default(),
            sound_sources: Arc::default(),
            download_sounds: false,
            share_cached_sounds: false,
            download_photos: false,
            share_cached_photos: false,
            links: Arc::from([]),
            check: None,
            coordinator: 0,
            online: 0,
            contacts: 0,
            rtt_ms: None,
            gauges: Gauges::default(),
            totals: Counters::default(),
            current_recording: None,
            video_upload_kbps: None,
            video_pressure: None,
            contributed: 0,
            sampled_at: Instant::now(),
            uptime_secs: 0,
            saving: false,
        }));
        let decoded = DecodedFrames::default();
        let control = Controller {
            decoded: decoded.clone(),
            tx: requests,
            notices: events,
            effects: playback,
            view: view.clone(),
            done,
        };
        let app = Self {
            contribution: None,
            idle: None,
            commands,
            notices,
            effects,
            view,
            input,
            output,
            _done: stop,
            decoded,
        };
        (app, Node { tx, rx, control })
    }
    pub fn error(&self, message: impl Into<String>) {
        let _ = self.notices.try_send(Notice::Error(message.into()));
    }
    pub fn emit(&self, update: Server) {
        let _ = self
            .output
            .send_timeout(update.into(), Duration::from_millis(40));
    }
}
