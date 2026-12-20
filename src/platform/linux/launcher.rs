//! Updating the menu may involve a filesystem sync. Keep it off the UI thread.
use eframe::egui::IconData;
use image::{ImageEncoder, codecs::png::PngEncoder};
use std::{
    sync::Arc,
    thread::{self, JoinHandle},
};

#[derive(Default)]
pub struct Launcher(Option<JoinHandle<()>>);

impl Launcher {
    pub fn theme(&mut self, palette: u8, icon: Arc<IconData>) {
        self.finish();
        self.0 = thread::Builder::new()
            .name("manga-launcher".into())
            .spawn(move || {
                let mut png = Vec::new();
                if palette != 0
                    && PngEncoder::new(&mut png)
                        .write_image(
                            &icon.rgba,
                            icon.width,
                            icon.height,
                            image::ExtendedColorType::Rgba8,
                        )
                        .is_err()
                {
                    return;
                }
                // Portable copies or customized desktop entries stay untouched.
                let _ = moxim::updates::linux::set_launcher_icon(palette, &png);
            })
            .ok();
    }

    fn finish(&mut self) {
        if let Some(worker) = self.0.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for Launcher {
    fn drop(&mut self) {
        self.finish();
    }
}
