//! StatusNotifierItem for Plasma. When the desktop has no watcher, minimize normally.
use super::*;
use crate::platform::{TrayRequest, brand, request_tray};
use eframe::egui::{Context, ViewportCommand};
use ksni::blocking::TrayMethods;
use std::sync::{Arc, atomic::AtomicBool};

struct Item {
    context: Context,
    in_call: bool,
    icons: Vec<ksni::Icon>,
}

fn pixmaps(color: [u8; 3], unread: bool) -> Vec<ksni::Icon> {
    [16, 22, 24, 32, 48, 64]
        .into_iter()
        .map(|size| {
            let mut data = brand::unread(brand::small(color, size, size), unread).rgba;
            for pixel in data.as_chunks_mut::<4>().0 {
                pixel.rotate_right(1); // StatusNotifierItem uses network-order ARGB.
            }
            ksni::Icon {
                width: size as i32,
                height: size as i32,
                data,
            }
        })
        .collect()
}

fn show(context: &Context) {
    context.send_viewport_cmd(ViewportCommand::Visible(true));
    context.send_viewport_cmd(ViewportCommand::Minimized(false));
    context.send_viewport_cmd(ViewportCommand::Focus);
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        APP_ID.into()
    }
    fn title(&self) -> String {
        "Manga".into()
    }
    fn activate(&mut self, _: i32, _: i32) {
        show(&self.context);
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icons.clone()
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        let mut menu = vec![
            StandardItem {
                label: moxim::i18n::tr("Abrir Manga").into(),
                activate: Box::new(|item: &mut Self| show(&item.context)),
                ..Default::default()
            }
            .into(),
        ];
        if self.in_call {
            for (name, action) in [
                ("Microfone", TrayRequest::Microphone),
                ("Som da chamada", TrayRequest::Headphones),
                ("Sair da chamada", TrayRequest::Leave),
            ] {
                menu.push(
                    StandardItem {
                        label: moxim::i18n::tr(name).into(),
                        activate: Box::new(move |item: &mut Self| {
                            request_tray(action);
                            show(&item.context);
                        }),
                        ..Default::default()
                    }
                    .into(),
                );
            }
        }
        menu.push(ksni::MenuItem::Separator);
        menu.push(
            StandardItem {
                label: moxim::i18n::tr("Sair do Manga").into(),
                activate: Box::new(|item: &mut Self| {
                    item.context.send_viewport_cmd(ViewportCommand::Close)
                }),
                ..Default::default()
            }
            .into(),
        );
        menu
    }
}

pub struct Tray {
    state: (bool, u8, [u8; 3], bool),
    context: Context,
    handle: Option<ksni::blocking::Handle<Item>>,
    stop: Arc<AtomicBool>,
    path: PathBuf,
}

// Keep the D-Bus exchange off the frame loop. The only strings sent are
// application constants and translated interface literals. A default action
// may restore the window, never select a private chat or accept an invitation.
async fn announce(ctx: &Context, service: &'static str) -> ashpd::zbus::Result<()> {
    use ashpd::zbus::{Connection, Proxy, Variant};
    use futures_util::StreamExt;
    let bus = Connection::session().await?;
    let proxy = Proxy::new(
        &bus,
        service,
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    )
    .await?;
    let mut actions = proxy.receive_signal("ActionInvoked").await?;
    let hints = std::collections::HashMap::from([
        ("desktop-entry", Variant::from(APP_ID)),
        ("suppress-sound", Variant::Bool(true)),
        ("transient", Variant::Bool(true)),
    ]);
    let id: u32 = proxy
        .call(
            "Notify",
            &(
                "Manga",
                0u32,
                APP_ID,
                "Manga",
                moxim::i18n::tr("Você tem mensagens não lidas."),
                vec!["default", moxim::i18n::tr("Abrir Manga")],
                hints,
                6500i32,
            ),
        )
        .await?;
    while let Some(signal) = actions.next().await {
        if let Ok((item, action)) = signal.body().deserialize::<(u32, String)>()
            && item == id
            && action == "default"
        {
            show(ctx);
            break;
        }
    }
    Ok(())
}

impl Tray {
    pub fn announce_chat(&self) {
        let ctx = self.context.clone();
        let _ = std::thread::Builder::new()
            .name("manga-notification".into())
            .spawn(move || {
                if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    runtime.block_on(async {
                        let _ = tokio::time::timeout(
                            Duration::from_secs(9),
                            announce(&ctx, "org.freedesktop.Notifications"),
                        )
                        .await;
                    });
                }
            });
    }
    pub fn update(&mut self, in_call: bool, color: [u8; 3], unread: bool) {
        let current = (in_call, moxim::i18n::language(), color, unread);
        if current == self.state {
            return;
        }
        if let Some(handle) = &self.handle {
            let changed =
                (self.state.2 != color || self.state.3 != unread).then(|| pixmaps(color, unread));
            handle.update(|item| {
                item.in_call = in_call;
                if let Some(icons) = changed {
                    item.icons = icons;
                }
            });
        }
        self.state = current;
    }
    pub fn hide(&self) -> bool {
        if self.handle.as_ref().is_none_or(|h| h.is_closed()) {
            return false;
        }
        // winit cannot unmap a Wayland toplevel without losing its surface.
        let cmd = if env::var_os("WAYLAND_DISPLAY").is_some() {
            ViewportCommand::Minimized(true)
        } else {
            ViewportCommand::Visible(false)
        };
        self.context.send_viewport_cmd(cmd);
        true
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = &self.handle {
            handle.shutdown();
        }
        let _ = fs::remove_file(&self.path);
    }
}

pub fn install(cc: &eframe::CreationContext<'_>, dir: &Path, unattended: bool) -> Option<Tray> {
    if unattended {
        return None;
    }
    let context = cc.egui_ctx.clone();
    let handle = Item {
        context: context.clone(),
        in_call: false,
        icons: pixmaps(brand::DEFAULT, false),
    }
    .spawn()
    .ok();
    let stop = Arc::new(AtomicBool::new(false));
    let path = dir.join(".desktop.sock");
    if let Ok(meta) = fs::symlink_metadata(&path) {
        use std::os::unix::fs::FileTypeExt;
        if !meta.file_type().is_socket() {
            return None;
        }
        let _ = fs::remove_file(&path);
    }
    let socket = UnixDatagram::bind(&path).ok()?;
    socket.set_read_timeout(Some(Duration::from_secs(1))).ok()?;
    let done = stop.clone();
    let desktop = context.clone();
    std::thread::spawn(move || {
        let mut message = [0u8; 8];
        while !done.load(Ordering::Acquire) {
            match socket.recv(&mut message) {
                Ok(4) if &message[..4] == b"open" => show(&desktop),
                Ok(_) => (),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => break,
            }
        }
    });
    Some(Tray {
        state: (false, moxim::i18n::language(), brand::DEFAULT, false),
        context,
        handle,
        stop,
        path,
    })
}

#[test]
fn tray_icons_match_all_theme_colors_in_network_order() {
    for [r, g, b] in crate::ui::test_logo_colors() {
        let images = pixmaps([r, g, b], false);
        assert_eq!(images.len(), 6);
        for image in images {
            let width = image.width as usize;
            assert_eq!(image.height, image.width);
            assert_eq!(image.data.len(), width * width * 4);
            let center = (width / 2 * width + width / 2) * 4;
            assert_eq!(image.data[center..center + 4], [255, r, g, b]);
            assert!(
                image
                    .data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[0] > 0 && p[0] < 255)
            );
        }
    }
}

#[test]
#[ignore = "run only on a disposable D-Bus session"]
fn private_status_notifier_keeps_its_images_until_the_palette_changes() {
    let dir = tempfile::tempdir().unwrap();
    let context = Context::default();
    let handle = Item {
        context: context.clone(),
        in_call: false,
        icons: pixmaps(brand::DEFAULT, false),
    }
    .assume_sni_available(true)
    .spawn()
    .unwrap();
    let mut tray = Tray {
        state: (false, moxim::i18n::language(), brand::DEFAULT, false),
        context,
        handle: Some(handle.clone()),
        stop: Arc::new(AtomicBool::new(false)),
        path: dir.path().join("notifier.sock"),
    };
    let current = || {
        handle
            .update(|item| (item.in_call, item.icons[0].data.as_ptr() as usize))
            .unwrap()
    };
    let mut prior = None;
    for color in crate::ui::test_logo_colors() {
        tray.update(false, color, false);
        let (active, image) = current();
        assert!(!active);
        assert_ne!(Some(image), prior);
        tray.update(false, color, false);
        assert_eq!(current(), (false, image));
        tray.update(true, color, false);
        assert_eq!(current(), (true, image));
        tray.update(true, color, true);
        assert_ne!(current().1, image);
        tray.update(true, color, false);
        prior = Some(current().1);
    }
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "use a disposable D-Bus session for the mock notification service"]
async fn only_generic_transient_notifications_can_restore_the_window() {
    use ashpd::zbus::{Connection, MessageStream, OwnedVariant};
    use futures_util::StreamExt;
    type Notice = (
        String,
        u32,
        String,
        String,
        String,
        Vec<String>,
        std::collections::HashMap<String, OwnedVariant>,
        i32,
    );
    // This test must never call the desktop's real notification service.
    const FIXTURE: &str = "org.example.Manga.TestNotifications";
    let bus = Connection::session().await.unwrap();
    bus.request_name(FIXTURE).await.unwrap();
    let mut stream = MessageStream::from(&bus);
    let ctx = Context::default();
    let server = async {
        loop {
            let message = stream.next().await.unwrap().unwrap();
            let header = message.header();
            if header.member().is_none_or(|name| name.as_str() != "Notify") {
                continue;
            }
            let (name, old, icon, title, text, actions, mut hints, ttl) =
                message.body().deserialize::<Notice>().unwrap();
            assert_eq!(
                (name.as_str(), old, icon.as_str(), title.as_str()),
                ("Manga", 0, APP_ID, "Manga")
            );
            assert_eq!(text, moxim::i18n::tr("Você tem mensagens não lidas."));
            assert_eq!(actions, ["default", moxim::i18n::tr("Abrir Manga")]);
            assert_eq!(hints.len(), 3);
            assert_eq!(
                String::try_from(hints.remove("desktop-entry").unwrap()).unwrap(),
                APP_ID
            );
            assert!(bool::try_from(hints.remove("suppress-sound").unwrap()).unwrap());
            assert!(bool::try_from(hints.remove("transient").unwrap()).unwrap());
            assert_eq!(ttl, 6500);
            bus.reply(&header, &77u32).await.unwrap();
            // Ignore an unrelated notification and a non-default action.
            for action in [(78u32, "default"), (77, "dismiss"), (77, "default")] {
                bus.emit_signal(
                    None::<&str>,
                    "/org/freedesktop/Notifications",
                    "org.freedesktop.Notifications",
                    "ActionInvoked",
                    &action,
                )
                .await
                .unwrap();
            }
            break;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), async {
        let (result, ()) = tokio::join!(announce(&ctx, FIXTURE), server);
        result.unwrap();
    })
    .await
    .unwrap();
    let mut frame = ctx.run_ui(Default::default(), |_| {});
    frame.textures_delta.clear();
    let commands = &frame.viewport_output[&eframe::egui::ViewportId::ROOT].commands;
    assert_eq!(
        commands
            .iter()
            .filter(|cmd| matches!(cmd, ViewportCommand::Focus))
            .count(),
        1
    );
}
