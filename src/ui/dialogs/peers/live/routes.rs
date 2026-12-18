use super::*;
use peer_rooms::{Controller, PathKind, VideoEdge};

fn contact_status(s: &View) -> (String, &'static str, Color32) {
    if s.gauges.voice == 2 {
        return (
            "Vocês estão em dois na chamada".into(),
            "Se você sair, a outra pessoa pode continuar no canal. A conferência entre os demais fica disponível a partir de três pessoas.",
            LILAC,
        );
    }
    if s.gauges.voice < 2 {
        return (
            "Contatos entre os demais participantes".into(),
            "Entre no canal de voz com pelo menos mais duas pessoas para conferir se elas já se encontraram.",
            LILAC,
        );
    }
    match s.check {
        None => (
            "Antes de sair da voz".into(),
            "Confira se os outros participantes do canal já informaram contato entre si.",
            LILAC,
        ),
        Some(v) if v.pairs == v.mutual => (
            if v.pairs == 1 {
                "Os dois participantes relataram contato".into()
            } else {
                format!("Contato mútuo nas {} duplas", v.pairs)
            },
            "Os dois lados de cada dupla relataram contato. A rede pode mudar depois desta consulta.",
            GREEN,
        ),
        Some(v) => (
            format!(
                "Contato mútuo em {} de {} {}",
                v.mutual,
                v.pairs,
                if v.pairs == 1 { "dupla" } else { "duplas" }
            ),
            if v.age_secs < 3 {
                "Consultando os participantes do seu canal de voz…"
            } else {
                "Falta uma confirmação. Confira se todos se ouvem antes de sair e tente de novo."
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
        bg(ui, rect(x, y + 104., w, 88.), 10, FIELD);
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
            SUB,
        );
        if eligible {
            let check = rect(r.right() - 154., y + 129., 138., 38.);
            if s.check.is_some_and(|v| v.age_secs < 3) {
                middle(
                    ui,
                    check.center(),
                    if s.check.is_some_and(|v| v.mutual == v.pairs) {
                        "Conferido"
                    } else {
                        "Consultando…"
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
                "Conferir",
                Btn::Main,
            ) && let Err(e) = c.request(PeerCmd::CheckLinks)
            {
                self.notify(e.to_string());
            }
        }
        caption(ui, x + 5., y + 216., "PARTICIPANTE");
        caption(ui, r.right() - 266., y + 216., "ROTA DESTE PC");
        caption(ui, r.right() - 111., y + 216., "IDA E VOLTA");
        let list = rect(x, y + 236., w, 201.);
        if s.links.is_empty() {
            bg(ui, list, 12, BODY);
            middle(
                ui,
                list.center(),
                "As rotas vão aparecer quando alguém se conectar.",
                NORMAL,
                13.,
                SUB,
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
                        bg(ui, row, 8, BODY);
                        let p = row.left_center();
                        let user = self.person(link.id);
                        let name = user.map_or("Conectando…", |p| p.profile.name.as_str());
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
                            FG,
                        );
                        if link.in_voice {
                            let role = match link.video {
                                Some(VideoEdge::FromSource) => "Origem",
                                Some(VideoEdge::FromHelper) => "Me repassa",
                                Some(VideoEdge::ToHelper) => "Voluntário",
                                Some(VideoEdge::ToViewer) => "Recebe",
                                None => "Na chamada",
                            };
                            label(ui, pos2(r.right() - 362., p.y), role, 12., LILAC);
                        }
                        let (path, color) = match link.path {
                            PathKind::Direct => ("Direta", GREEN),
                            PathKind::Relay => ("Relay", GOLD),
                            PathKind::Pending => ("Verificando…", SUB),
                        };
                        strong(ui, pos2(r.right() - 266., p.y), path, 13., color);
                        text(
                            ui,
                            pos2(r.right() - 39., p.y),
                            Align2::RIGHT_CENTER,
                            &ping_label(link.rtt_ms),
                            BOLD,
                            13.,
                            FG,
                        );
                    }
                });
        }
        paragraph(
            ui,
            rect(x, y + 452., w - 150., 48.),
            "A rota indica como seu PC chega a cada pessoa. O repasse de vídeo é independente. A consulta de contatos vale por 15 segundos.",
            12.3,
            MUTED,
        );
        button(
            ui,
            rect(r.right() - 128., y + 452., 128., 40.),
            "back-routes",
            ic::CARET_LEFT,
            "Voltar",
            Btn::Sub,
        )
    }
}
