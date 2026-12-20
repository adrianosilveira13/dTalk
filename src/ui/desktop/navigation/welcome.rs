use super::*;

impl Desktop {
    pub(in crate::ui::desktop) fn welcome(&mut self, ui: &mut Ui, body: Rect) {
        let tight = body.height() < 630.;
        let pad = if tight { 18. } else { 26. };
        let size = vec2(
            (body.width() - 52.).min(901.),
            (body.height() - if tight { 24. } else { 50. }).min(630.),
        );
        let paper = Rect::from_center_size(body.center(), size);
        self.home.glass(ui, paper, 22);
        let content = paper.shrink(pad);
        let (x, y, w) = (content.left(), content.top() + 18., content.width());
        glyph(ui, pos2(x + 13., y), ic::HOUSE, 24., accent_ink());
        text(
            ui,
            pos2(x + 36., y),
            Align2::LEFT_CENTER,
            tr("Início"),
            HEAVY,
            21.,
            FG,
        );
        let profile = rect(content.right() - 206., y - 22., 206., 44.);
        let user = action(ui, profile, "home-settings");
        if user.hovered() || user.has_focus() {
            bg(ui, profile, 12, OVER);
        }
        self.home.photo.draw(
            ui,
            profile.left_center() + vec2(23., 0.),
            35.,
            self.home.prefs.profile.avatar,
        );
        strong(
            ui,
            profile.left_center() + vec2(50., -8.),
            &fit(ui, &self.home.prefs.profile.name, 119., BOLD, 14.),
            14.,
            FG,
        );
        label(
            ui,
            profile.left_center() + vec2(50., 9.),
            tr("Meu perfil"),
            12.,
            SUB,
        );
        glyph(
            ui,
            profile.right_center() - vec2(18., 0.),
            ic::GEAR_SIX,
            21.,
            SUB,
        );
        if tip(user, tr("Configurações do Manga")).clicked() {
            self.home.settings_dialog();
        }
        let tools_end = profile.left() - 12.;
        if self
            .updates
            .button(ui, rect(tools_end - 294., y - 17., 144., 34.))
        {
            self.home.updates_dialog();
        }
        if icon_btn(
            ui,
            square(pos2(tools_end - 125., y), 33.),
            "home-video",
            ic::MONITOR_PLAY,
            tr("Transmissão"),
            SUB,
        ) {
            self.home.video_preferences();
        }
        if button(
            ui,
            rect(tools_end - 104., y - 17., 102., 34.),
            "home-audio",
            ic::MICROPHONE,
            tr("Áudio"),
            Btn::Ghost,
        ) {
            if self.home.other_call {
                self.home.nav = Some(Nav::CallAudio);
            } else {
                self.home.microphone_dialog();
            }
        }
        line(
            ui,
            pos2(tools_end, y - 15.),
            pos2(tools_end, y + 15.),
            rim(),
        );
        let top = y + if tight { 34. } else { 43. };
        let tools_y = content.bottom() - if tight { 49. } else { 59. };
        let heading = tools_y - 31.;
        let cards_h = if tight { 81. } else { 91. };
        let cards_y = heading - cards_h - if tight { 28. } else { 38. };
        self.banner(
            ui,
            rect(x, top, w, cards_y - top - if tight { 14. } else { 18. }),
        );
        let half = (w - 15.) / 2.;
        for (i, ico, title, detail) in [
            (
                0,
                ic::PLUS_CIRCLE,
                tr("Criar servidor"),
                tr("Comece um grupo e convide amigos."),
            ),
            (
                1,
                ic::SIGN_IN,
                tr("Entrar com convite"),
                tr("Cole o código do servidor."),
            ),
        ] {
            let r = rect(x + (half + 15.) * i as f32, cards_y, half, cards_h);
            let hit = action(ui, r, ("welcome-add", i));
            hit.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), title));
            let hover = transition(
                ui.ctx(),
                hit.id.with("hot"),
                hit.hovered() || hit.has_focus(),
                0.14,
            );
            bg(
                ui,
                r,
                14,
                Color32::from_white_alpha(13 + (hover * 15.) as u8),
            );
            border(ui, r, 14, rim().lerp_to_gamma(accent_ink(), hover));
            let c = r.left_center() + vec2(38., 0.);
            bg(ui, square(c, 43.), 13, accent_surface());
            glyph(ui, c, ico, 25., accent_ink());
            strong(ui, c + vec2(35., -13.), title, 15., FG);
            glyph(
                ui,
                r.right_center() - vec2(20., 0.),
                ic::CARET_RIGHT,
                17.,
                SUB,
            );
            paragraph(
                ui,
                rect(c.x + 35., c.y + 2., r.width() - 110., 39.),
                detail,
                13.,
                SUB,
            );
            if hit.clicked() {
                if i == 0 {
                    self.home.create_peer();
                } else {
                    self.home.join_dialog();
                }
            }
        }
        text(
            ui,
            pos2(x, heading),
            Align2::LEFT_CENTER,
            tr("FERRAMENTAS"),
            HEAVY,
            12.,
            SUB,
        );
        if button(
            ui,
            rect(content.right() - 133., heading - 16., 133., 32.),
            "home-guide",
            ic::QUESTION,
            tr("Como usar"),
            Btn::Ghost,
        ) {
            self.home.dialog = Some(Dialog::Help);
        }
        let col = (w - 36.) / 4.;
        for (i, id, icon, title) in [
            (0, "reports", ic::CHART_LINE_UP, tr("Métricas locais")),
            (1, "relays", ic::GLOBE, tr("Relay próprio")),
            (2, "connection-check", ic::GAUGE, tr("Testar conexão")),
            (3, "share-app", ic::PACKAGE, tr("Pacotes")),
        ] {
            if button(
                ui,
                rect(
                    x + i as f32 * (col + 12.),
                    tools_y,
                    col,
                    content.bottom() - tools_y,
                ),
                id,
                icon,
                title,
                Btn::Sub,
            ) {
                match i {
                    0 => self.home.reports(),
                    1 => self.home.open_relays(),
                    2 => self.home.dialog = Some(Dialog::Quality),
                    _ => self.home.dialog = Some(Dialog::Packages),
                }
            }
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
        let title = server.map_or(tr("Reúna sua turma"), |info| info.name.as_str());
        let eyebrow = if started {
            tr("EM CHAMADA")
        } else if self.recent.is_some() && server.is_some_and(|s| Some(s.server) == self.recent) {
            tr("ÚLTIMO SERVIDOR")
        } else if server.is_some() {
            tr("SALVO NESTE PC")
        } else {
            tr("BEM-VINDO AO MANGA")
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
            tr("A chamada continua enquanto você navega pelos servidores.")
        } else if server.is_some() {
            tr("Escolha um servidor na barra superior para voltar a ele.")
        } else {
            tr("Crie um servidor ou entre com o convite de um amigo.")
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
                    tr("Voltar à chamada"),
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
                    tr("Abrir servidor"),
                    Btn::Main,
                ) {
                    self.home.nav = Some(Nav::Select(key));
                }
                if icon_btn(
                    ui,
                    square(b.right_center() + vec2(29., 0.), 36.),
                    "home-options",
                    ic::DOTS_THREE,
                    tr("Opções do servidor"),
                    FG,
                ) {
                    self.home
                        .server_options(s.clone(), self.open.contains_key(&key), false);
                }
            }
            None => {
                if button(
                    ui,
                    b,
                    "start-profile",
                    ic::USER_CIRCLE,
                    tr("Personalizar perfil"),
                    Btn::Soft,
                ) {
                    self.home.settings_dialog();
                }
            }
        }
    }
}
