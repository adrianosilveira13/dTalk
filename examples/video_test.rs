//! The test avoids capturing the desktop or third-party windows.
//! --janela draws a synthetic pattern and captures only that child PID.
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    check::run()
}

#[cfg(windows)]
#[path = "support/call.rs"]
mod call;
#[cfg(windows)]
#[path = "support/window.rs"]
mod window;

#[cfg(windows)]
mod check {
    use anyhow::{Context, Result, ensure};
    use eframe::egui;
    use fluxo::{
        core::{Quality, now},
        media::{
            sources::{self, Target},
            video::*,
        },
    };
    use std::{
        process::Command,
        thread,
        time::{Duration, Instant},
    };
    struct Pattern(Instant);
    impl eframe::App for Pattern {
        fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
            let time = self.0.elapsed().as_secs_f32();
            let p = ui.painter();
            let r = ui.max_rect();
            for i in 0..25 {
                let color = egui::Color32::from_rgb(40 + i * 5, 24 + i * 2, 78 + i * 6);
                let x = r.left() + r.width() * i as f32 / 25.;
                p.rect_filled(
                    egui::Rect::from_min_size(
                        egui::pos2(x, r.top()),
                        egui::vec2(r.width() / 25. + 1., r.height()),
                    ),
                    0,
                    color,
                );
            }
            let x = r.center().x + (time * 2.4).sin() * r.width() * 0.43;
            let y = r.center().y + (time * 3.2).cos() * r.height() * 0.33;
            p.circle_filled(
                egui::pos2(x, y),
                r.height() * 0.085,
                egui::Color32::from_rgb(108, 232, 211),
            );
            // A binary timestamp in the synthetic window measures the rendering,
            // WGC, H.264, P2P and YUV stages independently of ping.
            let millis = now() as u32;
            let unit = r.width() / 40.;
            for i in 0..32 {
                let color = if millis & (1 << i) != 0 {
                    egui::Color32::WHITE
                } else {
                    egui::Color32::BLACK
                };
                p.rect_filled(
                    egui::Rect::from_min_size(
                        egui::pos2(
                            r.left() + unit * (4 + i) as f32,
                            r.top() + r.height() * 0.04,
                        ),
                        egui::vec2(unit, r.height() * 0.04),
                    ),
                    0,
                    color,
                );
            }
            p.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                format!("Fluxo    •    Teste de captura    {time:04.1} s"),
                egui::FontId::proportional(24.),
                egui::Color32::WHITE,
            );
            ui.ctx().request_repaint();
            if time > 30.0 {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
    pub(super) fn latency(f: &Frame) -> u32 {
        let mut sent = 0u32;
        for i in 0..32 {
            let x = (2 * i + 9) * f.width / 80;
            let y = 6 * f.height / 100;
            if f.pixels[y * f.width + x] > 125 {
                sent |= 1 << i;
            }
        }
        (now() as u32).wrapping_sub(sent)
    }

    struct Child(std::process::Child);
    impl Drop for Child {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    pub fn run() -> Result<()> {
        let args: Vec<_> = std::env::args().collect();
        let has = |s: &str| args.iter().any(|v| v == s);
        if has("--padrao") {
            let opt = eframe::NativeOptions {
                viewport: egui::ViewportBuilder::default()
                    .with_inner_size([1920., 1080.])
                    .with_decorations(false)
                    .with_active(false),
                ..Default::default()
            };
            return eframe::run_native(
                "Fluxo - Teste de captura",
                opt,
                Box::new(|_| Ok(Box::new(Pattern(Instant::now())))),
            )
            .map_err(|e| anyhow::anyhow!(e.to_string()));
        }
        let trial = super::window::Trial::new(has("--internet"))?;
        let mut _child = None;
        let source = if has("--janela") {
            let p = Child(
                Command::new(std::env::current_exe()?)
                    .arg("--padrao")
                    .spawn()?,
            );
            let target_pid = p.0.id();
            _child = Some(p);
            let now = Instant::now();
            loop {
                let v = sources::list();
                if let Some(s) = v.iter().find(|s| {
                    matches!(s.target,Target::Window{pid,..}if pid==target_pid)
                        && s.label == "Fluxo - Teste de captura"
                }) {
                    break s.target;
                }
                ensure!(
                    now.elapsed().as_secs() < 8,
                    "Janela de teste não encontrada"
                );
                thread::sleep(Duration::from_millis(100));
            }
        } else {
            Target::Demo
        };

        let codec = if has("--cpu") {
            Codec::Cpu
        } else {
            Codec::Auto.resolve()
        };
        let quality = Quality {
            height: if has("--1440") {
                1440
            } else if has("--720") {
                720
            } else {
                1080
            },
            fps: if has("--30") { 30 } else { 60 },
        };
        let cfg = Capture {
            source,
            rate: if has("--economica") {
                Rate::Economy
            } else if has("--equilibrada") {
                Rate::Balanced
            } else {
                Rate::High
            },
            quality,
            audio: false,
            cursor: false,
            codec,
        };
        let path = ffmpeg().context("FFmpeg não localizado")?;
        trial.measure(&path, cfg)
    }
}
