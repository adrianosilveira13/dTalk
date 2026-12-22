use super::*;

pub(super) fn icon(info: &Info) -> &'static str {
    match info
        .name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "mp4" | "m4v" | "mov" | "webm" | "mkv" => ic::FILM_STRIP,
        "png" | "jpg" | "jpeg" | "webp" | "gif" => ic::IMAGE,
        "mp3" | "wav" | "opus" | "ogg" | "m4a" => ic::FILE_AUDIO,
        "zip" | "tar" | "rar" | "7z" => ic::FILE_ARCHIVE,
        _ => ic::FILE,
    }
}

pub(super) fn picture_size(pic: &Picture, w: f32, h: f32) -> Vec2 {
    let size = pic.image.resolution_vec2();
    size * (w / size.x).min(h / size.y).min(1.)
}

impl App {
    pub(in crate::ui::chat) fn chat_thumbnail(
        &self,
        id: u64,
        info: &Info,
    ) -> Option<&TextureHandle> {
        self.file_picture(id, info, false).map(|p| &p.image)
    }
    pub(super) fn file_picture(&self, id: u64, info: &Info, revealed: bool) -> Option<&Picture> {
        if info.spoiler && !revealed {
            return None;
        }
        self.chat_ui
            .files
            .find(self.thread(), id)
            .filter(|f| f.file.info() == info)?
            .picture
            .as_ref()
    }

    pub(in crate::ui::chat) fn file_height(
        &self,
        id: u64,
        info: &Info,
        revealed: bool,
        w: f32,
    ) -> f32 {
        if (!info.spoiler || revealed)
            && player::playable(info)
            && self
                .chat_ui
                .files
                .find(self.thread(), id)
                .is_some_and(|f| f.file.info() == info)
        {
            return 105.;
        }
        60. + self
            .file_picture(id, info, revealed)
            .map_or(0., |p| picture_size(p, w.min(410.), 228.).y + 6.)
    }

    pub(in crate::ui::chat) fn file_card(
        &self,
        ui: &Ui,
        r: Rect,
        m: &Chat,
        info: &Info,
        revealed: bool,
    ) -> Option<Intent> {
        let id = m.id;
        let t = self.thread();
        let hidden = info.spoiler && !revealed;
        let pic = self.file_picture(id, info, revealed);
        let ready = self
            .chat_ui
            .files
            .find(t, id)
            .is_some_and(|f| f.file.info() == info);
        let loading = self
            .chat_ui
            .files
            .active
            .as_ref()
            .filter(|a| a.target == t && matches!(a.action,Operation::Fetch(mid) if mid==id));
        let loaded = loading.map(|a| a.transfer.progress.received());
        // A private file reference outlives its live delivery session.
        let kept = self
            .chat_ui
            .marks
            .get(&t)
            .is_some_and(|m| m.kept.contains(&id));
        let can_keep = !hidden && t.private() && (kept || ready) && self.local_key(t).is_some();
        let expired = !hidden && !ready && !kept && loading.is_none() && !self.live_attachment(m);
        let mut top = r.top();
        let w = r.width().min(410.);
        let mut intent = None;
        if let Some(pic) = pic {
            let b = Rect::from_min_size(r.left_top(), picture_size(pic, w, 228.));
            bg(ui, b, 10, tones().base);
            art(ui, &pic.image, b, 10, full_uv());
            let zoom = action(ui, b, ("image-zoom", id));
            #[cfg(debug_assertions)]
            qa::target("preview-image", b.center());
            if pic.frames.frames.len() > 1 {
                let pill = rect(b.left() + 5., b.top() + 5., 40., 23.);
                bg(ui, pill, 6, glass(Color32::BLACK, 179));
                middle(ui, pill.center(), "GIF", BOLD, 11., Color32::WHITE);
            }
            if zoom.hovered() {
                border(ui, b, 10, accent());
            }
            if tip(zoom, tr("Ampliar imagem")).clicked() {
                intent = Some(Intent::Preview(id));
            }
            top = b.bottom() + 6.;
        }
        let b = rect(r.left(), top, w, 53.);
        if !hidden
            && ready
            && player::playable(info)
            && self.chat_ui.files.audio_controls(
                ui,
                rect(b.left(), b.bottom() + 4., b.width(), 41.),
                Some(id),
            )
        {
            intent = Some(Intent::Listen(id));
        }
        let main = if can_keep {
            b.with_max_x(b.right() - 39.)
        } else {
            b
        };
        let hit = if expired {
            ui.interact(main, ui.scope_id().with(("attachment", id)), Sense::hover())
        } else {
            action(ui, main, ("attachment", id))
        };
        #[cfg(debug_assertions)]
        qa::target("chat-file", main.center());
        let watchable = ready && moxim::media::video::preview::supported(&info.name);
        let readable = ready && text::readable(&info.name) && pic.is_none();
        let (symbol, hint) = if hidden {
            (ic::EYE_SLASH, tr("Revelar spoiler"))
        } else if watchable {
            (ic::PLAY_CIRCLE, tr("Assistir à prévia"))
        } else if readable {
            (ic::ARTICLE, tr("Ler texto"))
        } else if ready {
            (ic::FLOPPY_DISK, tr("Salvar em uma pasta"))
        } else if loading.is_some() {
            (ic::X, tr("Cancelar download"))
        } else if kept {
            (ic::HARD_DRIVE, tr("Abrir cópia local"))
        } else if expired {
            (ic::CLOCK, tr("Anexo de outra sessão"))
        } else {
            (ic::DOWNLOAD_SIMPLE, tr("Baixar do autor"))
        };
        bg(
            ui,
            b,
            9,
            if !expired && hit.hovered() {
                tones().over
            } else {
                tones().field
            },
        );
        border(
            ui,
            b,
            9,
            if !expired && hit.hovered() {
                accent()
            } else {
                tones().line
            },
        );
        glyph(
            ui,
            b.left_center() + vec2(22., 0.),
            if hidden { ic::EYE_SLASH } else { icon(info) },
            23.,
            accent_ink(),
        );
        let title = if hidden {
            tr("Anexo oculto")
        } else {
            &info.name
        };
        strong(
            ui,
            b.left_center() + vec2(44., -9.),
            &fit(ui, title, main.width() - 83., BOLD, 13.),
            13.,
            tones().fg,
        );
        let caption = if let Some(done) = loaded {
            format!("{}% · {}", 100 * done / info.size, format_size(info.size))
        } else {
            format!("{} · {hint}", format_size(info.size))
        };
        label(
            ui,
            b.left_center() + vec2(44., 9.),
            &fit(ui, &caption, main.width() - 83., NORMAL, 11.5),
            11.5,
            tones().muted,
        );
        if let Some(done) = loaded {
            bg(
                ui,
                rect(
                    b.left() + 4.,
                    b.bottom() - 4.,
                    (w - 8.) * done as f32 / info.size as f32,
                    3.,
                ),
                2,
                accent(),
            );
        }
        glyph(
            ui,
            main.right_center() - vec2(19., 0.),
            symbol,
            20.,
            if expired { tones().muted } else { accent_ink() },
        );
        if can_keep {
            let center = b.right_center() - vec2(20., 0.);
            let button = square(center, 32.);
            #[cfg(debug_assertions)]
            qa::target("keep-attachment", center);
            let hint = if kept {
                tr("Remover a cópia do histórico local")
            } else {
                tr("Guardar no histórico local para abrir offline")
            };
            if icon_btn(
                ui,
                button,
                &format!("keep-{id}"),
                if kept {
                    ic::CHECK_CIRCLE
                } else {
                    ic::HARD_DRIVE
                },
                hint,
                if kept { accent_ink() } else { tones().sub },
            ) {
                intent = Some(Intent::KeepFile(id));
            }
        }
        if expired {
            tip(
                hit,
                tr("Só o registro do anexo ficou no histórico deste dispositivo."),
            );
            return intent;
        }
        hit.widget_info(|| {
            WidgetInfo::labeled(Role::Button, ui.is_enabled(), format!("{title} · {hint}"))
        });
        if tip(hit, hint).clicked() {
            intent = Some(if hidden {
                Intent::Follow(id, markup::Target::Reveal(model::Part::File))
            } else if watchable {
                Intent::Watch(id)
            } else if readable {
                Intent::Read(id)
            } else {
                Intent::File(id)
            });
        }
        intent
    }

    pub(in crate::ui::chat) fn keep_file(&mut self, ctx: &Context, id: u64) {
        let t = self.thread();
        if self.chat_ui.files.busy() {
            self.notify(tr("Aguarde a transferência atual."));
            return;
        }
        let Some(key) = self.local_key(t).filter(|_| t.private()) else {
            return;
        };
        let kept = self
            .chat_ui
            .marks
            .get(&t)
            .is_some_and(|m| m.kept.contains(&id));
        let file = if kept {
            None
        } else {
            let Some(s) = self.chat_ui.files.find(t, id) else {
                return;
            };
            Some(s.file.clone())
        };
        let Some(archive) = self.archive.as_mut() else {
            return;
        };
        let result = archive.keep(key, id, file);
        self.chat_ui.files.job = Some(file_job(ctx, t, Some(id), move || {
            Ok(match result.recv() {
                Ok(Ok(())) => Work::Kept(id, !kept),
                _ => Work::StorageError,
            })
        }));
    }

    pub(in crate::ui::chat) fn open_file(&mut self, ctx: &Context, id: u64) {
        let t = self.thread();
        let Some(m) = self.thread_messages().iter().find(|m| m.id == id) else {
            return;
        };
        let Some((_, info)) = Info::parse(model::body(m)) else {
            return;
        };
        if self
            .chat_ui
            .files
            .active
            .as_ref()
            .is_some_and(|a| a.target == t && matches!(a.action,Operation::Fetch(mid) if mid==id))
        {
            self.chat_ui.files.active = None;
            return;
        }
        if let Some(stored) = self
            .chat_ui
            .files
            .find(t, id)
            .filter(|s| s.file.info() == &info)
        {
            let file = stored.file.clone();
            if self.chat_ui.files.busy() {
                self.notify(tr("Aguarde a transferência atual."));
                return;
            }
            self.chat_ui.files.job = Some(file_job(ctx, t, Some(id), move || {
                let Some(folder) = peers::choose_download_directory()? else {
                    return Ok(Work::Cancelled);
                };
                let path = local::save(&folder, &file)?;
                Ok(Work::Saved(
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into(),
                ))
            }));
            return;
        }
        if self
            .chat_ui
            .marks
            .get(&t)
            .is_some_and(|m| m.kept.contains(&id))
        {
            if self.chat_ui.files.busy() {
                self.notify(tr("Aguarde a transferência atual."));
                return;
            }
            let (Some(key), Some(archive)) = (self.local_key(t), &self.archive) else {
                return;
            };
            let open = archive.attachment(key, id, info);
            self.chat_ui.files.job = Some(file_job(ctx, t, Some(id), move || {
                let Ok(file) = open() else {
                    return Ok(Work::Unavailable);
                };
                let preview = local::preview(&file);
                Ok(Work::Ready(id, file, preview))
            }));
            return;
        }
        if !self.live_attachment(m) {
            self.notify(tr(
                "Só o registro do anexo ficou no histórico deste dispositivo.",
            ));
            return;
        }
        let Some(author) = self.chat_device(m.author) else {
            self.notify(tr(
                "Arquivo indisponível. O autor precisa estar conectado com o arquivo.",
            ));
            return;
        };
        let room = match t {
            Thread::Room(r) => r,
            Thread::Direct(_) | Thread::Group(_) => 0,
        };
        self.transact(
            t,
            Operation::Fetch(id),
            Request::Download {
                group: if let Thread::Group(key) = t {
                    Some(key)
                } else {
                    None
                },
                author,
                room,
                message: id,
            },
        );
    }
}
