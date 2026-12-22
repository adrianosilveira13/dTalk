//! Real hub actors on authenticated loopback links. QA providers can only
//! publish fixtures generated under their own temporary directories.
use super::*;
use peer_rooms::{
    Controller, Device, Node, PublicKey, Summary, Vault,
    hub::{Request, Selection, Store},
};
use std::{fs, thread, time::Duration};
const ICON: &str = "Manga • Ícone.png";
const WAITING: &str = "Sinais da partida.wav";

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
                seed: true,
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

/// A temporary guest comes back online when a reader has actually queued
/// this sample. Other publications and real accounts never take this path.
pub(super) fn return_source(controls: &[Controller], since: &mut Option<Instant>) {
    for guest in controls {
        let v = guest.view();
        if let Some(f) =
            v.hub.files.iter().find(|f| {
                f.name == WAITING && f.id.author == v.device && !f.seeding && f.peers() > 0
            })
        {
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

pub(super) fn sample_online(app: &App) {
    for c in &app.checks.sound_guests {
        let v = c.view();
        if let Some(f) = v
            .hub
            .files
            .iter()
            .find(|f| f.id.author == v.device && f.name == WAITING)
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
    let files = &v.hub.files;
    let status = |name: &str, s: Status| {
        files
            .iter()
            .any(|f| f.name == name && f.download.as_ref().is_some_and(|d| d.status == s))
    };
    let own = files.iter().find(|f| f.id.author == v.device);
    match step {
        "ready" => v.hub.enabled,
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
        Tap("hub-seed-after"),
        Shot("hub-optin"),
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
