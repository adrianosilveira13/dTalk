//! Single writer for membership, calls and replicated state. All transports,
//! including the owner endpoint, enter through the same authentication gate.
use crate::{
    access::{Catalog, Directory, Permit},
    api::{App, Command, Node, Notice, Vault},
    bootstrap::{self, Online},
    contacts::{Card, Contact},
    device::{self, Device, Membership, Summary},
    history::Feed,
    identity::{now, random_id, short_id},
    metrics::Meter,
    policy::Route,
    transport::{Event, Network, Pipe},
    wire::{Op, Presence},
};
use anyhow::{Context, Result, bail, ensure};
use crossbeam_channel::{select, tick};
use iroh::{PublicKey, SecretKey};
use room_model::{
    Broadcast, Client, Guild, Id, Kind, MAX_PEOPLE, Packet, Person, Room, Screen, Server,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

mod admin;
mod attachments;
mod audio;
mod backup;
mod chat;
mod check;
mod direct;
mod groups;
mod hub;
mod links;
#[cfg(test)]
mod partition;
mod photos;
mod roster;
mod security;
mod soundboard;
mod state;
mod stream;
mod uplink;
mod wall;

struct Pending {
    pipe: Pipe,
    opened: Instant,
    enrolled: bool,
}

struct Peer {
    pipe: Pipe,
    permit: Permit,
    presence: Option<Presence>,
    selective: bool,
    server_images: bool,
    photo: photos::Link,
    hub: hub::Link,
    attachments: attachments::Link,
    feedback: bool,
    groups: bool,
    delivery: Option<groups::Link>,
    wall: wall::Link,
    board: soundboard::Link,
    away: bool,
    // None until the remote explicitly offers this extension. On the owner
    // keep the last sent list per link, on guests only the owner's live list.
    roster: Option<Vec<crate::wire::Listing>>,
    last: Instant,
    ping: Option<(u64, Instant)>,
    rtt: Option<u32>,
    delay: uplink::Delay,
    offset: i64,
    relay: Option<bool>,
    stats: (u64, u64),
    bad: bool,
    tokens: u32,
    advertised: Instant,
    pages: std::collections::VecDeque<chat::Page>,
    thread: std::collections::VecDeque<room_model::Chat>,
    audio: [audio::Track; 2],
}
impl Peer {
    fn allow(&mut self, cost: u32) -> bool {
        if self.tokens < cost {
            return false;
        }
        self.tokens -= cost;
        true
    }
}

struct Retry {
    in_flight: Option<Instant>,
    at: Instant,
    attempts: u32,
}

struct Engine<'a> {
    app: &'a App,
    vault: &'a mut dyn Vault,
    info: Summary,
    key: SecretKey,
    m: Membership,
    route: Route,
    card: Card,
    pending_route: Option<(Route, Card)>,
    network: Network,
    pending: HashMap<u64, Pending>,
    retiring: Vec<(Instant, Pipe)>,
    peers: BTreeMap<PublicKey, Peer>,
    check: Option<check::Check>,
    retry: BTreeMap<PublicKey, Retry>,
    seen: HashSet<PublicKey>,
    protection_failures: std::collections::BTreeSet<PublicKey>,
    relay_status: crate::RelayStatus,
    presence: Presence,
    photos: photos::Session,
    hub: crate::hub::Session,
    attachments: attachments::Session,
    groups: HashMap<crate::GroupId, groups::GroupThread>,
    mail: groups::Delivery,
    wall: wall::Session,
    board: soundboard::Session,
    away: bool,
    focus: Id,
    coordinator: Id,
    meter: Meter,
    upload: crate::metrics::UploadRate,
    audio: audio::AudioState,
    distribution: stream::Distribution,
    started: Instant,
    last_tick: Instant,
    last_save: Instant,
    dirty: bool,
    backup: backup::Backup,
    ended: bool,
    contributed: u64,
    health: uplink::Health,
}

impl Device {
    /// Start without blocking the caller. Read notices for asynchronous errors.
    pub fn start(self, vault: impl Vault) -> Result<Node> {
        self.launch(vault, None, None)
    }

    /// Start a membership sharing this computer's video forwarding allowance.
    /// Feed passive capacity samples to the same control for all memberships.
    pub fn start_with_upload(
        self,
        vault: impl Vault,
        upload: &crate::upload::Control,
    ) -> Result<Node> {
        self.launch(vault, Some(upload.register()), None)
    }

    /// Sample a fast, nonblocking system idle indicator even when the window
    /// is hidden. None from the probe leaves the previous state unchanged.
    pub fn start_desktop(
        self,
        vault: impl Vault,
        upload: &crate::upload::Control,
        idle: fn() -> Option<bool>,
    ) -> Result<Node> {
        self.launch(vault, Some(upload.register()), Some(idle))
    }

    fn launch(
        self,
        mut vault: impl Vault,
        contribution: Option<crate::upload::Session>,
        idle: Option<fn() -> Option<bool>>,
    ) -> Result<Node> {
        let (mut app, node) = App::channels(self.info.clone(), self.key.public());
        app.contribution = contribution;
        app.idle = idle;
        std::thread::Builder::new()
            .name("peer-room".into())
            .spawn(move || {
                let result = bootstrap::connect(self, &app, &mut vault)
                    .and_then(|online| Engine::run(online, &app, &mut vault));
                // A vault may hold a per-identity lock or join a report writer.
                // Signal completion only after it is safe to reopen this server.
                drop(vault);
                if let Err(e) = result {
                    let message = e.to_string();
                    app.error(message.clone());
                    app.emit(Server::Denied { message });
                }
                let mut view = app.view.lock().unwrap_or_else(|e| e.into_inner());
                view.ready = false;
                view.links = Arc::from([]);
                if view.info.choices.relay_only {
                    Arc::make_mut(&mut view.security).relay = crate::RelayStatus::Unavailable;
                }
                drop(view);
                app.emit(Server::Ending);
            })?;
        Ok(node)
    }
}

impl<'a> Engine<'a> {
    fn attach(online: Online, app: &'a App, vault: &'a mut dyn Vault) -> Result<Self> {
        let Online {
            info,
            key,
            m,
            route,
            card,
            network,
            first,
        } = online;
        let mut meter = Meter::default();
        if info.choices.metrics {
            meter.start(info.policy);
        }
        let focus = m
            .directory
            .channels
            .first()
            .context("Sem canal disponível.")?
            .id;
        let presence = Presence::idle(info.profile.clone());
        let now = Instant::now();
        let photos = photos::Session::new(vault, &m);
        let wall = wall::Session::new(vault, &m)?;
        let board = soundboard::Session::new(vault, &m)?;
        let hub = crate::hub::Session::start(
            vault.hub_store(),
            crate::hub::Access::for_member(&m, &info.profile),
            &key,
            &m.proof,
            app.view.clone(),
        );
        let mut e = Self {
            hub,
            protection_failures: Default::default(),
            relay_status: if info.choices.relay_only {
                crate::RelayStatus::Connected
            } else {
                crate::RelayStatus::NotRequired
            },
            board,
            attachments: Default::default(),
            groups: Default::default(),
            mail: groups::Delivery::start(vault.group_store(), info.server, key.clone())?,
            photos,
            wall,
            app,
            vault,
            info,
            key,
            m,
            route,
            card,
            pending_route: None,
            network,
            pending: HashMap::new(),
            retiring: Vec::new(),
            peers: BTreeMap::new(),
            check: None,
            retry: BTreeMap::new(),
            seen: HashSet::new(),
            presence,
            away: app.idle.and_then(|probe| probe()).unwrap_or(false),
            focus,
            coordinator: 0,
            meter,
            audio: Default::default(),
            upload: Default::default(),
            distribution: Default::default(),
            started: now,
            last_tick: now,
            last_save: now,
            dirty: false,
            backup: Default::default(),
            ended: false,
            contributed: 0,
            health: Default::default(),
        };
        app.emit(Server::Welcome {
            id: e.me(),
            host: e.info.owner,
        });
        e.state();
        e.history();
        if let Some(pipe) = first {
            e.open(pipe);
        }
        Ok(e)
    }

    fn run(online: Online, app: &'a App, vault: &'a mut dyn Vault) -> Result<()> {
        let mut e = Self::attach(online, app, vault)?;
        let result = e.serve();
        for p in e.peers.values() {
            p.pipe.cut_off();
        }
        e.peers.clear();
        e.pending.clear();
        e.record(true);
        e.finish_backup();
        if e.dirty {
            e.save()?;
        }
        result
    }

    fn serve(&mut self) -> Result<()> {
        let app = self.app;
        let timer = tick(Duration::from_millis(100));
        while !self.ended {
            let audio = self.audio_timer();
            let bulk = if self.hub_pending() {
                crossbeam_channel::after(Duration::from_millis(1))
            } else {
                crossbeam_channel::never()
            };
            select! {
                recv(bulk)->_=>self.retry_hub(),
                recv(self.mail.commits)->result=>match result {
                    Ok(change)=>self.group_commit(change),
                    Err(_)=>self.mail.commits=crossbeam_channel::never(),
                },
                recv(self.hub.shares)->share=>match share{
                    Ok(share)=>self.submit_share(share),
                    Err(_)=>self.hub.shares=crossbeam_channel::never(),
                },
                recv(self.hub.out)->packet=>match packet{
                    Ok(delivery)=>self.hub_delivery(delivery),
                    Err(_)=>self.hub.out=crossbeam_channel::never(),
                },
                recv(audio)->_=>{},
                recv(app.commands)->cmd=>match cmd {
                    Ok(Command::Shutdown)|Err(_)=>break,
                    Ok(command)=>if let Err(err)=self.command(command){app.error(err.to_string());}
                },
                recv(app.input)->local=>match local{
                    Ok(packet)=>if let Err(err)=self.client(packet){app.emit(Server::Warning{message:err.to_string()});}
                    Err(_)=>break,
                },
                recv(self.network.rx)->incoming=>match incoming{
                    Ok(event)=>self.event(event)?,
                    Err(_)=>bail!("Conexão de rede encerrada."),
                },
                recv(timer)->_=>self.maintain(),
            }
        }
        Ok(())
    }

    fn me(&self) -> Id {
        short_id(self.info.server, self.key.public())
    }
    fn peer_id(&self, k: PublicKey) -> Id {
        short_id(self.info.server, k)
    }
    fn key_for(&self, id: Id) -> Option<PublicKey> {
        let mut matches = self
            .peers
            .keys()
            .copied()
            .filter(|k| self.peer_id(*k) == id);
        let key = matches.next()?;
        matches.next().is_none().then_some(key)
    }
    fn save(&mut self) -> Result<()> {
        self.finish_backup();
        self.dirty = true;
        self.last_save = Instant::now();
        device::persist(self.vault, &self.info, &self.key, &self.m)
            .context("Não foi possível salvar o servidor localmente.")?;
        self.confirm_saved();
        Ok(())
    }
    fn confirm_saved(&mut self) {
        self.dirty = false;
        self.last_save = Instant::now();
        self.confirm_photo();
        self.confirm_board(self.m.board.epoch);
        // The new counter is now durable, including across an immediate crash.
        if let Some((route, card)) = self.pending_route.take() {
            self.route = route;
            self.card = card;
            for to in self.peers.keys().copied().collect::<Vec<_>>() {
                self.send(
                    to,
                    Op::Peers {
                        cards: vec![self.card.clone()],
                    },
                );
            }
        }
    }
    /// A ticket must not become usable, or be spent, unless the updated
    /// state is durable. Leave the previous state dirty on failure for retry.
    fn commit_tickets(&mut self, next: crate::invite::Tickets) -> Result<()> {
        let previous = std::mem::replace(&mut self.m.tickets, next);
        if let Err(error) = self.save() {
            self.m.tickets = previous;
            return Err(error);
        }
        Ok(())
    }
    fn collect_counters(&mut self) {
        self.app.decoded.collect(&mut self.meter);
        self.meter.totals.queue_dropped += self.network.take_dropped();
    }
    fn record(&mut self, flush: bool) -> bool {
        self.collect_counters();
        if !self.meter.sample(flush) {
            return true;
        }
        let Some(report) = &self.meter.recording else {
            return true;
        };
        let result = if flush {
            self.vault.record(report)
        } else {
            self.vault.checkpoint(report)
        };
        if result.is_err() {
            self.app.error("Falha ao gravar as métricas locais.");
        }
        result.is_ok()
    }
    fn configure(&mut self, choices: crate::Choices) -> Result<()> {
        ensure!(
            !(self.info.policy == crate::Policy::Isolated && choices.relay_only),
            "Somente relay não permite conexões da rede local."
        );
        let mut choices = choices.effective(self.info.policy);
        // An existing endpoint cannot add or remove direct transports.
        // An Internet veto must still take effect regardless of other settings.
        if choices.internet {
            ensure!(
                choices.relay_only == self.info.choices.relay_only,
                "Feche e reabra o servidor para alterar o uso de relay."
            );
        } else {
            choices.relay_only = self.info.choices.relay_only;
        }
        if self.info.choices.metrics != choices.metrics {
            if choices.metrics {
                self.collect_counters();
                self.meter.start(self.info.policy);
            } else {
                if let Some(run) = self.meter.stop()
                    && self.vault.discard_recording(&run).is_err()
                {
                    self.app
                        .error("Coleta parada. Apague o relatório salvo pelo painel de métricas.");
                }
            }
        }
        if !choices.internet && self.info.choices.internet {
            self.ended = true;
        }
        let previous = std::mem::replace(&mut self.info.choices, choices);
        // A local recording preference must not cause an announcement.
        if previous.help != choices.help
            || previous.mbps != choices.mbps
            || previous.limit_mib != choices.limit_mib
        {
            self.changed();
        }
        self.save()?;
        Ok(())
    }

    fn command(&mut self, cmd: Command) -> Result<()> {
        if matches!(cmd, Command::Invite { .. } | Command::Revoke { .. }) {
            ensure!(
                self.info.owned_by(self.key.public()),
                "Só o proprietário pode gerenciar convites."
            );
        }
        match cmd {
            Command::Invite {
                scope,
                single,
                lifetime_secs,
            } => {
                if self.pending_route.is_some() {
                    self.save()?;
                }
                let mut tickets = self.m.tickets.clone();
                let text = tickets.issue(
                    &self.key,
                    &self.m.directory,
                    (self.route.clone(), &self.network.relays),
                    scope,
                    single,
                    lifetime_secs,
                )?;
                self.commit_tickets(tickets)?;
                let _ = self.app.notices.try_send(Notice::Invitation(text));
            }
            Command::Revoke { ticket } => {
                self.m.tickets.revoke(ticket);
                self.save()?;
                let _ = self
                    .app
                    .notices
                    .try_send(Notice::Info("Convite revogado.".into()));
            }
            Command::Reconnect { code } => self.reconnect(None, &code)?,
            Command::ReconnectDevice { expected, code } => self.reconnect(Some(expected), &code)?,
            Command::VerifyDevice { device } => self.verify_device(device)?,
            Command::BlockDevice { device } => self.pause_device(device, None)?,
            Command::UnblockDevice { device } => self.unblock_device(device)?,
            Command::CheckLinks => self.check_links()?,
            Command::Observe(sample) => self.meter.process(sample),
            Command::Mark(issue) => {
                self.meter.mark(issue)?;
                self.refresh();
                if self.record(true) {
                    let _ = self
                        .app
                        .notices
                        .try_send(Notice::Info("Falha marcada nas métricas locais.".into()));
                }
            }
            Command::Configure(choices) => self.configure(choices)?,
            Command::Forwarding(help) => self.configure(crate::Choices {
                help,
                ..self.info.choices
            })?,
            Command::UploadLimit(mbps) => self.configure(crate::Choices {
                mbps,
                ..self.info.choices
            })?,
            Command::SessionLimit(limit_mib) => self.configure(crate::Choices {
                limit_mib,
                ..self.info.choices
            })?,
            Command::Metrics(metrics) => self.configure(crate::Choices {
                metrics,
                ..self.info.choices
            })?,
            Command::UpdateProfile(profile) => {
                self.client(room_model::Client::UpdateProfile { profile }.into())?;
            }
            Command::Away(away) => self.set_away(away),
            Command::SetPhoto(photo) => self.set_photo(photo)?,
            Command::DownloadPhotos(on) => self.download_photos(on),
            Command::ShareCachedPhotos(on) => self.share_cached_photos(on),
            Command::Group { group, action } => self.group_action(group, action)?,
            Command::SubmitText {
                to,
                edit,
                text,
                reply,
            } => {
                use room_model::DirectAction;
                let action = match edit {
                    Some(id) => DirectAction::Edit { id, text },
                    None => DirectAction::Say { text },
                };
                let result = match to {
                    _ if self.ended => Err(anyhow::anyhow!("Conexão encerrada.")),
                    crate::ChatTarget::Channel(room) => self.write_in(room, action),
                    crate::ChatTarget::Group(group) => {
                        self.submit_group(group, direct::note(action), reply);
                        return Ok(());
                    }
                    crate::ChatTarget::Direct(peer)
                        if self.key_for(self.peer_id(peer)) == Some(peer) =>
                    {
                        self.whisper(self.peer_id(peer), action)
                    }
                    _ => Err(anyhow::anyhow!("Participante desconectado.")),
                };
                let _ = reply.try_send(result);
            }
            Command::ChatHistory(reply) => {
                let feeds = self
                    .m
                    .directory
                    .channels
                    .iter()
                    .filter(|room| self.m.me.allows(room.id))
                    .filter_map(|room| Some((room.id, self.m.feeds.get(&room.id)?.clone())))
                    .collect();
                let _ = reply.try_send(crate::ChannelSnapshot {
                    feeds,
                    trust: self.m.trust.clone(),
                });
                return Ok(());
            }
            Command::Hub(action, reply) => self.hub.command(action, reply),
            Command::Attachment(action, progress, reply) => {
                if let Err(error) = self.attachment_action(action, progress, &reply) {
                    let _ = reply.try_send(Err(error));
                }
            }
            Command::Wall(action, reply) => {
                if let Err(error) = self.wall_action(action, &reply) {
                    let _ = reply.try_send(Err(error));
                }
            }
            Command::DownloadSounds(on) => self.download_sounds(on),
            Command::ShareCachedSounds(on) => self.share_cached_sounds(on),
            Command::RescanSounds => self.rescan_sounds(),
            Command::Soundboard(action, reply) => {
                if let Err(e) = self.board_action(action, &reply) {
                    let _ = reply.try_send(Err(e));
                }
            }
            Command::Shutdown => self.ended = true,
        }
        self.refresh();
        Ok(())
    }
}
