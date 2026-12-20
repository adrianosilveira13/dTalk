//! A suggested image stays in this dialog until the member explicitly
//! confirms. The file name is for the member's eyes and never reaches mesh.
use super::*;
use std::path::Path;

pub(super) struct Proposal {
    picture: shared::Picture,
    image: TextureHandle,
    name: String,
    size: String,
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(128)
        .collect()
}

impl Proposal {
    pub(super) fn prepare(ctx: &Context, path: &Path) -> Result<Self> {
        let picture = Import::shared(path)?;
        // Inspect exactly what would be sent, including resizing and metadata
        // removal. The original may change or disappear before confirmation.
        let jpeg = ::image::load_from_memory(picture.bytes())?;
        let pixels = jpeg.thumbnail(600, 310).into_rgba8();
        let dimensions = interpolate("{width} × {height} px", &[&jpeg.width(), &jpeg.height()]);
        let size = format!(
            "{dimensions}  ·  {} KiB",
            picture.bytes().len().div_ceil(1024)
        );
        Ok(Self {
            picture,
            name: display_name(path),
            image: paint::upload(ctx, &pixels),
            size,
        })
    }
}

impl Panel {
    pub(super) fn confirm_proposal(
        &mut self,
        app: &App,
        ui: &Ui,
        r: Rect,
        mesh: &peer_rooms::Controller,
        server: &str,
    ) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let n = self.proposals.len();
        Self::subtitle(ui, r, server);
        strong(ui, pos2(x, y + 62.), tr("Enviar foto"), 16., tones().fg);
        if n > 1 {
            let page = interpolate("{} de {n}", &[&(self.proposal_index + 1), &n]);
            dialogs::cycle(
                ui,
                rect(r.right() - 142., y + 46., 142., 32.),
                "wall-proposal-page",
                &page,
                n,
                &mut self.proposal_index,
            );
        }
        let photo = &self.proposals[self.proposal_index];
        Self::fit_photo(ui, rect(x, y + 87., w, 225.), Some(&photo.image));
        glyph(ui, pos2(x + 14., y + 345.), ic::IMAGE, 22., accent_ink());
        let limit = w - 202.;
        strong(
            ui,
            pos2(x + 36., y + 335.),
            &fit(ui, &photo.name, limit, BOLD, 14.),
            14.,
            tones().fg,
        );
        label(
            ui,
            pos2(x + 36., y + 355.),
            &fit(ui, &photo.size, limit, NORMAL, 12.5),
            12.5,
            tones().sub,
        );
        if button(
            ui,
            rect(r.right() - 156., y + 328., 156., 34.),
            "wall-change-photo",
            ic::FOLDER_OPEN,
            if n == 1 {
                tr("Trocar foto")
            } else {
                tr("Trocar fotos")
            },
            Btn::Soft,
        ) {
            self.submit(app, ui.ctx(), false);
        }
        let hint = rect(x, y + 379., w, 46.);
        bg(ui, hint, 10, accent_surface());
        glyph(
            ui,
            pos2(x + 20., hint.center().y),
            ic::SHIELD_CHECK,
            19.,
            accent_ink(),
        );
        paragraph(
            ui,
            rect(x + 40., y + 388., w - 50., 33.),
            tr("Antes da aprovação, só você e o proprietário veem a foto."),
            12.5,
            tones().fg,
        );
        self.status(
            ui,
            r,
            tr("Quando aprovada, a foto entra na galeria de todos."),
        );
        let bottom = r.bottom() - 38.;
        if button(
            ui,
            rect(x, bottom, 131., 38.),
            "wall-submit-cancel",
            "",
            tr("Cancelar"),
            Btn::Sub,
        ) {
            self.proposals.clear();
            self.selection.error.clear();
            return;
        }
        let submit = if n == 1 {
            tr("Enviar para análise").to_owned()
        } else {
            interpolate("Enviar {} fotos para análise", &[&n])
        };
        if button(
            ui,
            rect(r.right() - 306., bottom, 306., 38.),
            "wall-submit-review",
            ic::PAPER_PLANE_RIGHT,
            &submit,
            Btn::Main,
        ) {
            let pictures = self
                .proposals
                .iter()
                .map(|photo| photo.picture.clone())
                .collect::<Vec<_>>();
            let hash = pictures[self.proposal_index].description().hash.clone();
            self.command(
                mesh,
                shared::Request::Submit(pictures),
                Change::Imported { hash, owner: false },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_preview_omits_parent_directories_and_control_characters() {
        assert_eq!(
            display_name(Path::new("private/subdir/Fo\nto\u{202e}.jpg")),
            "Foto.jpg"
        );
        assert_eq!(
            display_name(Path::new(&"á".repeat(300))).chars().count(),
            128
        );
    }
}
