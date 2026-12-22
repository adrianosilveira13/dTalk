//! Real hub actors on authenticated loopback links. QA providers can only
//! publish fixtures generated under their own temporary directories.
use super::*;
use peer_rooms::{
    Controller, Device, Node, PublicKey, Summary, Vault,
    hub::{Audience, Batch, Category, Details, Request, Selection, Store},
};
use std::{fs, thread, time::Duration};
const ICON: &str = "Manga • Ícone.png";
const WAITING: &str = "Sinais da partida.wav";

#[derive(Debug)]
pub(super) struct SampleDrop(pub PathBuf);
impl DroppedFile for SampleDrop {
    fn path(&self) -> &std::path::Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        panic!("File drops must be streamed from disk")
    }
}

#[derive(Clone)]
struct Disposable(Arc<tempfile::TempDir>);
impl Vault for Disposable {
    fn store(&mut self, _: &Summary, _: &[u8]) -> Result<()> {
        Ok(())
    }
    fn hub_store(&self) -> Option<Box<dyn Store>> {
        Some(Box::new(self.clone()))
    }
}
impl Store for Disposable {
    fn directory(&self, _: PublicKey, _: PublicKey) -> Result<PathBuf> {
        let dir = self.0.path().join("index");
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }
    fn load(&self, _: PublicKey, _: PublicKey) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }
    fn save(&mut self, _: PublicKey, _: PublicKey, _: &[u8]) -> Result<()> {
        Ok(())
    }
    fn upload_rate(&self) -> Option<u64> {
        Some(1024 * 1024)
    }
}

pub(super) fn start(d: Device, publisher: Option<PublicKey>) -> Result<Node> {
    anyhow::ensure!(
        d.summary().policy == peer_rooms::Policy::Isolated && d.summary().local.ip.is_loopback()
    );
    let data = Disposable(Arc::new(tempfile::tempdir()?));
    let node = d.start(data.clone())?;
    let guest = node.control.clone();
    thread::Builder::new()
        .name("hub-demo".into())
        .spawn(move || {
            let _ = samples(&guest, &data, publisher);
        })?;
    Ok(node)
}

fn samples(guest: &Controller, data: &Disposable, publisher: Option<PublicKey>) -> Result<()> {
    let wait = |check: &dyn Fn(&peer_rooms::View) -> bool| -> Result<()> {
        let start = Instant::now();
        while !check(&guest.view()) {
            anyhow::ensure!(!guest.is_stopped() && start.elapsed() < Duration::from_secs(12));
            thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    };
    let publish = |name: &str, bytes: &[u8]| -> Result<peer_rooms::hub::Id> {
        let path = data.0.path().join(name);
        fs::write(&path, bytes)?;
        let selected = Selection::inspect(&path)?;
        guest
            .hub(Request::Publish(selected))?
            .recv_timeout(Duration::from_secs(4))??;
        let own = |v: &peer_rooms::View| {
            v.hub
                .files
                .iter()
                .find(|f| f.id.author == v.device && f.name == name && f.seeding)
                .map(|f| f.id)
        };
        wait(&|v| own(v).is_some())?;
        own(&guest.view()).ok_or_else(|| anyhow::anyhow!("Sample no longer listed"))
    };
    wait(&|v| v.ready && v.hub.enabled)?;
    let private = std::env::args().any(|a| a == "--test=p2p-private-files");
    let preview = std::env::args().any(|a| a == "--test=p2p-chat-preview");
    let send_private = || -> Result<()> {
        wait(&|v| {
            v.hub.package_connections > 0
                && v.roster.iter().any(|m| {
                    m.device == v.info.server && m.status != peer_rooms::Availability::Offline
                })
        })?;
        let v = guest.view();
        let audience = Audience::new(
            v.info.server,
            v.device,
            peer_rooms::ChatTarget::Direct(v.info.server),
        )?;
        let song = data.0.path().join("Horizonte.wav");
        let notes = data.0.path().join("Notas da gravação.txt");
        fs::write(&song, wave(120))?;
        fs::write(&notes, "Manga · faixa de exemplo para a conversa privada\n")?;
        let batch = Batch::inspect(&[song, notes])?;
        guest.hub(Request::PublishPrivate{
            audience:audience.clone(),
            details: Details{
                title:"Horizonte".into(),
                description:"Gravação de ensaio e notas. Escolha os arquivos que quiser guardar.".into(),
                category:Category::Audio,
                tags:"ensaio, WAV".into(),
            },
            entries:batch.entries,
        })?.recv_timeout(Duration::from_secs(5))??;
        wait(&|v| !v.hub.conversation(&audience).catalog.is_empty())
    };
    if private {
        return if publisher.is_none() {
            send_private()
        } else {
            Ok(())
        };
    }
    if let Some(author) = publisher {
        let id = publish(WAITING, &wave(16))?;
        guest
            .hub(Request::Seed { id, enabled: false })?
            .recv_timeout(Duration::from_secs(3))??;
        let icon = |v: &peer_rooms::View| {
            v.hub
                .files
                .iter()
                .find(|f| f.id.author == author && f.name == ICON && f.available)
                .map(|f| f.id)
        };
        wait(&|v| icon(v).is_some())?;
        let id = icon(&guest.view()).ok_or_else(|| anyhow::anyhow!("Sample no longer listed"))?;
        guest
            .hub(Request::Download {
                id,
                directory: data.0.path().to_owned(),
            })?
            .recv_timeout(Duration::from_secs(3))??;
    } else {
        publish("Trilha da campanha.wav", &wave(128))?;
        publish(ICON, include_bytes!("../../../assets/manga.png"))?;
        publish(
            "Regras da equipe.txt",
            b"1. Respeite a equipe.\n2. Divirta-se!\n",
        )?;
    }
    if std::env::args().any(|a| {
        matches!(
            a.as_str(),
            "--test=p2p-packages" | "--test=p2p-chat-preview"
        )
    }) {
        let partial = publisher.is_some();
        let (title, description, category, tags) = if partial {
            (
                "Farol",
                "Fotos e trilhas da expedição ao litoral.",
                Category::Other,
                "costa, expedição",
            )
        } else {
            (
                "Noite na serra",
                "Trilha sonora, capa e notas de bastidores da nossa campanha. Escolha as faixas ou baixe o álbum inteiro.",
                Category::Audio,
                "trilha, instrumental, WAV",
            )
        };
        let root = data.0.path().join(title);
        let tracks = root.join("Trilha");
        let extra = root.join("Encarte");
        fs::create_dir_all(&tracks)?;
        fs::create_dir_all(&extra)?;
        fs::write(extra.join("Notas.txt"), "Manga · Gravação de teste\n")?;
        fs::write(
            extra.join("Capa.png"),
            include_bytes!("../../../assets/manga.png"),
        )?;
        fs::write(
            tracks.join("01 - Abertura.wav"),
            wave(if partial { 4 } else { 64 }),
        )?;
        fs::write(
            tracks.join("02 - Travessia.wav"),
            wave(if partial { 4 } else { 24 }),
        )?;
        let batch = Batch::inspect(&[tracks, extra])?;
        let details = Details {
            title: title.into(),
            description: description.into(),
            category,
            tags: tags.into(),
        };
        guest
            .hub(Request::PublishBatch {
                details,
                entries: batch.entries,
            })?
            .recv_timeout(Duration::from_secs(5))??;
        wait(&|v| {
            v.hub
                .catalog
                .iter()
                .any(|p| p.title == title && p.id.author == v.device)
        })?;
        if partial {
            let v = guest.view();
            let publication = v
                .hub
                .catalog
                .iter()
                .find(|p| p.title == title && p.id.author == v.device)
                .unwrap();
            let id = publication.files(&v.hub)[3].id;
            guest
                .hub(Request::Seed { id, enabled: false })?
                .recv_timeout(Duration::from_secs(4))??;
        }
    }
    // Keep the public samples available even if the test conversation
    // is slow to open or the user reopens offline while it is starting.
    if preview && publisher.is_none() {
        send_private()?;
    }
    Ok(())
}

fn wave(seconds: u32) -> Vec<u8> {
    let rate = 48000_u32;
    let size = rate * 2 * seconds;
    let mut data = Vec::with_capacity(44 + size as usize);
    data.extend(b"RIFF");
    data.extend((size + 36).to_le_bytes());
    data.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    data.extend(rate.to_le_bytes());
    data.extend((2 * rate).to_le_bytes());
    data.extend(b"\x02\0\x10\0data");
    data.extend(size.to_le_bytes());
    let mut bar = vec![];
    for i in 0..rate * 4 {
        let t = i as f32 / rate as f32;
        let beat = (2. * t).fract();
        let frequency =
            [220., 329.63, 440., 293.66, 246.94, 329.63, 392., 293.66][(t * 2.) as usize];
        let phase = std::f32::consts::PI * beat * frequency;
        let amplitude = (beat * 60.).min(1.) * (1. - beat).powi(3);
        let sample = (3900. * (phase.sin() + 0.3 * (phase * 2.).sin()) * amplitude) as i16;
        bar.extend(sample.to_le_bytes());
    }
    for _ in 0..seconds / 4 {
        data.extend_from_slice(&bar);
    }
    data
}

/// A temporary guest brings the missing demo file back online only after a
/// reader has queued it. Never change the user's own sharing choices.
pub(super) fn return_source(controls: &[Controller], since: &mut Option<Instant>) {
    for guest in controls {
        let v = guest.view();
        if let Some(f) = v.hub.files.iter().find(|f| {
            (f.name == WAITING || f.name == "Trilha/02 - Travessia.wav")
                && f.id.author == v.device
                && !f.seeding
                && f.peers() > 0
        }) {
            if since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(6) {
                let _ = guest.hub(Request::Seed {
                    id: f.id,
                    enabled: true,
                });
                *since = None;
            }
            return;
        }
    }
    *since = None;
}

pub(super) fn sample_online(app: &App, package: bool) {
    let sample = if package {
        "Trilha/02 - Travessia.wav"
    } else {
        WAITING
    };
    for c in &app.checks.sound_guests {
        let v = c.view();
        if let Some(f) = v
            .hub
            .files
            .iter()
            .find(|f| f.id.author == v.device && f.name == sample && !f.seeding)
        {
            c.hub(Request::Seed {
                id: f.id,
                enabled: true,
            })
            .unwrap()
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .unwrap();
            return;
        }
    }
    panic!("Missing QA provider");
}
pub(super) fn ready(app: &App, step: &str) -> bool {
    use peer_rooms::hub::Status;
    let Some(v) = app.mesh.as_ref().map(|c| c.view()) else {
        return false;
    };
    if step.starts_with("pv-") {
        let Some([nina, caio]) = app.checks.sound_guests.get(..2) else {
            return false;
        };
        let nina = nina.view();
        let caio = caio.view();
        let audience = Audience::new(
            v.info.server,
            v.device,
            peer_rooms::ChatTarget::Direct(nina.device),
        )
        .unwrap();
        let private = v.hub.conversation(&audience);
        let recipient = nina.hub.conversation(&audience);
        let own = private
            .files
            .iter()
            .filter(|f| f.id.author == v.device && f.seeding)
            .count();
        let selected = private.files.iter().find(|f| f.name == "Horizonte.wav");
        let isolated = v.hub.files.is_empty()
            && nina.hub.files.is_empty()
            && caio.hub.files.is_empty()
            && caio.hub.conversation(&audience).files.is_empty();
        return isolated
            && match step {
                "pv-ready" => private.catalog.len() == 1 && private.catalog[0].complete(),
                "pv-active" => selected.is_some_and(|f| {
                    f.download
                        .as_ref()
                        .is_some_and(|d| d.status == Status::Downloading && d.received > 0)
                }),
                "pv-complete" => selected.is_some_and(|f| {
                    f.seeding
                        && f.download
                            .as_ref()
                            .is_some_and(|d| d.status == Status::Complete)
                }),
                "pv-stopped" => selected.is_some_and(|f| {
                    !f.seeding
                        && f.download
                            .as_ref()
                            .is_some_and(|d| !d.seed_after && d.status == Status::Complete)
                }),
                "pv-sent" => {
                    own == 6
                        && recipient.catalog.len() == 2
                        && recipient.files.len() == 8
                        && recipient
                            .files
                            .iter()
                            .any(|f| f.name == "Notas.txt" && f.size > 10 * 1024 * 1024)
                }
                "pv-paste-draft" => app.hub.open && app.dialog.is_some(),
                "pv-pasted" => {
                    own == 7
                        && recipient.catalog.len() == 3
                        && recipient
                            .files
                            .iter()
                            .any(|f| f.name == "Manga.txt" && f.size == 10 * 1024 * 1024 + 1)
                }
                _ => false,
            };
    }
    let files = &v.hub.files;
    let status = |name: &str, s: Status| {
        files
            .iter()
            .any(|f| f.name == name && f.download.as_ref().is_some_and(|d| d.status == s))
    };
    let own = files.iter().find(|f| f.id.author == v.device);
    match step {
        "ready" => v.hub.enabled,
        "packages" => {
            v.hub.catalog.len() == 6
                && v.hub
                    .catalog
                    .iter()
                    .any(|p| p.title == "Farol" && p.available == 3)
                && v.hub
                    .catalog
                    .iter()
                    .any(|p| p.title == "Noite na serra" && p.complete())
        }
        "partial-copy" => {
            files
                .iter()
                .filter(|f| f.seeding && f.id.author != v.device)
                .count()
                == 2
        }
        "file-stopped" => {
            files
                .iter()
                .filter(|f| f.seeding && f.id.author != v.device)
                .count()
                == 1
        }
        "complete-package" => {
            files
                .iter()
                .filter(|f| f.seeding && f.id.author != v.device)
                .count()
                == 4
        }
        "group-paused" => files.iter().any(|f| {
            f.download
                .as_ref()
                .is_some_and(|t| t.status == Status::Paused)
        }),
        "waiting-package" => files.iter().any(|f| {
            f.id.file > 0
                && f.download
                    .as_ref()
                    .is_some_and(|d| d.status == Status::Waiting)
        }),
        "packages-complete" => {
            files
                .iter()
                .filter(|f| f.seeding && f.id.author != v.device)
                .count()
                == 8
        }
        "selected-available" => {
            files
                .iter()
                .filter(|f| f.seeding && f.id.author != v.device)
                .count()
                == 7
        }
        "seeded" => {
            files.len() == 4
                && files
                    .iter()
                    .any(|f| f.name == "Manga • Ícone.png" && f.seeds() == 2)
                && files.iter().any(|f| f.name == WAITING && f.seeds() == 0)
        }
        "published" => own.is_some_and(|f| f.seeding),
        "stopped" => own.is_some_and(|f| !f.seeding),
        "withdrawn" => own.is_none(),
        "active" => files.iter().any(|f| {
            f.download
                .as_ref()
                .is_some_and(|d| d.status == Status::Downloading && d.received > 0)
        }),
        "paused" => status("Trilha da campanha.wav", Status::Paused),
        "cancelled" => files.iter().all(|f| f.download.is_none()),
        "waiting" => status(WAITING, Status::Waiting),
        "done" => status(WAITING, Status::Complete),
        "reseed" => files.iter().any(|f| f.name == WAITING && f.seeding),
        "stopped-again" => files.iter().any(|f| f.name == WAITING && !f.seeding),
        _ => false,
    }
}
pub(super) fn exercise() -> Vec<(f32, Step)> {
    let mut script = Vec::new();
    let mut now = 0.34;
    let steps = [
        Await(Await::Ready),
        Await(Await::Hub("ready")),
        Tap("hub"),
        Shot("hub-empty"),
        Tap("channel-Text-0"),
        JoinVoice,
        EnrollPair,
        Await(Await::Invite),
        OpenGroup(2, 0),
        Await(Await::Three),
        Await(Await::Hub("seeded")),
        Tap("hub"),
        Shot("hub-catalog"),
        Tap("hub-query"),
        Type("Ícone"),
        Shot("hub-search"),
        Tap("hub-seeds-0"),
        Shot("hub-sources"),
        Tap("hub-back"),
        Hit(Key::Escape),
        Tap("hub-share"),
        Shot("hub-publish"),
        Tap("hub-publish"),
        Await(Await::Hub("published")),
        Shot("hub-published"),
        Tap("hub-seed-0"),
        Shot("hub-stop"),
        Tap("hub-confirm"),
        Await(Await::Hub("stopped")),
        Shot("hub-stopped"),
        Tap("hub-seed-0"),
        Await(Await::Hub("published")),
        Tap("hub-withdraw-0"),
        Shot("hub-withdraw"),
        Tap("hub-confirm"),
        Await(Await::Hub("withdrawn")),
        Shot("hub-withdrawn"),
        Tap("hub-files"),
        Tap("hub-query"),
        Type("Trilha"),
        Tap("hub-action-0"),
        Shot("hub-space"),
        Tap("hub-folder"),
        Shot("hub-download"),
        Shot("hub-auto-seed"),
        Tap("hub-start"),
        Await(Await::Hub("active")),
        Shot("hub-progress"),
        Tap("hub-job-sources"),
        Shot("hub-provider-progress"),
        Tap("hub-back"),
        Tap("hub-pause"),
        Await(Await::Hub("paused")),
        Shot("hub-paused"),
        Tap("hub-pause"),
        Await(Await::Hub("active")),
        Shot("hub-resume"),
        Tap("hub-cancel"),
        Shot("hub-cancel"),
        Tap("hub-confirm"),
        Await(Await::Hub("cancelled")),
        Shot("hub-cancelled"),
        Tap("hub-files"),
        Hit(Key::Escape),
        Tap("hub-query"),
        Type("Sinais"),
        Tap("hub-action-0"),
        Shot("hub-no-seed"),
        Tap("hub-next"),
        Shot("hub-join"),
        Tap("hub-start"),
        Await(Await::Hub("waiting")),
        Shot("hub-wait"),
        HubOnline,
        Await(Await::Hub("active")),
        Shot("hub-returned"),
        Await(Await::Hub("done")),
        Shot("hub-done"),
        Tap("hub-become-seed"),
        Await(Await::Hub("reseed")),
        Tap("hub-mine"),
        Shot("hub-reseed"),
        Tap("hub-seed-0"),
        Tap("hub-confirm"),
        Await(Await::Hub("stopped-again")),
        Shot("hub-off"),
        Tap("hub-files"),
        Hit(Key::Escape),
        Resize(930., 610.),
        Shot("hub-narrow"),
        Tap("channel-Text-0"),
        Shot("hub-chat"),
        Close,
    ];
    for s in steps {
        now += match s {
            Shot(_) => 0.34,
            Await(_) => 0.14,
            _ => 0.27,
        };
        script.push((now, s));
    }
    script
}
pub(super) fn switch_servers() -> Vec<(f32, Step)> {
    let mut script = super::navigation::create_and_switch();
    script.retain(|(t, _)| *t <= 8.10);
    script.extend([
        (8.42, Await(Await::Hub("ready"))),
        (8.72, Tap("hub")),
        (9.02, Tap("hub-share")),
        (9.54, Tap("hub-publish")),
        (9.85, Await(Await::Hub("published"))),
        (10.20, Shot("hub-south")),
        (10.58, Tap("server-1")),
        (10.98, Shot("hub-north")),
        (11.32, Tap("server-2")),
        (11.73, Shot("hub-back")),
        (12.05, Hit(Key::Escape)),
        (12.42, Shot("hub-closed")),
        (12.77, Close),
    ]);
    script
}

/// Exercise the actual controls with two isolated providers. Only picker
/// paths and the first insufficient-space reading come from fixtures.
pub(super) fn private_files() -> Vec<(f32, Step)> {
    timed([
        Await(Await::Ready),
        Await(Await::Hub("ready")),
        JoinVoice,
        EnrollPair,
        Await(Await::Invite),
        OpenGroup(2, 0),
        Await(Await::Three),
        Await(Await::Hub("pv-ready")),
        Tap("channel-Text-0"),
        Tap("members-tab"),
        Tap("away-guest"),
        Shot("pv-card"),
        Tap("private-file-card"),
        Shot("pv-details"),
        Tap("pkg-main"),
        Tap("pkg-mark-1"),
        Shot("pv-selection"),
        Tap("pkg-continue"),
        Tap("pkg-change-folder"),
        Shot("pv-destination"),
        Tap("pkg-start"),
        Await(Await::Hub("pv-active")),
        Shot("pv-progress"),
        Await(Await::Hub("pv-complete")),
        Shot("pv-completed"),
        Tap("pkg-manage-seed"),
        Tap("pkg-manage-0"),
        Shot("pv-seeding"),
        Tap("pkg-seed-file-0"),
        Await(Await::Hub("pv-stopped")),
        Shot("pv-stopped"),
        Tap("pkg-close"),
        Tap("pv-back"),
        Tap("chat-plus"),
        Shot("pv-plus"),
        Tap("add-chat-0"),
        Tap("pkg-add-folder"),
        Tap("pkg-title"),
        Modified(Key::A, Modifiers::COMMAND),
        Type("Circuito do Vale"),
        Tap("pkg-description"),
        Type("Arquivos da volta de treino para a Nina."),
        Shot("pv-compose"),
        Tap("pkg-next"),
        Shot("pv-content"),
        Tap("pkg-next"),
        Shot("pv-review"),
        Tap("pkg-next"),
        Await(Await::Hub("pv-sent")),
        Shot("pv-sent"),
        Tap("pv-back"),
        Shot("pv-both"),
        Tap("chat-plus"),
        Tap("add-chat-8"),
        Shot("pv-catalog"),
        Tap("pv-back"),
        Tap("composer"),
        PastePrivateFile,
        Shot("pv-clipboard"),
        Tap("private-paste-folder"),
        Await(Await::Hub("pv-paste-draft")),
        Shot("pv-paste-draft"),
        Tap("pkg-next"),
        Tap("pkg-next"),
        Tap("pkg-next"),
        Await(Await::Hub("pv-pasted")),
        Shot("pv-paste-sent"),
        Tap("pkg-withdraw-0"),
        Shot("pv-withdraw"),
        Tap("pkg-yes"),
        Await(Await::Hub("pv-sent")),
        Tap("pv-back"),
        Shot("pv-withdrawn"),
        DropSample("Circuito do Vale"),
        Shot("pv-drop"),
        DropSample("Notas.txt"),
        Tap("pkg-next"),
        Shot("pv-drop-contents"),
        Hit(Key::Escape),
        Tap("pv-back"),
        Tap("hub"),
        Shot("pv-public"),
        Close,
    ])
}

pub(super) fn packages() -> Vec<(f32, Step)> {
    timed([
        Await(Await::Ready),
        Await(Await::Hub("ready")),
        JoinVoice,
        EnrollPair,
        Await(Await::Invite),
        OpenGroup(2, 0),
        Await(Await::Three),
        Await(Await::Hub("packages")),
        Tap("hub"),
        Shot("pkg-catalog"),
        Tap("hub-new"),
        Shot("pkg-create"),
        Tap("pkg-add-folder"),
        Shot("pkg-folder"),
        Tap("pkg-add-files"),
        Tap("pkg-add-files"),
        Tap("pkg-description"),
        Type("Mapas das duas etapas, regras e uma volta de treino."),
        Tap("pkg-tags"),
        Type("corrida, temporada"),
        Shot("pkg-draft"),
        Tap("pkg-next"),
        Tap("pkg-mark-3"),
        Shot("pkg-content"),
        Tap("pkg-next"),
        Shot("pkg-review"),
        Tap("pkg-back"),
        Shot("pkg-back-content"),
        Tap("pkg-next"),
        Tap("pkg-next"),
        Await(Await::Hub("published")),
        Shot("pkg-published"),
        Tap("pkg-edit-0"),
        Shot("pkg-edit"),
        Tap("pkg-title"),
        Type(" 2026"),
        Tap("pkg-next"),
        Tap("pkg-manage-0"),
        Shot("pkg-own-files"),
        Tap("pkg-seed-file-0"),
        Shot("pkg-last-file"),
        Tap("hub-confirm"),
        Await(Await::Hub("stopped")),
        Shot("pkg-own-partial"),
        Tap("pkg-share-0"),
        Shot("pkg-stop"),
        Tap("pkg-yes"),
        Shot("pkg-stopped"),
        Tap("pkg-share-0"),
        Await(Await::Hub("published")),
        Tap("pkg-withdraw-0"),
        Shot("pkg-withdraw"),
        Tap("pkg-yes"),
        Await(Await::Hub("withdrawn")),
        Tap("hub-files"),
        Tap("hub-query"),
        Type("bastidores"),
        Shot("pkg-search"),
        Tap("hub-favorite-0"),
        Tap("hub-detail-0"),
        Shot("pkg-details"),
        Tap("pkg-view-sources"),
        Shot("pkg-sources"),
        Tap("pkg-main"),
        Shot("pkg-select"),
        Tap("pkg-none"),
        Shot("pkg-empty-selection"),
        Tap("pkg-all"),
        Tap("pkg-filter"),
        Type("wav"),
        Tap("pkg-none"),
        Shot("pkg-filter"),
        Tap("pkg-all"),
        Tap("pkg-unfilter"),
        Tap("pkg-mark-0"),
        Shot("pkg-selected"),
        Tap("pkg-continue"),
        Shot("pkg-space"),
        Tap("pkg-change-folder"),
        Shot("pkg-destination"),
        Tap("pkg-start"),
        Await(Await::Hub("active")),
        Shot("pkg-progress"),
        Tap("pkg-pause"),
        Await(Await::Hub("group-paused")),
        Shot("pkg-paused"),
        Tap("pkg-files-progress"),
        Tap("pkg-priority-0"),
        Shot("pkg-priority"),
        Tap("pkg-close"),
        Tap("pkg-pause"),
        Tap("pkg-job-remove"),
        Shot("pkg-cancel"),
        Tap("pkg-no"),
        Await(Await::Hub("partial-copy")),
        Shot("pkg-completed"),
        Tap("pkg-manage-seed"),
        Shot("pkg-partial"),
        Tap("pkg-manage-0"),
        Shot("pkg-sharing"),
        Tap("pkg-seed-file-0"),
        Await(Await::Hub("file-stopped")),
        Shot("pkg-one-stopped"),
        Tap("pkg-seed-file-0"),
        Await(Await::Hub("partial-copy")),
        Tap("pkg-close"),
        Tap("hub-queue"),
        Tap("pkg-more"),
        Shot("pkg-more"),
        Tap("pkg-continue"),
        Tap("pkg-start"),
        Await(Await::Hub("complete-package")),
        Shot("pkg-complete"),
        Tap("hub-files"),
        Hit(Key::Escape),
        Tap("hub-query"),
        Type("Farol"),
        Tap("hub-action-0"),
        Tap("pkg-continue"),
        Shot("pkg-missing"),
        Tap("pkg-available"),
        Shot("pkg-available"),
        Tap("pkg-start"),
        Await(Await::Hub("selected-available")),
        Shot("pkg-available-done"),
        Tap("pkg-more"),
        Tap("pkg-continue"),
        Tap("pkg-start"),
        Await(Await::Hub("waiting-package")),
        Shot("pkg-waiting"),
        HubPackageOnline,
        Await(Await::Hub("packages-complete")),
        Shot("pkg-resumed"),
        Tap("hub-files"),
        Hit(Key::Escape),
        Resize(930., 610.),
        Shot("pkg-narrow"),
        Tap("hub-new"),
        Shot("pkg-narrow-create"),
        Hit(Key::Escape),
        DropSample("Circuito do Vale"),
        Shot("pkg-drop"),
        DropSample("Guia.txt"),
        Tap("pkg-next"),
        Shot("pkg-drop-contents"),
        Hit(Key::Escape),
        Tap("channel-Text-0"),
        Shot("pkg-chat"),
        Close,
    ])
}

fn timed(steps: impl IntoIterator<Item = Step>) -> Vec<(f32, Step)> {
    let mut now = 0.25;
    steps
        .into_iter()
        .map(|step| {
            now += match step {
                Shot(_) => 0.34,
                Await(_) => 0.15,
                _ => 0.28,
            };
            (now, step)
        })
        .collect()
}
