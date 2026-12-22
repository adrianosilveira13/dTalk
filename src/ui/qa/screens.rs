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
    sounds: &mut Vec<peer_rooms::Controller>,
) -> Result<Vec<Session>> {
    let ticket = Invitation::parse(code)?;
    let sidebar = std::env::args().any(|a| a == "--test=p2p-board-sidebar");
    let mut guests = vec![];
    let mut publisher = None;
    for (i, name) in ["Nina", "Caio", "Bia", "André", "Sofia", "Alexis"]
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
        let hub = std::env::args().any(|a| {
            matches!(
                a.as_str(),
                "--test=p2p-hub"
                    | "--test=p2p-packages"
                    | "--test=p2p-private-files"
                    | "--test=p2p-chat-preview"
            )
        });
        let node = if hub {
            let device = d.public_key();
            let guest = super::files::start(d, publisher)?;
            publisher.get_or_insert(device);
            guest
        } else {
            d.start(Ephemeral)?
        };
        let (session, control) = Session::peer(node, Arc::new(|| {}), Volume::default());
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
        if hub
            || std::env::args()
                .any(|a| a == "--test=p2p-identity-change" || a.starts_with("--test=p2p-chat"))
        {
            sounds.push(control);
        } else if std::env::args().any(|a| a == "--test=p2p-wall-gallery") {
            if i == 0 {
                super::wall::guest(&control)?;
            }
            sounds.push(control);
        } else if sidebar || std::env::args().any(|a| a == "--test=p2p-soundboard") {
            if i == 0 {
                super::soundboard::guest(&control, sidebar)?;
            }
            sounds.push(control);
        } else if std::env::args().any(|a| a == "--test=p2p-soundboard-recovery") {
            if i == 0 {
                super::soundboard::sample(&control)?;
            }
            sounds.push(control);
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
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        grant: None,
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
        (2.4, Tap("chat-close")),
        (2.8, Shot("center-wide")),
        (3.1, Tap("toggle-chat")),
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
        (2.85, Tap("stream-720")),
        (4.95, Shot("watching-a")),
        (5.22, Tap("strip-right")),
        (5.52, Shot("end-arrow")),
        (5.81, Tap("strip-left")),
        (6.11, Shot("start-arrow")),
        (6.42, PointAt("stream-720")),
        (6.6, Wheel(-2.)),
        (6.95, Shot("end-wheel")),
        (7.24, Hit(Key::Home)),
        (7.57, Shot("start-key")),
        (7.85, Hit(Key::End)),
        (8.1, Shot("end-key")),
        (8.32, Hit(Key::Home)),
        (8.64, Tap("stream-1080")),
        (10.93, Shot("watching-b")),
        (11.1, Resize(930., 610.)),
        (11.83, Shot("watching-small")),
        (12.05, Resize(1380., 860.)),
        (12.8, StartDemo),
        (14.92, Shot("duplex")),
        (15.38, EndDemo),
        (16.1, Shot("still-watching")),
        (16.55, Tap("stop-watching")),
        (17.04, Shot("stopped")),
        (17.20, Hit(Key::Home)),
        (17.55, Tap("stream-720")),
        (19.25, Shot("watching-again")),
        (19.60, EndGuest),
        (20.39, Shot("ended")),
        (20.85, Close),
    ]
}

pub(super) fn storage() -> Vec<(f32, Step)> {
    vec![
        (0.65, Shot("no-prompt")),
        (1., Tap("home-settings")),
        (1.35, Modified(Key::F, Modifiers::CTRL)),
        (1.72, Type("pasta")),
        (2.19, Shot("storage-search")),
        (2.51, Hit(Key::Escape)),
        (2.9, Shot("storage")),
        (3.26, Tap("choose-folder")),
        (3.97, Shot("destination")),
        (4.34, Tap("move-servers")),
        (4.99, Shot("moved")),
        (5.35, Resize(930., 610.)),
        (5.91, Shot("storage-small")),
        (6.4, Close),
    ]
}

pub(super) fn photos() -> Vec<(f32, Step)> {
    vec![
        (0.55, Tap("home-settings")),
        (0.96, Shot("photo-default")),
        (1.12, Tap("share-photo")),
        (1.34, Tap("choose-photo")),
        (2.15, Shot("crop-profile")),
        (2.39, Tap("zoom-in")),
        (2.61, Click(1045., 440.)),
        (2.83, Click(1124., 440.)),
        (3.02, Click(1070., 504.)),
        (3.34, Shot("crop-adjusted")),
        (3.54, Tap("cancel-crop")),
        (3.98, Shot("crop-cancelled")),
        (4.18, Tap("choose-photo")),
        (4.86, Tap("zoom-in")),
        (5.05, Tap("apply-crop")),
        (5.87, Shot("photo-private")),
        (6.04, Tap("share-photo")),
        (6.30, Shot("photo-added")),
        (6.40, Modified(Key::F, Modifiers::CTRL)),
        (6.60, Type("cache")),
        (7.04, Hit(Key::Escape)),
        (7.33, Tap("cache")),
        (7.92, Shot("file-cache")),
        (8.11, Tap("cache-size-next")),
        (8.52, Tap("cache-age-prev")),
        (8.98, Shot("file-settings")),
        (9.10, Tap("usage")),
        (9.73, Shot("file-usage")),
        (10.10, Tap("cache")),
        (10.50, Tap("clear-cache")),
        (10.88, Shot("clear-confirm")),
        (11.11, Tap("confirm-clear-cache")),
        (11.85, Shot("file-clear")),
        (12.21, Resize(930., 610.)),
        (12.89, Shot("file-compact")),
        (13.11, Tap("photo-redistribution")),
        (13.43, Shot("sharing-disabled")),
        (13.68, Tap("photo-downloads")),
        (14.02, Shot("photos-disabled")),
        (14.26, Tap("sound-downloads")),
        (14.57, Shot("sounds-manual")),
        (14.77, Tap("sound-redistribution")),
        (15.10, Shot("sounds-private")),
        (15.35, Close),
    ]
}

pub(super) fn photos_saved() -> Vec<(f32, Step)> {
    vec![
        (0.55, Tap("home-settings")),
        (1.1, Shot("photo-reopened")),
        (1.4, Tap("choose-photo")),
        (2.16, Shot("crop-replacement")),
        (2.44, Tap("apply-crop")),
        (3.25, Tap("adjust-photo")),
        (3.84, Shot("crop-current")),
        (3.99, Hit(Key::Escape)),
        (4.42, Shot("photo-replaced")),
        (4.65, Tap("remove-photo")),
        (5.21, Shot("photo-removed")),
        (5.54, Resize(930., 610.)),
        (6.20, Shot("photo-small")),
        (6.45, Modified(Key::F, Modifiers::CTRL)),
        (6.70, Type("baixar sons")),
        (7.05, Hit(Key::Escape)),
        (7.28, Tap("sound-downloads")),
        (7.56, Tap("sound-redistribution")),
        (7.92, Shot("sounds-restored")),
        (8.20, Close),
    ]
}

pub(super) fn controls() -> Vec<(f32, Step)> {
    vec![
        (0.42, Await(Await::Ready)),
        (0.75, JoinVoice),
        (1.1, EnrollPair),
        (1.4, Await(Await::Invite)),
        (1.74, OpenGroup(4, 2)),
        (2., Await(Await::Multiple)),
        (2.4, Tap("stream-720")),
        (4.6, Hit(Key::F11)),
        (5.45, Shot("video-full")),
        (5.69, Hit(Key::Escape)),
        (6.35, Hover(735., 428.)),
        (6.55, Tap("open-stats")),
        (6.95, Shot("video-stats")),
        (7.12, Hit(Key::Escape)),
        (7.34, Tap("channel-Text-0")),
        (7.95, Shot("video-small")),
        (8.12, Tap("mini-preview")),
        (8.51, Tap("end-live")),
        (8.91, Shot("video-stop")),
        (9.12, Tap("back")),
        (9.36, Tap("channel-Text-0")),
        (9.72, Tap("mini-close")),
        (10.16, Shot("video-close")),
        (10.4, Tap("channel-Voice-0")),
        (10.88, StartDemo),
        (12.62, Tap("channel-Voice-1")),
        (12.95, Shot("video-switch")),
        (13.11, Tap("back")),
        (13.34, Tap("leave-left")),
        (13.65, Shot("video-leave")),
        (13.95, Tap("confirm")),
        (14.52, Shot("video-left")),
        (14.93, Close),
    ]
}
