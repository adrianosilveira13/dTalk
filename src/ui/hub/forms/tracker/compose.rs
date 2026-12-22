use super::*;

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Step {
    #[default]
    Metadata,
    Contents,
    Review,
}

pub(super) struct Draft {
    server: PublicKey,
    device: PublicKey,
    audience: Option<peer_rooms::hub::Audience>,
    editing: Option<FileId>,
    step: Step,
    details: Details,
    picker: Picker<Batch>,
    batch: Batch,
    tree: Tree,
}

impl Draft {
    // Snapshot the server and the full recipient keys *before* the async
    // picker starts. A changed tab or user name cannot retarget the files.
    pub(super) fn new(v: &View, panel: &Panel) -> Self {
        Self {
            server: v.info.server,
            device: v.device,
            audience: panel.conversation.as_ref().map(|c| c.audience.clone()),
            editing: None,
            step: Step::Metadata,
            details: Details::default(),
            picker: Picker::default(),
            batch: Batch::default(),
            tree: Tree::default(),
        }
    }
    pub(super) fn start(&mut self, panel: &Panel, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            self.add(panel, false);
        } else {
            self.picker.start(move || Ok(Some(Batch::inspect(&paths)?)));
        }
    }
    pub fn edit(v: &View, panel: &Panel, id: FileId, details: Details) -> Self {
        Self {
            editing: Some(id),
            details,
            ..Self::new(v, panel)
        }
    }
    #[cfg(debug_assertions)]
    pub(super) fn count(&self) -> usize {
        self.tree.totals().count
    }
    pub fn frame(&self) -> (&'static str, &'static str, f32, f32) {
        if self.editing.is_some() {
            return ("pkg-edit", tr("Editar detalhes"), 620., 437.);
        }
        match self.step {
            Step::Metadata => (
                "pkg-create",
                if self.audience.is_some() {
                    tr("Enviar arquivos no privado")
                } else {
                    tr("Nova publicação")
                },
                640.,
                517.,
            ),
            Step::Contents if self.audience.is_some() => {
                ("pkg-content", tr("Arquivos do envio privado"), 670., 550.)
            }
            Step::Review if self.audience.is_some() => {
                ("pkg-review", tr("Revisar envio privado"), 670., 532.)
            }
            Step::Contents => ("pkg-content", tr("Conteúdo da publicação"), 670., 550.),
            Step::Review => ("pkg-review", tr("Revisar publicação"), 670., 532.),
        }
    }

    fn details(&self) -> Details {
        Details {
            title: self.details.title.trim().into(),
            description: self.details.description.trim().into(),
            category: self.details.category,
            tags: self.details.tags.trim().into(),
        }
    }

    fn add(&mut self, _panel: &Panel, folders: bool) {
        #[cfg(debug_assertions)]
        let test = _panel.test.clone();
        self.picker.start(move || {
            #[cfg(debug_assertions)]
            if let Some(dir) = test {
                let paths = if folders {
                    vec![dir.join("Circuito do Vale")]
                } else {
                    vec![dir.join("Guia.txt"), dir.join("Notas.txt")]
                };
                return Ok(Some(Batch::inspect(&paths)?));
            }
            let paths = peers::choose_hub_batch(folders)?;
            if paths.is_empty() {
                return Ok(None);
            }
            Ok(Some(Batch::inspect(&paths)?))
        });
    }

    fn poll(&mut self, ui: &Ui) {
        self.picker.poll(ui);
        let Some(batch) = self.picker.selected.take() else {
            return;
        };
        let first = self.batch.entries.len();
        if let Err(e) = self.batch.merge(batch) {
            self.picker.error = Some(error(&e.to_string()));
            return;
        }
        if self.details.title.trim().is_empty()
            && let Some(f) = self.batch.entries.get(first)
        {
            self.details.title = f
                .path
                .split('/')
                .next()
                .unwrap_or_default()
                .chars()
                .take(80)
                .collect();
        }
        self.tree.append(
            self.batch.entries[first..]
                .iter()
                .map(|e| (e.path.clone(), e.source.size())),
        );
    }

    fn sources(&mut self, ui: &Ui, r: Rect, panel: &Panel) {
        let (x, y, end) = (r.left(), r.top(), r.right());
        let a = rect(x, y, 168., 36.);
        if button(
            ui,
            a,
            "pkg-add-folder",
            ic::FOLDER_PLUS,
            tr("Adicionar pastas"),
            Btn::Soft,
        ) {
            self.add(panel, true);
        }
        if button(
            ui,
            rect(a.right() + 8., y, 168., 36.),
            "pkg-add-files",
            ic::FILES,
            tr("Adicionar arquivos"),
            Btn::Sub,
        ) {
            self.add(panel, false);
        }
        let t = self.tree.totals();
        let state = if self.picker.pending.is_some() {
            tr("Verificando…").to_owned()
        } else {
            format!("{}  ·  {}", file_count(t.count), size(t.bytes))
        };
        let state_rect = text(
            ui,
            pos2(end - 2., y + 18.),
            Align2::RIGHT_CENTER,
            &fit(ui, &state, r.width() - 355., BOLD, 13.),
            BOLD,
            13.,
            tones().fg,
        );
        spoken_text(ui, state_rect, &state);
        let (line, c) = if let Some(err) = self.picker.error {
            (err.to_owned(), CORAL)
        } else if self.batch.duplicates + self.batch.skipped > 0 {
            (
                interpolate(
                    "Ignorados · {}    Duplicados · {}    Confira a seleção.",
                    &[&self.batch.skipped, &self.batch.duplicates],
                ),
                GOLD,
            )
        } else {
            (tr("Ocultos, atalhos e links ficam de fora. Só os caminhos relativos serão publicados.").into(),tones().sub)
        };
        caption(ui, rect(x, y + 39., r.width(), 22.), &line, 12.5, c);
    }

    fn fields(&mut self, ui: &mut Ui, r: Rect) {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let title = if self.audience.is_some() {
            tr("Título do envio")
        } else {
            tr("Título da publicação")
        };
        strong(ui, pos2(x, y + 8.), title, 13., tones().fg);
        input(
            ui,
            rect(x, y + 23., w, 38.),
            "pkg-title",
            &mut self.details.title,
            title,
            80,
        );
        strong(ui, pos2(x, y + 84.), tr("Descrição"), 13., tones().fg);
        let count = self.details.description.chars().count();
        text(
            ui,
            pos2(r.right() - 2., y + 84.),
            Align2::RIGHT_CENTER,
            &format!("{count} / 300"),
            NORMAL,
            12.,
            tones().sub,
        );
        let area = rect(x, y + 99., w, 77.);
        bg(ui, area, 9, tones().base);
        let inside = area.shrink2(vec2(11., 8.));
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inside)
                .id_salt("pkg-description-box"),
        );
        child.shrink_clip_rect(inside);
        #[cfg(debug_assertions)]
        qa::target("pkg-description", inside.center());
        let response = ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                ui.add(
                    TextEdit::multiline(&mut self.details.description)
                        .id_salt("pkg-description")
                        .font(font(NORMAL, 14.))
                        .frame(egui::Frame::NONE)
                        .desired_width(inside.width() - 5.)
                        .desired_rows(3)
                        .char_limit(300)
                        .hint_text(tr("O que vem no pacote?"))
                        .text_color(tones().fg),
                )
            })
            .inner;
        ui.ctx()
            .accesskit_node_builder(response.id, |n| n.set_label(tr("Descrição")));
        border(
            ui,
            area,
            9,
            if response.has_focus() {
                accent_ink()
            } else {
                tones().line
            },
        );
        let split = x + w * 0.36;
        strong(ui, pos2(x, y + 198.), tr("Categoria"), 13., tones().fg);
        strong(ui, pos2(split + 12., y + 198.), tr("Tags"), 13., tones().fg);
        combo(
            ui,
            rect(x, y + 213., split - x, 38.),
            "pkg-category",
            &mut self.details.category,
            CATEGORIES,
            category_name,
        );
        input(
            ui,
            rect(split + 12., y + 213., r.right() - split - 12., 38.),
            "pkg-tags",
            &mut self.details.tags,
            tr("Separe as tags por vírgula"),
            60,
        );
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        v: &View,
        ctrl: &Controller,
        panel: &mut Panel,
    ) -> bool {
        if self.server != v.info.server
            || self.device != v.device
            || self.audience != v.hub.audience
        {
            return true;
        }
        self.poll(ui);
        if self.editing.is_none()
            && self.step != Step::Review
            && self.picker.pending.is_none()
            && let Some(paths) = dropped_package(ui, r, self.audience.is_some())
        {
            self.start(panel, paths);
        }
        let (x, y, w, end, bottom) = (r.left(), r.top(), r.width(), r.right(), r.bottom() - 39.);
        let editing = self.editing.is_some();
        // Keep the selection available while waiting for recipients to
        // connect. The worker rechecks live membership after verification.
        let waiting_for_peers = self
            .audience
            .as_ref()
            .is_some_and(|a| a.members().len() == 2 && v.hub.package_connections == 0);

        if let Some(id) = self.editing
            && (id.author != v.device || v.hub.publication(id).is_none())
        {
            panel.notice = Some((tr("Este anúncio já não está disponível."), true));
            return true;
        }
        if !editing {
            let steps = [
                (Step::Metadata, tr("Detalhes")),
                (Step::Contents, tr("Arquivos")),
                (Step::Review, tr("Revisão")),
            ];
            for (i, (step, label)) in steps.iter().enumerate() {
                let a = rect(x + i as f32 * (w + 6.) / 3., y + 45., (w - 12.) / 3., 30.);
                let active = self.step == *step;
                bg(
                    ui,
                    a,
                    8,
                    if active {
                        accent_surface()
                    } else {
                        glass(tones().field, 100)
                    },
                );
                middle(
                    ui,
                    a.center(),
                    &format!("{}   {label}", i + 1),
                    BOLD,
                    12.5,
                    if active { accent_ink() } else { tones().sub },
                );
            }
        }
        let mut review_notice = String::new();
        match self.step {
            Step::Metadata => {
                self.fields(ui, rect(x, y + if editing { 52. } else { 94. }, w, 251.));
                if editing {
                    hint(
                        ui,
                        rect(x, bottom - 76., w, 57.),
                        ic::INFO,
                        tr(
                            "Os arquivos e os downloads em andamento serão mantidos. Para mudar o conteúdo, crie outra publicação.",
                        ),
                        accent_ink(),
                    );
                } else {
                    self.sources(ui, rect(x, y + 365., w, 61.), panel);
                    caption(
                        ui,
                        rect(x, y + 429., w, 25.),
                        &format!(
                            "{}  ·  {}",
                            v.info.name,
                            if self.audience.is_some() {
                                tr("Somente nesta conversa")
                            } else {
                                tr(
                                    "Os membros precisam da versão 2.4 ou posterior para ver pacotes.",
                                )
                            }
                        ),
                        12.5,
                        tones().sub,
                    );
                }
            }
            Step::Contents => {
                self.sources(ui, rect(x, y + 87., w, 61.), panel);
                self.tree
                    .show(ui, r.with_min_y(y + 156.).with_max_y(bottom - 59.));
                summary(ui, rect(x, bottom - 49., w, 36.), &self.tree);
            }
            Step::Review => {
                let details = self.details();
                let t = self.tree.totals();
                let head = rect(x, y + 89., w, 61.);
                bg(ui, head, 10, accent_surface());
                let mut line = format!(
                    "{}  ·  {}  ·  {}",
                    category_name(details.category),
                    file_count(t.count),
                    size(t.bytes),
                );
                if !details.tags.is_empty() {
                    line.push_str("  ·  ");
                    line.push_str(&details.tags);
                }
                strong(
                    ui,
                    pos2(x + 12., y + 108.),
                    &fit(ui, &details.title, w - 25., BOLD, 15.),
                    15.,
                    tones().fg,
                );
                caption(
                    ui,
                    rect(x + 12., y + 120., w - 25., 22.),
                    &line,
                    12.5,
                    accent_ink(),
                );
                description(ui, rect(x, y + 160., w, 58.), &details.description);
                let items = self
                    .tree
                    .selected()
                    .map(|i| {
                        let e = &self.batch.entries[i];
                        (e.path.as_str(), e.source.size(), None)
                    })
                    .collect::<Vec<_>>();
                item_list(ui, r.with_min_y(y + 226.).with_max_y(bottom - 85.), &items);
                let audience = interpolate(
                    if v.hub
                        .audience
                        .as_ref()
                        .is_some_and(|a| a.members().len() == 2)
                    {
                        "Somente {} receberá os arquivos. Você será o primeiro seed."
                    } else if self.audience.is_some() {
                        "Só os participantes de {} receberão os arquivos. Você será o primeiro seed."
                    } else {
                        "Só membros com acesso em {} verão esta publicação. Você será o primeiro seed."
                    },
                    &[&v.info.name],
                );
                review_notice = if waiting_for_peers {
                    tr("O contato precisa estar online com o Manga 2.4.0 ou mais recente.")
                        .to_owned()
                } else {
                    audience
                };
                hint(
                    ui,
                    rect(x, bottom - 74., w, 61.),
                    ic::USERS_THREE,
                    &review_notice,
                    if waiting_for_peers {
                        GOLD
                    } else {
                        accent_ink()
                    },
                );
            }
        }
        let first = self.step == Step::Metadata;
        if button(
            ui,
            rect(x, bottom, 119., 39.),
            "pkg-back",
            "",
            if first { tr("Cancelar") } else { tr("Voltar") },
            Btn::Ghost,
        ) {
            self.step = match self.step {
                Step::Metadata => return true,
                Step::Contents => Step::Metadata,
                Step::Review => Step::Contents,
            };
            return false;
        }
        let details = self.details();
        let ready = details.valid()
            && (self.step != Step::Review || !waiting_for_peers)
            && self.picker.pending.is_none()
            && (editing || self.tree.totals().count > 0);
        let cta = if editing {
            tr("Salvar alterações")
        } else {
            match self.step {
                Step::Metadata => tr("Escolher conteúdo"),
                Step::Contents if self.audience.is_some() => tr("Revisar envio"),
                Step::Contents => tr("Revisar publicação"),
                Step::Review if self.audience.is_some() => tr("Enviar no privado"),
                Step::Review => tr("Publicar"),
            }
        };
        if proceed(
            ui,
            rect(end - 205., bottom, 205., 39.),
            "pkg-next",
            if editing || self.step == Step::Review {
                ic::CHECK
            } else {
                ic::ARROW_RIGHT
            },
            cta,
            ready,
            &review_notice,
        ) {
            if let Some(id) = self.editing {
                panel.send(
                    ctrl,
                    Request::Edit { id, details },
                    panel.tab,
                    Some(tr("Detalhes atualizados.")),
                );
                return true;
            }
            match self.step {
                Step::Metadata => self.step = Step::Contents,
                Step::Contents => self.step = Step::Review,
                Step::Review => {
                    let entries = self
                        .tree
                        .selected()
                        .map(|i| self.batch.entries[i].clone())
                        .collect();
                    panel.clear_filters();
                    panel.send(
                        ctrl,
                        if let Some(audience) = &self.audience {
                            Request::PublishPrivate {
                                audience: audience.clone(),
                                details,
                                entries,
                            }
                        } else {
                            Request::PublishBatch { details, entries }
                        },
                        Tab::Mine,
                        None,
                    );
                    return true;
                }
            }
        }
        false
    }
}
