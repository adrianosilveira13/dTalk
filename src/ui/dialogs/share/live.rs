use super::*;
use crossbeam_channel::{Receiver, Sender, bounded};
use platform::previews::{self, Host, Thumbnail};
use std::{
    collections::HashSet,
    sync::atomic::{AtomicBool, Ordering},
};

enum Task {
    Identify(Target),
    Monitor(Host, u64),
}

struct Result {
    target: Target,
    name: String,
    pixels: Option<ColorImage>,
}

#[derive(Default)]
struct Asset {
    name: String,
    image: Option<TextureHandle>,
    updated: Option<Instant>,
}

pub(super) struct Live {
    monitor_tab: Arc<AtomicBool>,
    submit: Sender<Task>,
    receive: Receiver<Result>,
    pending: HashSet<Target>,
    assets: HashMap<Target, Asset>,
    windows: HashMap<Target, Thumbnail>,
    visible: HashSet<Target>,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.monitor_tab.store(false, Ordering::Release);
    }
}

impl Default for Live {
    fn default() -> Self {
        // Backpressure limits outstanding copies even while scrolling quickly.
        // Dropping the picker disconnects both queues and releases DWM handles.
        let monitor_tab = Arc::new(AtomicBool::new(false));
        let showing = monitor_tab.clone();
        let (submit, jobs) = bounded(4);
        let (send, receive) = bounded(4);
        let _ = std::thread::Builder::new()
            .name("source-gallery".into())
            .spawn(move || {
                while let Ok(task) = jobs.recv() {
                    let result = match task {
                        Task::Identify(target) => {
                            let data = previews::identify(target);
                            Result {
                                target,
                                name: data.name,
                                pixels: data.image,
                            }
                        }
                        Task::Monitor(host, handle) => Result {
                            target: Target::Monitor { handle },
                            name: String::new(),
                            pixels: if showing.load(Ordering::Acquire) {
                                previews::screen(host, handle)
                            } else {
                                None
                            },
                        },
                    };
                    if send.send(result).is_err() {
                        break;
                    }
                }
            });
        Self {
            monitor_tab,
            submit,
            receive,
            pending: Default::default(),
            assets: Default::default(),
            windows: Default::default(),
            visible: Default::default(),
        }
    }
}

impl Live {
    pub(super) fn poll(&mut self, ctx: &Context, sources: &[sources::Source], tab: usize) {
        self.monitor_tab.store(tab == 1, Ordering::Release);
        self.visible.clear();
        for result in self.receive.try_iter() {
            let target = result.target;
            self.pending.remove(&target);
            if !sources.iter().any(|s| s.target == target)
                || (matches!(target, Target::Monitor { .. }) && tab != 1)
            {
                continue;
            }
            let asset = self.assets.entry(target).or_default();
            asset.updated = Some(Instant::now());
            asset.name = result.name;
            if let Some(pixels) = result.pixels {
                if let Some(image) = &mut asset.image {
                    image.set(pixels, TextureOptions::LINEAR);
                } else {
                    asset.image =
                        Some(ctx.load_texture("local-preview", pixels, TextureOptions::LINEAR));
                }
            } else {
                asset.image = None;
            }
        }
    }

    pub(super) fn identify(&mut self, target: Target) {
        if matches!(target, Target::Window { .. })
            && !self.assets.contains_key(&target)
            && !self.pending.contains(&target)
            && self.submit.try_send(Task::Identify(target)).is_ok()
        {
            self.pending.insert(target);
        }
    }

    pub(super) fn finish(&mut self, ctx: &Context, sources: &[sources::Source]) {
        self.windows.retain(|key, _| self.visible.contains(key));
        self.assets.retain(|key, _| match key {
            Target::Monitor { .. } => self.visible.contains(key),
            _ => sources.iter().any(|s| &s.target == key),
        });
        if !self.pending.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(34));
        }
    }

    pub(super) fn name(&self, target: Target) -> &str {
        match target {
            Target::Demo => tr("Vídeo de teste"),
            Target::Monitor { handle } => {
                if previews::monitor(handle).is_some_and(|s| s.dwFlags & 1 != 0) {
                    tr("Monitor principal")
                } else {
                    tr("Monitor")
                }
            }
            _ => self
                .assets
                .get(&target)
                .map(|e| e.name.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(tr("Aplicativo")),
        }
    }

    pub(super) fn icon(&self, ui: &Ui, target: Target, center: Pos2) {
        if matches!(target, Target::Window { .. })
            && let Some(icon) = self.assets.get(&target).and_then(|e| e.image.as_ref())
        {
            art(ui, icon, square(center, 22.), 3, full_uv());
        } else {
            let symbol = match target {
                Target::Window { .. } => ic::APP_WINDOW,
                Target::Monitor { .. } => ic::MONITOR,
                Target::Demo => ic::MONITOR_PLAY,
            };
            glyph(ui, center, symbol, 22., accent_ink());
        }
    }

    /// Returns true only while the visible tile has a working preview.
    pub(super) fn show(&mut self, ui: &Ui, host: Host, target: Target, area: Rect) -> bool {
        if !host.visible() || !ui.is_rect_visible(area) || ui.is_sizing_pass() {
            return false;
        }
        self.visible.insert(target);
        match target {
            Target::Window { .. } => {
                use std::collections::hash_map::Entry;
                let window = match self.windows.entry(target) {
                    Entry::Occupied(slot) => slot.into_mut(),
                    Entry::Vacant(slot) => {
                        let Some(thumb) = Thumbnail::new(host, target) else {
                            return false;
                        };
                        slot.insert(thumb)
                    }
                };
                if window.show(
                    area,
                    ui.clip_rect(),
                    ui.ctx().pixels_per_point(),
                    ui.opacity(),
                ) {
                    return true;
                }
                self.windows.remove(&target);
            }
            Target::Monitor { handle } => {
                let asset = self.assets.entry(target).or_default();
                if asset
                    .updated
                    .is_none_or(|t| t.elapsed() >= Duration::from_millis(235))
                    && !self.pending.contains(&target)
                    && self.submit.try_send(Task::Monitor(host, handle)).is_ok()
                {
                    self.pending.insert(target);
                }
                ui.ctx().request_repaint_after(Duration::from_millis(240));
                if let Some(image) = &asset.image {
                    art(
                        ui,
                        image,
                        area,
                        previews::RADIUS,
                        previews::cover(area, image.resolution_vec2()),
                    );
                    return true;
                }
            }
            Target::Demo => {}
        }
        false
    }

    #[cfg(debug_assertions)]
    pub(super) fn counts(&self) -> (usize, usize) {
        (
            self.windows.len(),
            self.assets
                .iter()
                .filter(|(t, info)| matches!(t, Target::Window { .. }) && info.image.is_some())
                .count(),
        )
    }
}
