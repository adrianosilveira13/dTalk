//! Window titles help people identify a source, but are never used as a
//! capture token. Each card owns its own short-lived, user-approved session.
use super::*;
use moxim::media::video::Preview;
use std::{sync::mpsc, thread};

#[derive(Default)]
pub(super) struct Gallery {
    titles: Vec<String>,
    listing: Option<mpsc::Receiver<Vec<String>>>,
    inspected: Option<Instant>,
    choosing: Option<sources::Selection>,
    replace: Option<usize>,
    message: Option<String>,
    cards: Vec<Card>,
    selected: Option<usize>,
    serial: usize,
    pub(super) hidden: bool,
}

struct Card {
    index: usize,
    grant: sources::Grant,
    label: String,
    loading: Option<Preview>,
    texture: Option<TextureHandle>,
}

impl Gallery {
    pub(super) fn new(hidden: bool) -> Self {
        Self {
            hidden,
            ..Default::default()
        }
    }

    fn selected(&self) -> Option<&Card> {
        self.cards
            .iter()
            .find(|c| Some(c.index) == self.selected && !c.grant.closed())
    }

    pub(super) fn title(&self) -> Option<&str> {
        self.selected().map(|s| s.label.as_str())
    }

    pub(super) fn grant(&self) -> Option<sources::Grant> {
        self.selected().map(|s| s.grant.clone())
    }

    pub(super) fn ready(&self) -> bool {
        self.choosing.is_none() && self.selected().is_some_and(|s| s.loading.is_none())
    }

    #[cfg(debug_assertions)]
    pub(super) fn counts(&self) -> (usize, usize) {
        (
            self.cards.iter().filter(|c| c.texture.is_some()).count(),
            self.titles.len(),
        )
    }

    pub(super) fn clear(&mut self) {
        self.choosing = None;
        self.cards.clear();
        self.selected = None;
        self.message = None;
        self.replace = None;
    }

    fn list(&mut self, ui: &Ui, qa: bool, refresh: bool) {
        if let Some(job) = &self.listing {
            ui.ctx().request_repaint_after(Duration::from_millis(60));
            match job.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Ok(names) => self.titles = names,
                Err(_) => self.titles.clear(),
            }
            self.listing = None;
        }
        if !refresh
            && self
                .inspected
                .is_some_and(|at| at.elapsed() < Duration::from_secs(4))
        {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
            return;
        }
        self.inspected = Some(Instant::now());
        let (send, receive) = mpsc::channel();
        let ctx = ui.ctx().clone();
        if thread::Builder::new()
            .name("manga-windows".into())
            .spawn(move || {
                let mut names = sources::window_titles();
                if qa {
                    names.retain(|n| n.starts_with("Manga Gallery QA · "));
                }
                let _ = send.send(names);
                ctx.request_repaint();
            })
            .is_ok()
        {
            self.listing = Some(receive);
        }
    }

    fn authorized(&mut self, grant: sources::Grant, window: bool) {
        if grant.closed() {
            self.message = Some("A fonte foi fechada. Escolha outra.".into());
            return;
        }
        self.serial += 1;
        let name = if window { "Janela" } else { "Tela" };
        let mut label = format!("{name} {}", self.serial);
        if let Some((w, h)) = grant.size {
            label.push_str(&format!("  ·  {w} × {h}"));
        }
        let card = Card {
            index: self.serial,
            loading: Preview::request(&grant).ok(),
            grant,
            label,
            texture: None,
        };
        if let Some(current) = self
            .cards
            .iter_mut()
            .find(|c| Some(c.index) == self.replace)
        {
            *current = card;
        } else {
            self.cards.push(card);
        }
        self.selected = Some(self.serial);
        self.message = None;
    }

    // Never silently fall back to another window after the selected one closes.
    fn poll(&mut self, ui: &Ui) {
        self.cards.retain(|c| !c.grant.closed());
        if self.selected.is_some() && self.selected().is_none() {
            self.selected = None;
            self.message = Some("A fonte foi fechada. Selecione outra para transmitir.".into());
        }
        for card in &mut self.cards {
            if let Some(job) = &mut card.loading {
                ui.ctx().request_repaint_after(Duration::from_millis(50));
                if let Some(pixels) = job.poll() {
                    card.loading = None;
                    if let Ok(pixels) = pixels {
                        let image = ColorImage::from_rgba_unmultiplied(Preview::SIZE, &pixels);
                        card.texture = Some(ui.ctx().load_texture(
                            "manga-portal",
                            image,
                            TextureOptions::LINEAR,
                        ));
                    }
                }
            }
        }
        if !self.cards.is_empty() {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
    }
}

impl Picker {
    fn portal_target(&self) -> Target {
        if self.tab == 0 {
            Target::Window { handle: 0, pid: 0 }
        } else {
            Target::Monitor { handle: 0 }
        }
    }

    pub(super) fn choose_source(&mut self, replace: bool, qa: bool) {
        if qa || self.linux.hidden || self.linux.choosing.is_some() || self.tab == 2 {
            return;
        }
        self.linux.replace = if replace { self.linux.selected } else { None };
        self.linux.message = None;
        match sources::Selection::start(self.portal_target(), self.cursor) {
            Ok(request) => self.linux.choosing = Some(request),
            Err(e) => self.linux.message = Some(e.to_string()),
        }
    }

    pub(super) fn awaiting_portal(&mut self, ui: &Ui, r: Rect) -> bool {
        let Some(request) = &mut self.linux.choosing else {
            return false;
        };
        if let Some(result) = request.poll() {
            self.linux.choosing = None;
            match result {
                Ok(grant) => self.linux.authorized(grant, self.tab == 0),
                Err(e) => self.linux.message = Some(e.to_string()),
            }
            ui.ctx().request_repaint();
            return false;
        }
        let center = r.center();
        glyph(ui, center - vec2(0., 64.), ic::MONITOR_ARROW_UP, 36., LILAC);
        middle(
            ui,
            center - vec2(0., 12.),
            "Escolha a fonte no seletor do sistema",
            BOLD,
            18.,
            FG,
        );
        middle(
            ui,
            center + vec2(0., 19.),
            "Confira a prévia no Manga antes de transmitir.",
            NORMAL,
            13.,
            SUB,
        );
        ui.ctx().request_repaint_after(Duration::from_millis(80));
        if button(
            ui,
            Rect::from_center_size(center + vec2(0., 72.), vec2(150., 40.)),
            "cancel-portal",
            "",
            "Cancelar",
            Btn::Soft,
        ) {
            self.linux.choosing = None;
        }
        true
    }

    pub(super) fn gallery(&mut self, ui: &mut Ui, r: Rect, _: Option<Host>, qa: bool) {
        let old = self.tab;
        segments(
            ui,
            rect(r.left(), r.top(), r.width().min(365.), CONTROL_HEIGHT),
            "source",
            &["Janelas", "Telas", "Vídeo de teste"],
            &[ic::APP_WINDOW, ic::MONITOR, ic::MONITOR_PLAY],
            &mut self.tab,
        );
        if old != self.tab {
            self.linux.clear();
            self.changed = Instant::now();
        }
        let body = r.with_min_y(r.top() + CONTROL_HEIGHT + SECTION_GAP);
        let (mut content, mut area) =
            page_content(ui, body, ("gallery", self.tab), Some(self.changed));
        self.target = None;
        if self.tab == 2 {
            self.target = Some(Target::Demo);
            gallery::demo(&mut content, area);
            return;
        }
        if self.linux.hidden {
            let c = area.center();
            glyph(ui, c - vec2(0., 64.), ic::EYE_SLASH, 34., LILAC);
            middle(
                ui,
                c - vec2(0., 23.),
                "Você está compartilhando a tela inteira",
                HEAVY,
                16.,
                FG,
            );
            middle(
                ui,
                c + vec2(0., 4.),
                "Outras pessoas poderão ver a lista e as prévias.",
                NORMAL,
                13.,
                SUB,
            );
            if button(
                ui,
                Rect::from_center_size(c + vec2(0., 55.), vec2(178., 39.)),
                "reveal",
                ic::EYE,
                "Ver prévias",
                Btn::Soft,
            ) {
                self.linux.hidden = false;
            }
            return;
        }
        self.linux.poll(ui);
        if let Some(message) = self.linux.message.as_deref() {
            let line = fit(ui, message, area.width() - 12., NORMAL, 12.5);
            label(&content, area.left_top() + vec2(4., 12.), &line, 12.5, GOLD);
            area.min.y += 31.;
        }
        if self.linux.cards.is_empty() {
            self.open_sources(&mut content, area, qa);
        } else {
            self.previews(&mut content, area, qa);
        }
        if self.linux.selected().is_some() {
            self.target = Some(self.portal_target());
        }
    }

    fn open_sources(&mut self, ui: &mut Ui, area: Rect, qa: bool) {
        let windows = self.tab == 0;
        if windows {
            let refresh = icon_btn(
                ui,
                square(area.right_top() + vec2(-16., 16.), 32.),
                "refresh",
                ic::ARROWS_CLOCKWISE,
                "Atualizar janelas",
                SUB,
            );
            self.linux.list(ui, qa, refresh);
        }
        if windows && !self.linux.titles.is_empty() {
            strong(
                ui,
                area.left_top() + vec2(0., 16.),
                "Janelas abertas",
                14.,
                FG,
            );
            label(
                ui,
                area.left_top() + vec2(0., 39.),
                "Confirme a janela no seletor do sistema para ver a prévia.",
                12.5,
                SUB,
            );
            let mut child =
                ui.new_child(UiBuilder::new().max_rect(area.with_min_y(area.top() + 60.)));
            let mut request = false;
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(&mut child, |ui| {
                    let width = ui.available_width() - 8.;
                    let columns = if width >= 520. { 2 } else { 1 };
                    let w = (width + 8.) / columns as f32;
                    let rows = self.linux.titles.len().div_ceil(columns);
                    let (grid, _) =
                        ui.allocate_exact_size(vec2(width, rows as f32 * 63. - 8.), Sense::hover());
                    for (i, title) in self.linux.titles.iter().enumerate() {
                        let r = rect(
                            grid.left() + (i % columns) as f32 * w,
                            grid.top() + (i / columns) as f32 * 63.,
                            w - 8.,
                            55.,
                        );
                        let a = action(ui, r, ("portal-window", i));
                        bg(
                            ui,
                            r,
                            9,
                            if a.hovered() || a.has_focus() {
                                SELECT
                            } else {
                                FIELD
                            },
                        );
                        glyph(
                            ui,
                            r.left_center() + vec2(24., 0.),
                            ic::APP_WINDOW,
                            21.,
                            LILAC,
                        );
                        strong(
                            ui,
                            r.left_center() + vec2(46., 0.),
                            &fit(ui, title, r.width() - 78., BOLD, 13.),
                            13.,
                            FG,
                        );
                        glyph(
                            ui,
                            r.right_center() - vec2(17., 0.),
                            ic::ARROW_UP_RIGHT,
                            15.,
                            SUB,
                        );
                        request |=
                            tip(a, &format!("{title}\nAbrir o seletor do sistema")).clicked();
                    }
                });
            if request {
                self.choose_source(false, qa);
            }
        } else {
            let c = area.center();
            let (icon, title, button_text) = if windows {
                (
                    ic::APP_WINDOW,
                    "Escolha uma janela no sistema",
                    "Escolher janela",
                )
            } else {
                (ic::MONITOR, "Escolha uma tela no sistema", "Escolher tela")
            };
            bg(ui, area.with_min_y(area.top() + 38.), 12, FIELD);
            glyph(ui, c - vec2(0., 56.), icon, 38., LILAC);
            middle(ui, c - vec2(0., 7.), title, HEAVY, 16., FG);
            middle(
                ui,
                c + vec2(0., 19.),
                "Confira a prévia aqui antes de transmitir.",
                NORMAL,
                13.,
                SUB,
            );
            if button(
                ui,
                Rect::from_center_size(c + vec2(0., 70.), vec2(183., 39.)),
                "portal-open",
                ic::PLUS,
                button_text,
                Btn::Soft,
            ) {
                self.choose_source(false, qa);
            }
        }
    }

    fn previews(&mut self, ui: &mut Ui, area: Rect, qa: bool) {
        let add = if self.tab == 0 {
            "Adicionar janela"
        } else {
            "Adicionar tela"
        };
        let can_replace = self.linux.selected.is_some();
        if button(
            ui,
            rect(area.left(), area.top(), 165., 35.),
            "add-source",
            ic::PLUS,
            add,
            Btn::Soft,
        ) {
            self.choose_source(false, qa);
        }
        if can_replace
            && button(
                ui,
                rect(area.left() + 174., area.top(), 108., 35.),
                "replace-source",
                ic::ARROWS_CLOCKWISE,
                "Trocar",
                Btn::Sub,
            )
        {
            self.choose_source(true, qa);
        }
        let area = area.with_min_y(area.top() + 47.);
        let mut child = ui.new_child(UiBuilder::new().max_rect(area));
        let mut remove = None;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let columns = if self.linux.cards.len() > 1 && area.width() >= 434. {
                    2
                } else {
                    1
                };
                let w = (area.width() - 8.) / columns as f32;
                let h = ((w - 22.) * 9. / 16. + 51.).min(area.height()).max(126.);
                let rows = self.linux.cards.len().div_ceil(columns);
                let (grid, _) = ui.allocate_exact_size(
                    vec2(area.width() - 10., rows as f32 * (h + 9.) - 9.),
                    Sense::hover(),
                );
                for (i, card) in self.linux.cards.iter().enumerate() {
                    let r = rect(
                        grid.left() + (i % columns) as f32 * w,
                        grid.top() + (i / columns) as f32 * (h + 9.),
                        w - 8.,
                        h,
                    );
                    let selected = self.linux.selected == Some(card.index);
                    let a = action(ui, r, ("authorize", card.index));
                    bg(ui, r, 10, if selected { SELECT } else { FIELD });
                    if selected || a.hovered() || a.has_focus() {
                        border(ui, r, 10, if selected { LILAC } else { SUB });
                    }
                    let view = r.shrink(7.).with_max_y(r.bottom() - 40.);
                    bg(ui, view, 6, BASE);
                    if let Some(texture) = &card.texture {
                        let size = vec2(16., 9.) * (view.width() / 16.).min(view.height() / 9.);
                        ui.painter().image(
                            texture.id(),
                            Rect::from_center_size(view.center(), size),
                            rect(0., 0., 1., 1.),
                            Color32::WHITE,
                        );
                    } else {
                        let msg = if card.loading.is_some() {
                            "Preparando prévia…"
                        } else {
                            "Prévia indisponível"
                        };
                        middle(ui, view.center(), msg, NORMAL, 13., SUB);
                    }
                    let x = r.left_bottom() + vec2(20., -20.);
                    glyph(
                        ui,
                        x,
                        if selected {
                            ic::CHECK_CIRCLE
                        } else {
                            ic::CIRCLE
                        },
                        18.,
                        if selected { LILAC } else { SUB },
                    );
                    strong(
                        ui,
                        x + vec2(18., 0.),
                        &fit(ui, &card.label, r.width() - 78., BOLD, 13.),
                        13.,
                        FG,
                    );
                    if icon_btn(
                        ui,
                        square(r.right_bottom() - vec2(19., 20.), 28.),
                        &format!("remove-source-{}", card.index),
                        ic::X,
                        "Fechar esta prévia",
                        SUB,
                    ) {
                        remove = Some(card.index);
                    } else if a.clicked() {
                        self.linux.selected = Some(card.index);
                        self.linux.message = None;
                    }
                }
            });
        if let Some(index) = remove {
            self.linux.cards.retain(|c| c.index != index);
            if self.linux.selected == Some(index) {
                self.linux.selected = None;
            }
        }
    }
}
