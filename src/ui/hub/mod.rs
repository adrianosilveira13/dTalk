//! Native file hub, one panel per open membership. Hidden pages keep their
//! queues in the engine. The UI only keeps filters and local picker state.
mod catalog;
mod forms;
mod private;
mod transfers;
mod widgets;
use super::*;
use forms::Confirm;
pub(super) use forms::Form;
use peer_rooms::{
    Controller, PublicKey, View,
    hub::{
        Batch, Category, Details, File, GroupAction, Id as FileId, Publication, Request, Status,
        Transfer,
    },
};
use widgets::*;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Tab {
    #[default]
    Files,
    Downloads,
    Mine,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Online,
    Offline,
    WithSeeds,
    WithoutSeeds,
    Mine,
}
impl Filter {
    fn name(self) -> &'static str {
        match self {
            Self::All => tr("Todos os arquivos"),
            Self::Online => tr("Completos"),
            Self::Offline => tr("Incompletos"),
            Self::WithSeeds => tr("Com seeds"),
            Self::WithoutSeeds => tr("Sem seeds"),
            Self::Mine => tr("Meus arquivos"),
        }
    }
}
struct Pending {
    result: crossbeam_channel::Receiver<Result<()>>,
    tab: Tab,
    notice: Option<&'static str>,
}
#[derive(Default)]
pub(super) struct Panel {
    conversation: Option<private::Conversation>,
    pub open: bool,
    tab: Tab,
    query: String,
    focus: bool,
    filter: Filter,
    category: Option<Category>,
    favorites: bool,
    order: catalog::Order,
    selected: Option<FileId>,
    pending: Option<Pending>,
    notice: Option<(&'static str, bool)>,
    next: Option<Form>,
    folder: Option<PathBuf>,
    publish_pending: bool,
    #[cfg(debug_assertions)]
    test: Option<PathBuf>,
}
fn pending_transfers(view: &peer_rooms::hub::View) -> usize {
    view.catalog
        .iter()
        .filter(|p| {
            p.files(view).iter().any(|f| {
                f.download
                    .as_ref()
                    .is_some_and(|d| d.status != Status::Complete)
            })
        })
        .count()
}
impl App {
    pub(super) fn hub_entry(&mut self, ui: &Ui, r: Rect) {
        let active = self.hub.open && !self.hub.is_private();
        let a = action(ui, r, "hub");
        tab_state(&a, tr("Hub de arquivos"), active);
        let color = if active || a.hovered() {
            tones().fg
        } else {
            accent_ink()
        };
        if active || a.hovered() || a.has_focus() {
            bg(ui, r, 10, accent_surface());
        } else {
            bg(ui, r, 10, glass(tones().field, 136));
        }
        border(
            ui,
            r,
            10,
            if active || a.has_focus() {
                accent_ink().gamma_multiply(0.7)
            } else {
                rim()
            },
        );
        let y = r.center().y;
        glyph(ui, pos2(r.left() + 19., y), ic::FOLDER_OPEN, 20., color);
        let pending = self
            .mesh
            .as_ref()
            .map(|m| pending_transfers(&m.view().hub))
            .unwrap_or_default();
        strong(
            ui,
            pos2(r.left() + 36., y),
            &fit(ui, tr("Hub de arquivos"), r.width() - 69., BOLD, 14.),
            14.,
            color,
        );
        if pending > 0 {
            let center = pos2(r.right() - 18., y);
            bg(ui, square(center, 23.), 8, accent_fill());
            middle(
                ui,
                center,
                &pending.min(99).to_string(),
                BOLD,
                12.,
                Color32::WHITE,
            );
        } else {
            glyph(ui, pos2(r.right() - 16., y), ic::CARET_RIGHT, 14., color);
        }
        if tip(a, tr("Hub de arquivos")).clicked() {
            if self.recording_note() {
                self.notify(tr("Termine a gravação antes de abrir o hub."));
                return;
            }
            self.enter_hub();
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn enter_hub(&mut self) {
        self.hub.select_conversation(None);
        self.close_inbox();
        self.search = None;
        self.chat_ui.browse = None;
        self.hub.open = true;
        self.hub.tab = Tab::Files;
        self.members_open = false;
    }

    pub(super) fn hub_page(&mut self, ui: &mut Ui, r: Rect) {
        let Some(control) = self.mesh.as_ref() else {
            return;
        };
        let v = self.hub.view(control);
        #[cfg(debug_assertions)]
        {
            self.hub.test =
                (self.qa && !self.checks.interactive_preview()).then(|| self.dir.clone());
        }
        self.hub.poll(ui, &v);
        self.hub.draw(ui, r, &v, control);
        if self.foreground
            && self.dialog.is_none()
            && self.hub.open
            && self.hub.next.is_none()
            && v.hub.enabled
            && v.hub.preparing.is_none()
            && let Some(paths) = dropped_package(ui, r, self.hub.is_private())
        {
            self.hub.draft_paths(&v, paths);
        }
        if let Some(form) = self.hub.next.take() {
            self.dialog = Some(Dialog::Hub(Box::new(form)));
        }
        if v.hub.preparing.is_some()
            || v.hub.files.iter().any(|f| {
                f.download.as_ref().is_some_and(|d| {
                    matches!(
                        d.status,
                        Status::Downloading | Status::Waiting | Status::Verifying
                    )
                })
            })
        {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(400));
        }
    }
}

impl Panel {
    pub fn hotkeys(&mut self, ctx: &Context) -> bool {
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            self.tab = Tab::Files;
            self.focus = true;
            return true;
        }
        if !Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            if self.tab == Tab::Files
                && (!self.query.is_empty()
                    || self.filter != Filter::All
                    || self.category.is_some()
                    || self.favorites)
            {
                self.clear_filters();
            } else {
                self.open = false;
            }
            return true;
        }
        false
    }
    fn send(
        &mut self,
        ctrl: &Controller,
        request: Request,
        tab: Tab,
        notice: Option<&'static str>,
    ) {
        if self.pending.is_some() {
            return;
        }
        self.notice = None;
        let publishing = matches!(
            request,
            Request::Publish(_) | Request::PublishBatch { .. } | Request::PublishPrivate { .. }
        );
        let recipients = match &request {
            Request::PublishPrivate { audience, .. } => Some(audience),
            _ => None,
        };
        if publishing && self.conversation.as_ref().map(|c| &c.audience) != recipients {
            self.notice = Some((
                tr("Não foi possível enviar os arquivos nesta conversa."),
                true,
            ));
            return;
        }
        match ctrl.hub(request) {
            Ok(result) => {
                if publishing {
                    self.selected = None;
                }
                self.pending = Some(Pending {
                    result,
                    tab,
                    notice,
                });
                if publishing {
                    self.publish_pending = true;
                }
            }
            Err(e) => self.notice = Some((error(&e.to_string()), true)),
        }
    }
    fn poll(&mut self, ui: &Ui, v: &View) {
        if let Some(job) = self.pending.take() {
            match job.result.try_recv() {
                Ok(Ok(())) => {
                    self.tab = job.tab;
                    self.notice = job.notice.map(|n| (n, false));
                }
                Ok(Err(e)) => {
                    self.publish_pending = false;
                    self.notice = Some((error(&e.to_string()), true));
                }
                Err(crossbeam_channel::TryRecvError::Empty) => {
                    self.pending = Some(job);
                    ui.ctx().request_repaint_after(Duration::from_millis(25));
                }
                Err(_) => {
                    self.publish_pending = false;
                    self.notice = Some((tr("Conexão encerrada."), true));
                }
            }
        }
        if self.publish_pending && self.pending.is_none() && v.hub.preparing.is_none() {
            self.publish_pending = false;
            if v.hub.error.is_none() {
                self.notice = Some((
                    if self.is_private() {
                        tr("Enviado na conversa privada. Você é o primeiro seed.")
                    } else {
                        tr("Publicado no hub. Você é o primeiro seed.")
                    },
                    false,
                ));
            }
        }
    }
    fn draw(&mut self, ui: &mut Ui, r: Rect, v: &View, ctrl: &Controller) {
        let inset = if r.width() < 820. { 18. } else { 27. };
        let area = r.shrink2(vec2(inset, if r.height() < 580. { 12. } else { 22. }));
        let left = area.left();
        let top = area.top();
        let right = area.right();
        let folder = rect(left, top, 48., 48.);
        bg(ui, folder, 13, accent_surface());
        border(ui, folder, 13, rim());
        let private = self.is_private();
        if private {
            if icon_btn(
                ui,
                folder,
                "pv-back",
                ic::ARROW_LEFT,
                tr("Voltar à conversa"),
                accent_ink(),
            ) {
                self.open = false;
                return;
            }
        } else {
            glyph(ui, folder.center(), ic::FOLDER_OPEN, 28., accent_ink());
        }
        let title = if private {
            tr("Enviar arquivos")
        } else {
            tr("Nova publicação")
        };
        let w = (width(ui, title, BOLD, 14.) + 60.)
            .max(164.)
            .min(area.width() * 0.41);
        let subtitle = format!(
            "{}  ·  {}",
            v.info.name,
            if private {
                tr("Somente nesta conversa")
            } else {
                tr("Só para membros deste servidor")
            }
        );
        let title_w = area.width() - w - 124.;
        text(
            ui,
            pos2(left + 62., top + 12.),
            Align2::LEFT_CENTER,
            &fit(
                ui,
                if private {
                    tr("Arquivos privados")
                } else {
                    tr("Hub de arquivos")
                },
                title_w,
                HEAVY,
                23.,
            ),
            HEAVY,
            23.,
            tones().fg,
        );
        caption(
            ui,
            rect(left + 62., top + 26., title_w, 21.),
            &subtitle,
            13.,
            tones().sub,
        );
        if !private
            && v.hub.enabled
            && v.hub.preparing.is_none()
            && icon_btn(
                ui,
                rect(right - w - 50., top + 3., 42., 42.),
                "hub-share",
                ic::FILE_PLUS,
                tr("Arquivo avulso · Compatível com a versão 2.3"),
                tones().sub,
            )
        {
            self.choose();
        }
        if v.hub.enabled
            && v.hub.preparing.is_none()
            && button(
                ui,
                rect(right - w, top + 3., w, 42.),
                "hub-new",
                ic::PLUS,
                title,
                Btn::Main,
            )
        {
            self.new_draft(v);
        }
        let tabs = rect(left, top + 57., area.width(), 43.);
        line(ui, tabs.left_bottom(), tabs.right_bottom(), rim());
        let mut x = left;
        let amount = pending_transfers(&v.hub);
        for (key, tab, name, ico) in [
            ("hub-files", Tab::Files, tr("Catálogo"), ic::FILES),
            (
                "hub-queue",
                Tab::Downloads,
                tr("Transferências"),
                ic::ARROWS_DOWN_UP,
            ),
            ("hub-mine", Tab::Mine, tr("Meus envios"), ic::UPLOAD_SIMPLE),
        ] {
            let title = if tab == Tab::Downloads && amount != 0 {
                format!("{name}  {amount}")
            } else {
                name.to_owned()
            };
            let active = self.tab == tab;
            let w = (width(ui, &title, BOLD, 14.) + 51.).min(area.width() / 3. - 4.);
            let tab_r = rect(x, tabs.top(), w, tabs.height());
            let hit = action(ui, tab_r, key);
            tab_state(&hit, name, active);
            let color = if active {
                accent_ink()
            } else if hit.hovered() || hit.has_focus() {
                tones().fg
            } else {
                tones().sub
            };
            glyph(ui, pos2(x + 15., tabs.center().y), ico, 19., color);
            strong(
                ui,
                pos2(x + 32., tabs.center().y),
                &fit(ui, &title, w - 38., BOLD, 14.),
                14.,
                color,
            );
            if active || hit.has_focus() {
                bg(ui, rect(x, tabs.bottom() - 2., w, 3.), 1, color);
            }
            if tip(hit, name).clicked() {
                self.tab = tab;
                self.notice = None;
            }
            x += w + 6.;
        }
        let note = if private {
            tr("P2P · Conversa privada")
        } else {
            tr("P2P · Apenas neste servidor")
        };
        let mark = right - width(ui, note, NORMAL, 12.);
        if x + 38. < mark {
            glyph(
                ui,
                pos2(mark - 15., tabs.center().y),
                ic::SHARE_NETWORK,
                16.,
                tones().sub,
            );
            label(ui, pos2(mark, tabs.center().y), note, 12., tones().sub);
        }
        let mut body = area.with_min_y(tabs.bottom() + 15.);
        if let Some(p) = &v.hub.preparing {
            let box_r = body.with_max_y(body.top() + 60.);
            let rate = ratio(p.read, p.size);
            bg(ui, box_r, 11, accent_surface());
            caption(
                ui,
                rect(left + 12., body.top() + 7., area.width() - 139., 26.),
                &format!(
                    "{}  ·  {}  ·  {:.0}%",
                    tr("Preparando arquivo"),
                    p.name,
                    rate * 100.
                ),
                14.,
                tones().fg,
            );
            meter(
                ui,
                rect(left + 13., body.top() + 42., area.width() - 145., 6.),
                rate,
                accent_ink(),
            );
            if p.cancellable
                && button(
                    ui,
                    rect(right - 112., body.top() + 12., 101., 35.),
                    "hub-cancel-publish",
                    "",
                    tr("Cancelar"),
                    Btn::Sub,
                )
            {
                self.publish_pending = false;
                self.send(ctrl, Request::CancelPublish, self.tab, None);
            }
            body = body.with_min_y(box_r.bottom() + 12.);
        }
        let warning = v
            .hub
            .error
            .as_deref()
            .map(|e| (error(e), true))
            .or(self.notice);
        if let Some((message, alert)) = warning {
            let box_r = body.with_max_y(body.top() + 42.);
            let color = if alert { GOLD } else { GREEN };
            bg(ui, box_r, 10, color.gamma_multiply(0.1));
            glyph(
                ui,
                pos2(left + 19., box_r.center().y),
                if alert {
                    ic::WARNING_CIRCLE
                } else {
                    ic::CHECK_CIRCLE
                },
                20.,
                color,
            );
            caption(ui, box_r.shrink2(vec2(38., 0.)), message, 13., color);
            if v.hub.error.is_none()
                && icon_btn(
                    ui,
                    square(pos2(right - 20., box_r.center().y), 28.),
                    "hub-dismiss",
                    ic::X,
                    tr("Fechar"),
                    tones().sub,
                )
            {
                self.notice = None;
            }
            body = body.with_min_y(box_r.bottom() + 10.);
        }
        if !v.hub.enabled {
            middle(
                ui,
                body.center(),
                tr("Aguardando o hub de arquivos…"),
                NORMAL,
                15.,
                tones().sub,
            );
            return;
        }
        match self.tab {
            Tab::Files => self.catalog(ui, body, v, ctrl),
            Tab::Downloads => self.transfers(ui, body, v, ctrl),
            Tab::Mine => self.mine(ui, body, v, ctrl),
        }
    }
    fn sources(&mut self, file: &File) {
        self.next = Some(Form::Sources(file.id));
    }
    fn track(&mut self, id: FileId) {
        self.tab = Tab::Downloads;
        self.selected = Some(id);
    }
}

#[cfg(debug_assertions)]
impl Panel {
    pub(super) fn record(&self, state: &mut serde_json::Value, view: &View) {
        let current = self
            .conversation
            .as_ref()
            .map_or_else(|| view.hub.clone(), |c| view.hub.conversation(&c.audience));
        state["hubPrivate"] = self.is_private().into();
        state["hubPublicFiles"] = view.hub.files.len().into();
        let files = &current.files;
        let transfer = files.iter().find_map(|f| f.download.as_ref());
        state["hubOpen"] = self.open.into();
        state["hubFiles"] = files.len().into();
        state["hubPublications"] = current.catalog.len().into();
        state["hubPackages"] = current
            .catalog
            .iter()
            .filter(|p| p.details.is_some())
            .count()
            .into();
        state["hubLinks"] = current.connections.into();
        state["hubSeed"] = files.iter().filter(|f| f.seeding).count().into();
        state["hubOwned"] = files
            .iter()
            .filter(|f| f.id.author == view.device)
            .count()
            .into();
        state["hubTransfer"] = transfer.map(|d| format!("{:?}", d.status)).into();
        state["hubBytes"] = transfer.map(|d| d.received).into();
        state["hubAfter"] = transfer.map(|d| d.seed_after).into();
        state["hubReturned"] = transfer.map(|d| d.resumed).into();
        state["hubTab"] = match self.tab {
            Tab::Files => "files",
            Tab::Downloads => "downloads",
            Tab::Mine => "mine",
        }
        .into();
    }
}

/// Only consume a drop over the active chat, catalog or editable draft.
/// Reading the bytes here would load the complete contents into memory.
pub(super) fn file_drop(ui: &Ui, r: Rect, label: &str) -> Vec<DroppedFileHandle> {
    if !ui.is_enabled() {
        return vec![];
    }
    let ctx = ui.ctx();
    let inside = ctx.input(|i| i.pointer.hover_pos().is_none_or(|p| r.contains(p)));
    let dragged = inside && ctx.input(|i| !i.raw.hovered_files.is_empty());
    if dragged {
        let cover = ui.painter().clone().with_layer_id(LayerId::new(
            Order::Foreground,
            ui.scope_id().with("drop-file"),
        ));
        cover.rect_filled(r, 12, glass(tones().base, 227));
        cover.rect_stroke(
            r.shrink(3.),
            10,
            Stroke::new(2., accent()),
            StrokeKind::Inside,
        );
        cover.text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            font(BOLD, 13.),
            tones().fg,
        );
    }
    if inside {
        ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files))
    } else {
        Vec::new()
    }
}

fn dropped_package(ui: &Ui, r: Rect, private: bool) -> Option<Vec<PathBuf>> {
    let label = if private {
        tr("Solte arquivos ou pastas para enviar no privado")
    } else {
        tr("Solte arquivos ou pastas para criar uma publicação")
    };
    let dropped = file_drop(ui, r, label);
    (!dropped.is_empty()).then(|| dropped.iter().map(|f| f.path().to_owned()).collect())
}
