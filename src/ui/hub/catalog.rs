use super::*;
use chrono::{DateTime, Local};

pub(super) fn stamp(at: u64) -> String {
    let Some(time) = DateTime::from_timestamp_millis(at.try_into().unwrap_or(-1)) else {
        return String::new();
    };
    let local = time.with_timezone(&Local);
    if local.date_naive() == Local::now().date_naive() {
        format!("{} {}", tr("Hoje"), local.format("%H:%M"))
    } else {
        local
            .format(if moxim::i18n::language() == 1 {
                "%m/%d/%Y"
            } else {
                "%d/%m/%Y"
            })
            .to_string()
    }
}

struct Columns {
    name: Rect,
    size: Rect,
    seeds: Rect,
    peers: Rect,
    state: Rect,
    action: Rect,
}
impl Columns {
    fn new(r: Rect) -> Self {
        let narrow = r.width() < 790.;
        let x = r.left() + 8.;
        let y = r.top();
        let h = r.height();
        let w = if narrow { 94. } else { 114. };
        let action = rect(r.right() - w - 7., y, w, h);
        let w = if narrow { 101. } else { 132. };
        let state = rect(action.left() - w - 4., y, w, h);
        let w = if narrow { 57. } else { 77. };
        let peers = rect(state.left() - w, y, w, h);
        let seeds = rect(peers.left() - w, y, w, h);
        let w = if narrow { 76. } else { 94. };
        let size = rect(seeds.left() - w, y, w, h);
        let name = rect(x, y, size.left() - x - 10., h);
        Self {
            name,
            size,
            seeds,
            peers,
            state,
            action,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Order {
    #[default]
    Recent,
    Seeds,
    Size,
}
impl Order {
    fn name(self) -> &'static str {
        match self {
            Self::Recent => tr("Recentes"),
            Self::Seeds => tr("Mais seeds"),
            Self::Size => tr("Maiores"),
        }
    }
}

impl Panel {
    pub(super) fn clear_filters(&mut self) {
        self.query.clear();
        self.filter = Filter::All;
        self.category = None;
        self.favorites = false;
    }

    fn matches(&self, v: &View, p: &Publication, query: &str) -> bool {
        let status = match self.filter {
            Filter::All => true,
            Filter::Online => p.complete(),
            Filter::Offline => !p.complete(),
            Filter::WithSeeds => p.seeds() > 0,
            Filter::WithoutSeeds => p.seeds() == 0,
            Filter::Mine => p.id.author == v.device,
        };
        let category = p.details.as_ref().map_or(Category::Other, |m| m.category);
        status
            && (!self.favorites || p.favorite)
            && self.category.is_none_or(|c| c == category)
            && (query.is_empty()
                || search_key(&p.title).contains(query)
                || search_key(&p.author_name).contains(query)
                || search_key(publication_author(v, p)).contains(query)
                || search_key(category_name(category)).contains(query)
                || p.details.as_ref().is_some_and(|m| {
                    search_key(&m.description).contains(query)
                        || search_key(&m.tags).contains(query)
                })
                || p.files(&v.hub)
                    .iter()
                    .any(|f| search_key(&f.name).contains(query)))
    }

    pub(super) fn catalog(&mut self, ui: &mut Ui, r: Rect, v: &View, ctrl: &Controller) {
        if v.hub.catalog.is_empty() {
            if empty(
                ui,
                r,
                ic::FOLDERS,
                if self.is_private() {
                    tr("Ainda não há arquivos privados")
                } else {
                    tr("Este hub ainda está vazio")
                },
                &interpolate(
                    if self.is_private() {
                        "Envie arquivos ou pastas apenas para {}."
                    } else {
                        "Publique uma pasta ou arquivos para os membros de {}."
                    },
                    &[&v.info.name],
                ),
                if self.is_private() {
                    tr("Enviar arquivos")
                } else {
                    tr("Nova publicação")
                },
            ) {
                self.new_draft(v);
            }
            return;
        }
        let (x, y) = (r.left(), r.top());
        let compact = r.width() < 750.;
        let cw = if compact {
            (r.width() - 16.) / 3.
        } else {
            (r.width() * 0.17).min(175.)
        };
        let sw = if compact {
            r.width() - 48.
        } else {
            r.width() - 72. - 3. * cw
        };
        let search = rect(x, y, sw, 38.);
        let edit = input(
            ui,
            search,
            "hub-query",
            &mut self.query,
            tr("Título, descrição, arquivo ou autor"),
            120,
        );
        if self.focus {
            edit.request_focus();
            self.focus = false;
        }
        let fx = if compact { x } else { search.right() + 8. };
        let fy = if compact { y + 45. } else { y };
        combo(
            ui,
            rect(fx, fy, cw, 38.),
            "hub-filter",
            &mut self.filter,
            [
                Filter::All,
                Filter::Online,
                Filter::Offline,
                Filter::Mine,
                Filter::WithSeeds,
                Filter::WithoutSeeds,
            ],
            Filter::name,
        );
        combo(
            ui,
            rect(fx + cw + 8., fy, cw, 38.),
            "hub-category",
            &mut self.category,
            std::iter::once(None).chain(CATEGORIES.map(Some)),
            |c| c.map_or_else(|| tr("Categorias"), category_name),
        );
        combo(
            ui,
            rect(fx + 2. * (cw + 8.), fy, cw, 38.),
            "hub-sort",
            &mut self.order,
            [Order::Recent, Order::Seeds, Order::Size],
            Order::name,
        );
        let fav = rect(r.right() - 39., y, 39., 38.);
        if self.favorites {
            bg(ui, fav, 9, GOLD.gamma_multiply(0.15));
        }
        if icon_btn(
            ui,
            fav,
            "hub-only-favorites",
            ic::STAR,
            if self.favorites {
                tr("Mostrar todos")
            } else {
                tr("Só favoritos")
            },
            if self.favorites { GOLD } else { tones().sub },
        ) {
            self.favorites = !self.favorites;
        }
        let query = search_key(self.query.trim());
        let mut list: Vec<_> = v
            .hub
            .catalog
            .iter()
            .filter(|p| self.matches(v, p, &query))
            .collect();
        match self.order {
            Order::Seeds => list.sort_by_key(|p| std::cmp::Reverse(p.seeds())),
            Order::Size => list.sort_by_key(|p| std::cmp::Reverse(p.size)),
            Order::Recent => (),
        }
        let bar = rect(x, fy + 50., r.width(), 34.);
        bg(ui, bar, 9, glass(tones().field, 138));
        let c = Columns::new(bar);
        let heading = format!("{}  ·  {}", tr("Publicações"), list.len());
        strong(
            ui,
            c.name.left_center() + vec2(3., 0.),
            &fit(ui, &heading, c.name.width() - 3., BOLD, 12.5),
            12.5,
            tones().sub,
        );
        for (text, area, color) in [
            (tr("Tamanho"), c.size, tones().sub),
            ("↑ Seeds", c.seeds, GREEN),
            ("↓ Peers", c.peers, BLUE),
            (tr("Disponíveis"), c.state, tones().sub),
        ] {
            middle(
                ui,
                area.center(),
                &fit(ui, text, area.width() - 2., BOLD, 12.5),
                BOLD,
                12.5,
                color,
            );
        }
        let footer = r.with_min_y(r.bottom() - 36.);
        let content = r
            .with_min_y(bar.bottom() + 4.)
            .with_max_y(footer.top() - 5.);
        if list.is_empty() {
            middle(
                ui,
                content.center() - vec2(0., 20.),
                tr("Nenhum arquivo encontrado."),
                BOLD,
                15.,
                tones().sub,
            );
            if button(
                ui,
                Rect::from_center_size(content.center() + vec2(0., 23.), vec2(180., 36.)),
                "hub-clear",
                ic::X,
                tr("Limpar filtros"),
                Btn::Soft,
            ) {
                self.clear_filters();
            }
        } else {
            rows(
                ui,
                content,
                "hub-catalog",
                if compact { 76. } else { 72. },
                list.len(),
                |ui, row, i| self.entry(ui, row, i, v, ctrl, list[i]),
            );
        }
        line(ui, footer.left_top(), footer.right_top(), rim());
        glyph(
            ui,
            pos2(x + 12., footer.center().y + 2.),
            ic::USERS_THREE,
            20.,
            accent_ink(),
        );
        caption(
            ui,
            footer.with_min_x(x + 32.).translate(vec2(0., 2.)),
            tr("Seeds oferecem tudo. Peers podem completar um pacote juntos."),
            13.,
            tones().sub,
        );
    }

    fn entry(
        &mut self,
        ui: &Ui,
        r: Rect,
        index: usize,
        v: &View,
        ctrl: &Controller,
        p: &Publication,
    ) {
        let c = Columns::new(r);
        let own = v.device == p.id.author;
        let files = p.files(&v.hub);
        let single = p.details.is_none().then(|| &files[0]);
        let active = files.iter().any(|f| f.download.is_some());
        let y = r.center().y;
        let x = c.name.left();
        let mark = square(pos2(x + 10., y), 27.);
        if icon_btn(
            ui,
            mark,
            &format!("hub-favorite-{index}"),
            if p.favorite {
                egui_phosphor::fill::STAR
            } else {
                ic::STAR
            },
            if p.favorite {
                tr("Remover dos favoritos")
            } else {
                tr("Adicionar aos favoritos")
            },
            if p.favorite { GOLD } else { tones().muted },
        ) {
            self.send(
                ctrl,
                Request::Favorite {
                    id: p.id,
                    enabled: !p.favorite,
                },
                Tab::Files,
                None,
            );
        }
        let body = c.name.with_min_x(x + 28.);
        let hit = action(ui, body, format!("hub-detail-{index}"));
        let category = p
            .details
            .as_ref()
            .map_or_else(|| tr("Arquivo avulso"), |d| category_name(d.category));
        let by = format!("{}  ·  {}", publication_author(v, p), stamp(p.published_ms));
        let metadata = format!("{}  ·  {}", category, file_count(p.count()));
        hit.widget_info(|| {
            WidgetInfo::labeled(
                Role::Button,
                true,
                format!("{} · {by} · {metadata} · {}", p.title, size(p.size)),
            )
        });
        if hit.hovered() || hit.has_focus() {
            bg(ui, body.shrink2(vec2(0., 2.)), 10, glass(tones().over, 94));
        }
        let mut left = body.left();
        if body.width() > 245. {
            let icon = square(pos2(left + 20., y), 40.);
            if single.is_some() {
                file_icon(ui, icon, &p.title);
            } else {
                let (symbol, color) = category_style(p.details.as_ref().unwrap().category);
                bg(ui, icon, 11, color.gamma_multiply(0.11));
                glyph(ui, icon.center(), symbol, 25., color);
            }
            left += 51.;
        }
        let w = (body.right() - left).max(1.);
        strong(
            ui,
            pos2(left, y - 17.),
            &fit(ui, &p.title, w, BOLD, 14.5),
            14.5,
            tones().fg,
        );
        caption(ui, rect(left, y - 7., w, 17.), &by, 12., tones().sub);
        caption(
            ui,
            rect(left, y + 10., w, 18.),
            &metadata,
            12.,
            accent_ink(),
        );
        if tip(hit, &format!("{}\n{by}\n{metadata}", p.title)).clicked() {
            self.open_publication(p, false);
        }
        middle(
            ui,
            c.size.center(),
            &fit(ui, &size(p.size), c.size.width(), NORMAL, 13.),
            NORMAL,
            13.,
            tones().fg,
        );
        for (key, area, count, color) in [
            ("seeds", c.seeds, p.seeds(), GREEN),
            ("peers", c.peers, p.peers(), BLUE),
        ] {
            let a = action(ui, area, format!("hub-{key}-{index}"));
            a.widget_info(|| {
                let (seeds, peers) = source_counts(p.seeds(), p.peers());
                let summary = if key == "seeds" { seeds } else { peers };
                WidgetInfo::labeled(Role::Button, true, format!("{summary} · {}", p.title))
            });
            if a.hovered() || a.has_focus() {
                bg(ui, area.shrink2(vec2(4., 14.)), 8, accent_surface());
            }
            middle(
                ui,
                area.center(),
                &count.to_string(),
                BOLD,
                15.,
                if count > 0 { color } else { tones().sub },
            );
            if tip(a, tr("Fontes")).clicked() {
                self.open_publication(p, true);
            }
        }
        let color = if !p.complete() {
            GOLD
        } else if p.seeds() == 0 {
            BLUE
        } else {
            GREEN
        };
        let coverage = format!("{} / {}", p.available, p.count());
        tag(ui, c.state, &coverage, color);
        let (label, ico) = if own {
            (tr("Gerenciar"), ic::GEAR)
        } else if active {
            (tr("Ver na fila"), ic::LIST_BULLETS)
        } else if single.is_none() {
            (tr("Escolher"), ic::DOWNLOAD_SIMPLE)
        } else if p.complete() {
            (tr("Baixar"), ic::DOWNLOAD_SIMPLE)
        } else {
            (tr("Detalhes"), ic::INFO)
        };
        if button(
            ui,
            Rect::from_center_size(c.action.center(), vec2(c.action.width(), 34.)),
            &format!("hub-action-{index}"),
            ico,
            label,
            Btn::Sub,
        ) {
            if own {
                self.tab = Tab::Mine;
                self.selected = Some(p.id);
            } else if active {
                self.track(p.id);
            } else if let Some(f) = single {
                if f.available {
                    self.download(f);
                } else {
                    self.sources(f);
                }
            } else {
                self.choose_package(p, files);
            }
        }
        describe_row(ui, index, &["hub-favorite", "hub-action"], &p.title);
        line(
            ui,
            r.left_bottom(),
            r.right_bottom(),
            glass(tones().line, 118),
        );
    }
}

fn category_style(category: Category) -> (&'static str, Color32) {
    match category {
        Category::Video => (ic::FILM_STRIP, BLUE),
        Category::Games => (ic::GAME_CONTROLLER, GOLD),
        Category::Audio => (ic::MUSIC_NOTES, GREEN),
        Category::Documents => (ic::FILES, CORAL),
        Category::Other => (ic::PACKAGE, accent_ink()),
    }
}
