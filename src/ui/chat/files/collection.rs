use super::*;
use local::stickers as import;
use peers::chat::album::{Album, Change, Item};

struct Tile {
    item: Item,
    key: [u8; 32],
    picture: Picture,
}
impl Tile {
    fn new(ctx: &Context, item: Item, pixels: local::Preview) -> Self {
        Self {
            key: item.key(),
            item,
            picture: Picture::new(ctx, pixels),
        }
    }
    fn draw(&mut self, ui: &Ui, r: Rect, playing: bool) {
        self.picture.playing = playing
            && self.picture.frames.frames.len() > 1
            && ui.ctx().global_style().animation_time > 0.;
        self.picture.tick(ui.ctx());
        let size = super::cards::picture_size(&self.picture, r.width(), r.height());
        let dest = Rect::from_center_size(r.center(), size);
        art(ui, &self.picture.image, dest, 5, full_uv());
    }
}
enum Work {
    List(Vec<(Item, Option<local::Preview>)>),
    Preview(Item, local::Preview),
    Cancel,
}

#[derive(Default)]
pub(in crate::ui) struct Collection {
    entries: Vec<Tile>,
    query: String,
    tab: usize,
    edit: Option<Tile>,
    remove: Option<usize>,
    worker: Option<JoinHandle<Result<Work>>>,
    writing: bool,
    loaded: bool,
    focus: bool,
    error: Option<&'static str>,
}
impl Drop for Collection {
    fn drop(&mut self) {
        // Never detach a mutation while the server is being forgotten.
        if self.writing
            && let Some(worker) = self.worker.take()
        {
            let _ = worker.join();
        }
    }
}

impl App {
    pub(in crate::ui) fn open_stickers(&mut self, ctx: &Context) {
        self.open_collection(ctx, 0);
    }
    pub(in crate::ui) fn open_collection(&mut self, ctx: &Context, tab: usize) {
        let mut collection = Collection::default();
        collection.tab = tab;
        collection.focus = true;
        if let Some(archive) = &self.archive {
            collection.update(ctx, archive.album(), Change::Read);
        }
        self.chat_panel(Panel::Collection(Box::new(collection)));
    }
}

impl Collection {
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn observation(&self) -> (usize, usize, bool, bool) {
        (
            self.entries.len(),
            self.entries.iter().filter(|t| t.item.favorite).count(),
            self.edit.is_some(),
            self.worker.is_none(),
        )
    }

    fn run(
        &mut self,
        ctx: &Context,
        writing: bool,
        work: impl FnOnce() -> Result<Work> + Send + 'static,
    ) {
        let wake = ctx.clone();
        self.writing = writing;
        self.error = None;
        self.worker = Some(std::thread::spawn(move || {
            let result = work();
            wake.request_repaint();
            result
        }));
    }
    fn update(&mut self, ctx: &Context, album: Album, change: Change) {
        let known = self.entries.iter().map(|t| t.key).collect::<Vec<_>>();
        self.run(ctx, !matches!(change, Change::Read), move || {
            let items = album.apply(change)?;
            let mut tiles = vec![];
            for item in items {
                let pixels = if known.contains(&item.key()) {
                    None
                } else {
                    Some(import::thumbnail(&item)?)
                };
                tiles.push((item, pixels));
            }
            tiles.sort_by_key(|(item, _)| !item.favorite);
            Ok(Work::List(tiles))
        });
    }
    fn prepare(
        &mut self,
        ctx: &Context,
        source: impl FnOnce() -> Result<Option<File>> + Send + 'static,
    ) {
        self.run(ctx, false, move || {
            let Some(file) = source()? else {
                return Ok(Work::Cancel);
            };
            let item = import::import(file)?;
            let pixels = import::thumbnail(&item)?;
            Ok(Work::Preview(item, pixels))
        });
    }
    fn poll(&mut self, ctx: &Context) {
        let Some(worker) = self.worker.as_ref() else {
            return;
        };
        if !worker.is_finished() {
            ctx.request_repaint_after(Duration::from_millis(55));
            return;
        }
        let writing = std::mem::take(&mut self.writing);
        let result = self.worker.take().unwrap().join().ok().and_then(Result::ok);
        match result {
            Some(Work::List(items)) => {
                let mut old = std::mem::take(&mut self.entries);
                for (item, pixels) in items {
                    if let Some(pixels) = pixels {
                        self.entries.push(Tile::new(ctx, item, pixels));
                    } else if let Some(index) = old.iter().position(|t| t.key == item.key()) {
                        let mut tile = old.swap_remove(index);
                        tile.item = item;
                        self.entries.push(tile);
                    }
                }
                self.loaded = true;
                self.remove = None;
                self.edit = None;
            }
            Some(Work::Preview(item, pixels)) => {
                self.edit = Some(Tile::new(ctx, item, pixels));
                self.focus = true;
            }
            Some(Work::Cancel) => {}
            None => {
                self.error = Some(if writing || !self.loaded {
                    tr("Confira o armazenamento e o limite de 48 itens ou 16 MiB.")
                } else {
                    tr("Use PNG, JPEG, WebP ou um GIF curto de até 96 quadros.")
                })
            }
        }
    }
    fn edit_item(&mut self, ui: &mut Ui, r: Rect, album: Album) {
        let Some(tile) = self.edit.as_mut() else {
            return;
        };
        let preview = rect(r.left(), r.top() + 56., r.width(), 145.);
        bg(ui, preview, 13, tones().base);
        tile.draw(ui, preview, true);
        let x = r.left() + 22.;
        let w = r.width() - 44.;
        let y = preview.bottom() + 28.;
        strong(
            ui,
            pos2(x, y),
            tr("Nome para a busca neste dispositivo"),
            14.,
            tones().fg,
        );
        let field = input(
            ui,
            rect(x, y + 17., w, 38.),
            "sticker-name",
            &mut tile.item.name,
            tr("Nome"),
            42,
        );
        if std::mem::take(&mut self.focus) {
            field.request_focus();
        }
        paragraph(
            ui,
            rect(x, y + 65., w, 56.),
            tr("A coleção fica neste dispositivo. Escolha um item para anexá-lo ao rascunho."),
            13.,
            tones().muted,
        );
        let w = (w - 10.) / 2.;
        let top = r.bottom() - 87.;
        if button(
            ui,
            rect(x, top, w, 39.),
            "sticker-cancel",
            ic::X,
            tr("Cancelar"),
            Btn::Sub,
        ) {
            self.edit = None;
            return;
        }
        if button(
            ui,
            rect(x + w + 10., top, w, 39.),
            "sticker-save",
            ic::CHECK,
            tr("Adicionar"),
            Btn::Main,
        ) || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
        {
            let mut item = tile.item.clone();
            item.name = item.name.trim().to_owned();
            if item.name.is_empty() {
                self.focus = true;
                return;
            }
            self.query.clear();
            self.tab = if item.animated { 2 } else { 1 };
            self.update(ui.ctx(), album, Change::Add(item));
        }
    }
    fn confirm_removal(&mut self, ui: &Ui, r: Rect, album: Album, index: usize) {
        let Some(tile) = self.entries.get_mut(index) else {
            self.remove = None;
            return;
        };
        let b = rect(r.left(), r.top() + 78., r.width(), 150.);
        bg(ui, b, 11, tones().field);
        tile.draw(ui, b, false);
        middle(
            ui,
            b.center_bottom() + vec2(0., 28.),
            &fit(ui, &tile.item.name, r.width() - 26., BOLD, 16.),
            BOLD,
            16.,
            tones().fg,
        );
        paragraph(
            ui,
            rect(r.left() + 28., b.bottom() + 52., r.width() - 56., 62.),
            tr("Remover da coleção? As mensagens que você já enviou vão continuar nas conversas."),
            14.,
            tones().sub,
        );
        let w = (r.width() - 58.) / 2.;
        let x = r.left() + 24.;
        let y = r.bottom() - 89.;
        if button(
            ui,
            rect(x, y, w, 38.),
            "sticker-keep",
            ic::X,
            tr("Cancelar"),
            Btn::Sub,
        ) {
            self.remove = None;
        }
        if button(
            ui,
            rect(x + w + 10., y, w, 38.),
            "sticker-delete",
            ic::TRASH,
            tr("Excluir"),
            Btn::Danger,
        ) {
            let key = tile.key;
            self.update(ui.ctx(), album, Change::Remove(key));
        }
    }

    pub(in crate::ui::chat) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) -> bool {
        self.poll(ui.ctx());
        let busy = self.worker.is_some();
        let album = app.archive.as_ref().map(peers::chat::Archive::album);
        let status = if busy {
            tr("Carregando…")
        } else if let Some(e) = self.error {
            e
        } else if self.edit.is_none() && self.remove.is_none() {
            tr("Cole ou arraste uma imagem para adicionar à coleção.")
        } else {
            ""
        };
        let status_pos = pos2(r.left() + 6., r.bottom() - 15.);
        label(
            ui,
            status_pos,
            &fit(ui, status, r.width() - 65., NORMAL, 12.),
            12.,
            if self.error.is_some() {
                CORAL
            } else {
                tones().muted
            },
        );
        if self.writing {
            ui.disable();
        }
        if let Some(album) = album.clone() {
            if self.edit.is_some() {
                self.edit_item(ui, r, album);
                return false;
            }
            if let Some(index) = self.remove {
                self.confirm_removal(ui, r, album, index);
                return false;
            }
        }
        text(
            ui,
            pos2(r.right() - 5., status_pos.y),
            Align2::RIGHT_CENTER,
            &format!("{} / 48", self.entries.len()),
            BOLD,
            12.,
            tones().sub,
        );
        let y = r.top() + 48.;
        let field = input(
            ui,
            rect(r.left(), y, r.width() - 128., 35.),
            "sticker-search",
            &mut self.query,
            tr("Buscar na coleção"),
            42,
        );
        if std::mem::take(&mut self.focus) {
            field.request_focus();
        }
        if album.is_some() && self.loaded && !busy {
            if button(
                ui,
                rect(r.right() - 119., y, 119., 35.),
                "sticker-import",
                ic::PLUS,
                tr("Adicionar"),
                Btn::Soft,
            ) {
                self.prepare(ui.ctx(), || {
                    peers::choose_attachment()?
                        .map(|p| local::input(&p))
                        .transpose()
                });
            } else if let Some(path) =
                ui.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned()))
            {
                self.prepare(ui.ctx(), move || Ok(Some(local::input(&path)?)));
            } else if let Some(image) = pasted_image(ui.ctx()) {
                self.prepare(ui.ctx(), move || Ok(Some(from_paste(image)?)));
            }
        }
        let previous = self.tab;
        crate::ui::dialogs::tabs(
            ui,
            rect(r.left(), y + 43., r.width(), 39.),
            "sticker-tabs",
            &["Manga", tr("Minhas figurinhas"), "GIFs"],
            &mut self.tab,
        );
        if previous != self.tab {
            self.query.clear();
        }
        let q = model::folded(self.query.trim());
        let mut results = Vec::new();
        let count = stickers::CODES.len();
        if self.tab == 0 || !q.is_empty() {
            for (i, code) in stickers::CODES.iter().enumerate() {
                let name = stickers::name(i);
                if q.is_empty() || code.contains(&q) || model::folded(name).contains(&q) {
                    results.push(i);
                }
            }
        }
        for (i, e) in self.entries.iter().enumerate() {
            if if q.is_empty() {
                self.tab == if e.item.animated { 2 } else { 1 }
            } else {
                model::folded(&e.item.name).contains(&q)
            } {
                results.push(count + i);
            }
        }
        let list = r.with_min_y(y + 91.).with_max_y(r.bottom() - 35.);
        if results.is_empty() {
            glyph(
                ui,
                list.center() - vec2(0., 26.),
                if self.tab == 2 { ic::GIF } else { ic::STICKER },
                38.,
                accent_ink(),
            );
            let msg = if q.is_empty() {
                tr("Adicione sua primeira imagem")
            } else {
                tr("Nenhum resultado")
            };
            middle(
                ui,
                list.center() + vec2(0., 17.),
                msg,
                BOLD,
                14.,
                tones().sub,
            );
            return false;
        }
        let mut pick = None;
        let mut change = None;
        if (field.has_focus() || field.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter)) {
            pick = results.first().copied();
        }
        let mut child = ui.new_child(UiBuilder::new().max_rect(list).id_salt("sticker-grid"));
        child.shrink_clip_rect(list);
        let mut scroll = ScrollArea::vertical().id_salt("sticker-scroll");
        if field.changed() || previous != self.tab {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        scroll.show(&mut child, |ui| {
            let w = (list.width() - 10.) / 4.;
            for row in results.chunks(4) {
                let (line, _) =
                    ui.allocate_exact_size(vec2(list.width() - 10., 130.), Sense::hover());
                if !ui.is_rect_visible(line) {
                    continue;
                }
                for (col, &index) in row.iter().enumerate() {
                    let b = rect(
                        line.left() + col as f32 * w + 3.,
                        line.top() + 3.,
                        w - 6.,
                        line.height() - 6.,
                    );
                    let custom = index >= count;
                    let tile = if custom {
                        b.with_max_y(b.bottom() - 26.)
                    } else {
                        b
                    };
                    let h = action(ui, tile, ("sticker", index));
                    #[cfg(debug_assertions)]
                    qa::target(format!("sticker-pick-{index}"), tile.center());
                    let hot = h.hovered() || h.has_focus();
                    bg(
                        ui,
                        b,
                        10,
                        if hot { accent_surface() } else { tones().field },
                    );
                    if hot {
                        border(ui, b, 10, accent());
                    }
                    let area = tile.shrink(4.).with_max_y(tile.bottom() - 25.);
                    let name = if custom {
                        let n = index - count;
                        let entry = &mut self.entries[n];
                        entry.draw(ui, area, hot);
                        let bottom = pos2(b.center().x, b.bottom() - 14.);
                        let star = entry.item.favorite;
                        if !busy
                            && icon_btn(
                                ui,
                                square(bottom - vec2(18., 0.), 27.),
                                &format!("sticker-star-{n}"),
                                ic::STAR,
                                if star {
                                    tr("Remover dos favoritos")
                                } else {
                                    tr("Adicionar aos favoritos")
                                },
                                if star { GOLD } else { tones().sub },
                            )
                        {
                            change = Some(Change::Star(entry.key));
                        }
                        if !busy
                            && icon_btn(
                                ui,
                                square(bottom + vec2(18., 0.), 27.),
                                &format!("sticker-remove-{n}"),
                                ic::TRASH,
                                tr("Remover da coleção"),
                                tones().muted,
                            )
                        {
                            self.remove = Some(n);
                        }
                        entry.item.name.as_str()
                    } else {
                        stickers::draw(
                            ui,
                            square(area.center(), area.width().min(area.height())),
                            index,
                        );
                        stickers::name(index)
                    };
                    middle(
                        ui,
                        tile.center_bottom() - vec2(0., 13.),
                        &fit(ui, name, tile.width() - 8., BOLD, 12.),
                        BOLD,
                        12.,
                        tones().sub,
                    );
                    h.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
                    if tip(h, name).clicked() {
                        pick = Some(index);
                    }
                }
            }
        });
        if let (Some(change), Some(album)) = (change, album) {
            self.update(ui.ctx(), album, change);
        }
        if let Some(i) = pick {
            if i < count {
                app.select_sticker(Some(i));
            } else {
                let item = self.entries[i - count].item.clone();
                app.accept_file(ui.ctx(), 1, move || Ok(Some(vec![item.attachment()?])));
            }
            return true;
        }
        false
    }
}
