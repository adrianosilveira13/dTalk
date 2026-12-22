use super::*;
use chrono::{DateTime, Local};

fn stamp(at: u64) -> String {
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

impl Panel {
    pub(super) fn catalog(&mut self, ui: &mut Ui, r: Rect, v: &View) {
        if v.hub.files.is_empty() {
            if empty(
                ui,
                r,
                ic::FOLDER_OPEN,
                tr("Este hub ainda está vazio"),
                &interpolate(
                    "Disponibilize o primeiro arquivo para os membros de {}. O conteúdo fica no computador de quem compartilha.",
                    &[&v.info.name],
                ),
                tr("Escolher arquivo"),
            ) {
                self.choose();
            }
            return;
        }
        let x = r.left();
        let y = r.top();
        let sw = (r.width() * 0.46).min(396.);
        let search = rect(x, y, sw, 38.);
        let edit = input(
            ui,
            search,
            "hub-query",
            &mut self.query,
            tr("Buscar arquivo ou membro"),
            120,
        );
        if self.focus {
            edit.request_focus();
            self.focus = false;
        }
        let choice = rect(search.right() + 12., y, 193., 38.);
        ui.scope_builder(
            UiBuilder::new().id_salt("hub-filters").max_rect(choice),
            |ui| {
                ui.spacing_mut().interact_size.y = choice.height();
                #[cfg(debug_assertions)]
                qa::target("hub-filter", choice.center());
                ComboBox::from_id_salt("filter")
                    .width(choice.width())
                    .selected_text(RichText::new(self.filter.name()).font(font(NORMAL, 14.)))
                    .show_ui(ui, |ui| {
                        for mode in [Filter::All, Filter::Online, Filter::Offline, Filter::Mine] {
                            let o = ui.selectable_value(&mut self.filter, mode, mode.name());
                            #[cfg(debug_assertions)]
                            qa::target(
                                match mode {
                                    Filter::All => "hub-filter-all",
                                    Filter::Online => "hub-filter-on",
                                    Filter::Offline => "hub-filter-off",
                                    Filter::Mine => "hub-filter-mine",
                                },
                                o.rect.center(),
                            );
                            #[cfg(not(debug_assertions))]
                            let _ = o;
                        }
                    });
            },
        );
        let query = search_key(self.query.trim());
        let files: Vec<_> = v
            .hub
            .files
            .iter()
            .filter(|f| {
                let fits = match self.filter {
                    Filter::All => true,
                    Filter::Online => f.seeds() != 0,
                    Filter::Offline => f.seeds() == 0,
                    Filter::Mine => f.id.author == v.device,
                };
                fits && (query.is_empty()
                    || search_key(&f.name).contains(&query)
                    || search_key(author(v, f)).contains(&query)
                    || search_key(&f.author_name).contains(&query))
            })
            .collect();
        let count = moxim::i18n::count(files.len(), "{} arquivo", "{} arquivos");
        text(
            ui,
            pos2(r.right() - 5., y + 19.),
            Align2::RIGHT_CENTER,
            &count,
            NORMAL,
            13.,
            tones().sub,
        );
        let bar = rect(x, y + 53., r.width(), 36.);
        bg(ui, bar, 9, glass(tones().field, 138));
        let cols = Columns::new(bar);
        for (title, area, left) in [
            (tr("Arquivo"), cols.name, true),
            (tr("Tamanho"), cols.size, false),
            (tr("Situação"), cols.state, false),
        ] {
            let align = if left {
                Align2::LEFT_CENTER
            } else {
                Align2::CENTER_CENTER
            };
            text(
                ui,
                if left {
                    area.left_center() + vec2(4., 0.)
                } else {
                    area.center()
                },
                align,
                &fit(ui, title, area.width(), BOLD, 12.5),
                BOLD,
                12.5,
                tones().sub,
            );
        }
        for (title, symbol, color, area) in [
            ("Seeds", ic::ARROW_UP, GREEN, cols.seeds),
            ("Peers", ic::ARROW_DOWN, BLUE, cols.peers),
        ] {
            glyph(ui, area.center() - vec2(20., 0.), symbol, 14., color);
            middle(
                ui,
                area.center() + vec2(7., 0.),
                title,
                BOLD,
                12.,
                tones().sub,
            );
        }
        let footer = r.with_min_y(r.bottom() - 43.);
        let content = r
            .with_min_y(bar.bottom() + 3.)
            .with_max_y(footer.top() - 4.);
        if files.is_empty() {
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
                Rect::from_center_size(content.center() + vec2(0., 23.), vec2(175., 36.)),
                "hub-clear",
                ic::X,
                tr("Limpar filtros"),
                Btn::Soft,
            ) {
                self.query.clear();
                self.filter = Filter::All;
            }
        } else {
            let h = if content.height() >= 422. { 69. } else { 61. };
            let mut list = ui.new_child(UiBuilder::new().id_salt("hub-list").max_rect(content));
            list.shrink_clip_rect(content);
            list.spacing_mut().item_spacing.y = 0.;
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt("hub-catalog")
                .show_rows(&mut list, h, files.len(), |ui, rows| {
                    for i in rows {
                        let (row, _) =
                            ui.allocate_exact_size(vec2(content.width(), h), Sense::hover());
                        self.entry(ui, row, i, v, files[i]);
                    }
                });
        }
        line(ui, footer.left_top(), footer.right_top(), rim());
        glyph(
            ui,
            pos2(x + 12., footer.center().y + 2.),
            ic::USERS_THREE,
            21.,
            accent_ink(),
        );
        let info =
            tr("Seeds têm o arquivo completo. Peers baixam e podem enviar as partes que já têm.");
        caption(
            ui,
            footer.with_min_x(x + 32.).translate(vec2(0., 2.)),
            info,
            13.,
            tones().sub,
        );
    }

    fn entry(&mut self, ui: &Ui, r: Rect, index: usize, v: &View, f: &File) {
        let cols = Columns::new(r);
        let own = v.device == f.id.author;
        let item = action(ui, cols.name, format!("hub-detail-{index}"));
        item.widget_info(|| WidgetInfo::labeled(Role::Button, true, &f.name));
        if item.hovered() || item.has_focus() {
            bg(ui, r.shrink2(vec2(0., 2.)), 10, glass(tones().over, 94));
        }
        file_row(
            ui,
            cols.name,
            &f.name,
            &format!("{}  ·  {}", author(v, f), stamp(f.published_ms)),
        );
        if tip(item, &f.name).clicked() {
            self.sources(f);
        }
        middle(
            ui,
            cols.size.center(),
            &size(f.size),
            NORMAL,
            13.,
            tones().fg,
        );
        for (key, area, count, color) in [
            ("seeds", cols.seeds, f.seeds(), GREEN),
            ("peers", cols.peers, f.peers(), BLUE),
        ] {
            let response = action(ui, area, format!("hub-{key}-{index}"));
            response.widget_info(|| {
                WidgetInfo::labeled(Role::Button, true, format!("{count} {key} · {}", f.name))
            });
            if response.hovered() || response.has_focus() {
                bg(ui, area.shrink2(vec2(4., 12.)), 8, accent_surface());
            }
            middle(
                ui,
                area.center(),
                &count.to_string(),
                BOLD,
                15.,
                if count > 0 { color } else { tones().sub },
            );
            if tip(response, tr("Detalhes do arquivo")).clicked() {
                self.sources(f);
            }
        }
        let (label, c) = match f.download.as_ref().map(|d| d.status) {
            Some(Status::Complete) => (tr("Baixado"), GREEN),
            Some(s) => status(s),
            None if f.seeding => (tr("Enviando"), GREEN),
            None if f.seeds() > 0 => (tr("Disponível"), GREEN),
            None if f.available => (tr("Via peers"), BLUE),
            None => (tr("Sem seed"), GOLD),
        };
        tag(ui, cols.state, label, c);
        let (cta, ico) = if own {
            (tr("Gerenciar"), ic::GEAR)
        } else if f.download.is_some() {
            (tr("Ver na fila"), ic::LIST_BULLETS)
        } else if f.available {
            (tr("Baixar"), ic::DOWNLOAD_SIMPLE)
        } else {
            (tr("Detalhes"), ic::INFO)
        };
        let action = Rect::from_center_size(cols.action.center(), vec2(cols.action.width(), 34.));
        if button(
            ui,
            action,
            &format!("hub-action-{index}"),
            ico,
            cta,
            Btn::Sub,
        ) {
            if own {
                self.tab = Tab::Mine;
            } else if f.download.is_some() {
                self.track(f.id);
            } else if f.available {
                self.download(f);
            } else {
                self.sources(f);
            }
        }
        line(
            ui,
            r.left_bottom(),
            r.right_bottom(),
            glass(tones().line, 118),
        );
    }
}
