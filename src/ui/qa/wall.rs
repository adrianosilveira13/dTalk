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
        (2.6, Tap("channel-background")),
        (2.76, Tap("(\"wall-tabs\", 2)")),
        (2.9, Await(Await::WallEditor)),
        (3.1, Shot("wall-still")),
        (3.4, Tap("(\"wall-kind\", 1)")),
        (3.7, Tap("(\"wall-choice\", 0)")),
        (4.0, Tap("(\"wall-choice\", 1)")),
        (4.3, Shot("wall-single")),
        // One image is insufficient for a slideshow. Applying stays disabled.
        (4.6, Shot("wall-invalid-slide")),
        (4.9, Tap("(\"wall-choice\", 2)")),
        (5.2, Tap("(\"wall-choice\", 0)")),
        (5.5, Tap("slide-time-previous")),
        (5.8, Tap("wall-shade")),
        (6.1, Hover(430., 280.)),
        (6.4, Shot("wall-editor")),
        (6.7, Tap("wall-save")),
        (7.1, Await(Await::Wall(3, 0))),
        (7.5, Tap("wall-pause")),
        (7.9, Tap("wall-prev")),
        (8.15, Await(Await::Wall(3, 2))),
        (8.45, Shot("wall-wrap")),
        (8.8, Tap("wall-next")),
        (9.03, Await(Await::Wall(3, 0))),
        (9.4, Tap("wall-pause")),
        (9.7, Hover(430., 280.)),
        (10.1, Shot("wall-aurora")),
        (10.4, Await(Await::Wall(3, 1))),
        (10.7, Tap("wall-pause")),
        (11., Hover(430., 280.)),
        (11.4, Shot("wall-farol")),
        (11.7, Tap("channel-background")),
        (11.86, Tap("(\"wall-tabs\", 2)")),
        (12., Await(Await::WallEditor)),
        (12.3, Tap("wall-reset")),
        (12.6, Tap("wall-cancel")),
        (13., Shot("wall-cancelled")),
        (13.3, SwitchVoice),
        (13.7, Await(Await::Wall(1, 0))),
        (14., Shot("wall-other")),
        (14.3, Tap("channel-background")),
        (14.46, Tap("(\"wall-tabs\", 2)")),
        (14.6, Await(Await::WallEditor)),
        (14.9, Tap("import-wall")),
        (15.25, Await(Await::WallEditor)),
        (15.6, Shot("wall-import")),
        (15.9, Tap("wall-save")),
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
        (22.2, Tap("channel-background")),
        (22.36, Tap("(\"wall-tabs\", 2)")),
        (22.5, Await(Await::WallEditor)),
        (22.8, Shot("wall-editor-small")),
        (23.1, Hit(Key::Escape)),
        (23.55, Resize(1380., 860.)),
        (24.24, Tap("chat-close")),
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
        (0.6, Tap("server-1")),
        (1., Await(Await::Ready)),
        (1.3, JoinVoice),
        (1.6, Await(Await::Wall(3, 0))),
        (2., Shot("wall-saved")),
        (2.3, SwitchVoice),
        (2.6, Await(Await::Wall(1, 0))),
        (3.1, Shot("wall-local")),
        (3.4, Tap("channel-background")),
        (3.56, Tap("(\"wall-tabs\", 2)")),
        (3.7, Await(Await::WallEditor)),
        (4., Tap("wall-reset")),
        (4.3, Tap("wall-save")),
        (4.6, Await(Await::Wall(1, 0))),
        (5., Shot("wall-restored")),
        (5.3, Tap("channel-background")),
        (5.46, Tap("(\"wall-tabs\", 2)")),
        (5.6, Await(Await::WallEditor)),
        // The original file has been removed. Leave the existing setting intact.
        (5.9, Tap("import-wall")),
        (6.2, Await(Await::WallEditor)),
        (6.5, Shot("wall-missing")),
        (6.7, BatchImages),
        (7., Tap("import-wall")),
        (7.3, Await(Await::WallEditor)),
        (7.6, Shot("wall-batch")),
        (7.9, Tap("images-prev")),
        (8.2, Shot("wall-page")),
        (8.5, Tap("wall-save")),
        (8.8, Await(Await::Wall(5, 0))),
        (9.2, Shot("wall-custom-slides")),
        (9.45, Tap("wall-next")),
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
            && owner.withdrawing.is_empty()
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
        (2.2, Tap("channel-background")),
        (2.5, Await(WallEditor)),
        (2.8, Shot("wall-gallery")),
        (3.1, Tap("(\"wall-tabs\", 1)")),
        (3.5, Shot("wall-review")),
        (3.8, Tap("wall-approve")),
        (4.1, Await(WallGallery(1, 1, false))),
        (4.4, Await(WallEditor)),
        (4.7, Shot("wall-reviewed")),
        (5., Tap("wall-decline")),
        (5.3, Await(WallGallery(1, 0, false))),
        (5.6, Shot("wall-rejected")),
        (5.9, Tap("(\"wall-tabs\", 0)")),
        (6.05, Tap("images-next")),
        (6.2, Tap("(\"wall-choice\", 4)")),
        (6.5, Shot("wall-selected")),
        (6.8, Tap("wall-apply")),
        (7.1, Await(WallGallery(1, 0, true))),
        (7.4, Await(Wall(1, 0))),
        (7.7, Shot("wall-server-image")),
        (8., SwitchVoice),
        (8.3, Await(Wall(1, 0))),
        (8.6, Shot("wall-server-other")),
        (8.9, Tap("channel-background")),
        (9.2, Await(WallEditor)),
        (9.5, Tap("(\"wall-kind\", 1)")),
        (9.8, Tap("(\"wall-choice\", 1)")),
        (10.1, Tap("slide-time-previous")),
        (10.4, Shot("wall-server-slides")),
        (10.7, Tap("wall-apply")),
        (11., Await(Wall(2, 0))),
        (11.3, Await(WallGallery(1, 0, true))),
        (11.6, Shot("wall-server-first")),
        (11.9, Await(Wall(2, 1))),
        (12.2, Shot("wall-server-next")),
        (12.5, Tap("channel-background")),
        (12.8, Await(WallEditor)),
        (13.1, Tap("(\"wall-kind\", 0)")),
        (13.25, Tap("images-next")),
        (13.4, Tap("(\"wall-choice\", 4)")),
        (13.7, Tap("wall-apply")),
        (14., Await(Wall(1, 0))),
        (14.3, Await(WallGallery(1, 0, true))),
        (14.6, Shot("wall-server-still")),
        (14.9, Tap("channel-background")),
        (15.2, Await(WallEditor)),
        (15.5, Tap("wall-remove")),
        (15.8, Shot("wall-server-remove")),
        (16.1, Tap("wall-revoke")),
        (16.4, Await(WallGallery(0, 0, true))),
        (16.7, Shot("wall-server-revoked")),
        (17., Tap("wall-release")),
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
        (0.60, Tap("(\"welcome-add\", 1)")),
        (0.91, Tap("code")),
        (1.12, PasteOffer(Some(true))),
        (1.55, Tap("submit")),
        (1.95, Tap("submit")),
        (2.50, Await(Await::Ready)),
        (2.80, JoinVoice),
        (3.1, Await(Await::Wall(1, 0))),
        (3.4, Tap("channel-background")),
        (3.7, Await(Await::WallEditor)),
        (4., Shot("wall-member")),
        (4.17, PointAt("wall-propose")),
        (4.3, Tap("wall-propose")),
        (4.6, Await(Await::WallEditor)),
        (4.8, Await(Await::WallGallery(0, 0, false))),
        (5.0, Shot("wall-member-upload")),
        (5.2, Tap("wall-change-photo")),
        (5.4, Await(Await::WallEditor)),
        (5.6, Tap("wall-submit-cancel")),
        (5.8, Shot("wall-member-canceled")),
        (6.0, Tap("wall-propose")),
        (6.2, Await(Await::WallEditor)),
        (6.4, Tap("wall-submit-review")),
        (6.6, Await(Await::WallGallery(0, 1, false))),
        (6.9, Shot("wall-member-pending")),
        (7.2, Tap("wall-withdraw")),
        (7.5, Await(Await::WallGallery(0, 0, false))),
        (7.8, Shot("wall-member-withdrawn")),
        (8.1, Tap("wall-back")),
        (8.4, Tap("wall-propose")),
        (8.7, Await(Await::WallEditor)),
        (9.0, Tap("wall-submit-review")),
        (9.3, Await(Await::WallGallery(0, 1, false))),
        (9.6, Shot("wall-member-resubmitted")),
        (9.9, ApproveWall),
        (10.2, Await(Await::WallGallery(1, 0, true))),
        (10.5, Tap("(\"wall-tabs\", 0)")),
        (10.8, Await(Await::WallEditor)),
        (11.1, Shot("wall-member-approved")),
        (11.4, Tap("(\"wall-tabs\", 2)")),
        (11.7, Shot("wall-member-locked")),
        (12.0, Hit(Key::Escape)),
        (12.3, Await(Await::Wall(1, 0))),
        (12.6, Shot("wall-member-active")),
        (12.9, Close),
    ]
}
