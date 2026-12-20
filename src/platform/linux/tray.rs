//! StatusNotifierItem for Plasma. When the desktop has no watcher, minimize normally.
use super::*;
use crate::platform::{TrayRequest, request_tray};
use eframe::egui::{Context, ViewportCommand};
use ksni::blocking::TrayMethods;
use std::sync::{Arc, atomic::AtomicBool};

struct Item(Context, bool);

impl Item {
    fn show(&self) {
        self.0.send_viewport_cmd(ViewportCommand::Visible(true));
        self.0.send_viewport_cmd(ViewportCommand::Minimized(false));
        self.0.send_viewport_cmd(ViewportCommand::Focus);
    }
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        APP_ID.into()
    }
    fn title(&self) -> String {
        "Manga".into()
    }
    fn activate(&mut self, _: i32, _: i32) {
        self.show();
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let Ok(image) = image::load_from_memory(include_bytes!("../../../assets/manga.png")) else {
            return Vec::new();
        };
        let mut data = image.thumbnail(64, 64).to_rgba8();
        for pixel in data.pixels_mut() {
            pixel.0.rotate_right(1);
        }
        vec![ksni::Icon {
            width: data.width() as i32,
            height: data.height() as i32,
            data: data.into_raw(),
        }]
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        let mut menu = vec![
            StandardItem {
                label: moxim::i18n::tr("Abrir Manga").into(),
                activate: Box::new(|item: &mut Self| item.show()),
                ..Default::default()
            }
            .into(),
        ];
        if self.1 {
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
                            item.show();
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
                    item.0.send_viewport_cmd(ViewportCommand::Close)
                }),
                ..Default::default()
            }
            .into(),
        );
        menu
    }
}

pub struct Tray {
    state: (bool, u8),
    context: Context,
    handle: Option<ksni::blocking::Handle<Item>>,
    stop: Arc<AtomicBool>,
    path: PathBuf,
}

impl Tray {
    pub fn update(&mut self, in_call: bool) {
        let current = (in_call, moxim::i18n::language());
        if current != self.state {
            self.state = current;
            if let Some(handle) = &self.handle {
                handle.update(|item| item.1 = in_call);
            }
        }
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
    let handle = Item(context.clone(), false).spawn().ok();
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
    let desktop = Item(context.clone(), false);
    std::thread::spawn(move || {
        let mut message = [0u8; 8];
        while !done.load(Ordering::Acquire) {
            match socket.recv(&mut message) {
                Ok(4) if &message[..4] == b"open" => desktop.show(),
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
        state: (false, moxim::i18n::language()),
        context,
        handle,
        stop,
        path,
    })
}
