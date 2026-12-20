use super::*;
use peer_rooms::{Controller, PathKind, VideoEdge};

fn contact_status(s: &View) -> (String, &'static str, Color32) {
    if s.gauges.voice == 2 {
        return (
            tr("Vocês estão em dois na chamada").into(),
            tr(
                "Se você sair, a outra pessoa pode continuar no canal. A conferência entre os demais fica disponível a partir de três pessoas.",
            ),
            accent_ink(),
        );
    }
    if s.gauges.voice < 2 {
        return (
            tr("Contatos entre os demais participantes").into(),
            tr(
                "Entre no canal de voz com pelo menos mais duas pessoas para conferir se elas já se encontraram.",
            ),
            accent_ink(),
        );
    }
    match s.check {
        None => (
            tr("Antes de sair da voz").into(),
            tr("Confira se os outros participantes do canal já informaram contato entre si."),
            accent_ink(),
        ),
        Some(v) if v.pairs == v.mutual => (
            if v.pairs == 1 {
                tr("Os dois participantes relataram contato").into()
            } else {
                interpolate("Contato mútuo nas {} duplas", &[&v.pairs])
            },
            tr(
                "Os dois lados de cada dupla relataram contato. A rede pode mudar depois desta consulta.",
            ),
            GREEN,
        ),
        Some(v) => (
            interpolate(
                "Contato mútuo em {} de {} {}",
                &[
                    &v.mutual,
                    &v.pairs,
                    &if v.pairs == 1 {
                        tr("dupla")
                    } else {
                        tr("duplas")
                    },
                ],
            ),
            if v.age_secs < 3 {
                tr("Consultando os participantes do seu canal de voz…")
            } else {
                tr(
                    "Falta uma confirmação. Confira se todos se ouvem antes de sair e tente de novo.",
                )
            },
            GOLD,
        ),
    }
}

impl App {
    pub(super) fn routes(&mut self, ui: &mut Ui, r: Rect, s: &View, c: &Controller) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let (title, detail, col) = contact_status(s);
        let eligible = s.gauges.voice >= 3;
        bg(ui, rect(x, y + 104., w, 88.), 10, tones().field);
        strong(ui, pos2(x + 16., y + 127.), &title, 14., col);
        paragraph(
            ui,
            rect(
                x + 16.,
                y + 143.,
                w - if eligible { 183. } else { 36. },
                43.,
            ),
            detail,
            12.8,
            tones().sub,
        );
        if eligible {
            let check = rect(r.right() - 154., y + 129., 138., 38.);
            if s.check.is_some_and(|v| v.age_secs < 3) {
                middle(
                    ui,
                    check.center(),
                    if s.check.is_some_and(|v| v.mutual == v.pairs) {
                        tr("Conferido")
                    } else {
                        tr("Consultando…")
                    },
                    BOLD,
                    13.,
                    col,
                );
            } else if button(
                ui,
                check,
                "survey",
                ic::ARROWS_CLOCKWISE,
                tr("Conferir"),
                Btn::Main,
            ) && let Err(e) = c.request(PeerCmd::CheckLinks)
            {
                self.notify(e.to_string());
            }
        }
        caption(ui, x + 5., y + 216., tr("PARTICIPANTE"));
        caption(ui, r.right() - 266., y + 216., tr("ROTA DESTE PC"));
        caption(ui, r.right() - 111., y + 216., tr("IDA E VOLTA"));
        let list = rect(x, y + 236., w, 201.);
        if s.links.is_empty() {
            bg(ui, list, 12, tones().body);
            middle(
                ui,
                list.center(),
                tr("As rotas vão aparecer quando alguém se conectar."),
                NORMAL,
                13.,
                tones().sub,
            );
        } else {
            let mut column = ui.new_child(UiBuilder::new().max_rect(list).id_salt("routes"));
            column.set_clip_rect(list);
            ScrollArea::vertical()
                .id_salt("peer-paths")
                .auto_shrink([false, false])
                .show(&mut column, |ui| {
                    for link in s.links.iter() {
                        let (row, _) = ui.allocate_exact_size(
                            vec2(ui.available_width() - 9., 46.),
                            Sense::hover(),
                        );
                        bg(ui, row, 8, tones().body);
                        let p = row.left_center();
                        let user = self.person(link.id);
                        let name = user.map_or(tr("Conectando…"), |p| p.profile.name.as_str());
                        self.member_avatar(
                            ui,
                            p + vec2(24., 0.),
                            29.,
                            link.id,
                            user.map_or(0, |p| p.profile.avatar),
                        );
                        strong(
                            ui,
                            p + vec2(49., 0.),
                            &fit(ui, name, w - 427., BOLD, 13.5),
                            13.5,
                            tones().fg,
                        );
                        if link.in_voice {
                            let role = match link.video {
                                Some(VideoEdge::FromSource) => tr("Origem"),
                                Some(VideoEdge::FromHelper) => tr("Me repassa"),
                                Some(VideoEdge::ToHelper) => tr("Voluntário"),
                                Some(VideoEdge::ToViewer) => tr("Recebe"),
                                None => tr("Na chamada"),
                            };
                            label(ui, pos2(r.right() - 362., p.y), role, 12., accent_ink());
                        }
                        let (path, color) = match link.path {
                            PathKind::Direct => (tr("Direta"), GREEN),
                            PathKind::Relay => (tr("Relay"), GOLD),
                            PathKind::Pending => (tr("Verificando…"), tones().sub),
                        };
                        strong(ui, pos2(r.right() - 266., p.y), path, 13., color);
                        text(
                            ui,
                            pos2(r.right() - 39., p.y),
                            Align2::RIGHT_CENTER,
                            &ping_label(link.rtt_ms),
                            BOLD,
                            13.,
                            tones().fg,
                        );
                    }
                });
        }
        paragraph(
            ui,
            rect(x, y + 452., w - 150., 48.),
            tr(
                "A rota indica como seu PC chega a cada pessoa. O repasse de vídeo é independente. A consulta de contatos vale por 15 segundos.",
            ),
            12.3,
            tones().muted,
        );
        button(
            ui,
            rect(r.right() - 128., y + 452., 128., 40.),
            "back-routes",
            ic::CARET_LEFT,
            tr("Voltar"),
            Btn::Sub,
        )
    }
}
