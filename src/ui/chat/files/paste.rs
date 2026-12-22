//! Large clipboard payloads need a real source for the file worker. Save
//! only after confirmation, then enter the usual private review flow.
use super::*;
use peer_rooms::hub::Audience;
use std::io::Write;

pub(in crate::ui) enum PrivatePaste {
    Text(String),
    Image(Arc<ColorImage>),
}

impl App {
    pub(in crate::ui::chat) fn needs_disk_paste(&self, bytes: usize) -> bool {
        let files = &self.chat_ui.files;
        let key = self.draft_key();
        // Leave room for PNG row filters and chunk headers.
        bytes > 9 * 1024 * 1024
            || bytes > files.remaining()
            || files.draft_count(key) >= MAX_BATCH
            || (!files.attached(key) && files.prepared.len() >= 4)
    }

    pub(in crate::ui::chat) fn offer_private_paste(&mut self, source: PrivatePaste) {
        if self.editing.is_some() || self.chat_ui.files.busy() {
            self.notify(tr("Conclua o anexo ou a edição atual primeiro."));
        } else if let Some(v) = self.private_file_view()
            && let Some(audience) = v.audience.as_ref()
        {
            self.chat_panel(Panel::PrivatePaste(audience.clone(), source));
        }
    }
}

impl PrivatePaste {
    fn save(&self, parent: &std::path::Path) -> Result<PathBuf> {
        local::save_clipboard(parent, matches!(self, Self::Image(_)), |out| {
            match self {
                Self::Text(text) => out.write_all(text.as_bytes())?,
                Self::Image(image) => {
                    let [w, h] = image.resolution();
                    anyhow::ensure!(
                        w > 0 && h > 0 && w.checked_mul(h) == Some(image.pixels().len()),
                        "Imagem inválida."
                    );
                    let mut enc = png::Encoder::new(out, w.try_into()?, h.try_into()?);
                    enc.set_color(png::ColorType::Rgba);
                    enc.set_depth(png::BitDepth::Eight);
                    let mut writer = enc.write_header()?;
                    let mut stream = writer.stream_writer()?;
                    let mut row = Vec::with_capacity(w * 4);
                    for pixels in image.pixels().chunks_exact(w) {
                        row.clear();
                        row.extend(pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()));
                        stream.write_all(&row)?;
                    }
                    stream.finish()?;
                    writer.finish()?;
                }
            }
            Ok(())
        })
    }

    pub(in crate::ui::chat) fn show(
        &mut self,
        app: &mut App,
        ui: &mut Ui,
        r: Rect,
        audience: &Audience,
    ) -> bool {
        if app
            .private_file_view()
            .is_none_or(|v| v.audience.as_ref() != Some(audience))
        {
            return true;
        }
        let (x, y, w) = (r.left(), r.top(), r.width());
        let info = match self {
            Self::Text(t) => format!("Manga.txt  ·  {}", format_size(t.len())),
            Self::Image(im) => {
                let [width, height] = im.resolution();
                format!("Manga.png  ·  {width} × {height}")
            }
        };
        strong(ui, pos2(x, y + 71.), &info, 15., tones().fg);
        paragraph(
            ui,
            rect(x, y + 98., w, 112.),
            tr(
                "Escolha uma pasta para guardar a cópia e mantê-la disponível como seed. Você poderá conferir o envio antes de confirmar. O arquivo salvo fica no disco mesmo se cancelar.",
            ),
            14.,
            tones().sub,
        );
        let top = r.bottom() - 41.;
        if button(
            ui,
            rect(x, top, 149., 39.),
            "private-paste-cancel",
            ic::X,
            tr("Cancelar"),
            Btn::Sub,
        ) {
            return true;
        }
        if button(
            ui,
            rect(x + w - 222., top, 222., 39.),
            "private-paste-folder",
            ic::FOLDER,
            tr("Escolher pasta"),
            Btn::Main,
        ) {
            let source = std::mem::replace(self, Self::Text(String::new()));
            let scope = audience.clone();
            #[cfg(debug_assertions)]
            let test = (app.qa && !app.checks.interactive_preview()).then(|| app.dir.clone());
            app.chat_ui.files.job = Some(file_job(ui.ctx(), app.thread(), None, move || {
                #[cfg(debug_assertions)]
                let folder = match test {
                    Some(dir) => Ok(Some(dir)),
                    None => peers::choose_download_directory(),
                };
                #[cfg(not(debug_assertions))]
                let folder = peers::choose_download_directory();
                let work = match folder {
                    Ok(Some(dir)) => match source.save(&dir) {
                        Ok(path) => Work::PrivatePaste(scope, path),
                        Err(_) => Work::PasteFailed,
                    },
                    Ok(None) => Work::Cancelled,
                    Err(_) => Work::PasteFailed,
                };
                Ok(work)
            }));
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn oversized_private_paste_keeps_a_real_source_without_overwriting() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let text = PrivatePaste::Text("a".repeat(peer_rooms::attachment::MAX_SIZE + 1));
        let a = text.save(dir.path())?;
        let b = text.save(dir.path())?;
        assert_ne!(a, b);
        assert_eq!(a.metadata()?.len(), 10 * 1024 * 1024 + 1);
        let pixels = image::RgbaImage::from_pixel(12, 14, image::Rgba([31, 90, 56, 255]));
        let image = PrivatePaste::Image(Arc::new(image_data(&pixels)));
        let file = image.save(dir.path())?;
        assert_eq!(image::open(file)?.into_rgba8(), pixels);
        Ok(())
    }
}
