use super::*;

pub(super) fn header(ui: &Ui, r: Rect, title: &str, caption: &str, reserve: f32) -> bool {
    text(
        ui,
        r.left_top() + vec2(0., 10.),
        Align2::LEFT_CENTER,
        title,
        HEAVY,
        19.,
        tones().fg,
    );
    label(
        ui,
        r.left_top() + vec2(0., 33.),
        &fit(ui, caption, r.width() - reserve, NORMAL, 12.5),
        12.5,
        tones().sub,
    );
    icon_btn(
        ui,
        square(r.right_top() + vec2(-12., 18.), 30.),
        "close-board",
        ic::X,
        tr("Fechar   Esc"),
        tones().sub,
    )
}
pub(super) fn footer(
    ui: &Ui,
    r: Rect,
    title: &str,
    icon: &str,
    style: Btn,
    enabled: bool,
) -> (bool, bool) {
    let y = r.bottom() - 20.;
    let apply_width = (width(ui, title, BOLD, 14.) + 49.).clamp(176., r.width() - 106.);
    let cancel = button(
        ui,
        rect(r.right() - apply_width - 100., y - 20., 95., 40.),
        "board-cancel",
        "",
        tr("Cancelar"),
        Btn::Ghost,
    );
    let area = rect(r.right() - apply_width, y - 20., apply_width, 40.);
    let apply = if enabled {
        button(ui, area, "board-apply", icon, title, style)
    } else {
        bg(ui, area, 9, tones().field);
        middle(ui, area.center(), title, BOLD, 14., tones().muted);
        false
    };
    (cancel, apply)
}

impl Board {
    pub(super) fn category_panel(
        &mut self,
        app: &mut App,
        ui: &mut Ui,
        r: Rect,
        view: &View,
    ) -> bool {
        let close = header(
            ui,
            r,
            tr("Criar categoria"),
            tr("Todos os membros podem criar categorias neste servidor."),
            32.,
        );
        let form = self.creating.as_mut().unwrap();
        let (x, y) = (r.left(), r.top());
        strong(
            ui,
            pos2(x, y + 74.),
            tr("Nome da categoria"),
            13.,
            tones().sub,
        );
        let field = input(
            ui,
            rect(x, y + 91., r.width(), 40.),
            "category-input",
            &mut form.name,
            tr("Ex. Memes"),
            36,
        );
        if form.focus {
            field.request_focus();
            form.focus = false;
        }
        if field.changed() {
            form.error.clear();
        }
        let mut valid = board_api::category(&form.name);
        let limit = view.soundboard.category_limit(view.device);
        let help = if let Some(reason) = &limit {
            valid = None;
            reason.as_str()
        } else if let Some(s) = &valid
            && view.soundboard.has_category(s)
        {
            valid = None;
            tr("Esta categoria já existe.")
        } else if !form.error.is_empty() {
            &form.error
        } else if valid.is_none() && !form.name.trim().is_empty() {
            tr("Escolha outro nome para a categoria.")
        } else {
            ""
        };
        label(
            ui,
            pos2(x, y + 151.),
            &fit(ui, help, r.width(), NORMAL, 13.),
            13.,
            CORAL,
        );
        let (cancel, apply) = footer(
            ui,
            r,
            tr("Criar categoria"),
            ic::PLUS,
            Btn::Main,
            valid.is_some(),
        );
        if (apply || ui.input(|i| i.key_pressed(Key::Enter)))
            && let Some(name) = valid
        {
            self.submit(app, Request::Category(name.clone()), Save::Category(name));
        }
        close || cancel
    }

    pub(super) fn confirm_remove(
        &mut self,
        app: &mut App,
        ui: &mut Ui,
        r: Rect,
        view: &View,
    ) -> bool {
        let Some(sound) = self
            .selected
            .and_then(|id| view.soundboard.find(id))
            .filter(|s| s.id.author == view.device)
        else {
            return true;
        };
        let close = header(
            ui,
            r,
            tr("Excluir som?"),
            tr("Você está removendo um envio seu."),
            38.,
        );
        let row = rect(r.left(), r.top() + 55., r.width(), 66.);
        bg(ui, row, 10, tones().field);
        badge(
            ui,
            square(row.left_center() + vec2(34., 0.), 42.),
            &sound.labels.icon,
            self.thumbs.get(&sound.id),
        );
        strong(
            ui,
            row.left_center() + vec2(69., -10.),
            &fit(ui, &sound.labels.name, row.width() - 86., BOLD, 14.),
            14.,
            tones().fg,
        );
        label(
            ui,
            row.left_center() + vec2(69., 11.),
            &fit(
                ui,
                &format!(
                    "{} · {}",
                    category_label(&sound.labels.category),
                    duration(sound.frames)
                ),
                row.width() - 86.,
                NORMAL,
                12.5,
            ),
            12.5,
            tones().sub,
        );
        paragraph(
            ui,
            rect(r.left(), r.top() + 136., r.width(), 46.),
            tr(
                "O som sairá da biblioteca deste servidor para todos. Essa ação não pode ser desfeita.",
            ),
            13.,
            tones().sub,
        );
        let (cancel, remove) = footer(ui, r, tr("Excluir som"), ic::TRASH, Btn::Danger, true);
        if remove {
            self.submit(app, Request::Remove(sound.id), Save::Remove);
        }
        cancel || close
    }
}

impl Board {
    pub(super) fn permissions(&mut self, app: &mut App, ui: &mut Ui, r: Rect, view: &View) -> bool {
        let owner = view.is_owner();
        let close = header(
            ui,
            r,
            tr("Permissões"),
            &interpolate("{} · Membros", &[&view.info.name]),
            38.,
        );
        let rules = self.rules.as_mut().unwrap();
        if !owner {
            *rules = view.soundboard.permissions;
        }
        paragraph(
            ui,
            rect(r.left(), r.top() + 55., r.width(), 36.),
            tr(
                "As regras de envio e exclusão valem para todos, inclusive para o proprietário do servidor.",
            ),
            13.,
            tones().sub,
        );
        for (i, (symbol, title, detail)) in [
            (
                ic::PLUS,
                tr("Enviar sons e criar categorias"),
                tr("Qualquer membro pode adicionar trechos de até 1 minuto."),
            ),
            (
                ic::TRASH,
                tr("Excluir sons"),
                tr("Só quem enviou o áudio pode excluí-lo."),
            ),
            (
                ic::PENCIL_SIMPLE,
                tr("Editar sons"),
                tr("Alterar o nome, o ícone ou a categoria preserva a autoria."),
            ),
            (
                ic::SPEAKER_HIGH,
                tr("Reproduzir na chamada"),
                tr("Permitir tocar efeitos no canal de voz. A prévia é sempre privada."),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let row = rect(r.left(), r.top() + 96. + i as f32 * 70., r.width(), 70.);
            if i > 0 {
                line(ui, row.left_top(), row.right_top(), rim());
            }
            glyph(
                ui,
                row.left_center() + vec2(12., 0.),
                symbol,
                20.,
                accent_ink(),
            );
            strong(ui, row.left_top() + vec2(35., 16.), title, 13.5, tones().fg);
            let label = if i == 0 {
                tr("Todos")
            } else {
                tr("Só o autor")
            };
            let label_width = width(ui, label, BOLD, 12.);
            paragraph(
                ui,
                rect(
                    row.left() + 35.,
                    row.top() + 28.,
                    row.width()
                        - if i < 2 {
                            (label_width + 66.).max(133.)
                        } else {
                            101.
                        },
                    38.,
                ),
                detail,
                12.5,
                tones().sub,
            );
            if i <= 1 {
                let left = row.right() - label_width - 1.;
                glyph(
                    ui,
                    pos2(left - 12., row.center().y),
                    ic::LOCK_SIMPLE,
                    13.,
                    accent_ink(),
                );
                strong(ui, pos2(left, row.center().y), label, 12., accent_ink());
            } else {
                let (key, value) = if i == 2 {
                    ("edit-sounds", &mut rules.edit)
                } else {
                    ("broadcast-sounds", &mut rules.broadcast)
                };
                let track = rect(row.right() - 48., row.center().y - 16., 48., 32.);
                ui.add_enabled_ui(owner, |ui| {
                    switch(ui, track, key, value);
                });
            }
        }
        if owner {
            let (cancel, apply) =
                footer(ui, r, tr("Salvar permissões"), ic::CHECK, Btn::Main, true);
            if apply {
                let rules = *rules;
                self.submit(app, Request::Permissions(rules), Save::Rules);
            }
            close || cancel
        } else {
            close
                || button(
                    ui,
                    rect(r.right() - 186., r.bottom() - 40., 186., 40.),
                    "back-library",
                    ic::ARROW_LEFT,
                    tr("Voltar à biblioteca"),
                    Btn::Sub,
                )
        }
    }
}
