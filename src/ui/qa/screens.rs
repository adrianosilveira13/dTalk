//! Ephemeral loopback guests can run the real FFmpeg test pattern,
//! without access to a display, a microphone or a user's saved identities.
use super::*;
use peer_rooms::{Device, Ephemeral, Invitation, Policy, short_id};

pub(super) fn group(
    code: &str,
    room: Uid,
    count: usize,
    streams: usize,
    photo: bool,
) -> Result<Vec<Session>> {
    let ticket = Invitation::parse(code)?;
    let mut guests = vec![];
    for (i, name) in ["Nina", "Caio", "Bia", "André"]
        .into_iter()
        .take(count)
        .enumerate()
    {
        let d = Device::join(
            ticket.clone(),
            Profile {
                name: name.into(),
                avatar: (i + 1) as u8,
            },
        )?;
        anyhow::ensure!(
            d.summary().policy == Policy::Isolated && d.summary().local.ip.is_loopback()
        );
        let id = short_id(ticket.server(), d.public_key());
        let (session, control) =
            Session::peer(d.start(Ephemeral)?, Arc::new(|| {}), Volume::default());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !control.view().ready {
            anyhow::ensure!(Instant::now() < deadline, "Demo guest not admitted");
            std::thread::sleep(Duration::from_millis(10));
        }
        if i == 0 {
            control.request(peer_rooms::Command::Away(true))?;
        } else if i == 1 && photo {
            let mut png = std::io::Cursor::new(Vec::new());
            image::load_from_memory(include_bytes!("../../../assets/manga.png"))?
                .resize_to_fill(128, 128, image::imageops::FilterType::Lanczos3)
                .to_rgba8()
                .write_to(&mut png, image::ImageFormat::Png)?;
            control.request(peer_rooms::Command::SetPhoto(Some(
                peer_rooms::Photo::from_png(png.into_inner())?,
            )))?;
        }
        session.send(Client::Join { room });
        loop {
            if matches!(session.updates.recv_deadline(deadline)?, Update::Server(Server::State { room: joined, .. }) if joined == room)
            {
                break;
            }
        }
        guests.push((id, session));
    }
    guests.sort_by_key(|s| s.0);
    for (index, (_, s)) in guests.iter().take(streams).enumerate() {
        share(s, room, [720, 1080][index]);
    }
    Ok(guests.into_iter().map(|(_, s)| s).collect())
}

pub(super) fn share(s: &Session, room: Uid, height: u16) {
    s.act(Action::Go {
        room,
        replace: None,
        capture: Capture {
            source: Target::Demo,
            quality: Quality { height, fps: 30 },
            codec: Codec::Cpu,
            rate: Rate::Balanced,
            cursor: false,
            audio: false,
        },
    });
}

pub(super) fn centered() -> Vec<(f32, Step)> {
    vec![
        (0.4, Await(Await::Ready)),
        (0.6, JoinVoice),
        (0.9, EnrollPair),
        (1.1, Await(Await::Invite)),
        (1.3, OpenGroup(2, 0)),
        (1.65, Await(Await::Three)),
        (2.1, Shot("center-chat")),
        (2.4, Click(1354., 63.)),
        (2.8, Shot("center-wide")),
        (3.1, Click(1346., 63.)),
        (3.5, ShareGuest),
        (3.8, Await(Await::GuestScreen)),
        (4.2, Shot("center-offer")),
        (4.5, Hit(Key::Home)),
        (4.7, Hit(Key::ArrowRight)),
        (4.9, Hit(Key::ArrowRight)),
        (5.1, Hit(Key::Enter)),
        (7.3, Shot("center-watching")),
        (7.7, Resize(930., 610.)),
        (8.3, Hit(Key::End)),
        (8.75, Shot("center-last")),
        (9.02, Hit(Key::Home)),
        (9.4, Shot("center-first")),
        (9.75, Close),
    ]
}

pub(super) fn call() -> Vec<(f32, Step)> {
    vec![
        (0.4, Await(Await::Ready)),
        (0.6, JoinVoice),
        (0.9, EnrollPair),
        (1.1, Await(Await::Invite)),
        (1.3, OpenGroup(4, 2)),
        (2.1, Await(Await::Multiple)),
        (2.5, Shot("voice-only")),
        (2.85, Click(680., 711.)),
        (4.95, Shot("watching-a")),
        (5.22, Click(1038., 634.)),
        (5.52, Shot("end-arrow")),
        (5.81, Click(1002., 634.)),
        (6.11, Shot("start-arrow")),
        (6.42, Hover(690., 710.)),
        (6.6, Wheel(-2.)),
        (6.95, Shot("end-wheel")),
        (7.24, Hit(Key::Home)),
        (7.57, Shot("start-key")),
        (7.85, Hit(Key::End)),
        (8.1, Shot("end-key")),
        (8.32, Hit(Key::Home)),
        (8.64, Click(982., 709.)),
        (10.93, Shot("watching-b")),
        (11.1, Resize(930., 610.)),
        (11.83, Shot("watching-small")),
        (12.05, Resize(1380., 860.)),
        (12.8, StartDemo),
        (14.92, Shot("duplex")),
        (15.38, EndDemo),
        (16.1, Shot("still-watching")),
        (16.55, Click(916., 582.)),
        (17.04, Shot("stopped")),
        (17.20, Hit(Key::Home)),
        (17.55, Click(684., 709.)),
        (19.25, Shot("watching-again")),
        (19.60, EndGuest),
        (20.39, Shot("ended")),
        (20.85, Close),
    ]
}

pub(super) fn storage() -> Vec<(f32, Step)> {
    vec![
        (0.65, Shot("no-prompt")),
        (1., Click(36., 826.)),
        (1.35, Modified(Key::F, Modifiers::CTRL)),
        (1.72, Type("pasta")),
        (2.19, Shot("storage-search")),
        (2.51, Hit(Key::Escape)),
        (2.9, Shot("storage")),
        (3.26, Click(550., 417.)),
        (3.97, Shot("destination")),
        (4.34, Click(540., 489.)),
        (4.99, Shot("moved")),
        (5.35, Resize(930., 610.)),
        (5.91, Shot("storage-small")),
        (6.4, Close),
    ]
}

pub(super) fn photos() -> Vec<(f32, Step)> {
    vec![
        (0.55, Click(36., 826.)),
        (0.96, Shot("photo-default")),
        (1.12, Click(1123., 351.)),
        (1.34, Click(1060., 410.)),
        (1.87, Shot("photo-private")),
        (2.04, Click(1123., 351.)),
        (2.30, Shot("photo-added")),
        (2.4, Modified(Key::F, Modifiers::CTRL)),
        (2.6, Type("cache")),
        (3.04, Hit(Key::Escape)),
        (3.33, Click(810., 211.)),
        (3.92, Shot("file-cache")),
        (4.11, Click(754., 395.)),
        (4.52, Click(847., 395.)),
        (4.98, Shot("file-settings")),
        (5.1, Click(1040., 211.)),
        (5.73, Shot("file-usage")),
        (6.1, Click(810., 211.)),
        (6.5, Click(555., 502.)),
        (6.88, Shot("clear-confirm")),
        (7.11, Click(585., 502.)),
        (7.85, Shot("file-clear")),
        (8.21, Resize(930., 610.)),
        (8.89, Shot("file-compact")),
        (9.11, Click(721., 546.)),
        (9.43, Shot("sharing-disabled")),
        (9.68, Click(454., 546.)),
        (10.02, Shot("photos-disabled")),
        (10.35, Close),
    ]
}

pub(super) fn photos_saved() -> Vec<(f32, Step)> {
    vec![
        (0.55, Click(36., 826.)),
        (1.1, Shot("photo-reopened")),
        (1.4, Click(1024., 410.)),
        (2.42, Shot("photo-replaced")),
        (2.65, Click(1132., 410.)),
        (3.21, Shot("photo-removed")),
        (3.54, Resize(930., 610.)),
        (4.2, Shot("photo-small")),
        (4.57, Close),
    ]
}
