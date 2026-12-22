//! The private inbox and the server catalog share controls, never a view.
//! Resolve recipients by key when entering a conversation and bind that
//! audience to the draft even while the native picker is open.
use super::*;
use peer_rooms::{
    ChatTarget,
    hub::{Audience, PrivateFile},
};

pub(super) struct Conversation {
    pub(super) audience: Audience,
    name: String,
}

impl Panel {
    pub(in crate::ui) fn is_private(&self) -> bool {
        self.conversation.is_some()
    }

    pub(super) fn select_conversation(&mut self, next: Option<Conversation>) {
        if self.conversation.as_ref().map(|c| &c.audience) != next.as_ref().map(|c| &c.audience) {
            *self = Self::default();
        }
        self.conversation = next;
    }

    pub(super) fn view(&self, control: &Controller) -> View {
        let mut view = control.view();
        if let Some(c) = &self.conversation {
            view.hub = view.hub.conversation(&c.audience);
            view.info.name.clone_from(&c.name);
        }
        view
    }
}

impl App {
    fn file_conversation(&self, v: &View) -> Option<Conversation> {
        let target = match self.thread() {
            Thread::Room(_) => return None,
            Thread::Direct(id) => ChatTarget::Direct(self.chat_device(id)?),
            Thread::Group(id) => ChatTarget::Group(self.group(id)?.clone()),
        };
        let audience = Audience::new(v.info.server, v.device, target).ok()?;
        let name = self.direct_profile()?.name.clone();
        Some(Conversation { audience, name })
    }

    pub(in crate::ui) fn private_file_view(&self) -> Option<std::sync::Arc<peer_rooms::hub::View>> {
        let v = self.mesh.as_ref()?.view();
        let c = self.file_conversation(&v)?;
        Some(v.hub.conversation(&c.audience))
    }

    pub(in crate::ui) fn private_files(
        &mut self,
        paths: Option<Vec<PathBuf>>,
        message: Option<(Uid, u64)>,
    ) {
        if self.recording_note() {
            self.notify(tr("Termine a gravação antes de abrir o hub."));
            return;
        }
        let Some(control) = &self.mesh else { return };
        let v = control.view();
        let Some(conversation) = self.file_conversation(&v) else {
            self.notify(tr("Não foi possível enviar os arquivos nesta conversa."));
            return;
        };
        let local = v.hub.conversation(&conversation.audience);
        self.hub.select_conversation(Some(conversation));
        self.hub.open = true;
        self.hub.tab = Tab::Files;
        self.hub.clear_filters();
        self.hub.notice = None;
        self.members_open = false;
        self.search = None;
        self.chat_ui.browse = None;
        #[cfg(debug_assertions)]
        {
            self.hub.test =
                (self.qa && !self.checks.interactive_preview()).then(|| self.dir.clone());
        }
        if let Some(paths) = paths {
            self.hub.draft_paths(&v, paths);
        } else if let Some((sender, slot)) = message {
            if let Some(p) = local.catalog.iter().find(|p| {
                p.id.slot == slot && peer_rooms::short_id(v.info.server, p.id.author) == sender
            }) {
                self.hub.open_publication(p, false);
            } else {
                self.hub.notice = Some((
                    tr(
                        "Arquivo privado indisponível. Aguarde a fonte ou confira se o envio foi retirado.",
                    ),
                    true,
                ));
            }
        }
    }

    /// Never hand the internal reference to a link opener. Downloads still
    /// require selecting files and confirming the local directory.
    pub(in crate::ui) fn private_card(
        &self,
        ui: &Ui,
        r: Rect,
        m: &Chat,
        file: &PrivateFile,
    ) -> bool {
        let r = r.shrink2(vec2(0., 3.));
        let r = r.with_max_x((r.left() + 468.).min(r.right()));
        let response = action(ui, r, ("private-file", m.id));
        #[cfg(debug_assertions)]
        if ui.is_rect_visible(r) {
            qa::target("private-file-card", r.center());
        }
        let snapshot = self.mesh.as_ref().map(Controller::view);
        let catalog = snapshot.as_ref().and_then(|v| {
            let conversation = self.file_conversation(v)?;
            Some((v.info.server, v.hub.conversation(&conversation.audience)))
        });
        let matched = catalog.as_ref().and_then(|(server, view)| {
            let p = view.catalog.iter().find(|p| {
                p.id.slot == m.id && peer_rooms::short_id(*server, p.id.author) == m.author
            })?;
            Some((p, p.files(view)))
        });
        let title = matched.map_or(file.title.as_str(), |(p, _)| p.title.as_str());
        let n = file_count(matched.map_or(usize::from(file.count), |(p, _)| p.count()));
        let total = matched.map_or(file.size, |(p, _)| p.size);
        let (status, color) = if let Some((_, files)) = matched {
            let active = files.iter().any(|f| f.seeding);
            if files.iter().any(|f| {
                f.download
                    .as_ref()
                    .is_some_and(|d| d.status == Status::Downloading)
            }) {
                (tr("Baixando"), BLUE)
            } else if active && files.iter().all(|f| f.seeding) {
                (tr("Você é seed"), GREEN)
            } else if active {
                (tr("Envio parcial"), BLUE)
            } else if m.author == self.me
                || files.iter().any(|f| {
                    f.download
                        .as_ref()
                        .is_some_and(|d| d.status == Status::Complete && !d.seed_after)
                })
            {
                (tr("Envio parado"), tones().sub)
            } else if files.iter().all(|f| !f.available) {
                (tr("Aguardando fonte"), GOLD)
            } else {
                (tr("Arquivos privados"), tones().sub)
            }
        } else {
            (tr("Envio indisponível"), GOLD)
        };
        let sub = format!("{}  ·  {}  ·  {}", status, n, size(total));
        let desc = format!("{} · {} · {}", title, sub, tr("Ver arquivos"));
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &desc));
        bg(
            ui,
            r,
            11,
            if response.hovered() {
                tones().over
            } else {
                accent_surface()
            },
        );
        border(
            ui,
            r,
            11,
            if response.has_focus() {
                accent_ink()
            } else {
                rim()
            },
        );
        let icon = if file.count > 1 {
            ic::FOLDER_LOCK
        } else {
            ic::FILE
        };
        glyph(
            ui,
            pos2(r.left() + 23., r.center().y),
            icon,
            23.,
            accent_ink(),
        );
        let body = r.with_min_x(r.left() + 45.).with_max_x(r.right() - 37.);
        strong(
            ui,
            body.left_center() - vec2(0., 10.),
            &fit(ui, title, body.width().max(1.), BOLD, 14.),
            14.,
            tones().fg,
        );
        label(
            ui,
            body.left_center() + vec2(0., 11.),
            &fit(ui, &sub, body.width().max(1.), NORMAL, 12.5),
            12.5,
            color,
        );
        glyph(
            ui,
            pos2(r.right() - 19., r.center().y),
            if m.author == self.me {
                ic::CARET_RIGHT
            } else {
                ic::DOWNLOAD_SIMPLE
            },
            19.,
            accent_ink(),
        );
        tip(response, &desc).clicked()
    }
}
