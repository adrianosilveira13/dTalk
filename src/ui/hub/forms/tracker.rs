//! The native package dialogs share the main hub's command queue and
//! membership. No selections or local paths live in global UI state.
mod choose;
mod compose;
mod manage;
mod tree;
use super::*;
use choose::Choice;
use compose::Draft;
use tree::Tree;

pub(in crate::ui::hub) enum Confirm {
    Stop,
    Cancel,
    Withdraw,
    Forget,
}

pub(in crate::ui) struct Screen(Page);
enum Page {
    Compose(Box<Draft>),
    Details(FileId, bool),
    Choose(FileId, Box<Choice>),
    Manage(FileId, bool),
    Confirm(FileId, Confirm),
}

impl Panel {
    fn page(&mut self, page: Page) {
        self.next = Some(Form::Tracker(Box::new(Screen(page))));
    }
    pub(in crate::ui::hub) fn new_draft(&mut self, v: &View) {
        self.page(Page::Compose(Box::new(Draft::new(v, self))));
    }
    pub(in crate::ui::hub) fn draft_paths(&mut self, v: &View, paths: Vec<PathBuf>) {
        let mut draft = Draft::new(v, self);
        draft.start(self, paths);
        self.page(Page::Compose(Box::new(draft)));
    }
    pub(in crate::ui::hub) fn open_publication(&mut self, p: &Publication, sources: bool) {
        if p.details.is_none() {
            self.next = Some(Form::Sources(p.id));
        } else {
            self.page(Page::Details(p.id, sources));
        }
    }
    pub(in crate::ui::hub) fn choose_package(&mut self, p: &Publication, files: &[File]) {
        self.page(Page::Choose(p.id, Box::new(Choice::new(files))));
    }
    pub(in crate::ui::hub) fn edit_package(&mut self, v: &View, p: &Publication) {
        if let Some(meta) = &p.details {
            self.page(Page::Compose(Box::new(Draft::edit(
                v,
                self,
                p.id,
                meta.clone(),
            ))));
        }
    }
    pub(in crate::ui::hub) fn manage_files(&mut self, p: &Publication, uploads: bool) {
        self.page(Page::Manage(p.id, uploads));
    }
    pub(in crate::ui::hub) fn confirm_package(&mut self, id: FileId, action: Confirm) {
        self.page(Page::Confirm(id, action));
    }
}

impl Screen {
    #[cfg(debug_assertions)]
    pub(super) fn draft_files(&self) -> Option<usize> {
        match &self.0 {
            Page::Compose(draft) => Some(draft.count()),
            _ => None,
        }
    }

    pub(super) fn frame(&self) -> (&'static str, &'static str, f32, f32) {
        match &self.0 {
            Page::Compose(draft) => draft.frame(),
            Page::Details(_, true) => ("pkg-sources", tr("Fontes do pacote"), 660., 522.),
            Page::Details(_, false) => ("pkg-details", tr("Detalhes da publicação"), 660., 540.),
            Page::Choose(_, choice) => choice.frame(),
            Page::Manage(_, true) => ("pkg-sharing", tr("Arquivos em Meus envios"), 700., 530.),
            Page::Manage(_, false) => ("pkg-progress", tr("Progresso por arquivo"), 700., 530.),
            Page::Confirm(id, action) => (
                "pkg-confirm",
                match action {
                    Confirm::Stop => tr("Parar de enviar?"),
                    Confirm::Cancel => tr("Cancelar download?"),
                    Confirm::Withdraw if id.is_private() => tr("Retirar envio privado?"),
                    Confirm::Withdraw => tr("Retirar do hub?"),
                    Confirm::Forget => tr("Remover da lista?"),
                },
                520.,
                300.,
            ),
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        v: &View,
        ctrl: &Controller,
        panel: &mut Panel,
    ) -> bool {
        let id = match &mut self.0 {
            Page::Compose(d) => return d.show(ui, r, v, ctrl, panel),
            Page::Choose(id, _)
            | Page::Details(id, _)
            | Page::Manage(id, _)
            | Page::Confirm(id, _) => *id,
        };
        let Some(p) = v.hub.publication(id) else {
            panel.notice = Some((tr("Este anúncio já não está disponível."), true));
            return true;
        };
        match &mut self.0 {
            Page::Compose(_) => unreachable!(),
            Page::Choose(_, choice) => choice.show(ui, r, v, ctrl, panel, p),
            Page::Details(_, sources) => manage::details(ui, r, v, panel, p, *sources),
            Page::Manage(_, uploads) => manage::files(ui, r, v, ctrl, panel, p, *uploads),
            Page::Confirm(_, action) => manage::confirm(ui, r, v, ctrl, panel, p, action),
        }
    }
}

fn summary(ui: &Ui, r: Rect, tree: &Tree) {
    let t = tree.totals();
    let left = format!(
        "{}  ·  {} / {}",
        file_count(t.count),
        size(t.bytes),
        size(t.all)
    );
    let right = if t.outside > 0 {
        moxim::i18n::count(
            t.outside,
            "{} marcado fora da busca",
            "{} marcados fora da busca",
        )
    } else {
        interpolate(
            "{} fora da seleção",
            &[&size(t.all.saturating_sub(t.bytes))],
        )
    };
    bg(ui, r, 9, accent_surface());
    strong(
        ui,
        r.left_center() + vec2(12., 0.),
        &fit(ui, &left, r.width() * 0.55, BOLD, 13.5),
        13.5,
        accent_ink(),
    );
    let right_rect = text(
        ui,
        r.right_center() - vec2(12., 0.),
        Align2::RIGHT_CENTER,
        &fit(ui, &right, r.width() * 0.39, NORMAL, 12.5),
        NORMAL,
        12.5,
        if t.outside > 0 { GOLD } else { tones().sub },
    );
    spoken_text(ui, right_rect, &right);
}

fn coverage(file: &File) -> u8 {
    if file.available {
        100
    } else if file.available_bytes == 0 {
        0
    } else {
        ((u128::from(file.available_bytes) * 100 / u128::from(file.size.max(1))) as u8).clamp(1, 99)
    }
}

fn item_list(ui: &mut Ui, r: Rect, items: &[(&str, u64, Option<u8>)]) {
    bg(ui, r, 10, glass(tones().field, 93));
    rows(
        ui,
        r.shrink(6.),
        "pkg-files",
        32.,
        items.len(),
        |ui, line, i| {
            let (path, n, state) = items[i];
            let y = line.center().y;
            glyph(ui, pos2(line.left() + 13., y), ic::FILE, 17., accent_ink());
            let end = if state.is_some() {
                line.right() - 202.
            } else {
                line.right() - 96.
            };
            caption(
                ui,
                line.with_min_x(line.left() + 30.).with_max_x(end),
                path,
                13.,
                tones().fg,
            );
            if let Some(percent) = state {
                let label = match percent {
                    100 => tr("Disponível"),
                    0 => tr("Sem fonte"),
                    _ => &format!("{percent}%"),
                };
                tag(
                    ui,
                    rect(line.right() - 198., line.top(), 109., 32.),
                    label,
                    if percent == 100 { GREEN } else { GOLD },
                );
            }
            let bytes = size(n);
            let bytes_rect = text(
                ui,
                pos2(line.right() - 7., y),
                Align2::RIGHT_CENTER,
                &bytes,
                NORMAL,
                12.5,
                tones().sub,
            );
            spoken_text(ui, bytes_rect, &bytes);
        },
    );
}

fn package_header(ui: &Ui, r: Rect, p: &Publication, v: &View) {
    let area = rect(r.left(), r.top() + 43., r.width(), 65.);
    bg(ui, area, 12, accent_surface());
    let sub = format!(
        "{}  ·  {}  ·  {}  ·  {}",
        publication_author(v, p),
        file_count(p.count()),
        size(p.size),
        if v.hub
            .audience
            .as_ref()
            .is_some_and(|a| a.members().len() == 2)
        {
            tr("Somente nesta conversa")
        } else {
            &v.info.name
        }
    );
    let inner = area.shrink2(vec2(14., 8.));
    strong(
        ui,
        pos2(inner.left(), area.center().y - 10.),
        &fit(ui, &p.title, inner.width() - 110., BOLD, 15.),
        15.,
        tones().fg,
    );
    caption(
        ui,
        rect(
            inner.left(),
            area.center().y + 1.,
            inner.width() - 110.,
            21.,
        ),
        &sub,
        12.5,
        tones().sub,
    );
    tag(
        ui,
        inner.with_min_x(inner.right() - 104.),
        &format!("{} / {}", p.available, p.count()),
        if p.complete() { GREEN } else { GOLD },
    );
}

fn description(ui: &mut Ui, r: Rect, description: &str) {
    let mut child = ui.new_child(UiBuilder::new().id_salt("pkg-summary").max_rect(r));
    child.shrink_clip_rect(r);
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            let text = if description.is_empty() {
                tr("Sem descrição.")
            } else {
                description
            };
            ui.label(
                RichText::new(text)
                    .font(font(NORMAL, 13.5))
                    .color(tones().sub),
            );
        });
}
