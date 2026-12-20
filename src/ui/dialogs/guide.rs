use super::*;
use platform::PackageLink;

// Both the keyboard and the pointer go through the same button.
fn row(ui: &Ui, r: Rect, id: &str, icon: &str, title: &str, description: &str) -> bool {
    let hit = action(ui, r, id);
    hit.widget_info(|| {
        WidgetInfo::labeled(
            Role::Button,
            ui.is_enabled(),
            format!("{title}. {description}"),
        )
    });
    let over = hit.hovered() || hit.has_focus();
    bg(ui, r, 12, if over { tones().over } else { tones().panel });
    border(
        ui,
        r,
        12,
        if hit.has_focus() { accent_ink() } else { rim() },
    );
    let c = pos2(r.left() + 30., r.center().y);
    bg(ui, square(c, 36.), 10, accent_surface());
    glyph(ui, c, icon, 21., accent_ink());
    strong(ui, pos2(r.left() + 62., c.y - 10.), title, 15., tones().fg);
    let line = fit(ui, description, r.width() - 108., NORMAL, 13.);
    label(ui, pos2(r.left() + 62., c.y + 11.), &line, 13., tones().sub);
    glyph(
        ui,
        pos2(r.right() - 23., c.y),
        ic::CARET_RIGHT,
        17.,
        tones().sub,
    );
    let clicked = hit.clicked();
    if line != description {
        tip(hit, description);
    }
    clicked
}

impl App {
    pub(super) fn help(&mut self, ui: &Ui, r: Rect) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        for (i, (id, icon, title)) in [
            ("tutorial", ic::BOOK_OPEN, tr("Guia P2P")),
            ("open-packages", ic::PACKAGE, tr("Pacotes")),
            (
                "replay-welcome",
                ic::ARROW_COUNTER_CLOCKWISE,
                tr("Rever boas-vindas"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if button(
                ui,
                rect(x + (w + 10.) / 3. * i as f32, y + 51., (w - 20.) / 3., 40.),
                id,
                icon,
                title,
                Btn::Soft,
            ) {
                match i {
                    0 => self.dialog = Some(Dialog::Guide),
                    1 => self.dialog = Some(Dialog::Packages),
                    _ => self.nav = Some(Nav::Welcome),
                }
                return true;
            }
        }
        caption(ui, x, y + 110., tr("ATALHOS COM A JANELA ATIVA"));
        let list = rect(x, y + 136., w, 239.);
        bg(ui, list, 14, tones().panel);
        border(ui, list, 14, rim());
        let mut shortcuts = vec![
            ("Ctrl + Shift + M", tr("Microfone")),
            ("Ctrl + Shift + D", tr("Ativar ou silenciar o som")),
            ("Ctrl + Shift + S", tr("Transmitir ou encerrar")),
            ("Ctrl + Shift + H", tr("Sair da chamada")),
            (
                if cfg!(target_os = "macos") {
                    "⌘ K"
                } else {
                    "Ctrl + K"
                },
                tr("PV neste servidor"),
            ),
            ("Shift + Enter", tr("Nova linha no chat")),
            (
                if cfg!(target_os = "macos") {
                    "⌘ F"
                } else {
                    "Ctrl + F"
                },
                tr("Pesquisar no chat"),
            ),
            ("F11 / Esc", tr("Entrar ou sair da tela cheia")),
        ];
        if cfg!(target_os = "macos") {
            shortcuts.extend([
                ("⌘ ,", tr("Ajustes…")),
                ("⌘ W", tr("Fechar")),
                ("⌘ Q", tr("Sair do Manga")),
            ]);
        }
        let height = list.height() / shortcuts.len() as f32;
        for (i, (shortcut, desc)) in shortcuts.iter().enumerate() {
            let t = list.top() + (i as f32 + 0.5) * height;
            label(ui, pos2(x + 15., t), desc, 14., tones().fg);
            bg(
                ui,
                rect(r.right() - 153., t - 9.5, 138., 19.),
                6,
                accent_surface(),
            );
            middle(
                ui,
                pos2(r.right() - 84., t),
                shortcut,
                BOLD,
                12.,
                accent_ink(),
            );
            spoken_text(ui, rect(x, t - 12., w, 24.), &format!("{desc}, {shortcut}"));
        }
        if button(
            ui,
            rect(r.right() - 242., r.bottom() - 37., 242., 37.),
            "configure-keys",
            ic::GEAR,
            tr("Configurar atalhos"),
            Btn::Soft,
        ) {
            self.keys_dialog();
        }
        false
    }

    pub(super) fn guide(&mut self, ui: &Ui, r: Rect) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let banner = rect(x, y + 50., w, 110.);
        landscape(ui, &self.art, banner, 14);
        bg(ui, banner, 14, Color32::from_black_alpha(94));
        text(
            ui,
            pos2(x + 23., banner.center().y - 14.),
            Align2::LEFT_CENTER,
            tr("Seu grupo em uma chamada"),
            HEAVY,
            22.,
            Color32::WHITE,
        );
        label(
            ui,
            pos2(x + 23., banner.center().y + 14.),
            tr("Escolha um canal de voz para começar."),
            14.,
            Color32::WHITE,
        );
        let card = |i: f32| rect(x, y + 174. + i * 76., w, 66.);
        if row(
            ui,
            card(0.),
            "guide-share",
            ic::MONITOR_PLAY,
            tr("Sua primeira transmissão"),
            tr("Escolha uma janela, uma tela ou um vídeo de teste."),
        ) {
            if self.voice != 0 {
                self.show_picker();
            } else {
                self.notify(tr("Entre em um canal de voz e clique em Transmitir. Selecione Vídeo de teste para conferir a imagem antes de exibir o jogo.").to_owned());
            }
        }
        if row(
            ui,
            card(1.),
            "guide-invites",
            ic::USER_PLUS,
            tr("Convide seu grupo"),
            tr("Defina o acesso, a validade e o uso do convite."),
        ) {
            if self.admin() {
                self.invite_dialog();
            } else {
                self.notify(tr("O proprietário gera um convite por amigo. Fique online até ele entrar pela primeira vez. Depois, o acesso fica salvo no PC dele.").to_owned());
            }
        }
        if row(
            ui,
            card(2.),
            "guide-keys",
            ic::KEYBOARD,
            tr("Atalhos do teclado"),
            tr("Controle a chamada enquanto joga."),
        ) {
            self.keys_dialog();
        }
        let bot = r.bottom() - 38.;
        if button(
            ui,
            rect(x, bot, 116., 38.),
            "guide-back",
            ic::ARROW_LEFT,
            tr("Voltar"),
            Btn::Ghost,
        ) {
            self.dialog = Some(Dialog::Help);
        }
        if button(
            ui,
            rect(x + 122., bot, 190., 38.),
            "guide-local",
            ic::BOOK_OPEN,
            tr("Guia local (PT-BR)"),
            Btn::Sub,
        ) && let Err(e) = platform::open_guide(platform::Guide::Setup)
        {
            self.notify(e.to_string());
        }
        if button(
            ui,
            rect(x + 322., bot, 178., 38.),
            "guide-reports",
            ic::CHART_LINE_UP,
            tr("Métricas locais"),
            Btn::Sub,
        ) {
            self.reports();
        }
        if button(
            ui,
            rect(x + 510., bot, w - 510., 38.),
            "guide-packages",
            ic::PACKAGE,
            tr("Pacotes"),
            Btn::Soft,
        ) {
            self.dialog = Some(Dialog::Packages);
        }
        false
    }

    pub(super) fn packages_dialog(&mut self, ui: &Ui, r: Rect) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        label(
            ui,
            pos2(x, y + 49.),
            concat!("Manga ", env!("CARGO_PKG_VERSION"), "  ·  GitHub"),
            14.,
            tones().sub,
        );
        let mut open = None;
        for (i, (id, icon, title, desc, link)) in [
            (
                "windows",
                ic::WINDOWS_LOGO,
                tr("Instalador para Windows"),
                tr("Instalação para Windows 11 x64."),
                PackageLink::Installer,
            ),
            (
                "linux",
                ic::LINUX_LOGO,
                tr("Aplicativo para Linux"),
                tr("Pacote portátil para Linux x86-64."),
                PackageLink::Linux,
            ),
            (
                "portable",
                ic::FILE_ZIP,
                tr("Versão portátil"),
                tr("Windows x64. Extraia a pasta inteira antes de abrir o aplicativo."),
                PackageLink::Portable,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if row(
                ui,
                rect(x, y + 78. + i as f32 * 74., w, 65.),
                id,
                icon,
                title,
                desc,
            ) {
                open = Some(link);
            }
        }
        caption(ui, x, y + 310., tr("PARA DESENVOLVER"));
        for (i, (id, icon, title, link)) in [
            ("source", ic::CODE, tr("Código-fonte"), PackageLink::Source),
            (
                "protocol",
                ic::BOOK_OPEN,
                tr("Protocolo dTalk"),
                PackageLink::Protocol,
            ),
            (
                "checksums",
                ic::SHIELD_CHECK,
                tr("Somas SHA-256"),
                PackageLink::Checksums,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if button(
                ui,
                rect(x + (w + 10.) / 3. * i as f32, y + 335., (w - 20.) / 3., 40.),
                id,
                icon,
                title,
                Btn::Sub,
            ) {
                open = Some(link);
            }
        }
        if let Some(link) = open
            && link.open().is_err()
        {
            self.notify(tr("Não foi possível abrir o navegador padrão.").to_owned());
        }
        let bot = r.bottom() - 37.;
        if button(
            ui,
            rect(x, bot, 166., 37.),
            "packages-back",
            ic::ARROW_LEFT,
            tr("Guia do Manga"),
            Btn::Ghost,
        ) {
            self.dialog = Some(Dialog::Guide);
        }
        if self.dir.join("Pacotes").is_dir()
            && button(
                ui,
                rect(r.right() - 222., bot, 222., 37.),
                "packages-folder",
                ic::FOLDER_OPEN,
                tr("Abrir pasta local"),
                Btn::Soft,
            )
            && let Err(e) = platform::packages(&self.dir)
        {
            self.notify(e.to_string());
        }
        false
    }
}
