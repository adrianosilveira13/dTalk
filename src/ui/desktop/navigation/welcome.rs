use super::*;

impl Desktop {
    pub(in crate::ui::desktop) fn welcome(&mut self, ui: &mut Ui, body: Rect) {
        let w = (body.width() - 64.).min(1030.);
        let x = body.center().x - w / 2.;
        let tight = body.height() < 665.;
        let y = body.top() + if tight { 35. } else { 50. };
        text(
            ui,
            pos2(x, y),
            Align2::LEFT_CENTER,
            "Início",
            HEAVY,
            25.,
            FG,
        );
        let audio = if self.home.other_call { 188. } else { 106. };
        if self
            .updates
            .button(ui, rect(x + w - 292. - audio, y - 17., 144., 34.))
        {
            self.home.updates_dialog();
        }
        if button(
            ui,
            rect(x + w - 142. - audio, y - 17., audio, 34.),
            "home-audio",
            ic::MICROPHONE,
            if self.home.other_call {
                "Áudio da chamada"
            } else {
                "Áudio"
            },
            Btn::Ghost,
        ) {
            if self.home.other_call {
                self.home.nav = Some(Nav::CallAudio);
            } else {
                self.home.microphone_dialog();
            }
        }
        if button(
            ui,
            rect(x + w - 134., y - 17., 134., 34.),
            "home-guide",
            ic::BOOK_OPEN,
            "Como usar",
            Btn::Sub,
        ) && let Err(err) = platform::open_guide(platform::Guide::Setup)
        {
            self.home.notify(err.to_string());
        }
        let top = y + if tight { 36. } else { 48. };
        let height = (body.height() * 0.368).clamp(217., 326.);
        let banner = rect(x, top, w, height);
        self.banner(ui, banner);
        let y = banner.bottom() + if tight { 24. } else { 36. };
        text(
            ui,
            pos2(x, y),
            Align2::LEFT_CENTER,
            if self.saved.is_empty() {
                "Personalize o Manga"
            } else {
                "Adicionar servidor"
            },
            HEAVY,
            17.,
            FG,
        );
        let half = (w - 16.) / 2.;
        let cards = (body.height() * 0.16).clamp(103., 139.);
        let new_user = self.saved.is_empty();
        let actions = if new_user {
            [
                (
                    0,
                    ic::USER_GEAR,
                    "Seu perfil",
                    "Escolha seu nome e avatar para novos servidores.",
                ),
                (
                    1,
                    ic::MONITOR_PLAY,
                    "Transmissão",
                    "Escolha a resolução e a taxa de quadros para jogar.",
                ),
            ]
        } else {
            [
                (
                    0,
                    ic::PLUS,
                    "Criar servidor",
                    "Dê um nome ao grupo e convide seus amigos.",
                ),
                (
                    1,
                    ic::SIGN_IN,
                    "Entrar com convite",
                    "Cole o código recebido de um amigo para entrar.",
                ),
            ]
        };
        for (i, ico, title, detail) in actions {
            let r = rect(x + (half + 16.) * i as f32, y + 24., half, cards);
            let hit = action(ui, r, ("welcome-add", i));
            bg(ui, r, 15, if hit.hovered() { FIELD } else { PANEL });
            border(ui, r, 15, if hit.hovered() { LILAC } else { LINE });
            let c = r.left_center() + vec2(38., 0.);
            let primary = i == 0;
            bg(
                ui,
                square(c, 44.),
                14,
                if primary { SELECT } else { rgb(0x243e3b) },
            );
            glyph(ui, c, ico, 23., if primary { LILAC } else { GREEN });
            strong(ui, c + vec2(38., -21.), title, 15.5, FG);
            glyph(
                ui,
                r.right_center() - vec2(20., 0.),
                ic::CARET_RIGHT,
                16.,
                MUTED,
            );
            paragraph(
                ui,
                rect(c.x + 38., c.y - 5., r.width() - 115., 52.),
                detail,
                13.,
                SUB,
            );
            if hit.clicked() {
                if new_user {
                    if primary {
                        self.home.settings_dialog();
                    } else {
                        self.home.video_preferences();
                    }
                } else if primary {
                    self.home.create_peer();
                } else {
                    self.home.join_dialog();
                }
            }
        }
        let y = y + cards + if tight { 55. } else { 68. };
        line(ui, pos2(x, y), pos2(x + w, y), LINE);
        let y = y + 17.;
        if button(
            ui,
            rect(x, y, 164., 37.),
            "reports",
            ic::CHART_LINE_UP,
            "Métricas locais",
            Btn::Ghost,
        ) {
            self.home.reports();
        }
        if button(
            ui,
            rect(x + 170., y, 152., 37.),
            "relays",
            ic::GLOBE,
            "Relay próprio",
            Btn::Ghost,
        ) {
            self.home.open_relays();
        }
        if button(
            ui,
            rect(x + 328., y, 181., 37.),
            "connection-check",
            ic::GAUGE,
            "Testar conexão",
            Btn::Ghost,
        ) {
            self.home.dialog = Some(Dialog::Quality);
        }
        if self.home.dir.join("Pacotes").is_dir()
            && button(
                ui,
                rect(x + w - 185., y, 185., 37.),
                "share-app",
                ic::FOLDER_OPEN,
                "Enviar o Manga",
                Btn::Soft,
            )
            && let Err(e) = platform::packages(&self.home.dir)
        {
            self.home.notify(e.to_string());
        }
    }

    fn banner(&mut self, ui: &Ui, r: Rect) {
        landscape(ui, &self.home.art, r, 18);
        // A left-to-right veil keeps text legible without losing the scenery.
        let mut veil = Mesh::default();
        for j in 0..=25 {
            let t = j as f32 / 25.;
            let v = (r.height() * t).min(r.height() * (1. - t)).clamp(0., 18.);
            let edge = 18. - (324. - (18. - v) * (18. - v)).sqrt();
            let y = r.top() + r.height() * t;
            let first = veil.vertices.len() as u32;
            for (x, alpha) in [
                (r.left() + edge, 232),
                (r.left() + r.width() * 0.37, 176),
                (r.right() - edge, 17),
            ] {
                veil.colored_vertex(
                    pos2(x, y),
                    Color32::from_rgba_unmultiplied(11, 10, 34, alpha),
                );
            }
            if first >= 3 {
                for k in first..first + 2 {
                    veil.add_triangle(k - 3, k - 2, k);
                    veil.add_triangle(k - 2, k, k + 1);
                }
            }
        }
        ui.painter().add(veil);
        border(ui, r, 18, Color32::from_white_alpha(24));
        let call = self.call();
        let recent = call.or(self.recent);
        let server = recent
            .and_then(|id| self.saved.iter().find(|s| s.server == id))
            .or_else(|| self.saved.first());
        let started = call.is_some() && server.is_some_and(|s| Some(s.server) == call);
        let margin = (r.width() * 0.047).clamp(24., 48.);
        let x = r.left() + margin;
        let y = r.center().y;
        let title = server.map_or("Reúna sua turma", |info| info.name.as_str());
        let eyebrow = if started {
            "EM CHAMADA"
        } else if self.recent.is_some() && server.is_some_and(|s| Some(s.server) == self.recent) {
            "ÚLTIMO SERVIDOR"
        } else if server.is_some() {
            "SALVO NESTE PC"
        } else {
            "BEM-VINDO AO MANGA"
        };
        if started {
            ui.painter().circle_filled(pos2(x + 4., y - 77.), 4., GREEN);
        }
        text(
            ui,
            pos2(x + if started { 18. } else { 0. }, y - 77.),
            Align2::LEFT_CENTER,
            eyebrow,
            HEAVY,
            11.5,
            if started { GREEN } else { rgb(0xd7caff) },
        );
        let sz = (r.width() * 0.045).clamp(30., 43.);
        let name = fit(ui, title, r.width() - margin * 2., HEAVY, sz);
        text(
            ui,
            pos2(x, y - 41.),
            Align2::LEFT_CENTER,
            &name,
            HEAVY,
            sz,
            FG,
        );
        let desc = if started {
            "A chamada continua enquanto você navega pelos servidores."
        } else if server.is_some() {
            "Para voltar, clique no ícone do servidor na barra lateral."
        } else {
            "Converse por voz, mande mensagens e transmita sua tela para os amigos."
        };
        paragraph(
            ui,
            rect(x, y - 8., (r.width() * 0.73).min(454.), 47.),
            desc,
            14.,
            rgb(0xe7e4fc),
        );
        let b = rect(x, y + 42., 202., 43.);
        match server {
            Some(_) if started => {
                if button(
                    ui,
                    b,
                    "resume-call",
                    ic::HEADPHONES,
                    "Voltar à chamada",
                    Btn::Main,
                ) {
                    self.home.nav = Some(Nav::ReturnToCall);
                }
            }
            Some(s) => {
                let key = s.server;
                if button(
                    ui,
                    b,
                    "resume-server",
                    ic::ARROW_RIGHT,
                    "Abrir servidor",
                    Btn::Main,
                ) {
                    self.home.nav = Some(Nav::Select(key));
                }
                if icon_btn(
                    ui,
                    square(b.right_center() + vec2(29., 0.), 36.),
                    "home-options",
                    ic::DOTS_THREE,
                    "Opções do servidor",
                    FG,
                ) {
                    self.home
                        .server_options(s.clone(), self.open.contains_key(&key), false);
                }
            }
            None => {
                if button(ui, b, "start-group", ic::PLUS, "Criar servidor", Btn::Main) {
                    self.home.create_peer();
                }
                if button(
                    ui,
                    b.translate(vec2(215., 0.)),
                    "start-invite",
                    ic::SIGN_IN,
                    "Entrar com convite",
                    Btn::Sub,
                ) {
                    self.home.join_dialog();
                }
            }
        }
    }
}
