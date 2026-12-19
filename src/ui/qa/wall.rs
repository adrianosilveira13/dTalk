//! Two voice channels in a disposable profile. The normal editor, slideshow
//! timer and local image import run without opening the system file picker.
use super::*;

pub(super) fn customize() -> Vec<(f32, Step)> {
    vec![
        (0.4, Await(Await::Ready)),
        (0.6, JoinVoice),
        (0.9, EnrollPair),
        (1.1, Await(Await::Invite)),
        (1.3, OpenGroup(2, 0)),
        (1.6, Await(Await::Three)),
        (1.8, Await(Await::Wall(1, 0))),
        (2.2, Shot("wall-default")),
        (2.6, EditWall),
        (2.76, Click(845.0, 230.0)),
        (2.9, Await(Await::WallEditor)),
        (3.1, Shot("wall-still")),
        (3.4, Click(812., 273.)),
        (3.7, Click(510., 492.)),
        (4.0, Click(630., 492.)),
        (4.3, Shot("wall-single")),
        (4.6, Click(865., 664.)),
        (4.9, Click(750., 492.)),
        (5.2, Click(510., 492.)),
        (5.5, Click(774., 551.)),
        (5.8, Click(660., 589.)),
        (6.1, Hover(430., 280.)),
        (6.4, Shot("wall-editor")),
        (6.7, Click(865., 664.)),
        (7.1, Await(Await::Wall(3, 0))),
        (7.5, Slide(138.)),
        (7.9, Slide(19.)),
        (8.15, Await(Await::Wall(3, 2))),
        (8.45, Shot("wall-wrap")),
        (8.8, Slide(106.)),
        (9.03, Await(Await::Wall(3, 0))),
        (9.4, Slide(138.)),
        (9.7, Hover(430., 280.)),
        (10.1, Shot("wall-aurora")),
        (10.4, Await(Await::Wall(3, 1))),
        (10.7, Slide(138.)),
        (11., Hover(430., 280.)),
        (11.4, Shot("wall-farol")),
        (11.7, EditWall),
        (11.86, Click(845.0, 230.0)),
        (12., Await(Await::WallEditor)),
        (12.3, Click(535., 664.)),
        (12.6, Click(755., 664.)),
        (13., Shot("wall-cancelled")),
        (13.3, SwitchVoice),
        (13.7, Await(Await::Wall(1, 0))),
        (14., Shot("wall-other")),
        (14.3, EditWall),
        (14.46, Click(845.0, 230.0)),
        (14.6, Await(Await::WallEditor)),
        (14.9, Click(845., 438.)),
        (15.25, Await(Await::WallEditor)),
        (15.6, Shot("wall-import")),
        (15.9, Click(865., 664.)),
        (16.2, Await(Await::Wall(1, 0))),
        (16.8, Shot("wall-image")),
        (17.2, SwitchVoice),
        (17.5, Await(Await::Three)),
        (17.7, Await(Await::Wall(3, 0))),
        (18.1, Maximize(true)),
        (19., Shot("wall-max")),
        (19.3, ClickSoundboard),
        (19.8, Shot("wall-board")),
        (20.2, Hit(Key::Escape)),
        (20.55, Maximize(false)),
        (21.25, Resize(930., 610.)),
        (21.9, Shot("wall-small")),
        (22.2, EditWall),
        (22.36, Click(620.0, 105.0)),
        (22.5, Await(Await::WallEditor)),
        (22.8, Shot("wall-editor-small")),
        (23.1, Hit(Key::Escape)),
        (23.55, Resize(1380., 860.)),
        (24.24, Click(1354., 63.)),
        (24.65, Hover(420., 250.)),
        (25.0, Shot("wall-no-chat")),
        (25.4, ShareGuest),
        (25.65, Await(Await::GuestScreen)),
        (25.9, Await(Await::Video)),
        (26.45, Shot("wall-live")),
        (26.85, EndGuest),
        (27.65, Shot("wall-continued")),
        (27.95, Close),
    ]
}

pub(super) fn restored() -> Vec<(f32, Step)> {
    vec![
        (0.6, Click(36., 129.)),
        (1., Await(Await::Ready)),
        (1.3, JoinVoice),
        (1.6, Await(Await::Wall(3, 0))),
        (2., Shot("wall-saved")),
        (2.3, SwitchVoice),
        (2.6, Await(Await::Wall(1, 0))),
        (3.1, Shot("wall-local")),
        (3.4, EditWall),
        (3.56, Click(845.0, 230.0)),
        (3.7, Await(Await::WallEditor)),
        (4., Click(535., 664.)),
        (4.3, Click(865., 664.)),
        (4.6, Await(Await::Wall(1, 0))),
        (5., Shot("wall-restored")),
        (5.3, EditWall),
        (5.46, Click(845.0, 230.0)),
        (5.6, Await(Await::WallEditor)),
        // The original file has been removed. Leave the existing setting intact.
        (5.9, Click(845., 438.)),
        (6.2, Await(Await::WallEditor)),
        (6.5, Shot("wall-missing")),
        (6.7, BatchImages),
        (7., Click(845., 438.)),
        (7.3, Await(Await::WallEditor)),
        (7.6, Shot("wall-batch")),
        (7.9, Click(467., 492.)),
        (8.2, Shot("wall-page")),
        (8.5, Click(865., 664.)),
        (8.8, Await(Await::Wall(5, 0))),
        (9.2, Shot("wall-custom-slides")),
        (9.45, Slide(106.)),
        (9.7, Await(Await::Wall(5, 1))),
        (10.1, Shot("wall-custom-next")),
        (10.4, SwitchVoice),
        (10.7, Await(Await::Wall(3, 0))),
        (11., Shot("wall-unaffected")),
        (11.4, Close),
    ]
}

impl Checks {
    pub(in crate::ui) fn wall_files(&self, dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        if self.wall_batch {
            [
                "wall-default.png",
                "wall-aurora.png",
                "wall-small.png",
                "wall-editor.png",
                "wall-farol.png",
            ]
            .iter()
            .map(|name| dir.join(name))
            .collect()
        } else {
            vec![dir.join("qa-photo.png")]
        }
    }
}

/// The first guest privately submits two different pictures. The second
/// guest should receive only the first one, once the owner has approved it.
pub(super) fn guest(control: &peer_rooms::Controller) -> Result<()> {
    use peer_rooms::wall::{Picture, Request};
    let deadline = Instant::now() + Duration::from_secs(5);
    while !control.view().gallery.ready {
        anyhow::ensure!(Instant::now() < deadline, "Gallery not ready");
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut files = vec![];
    for bytes in [
        include_bytes!("../../../assets/farol.png").as_slice(),
        include_bytes!("../../../assets/aurora.png").as_slice(),
    ] {
        let picture = ::image::load_from_memory(bytes)?
            .thumbnail(480, 270)
            .into_rgb8();
        let mut jpeg = vec![];
        ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85)
            .encode_image(&picture)?;
        files.push(Picture::from_jpeg(jpeg.into())?);
    }
    control
        .wall(Request::Submit(files))?
        .recv_timeout(Duration::from_secs(5))??;
    Ok(())
}

pub(super) fn converged(app: &App, images: usize, pending: usize, active: bool) -> bool {
    let Some(mesh) = &app.mesh else {
        return false;
    };
    let owner = mesh.view().gallery;
    if let Some(device) = &app.checks.owner {
        let server = device.control().view().gallery;
        return owner.ready
            && !mesh.view().is_owner()
            && owner.pending.len() == pending
            && owner.pending == server.pending
            && owner
                .pending
                .iter()
                .all(|entry| owner.delivered >= entry.serial)
            && owner.images.len() == images
            && owner.display.is_some() == active
            && owner.images == server.images
            && owner.display == server.display
            && owner
                .images
                .iter()
                .all(|img| owner.picture(&img.hash).is_some());
    }
    let guests = &app.checks.sound_guests;
    owner.ready
        && owner.pending.len() == pending
        && owner.images.len() == images
        && owner.display.is_some() == active
        && guests.len() == 2
        && guests.iter().enumerate().all(|(i, peer)| {
            let remote = peer.view().gallery;
            remote.ready
                && remote.pending.len() == if i == 0 { pending } else { 0 }
                && remote.images == owner.images
                && remote.display == owner.display
                && remote
                    .images
                    .iter()
                    .all(|img| remote.picture(&img.hash).is_some())
        })
}

pub(super) fn shared() -> Vec<(f32, Step)> {
    use self::Await::{Wall, WallEditor, WallGallery};
    vec![
        (0.4, Await(Await::Ready)),
        (0.6, JoinVoice),
        (0.9, EnrollPair),
        (1.1, Await(Await::Invite)),
        (1.3, OpenGroup(2, 0)),
        (1.6, Await(Await::Three)),
        (1.9, Await(WallGallery(0, 2, false))),
        (2.2, EditWall),
        (2.5, Await(WallEditor)),
        (2.8, Shot("wall-gallery")),
        (3.1, Click(690., 230.)),
        (3.5, Shot("wall-review")),
        (3.8, Click(856., 665.)),
        (4.1, Await(WallGallery(1, 1, false))),
        (4.4, Await(WallEditor)),
        (4.7, Shot("wall-reviewed")),
        (5., Click(701., 665.)),
        (5.3, Await(WallGallery(1, 0, false))),
        (5.6, Shot("wall-rejected")),
        (5.9, Click(523., 230.)),
        (6.2, Click(866., 494.)),
        (6.5, Shot("wall-selected")),
        (6.8, Click(833., 666.)),
        (7.1, Await(WallGallery(1, 0, true))),
        (7.4, Await(Wall(1, 0))),
        (7.7, Shot("wall-server-image")),
        (8., SwitchVoice),
        (8.3, Await(Wall(1, 0))),
        (8.6, Shot("wall-server-other")),
        (8.9, EditWall),
        (9.2, Await(WallEditor)),
        (9.5, Click(821., 273.)),
        (9.8, Click(633., 493.)),
        (10.1, Click(775., 551.)),
        (10.4, Shot("wall-server-slides")),
        (10.7, Click(833., 666.)),
        (11., Await(Wall(2, 0))),
        (11.3, Await(WallGallery(1, 0, true))),
        (11.6, Shot("wall-server-first")),
        (11.9, Await(Wall(2, 1))),
        (12.2, Shot("wall-server-next")),
        (12.5, EditWall),
        (12.8, Await(WallEditor)),
        (13.1, Click(526., 273.)),
        (13.4, Click(862., 494.)),
        (13.7, Click(833., 666.)),
        (14., Await(Wall(1, 0))),
        (14.3, Await(WallGallery(1, 0, true))),
        (14.6, Shot("wall-server-still")),
        (14.9, EditWall),
        (15.2, Await(WallEditor)),
        (15.5, Click(901., 321.)),
        (15.8, Shot("wall-server-remove")),
        (16.1, Click(841., 665.)),
        (16.4, Await(WallGallery(0, 0, true))),
        (16.7, Shot("wall-server-revoked")),
        (17., Click(540., 665.)),
        (17.3, Await(WallGallery(0, 0, false))),
        (17.6, Await(Wall(1, 0))),
        (17.9, Shot("wall-server-local")),
        (18.2, Close),
    ]
}

pub(super) fn approve(app: &App) -> Result<()> {
    use peer_rooms::wall::Request;
    let owner = app.checks.owner.as_ref().unwrap().control();
    let view = owner.view();
    let item = &view.gallery.pending[0];
    for request in [
        Request::Review {
            author: item.author,
            serial: item.serial,
            approve: true,
        },
        Request::Show {
            slides: vec![item.image.hash.clone()],
            seconds: 30,
            shade: 25,
        },
    ] {
        owner
            .wall(request)?
            .recv_timeout(Duration::from_secs(3))??;
    }
    Ok(())
}

pub(super) fn member() -> Vec<(f32, Step)> {
    vec![
        (0.60, Click(36., 728.)),
        (0.91, Click(600., 417.)),
        (1.12, PasteOffer(Some(true))),
        (1.55, Click(844., 543.)),
        (1.95, Click(919., 659.)),
        (2.50, Await(Await::Ready)),
        (2.80, JoinVoice),
        (3.1, Await(Await::Wall(1, 0))),
        (3.4, EditWall),
        (3.7, Await(Await::WallEditor)),
        (4., Shot("wall-member")),
        (4.3, Click(847., 665.)),
        (4.6, Await(Await::WallEditor)),
        (4.9, Await(Await::WallGallery(0, 1, false))),
        (5.2, Shot("wall-member-pending")),
        (5.5, ApproveWall),
        (5.8, Await(Await::WallGallery(1, 0, true))),
        (6.1, Click(520., 230.)),
        (6.4, Await(Await::WallEditor)),
        (6.7, Shot("wall-member-approved")),
        (7., Click(845., 230.)),
        (7.3, Shot("wall-member-locked")),
        (7.6, Hit(Key::Escape)),
        (7.9, Await(Await::Wall(1, 0))),
        (8.2, Shot("wall-member-active")),
        (8.5, Close),
    ]
}
