use super::*;

pub(super) fn sounds(ui: &Ui, r: Rect, prefs: &mut audio::SoundSettings) -> Option<audio::Sound> {
    use audio::Sound::*;
    let x = r.left();
    slider(
        ui,
        rect(x, r.top(), r.width(), 50.),
        tr("Volume dos avisos"),
        &mut prefs.volume,
    );
    let top = r.top() + 63.;
    let height = (r.bottom() - top - 5.) / audio::Sound::ALL.len() as f32;
    let mut play = None;
    for (index, cue) in audio::Sound::ALL.into_iter().enumerate() {
        let (icon, title) = match cue {
            Join => (ic::SIGN_IN, tr("Entrar em um canal de voz")),
            PeerJoined => (ic::USER_PLUS, tr("Alguém entrou no canal")),
            PeerLeft => (ic::USER_MINUS, tr("Alguém saiu do canal")),
            MicOn => (ic::MICROPHONE, tr("Meu microfone foi ativado")),
            MicOff => (ic::MICROPHONE_SLASH, tr("Meu microfone foi silenciado")),
            StreamStarted => (ic::MONITOR_PLAY, tr("Início da transmissão")),
            StreamEnded => (ic::STOP_CIRCLE, tr("Fim da transmissão")),
            Message => (ic::CHAT_CIRCLE, tr("Mensagem privada recebida")),
        };
        let y = top + height * (index as f32 + 0.5);
        let right = r.right();
        if index > 0 {
            line(
                ui,
                pos2(x, y - height / 2.),
                pos2(right, y - height / 2.),
                tones().line,
            );
        }
        let mut enabled = prefs.enabled(cue);
        let row = rect(x, y - height / 2., r.width() - 118., height);
        let label = switch_label(ui, row, ("sound", index));
        glyph(
            ui,
            pos2(x + 13., y),
            icon,
            21.,
            if enabled { accent_ink() } else { tones().muted },
        );
        strong(
            ui,
            pos2(x + 37., y),
            title,
            14.,
            if enabled || label.hovered() {
                tones().fg
            } else {
                tones().sub
            },
        );
        let preview = square(pos2(right - 81., y), 31.);
        if enabled && prefs.volume > 0. {
            if icon_btn(
                ui,
                preview,
                &format!("listen-{index}"),
                ic::PLAY,
                &interpolate("Ouvir · {title}", &[&title]),
                tones().sub,
            ) {
                play = Some(cue);
            }
        } else {
            glyph(ui, preview.center(), ic::PLAY, 19., tones().dim);
        }
        if label.clicked() {
            enabled = !enabled;
        }
        named_switch(
            ui,
            rect(right - 48., y - 16., 48., 32.),
            &format!("sound-toggle-{index}"),
            title,
            &mut enabled,
        );
        if enabled != prefs.enabled(cue) {
            prefs.set_enabled(cue, enabled);
        }
    }
    play
}

impl Preferences {
    pub(super) fn profile(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        draft: &mut Settings,
        app: &mut App,
    ) -> bool {
        let (x, y, w) = (r.left(), r.top(), r.width());
        let preview = rect(x, y, w, r.height() - 231.);
        landscape(ui, &app.art, preview, 13);
        let shade = glass(tones().base, 218);
        let strip = rect(x, preview.bottom() - 57., w, 57.);
        ui.painter().rect_filled(
            strip,
            CornerRadius {
                sw: 13,
                se: 13,
                nw: 0,
                ne: 0,
            },
            shade,
        );
        let c = pos2(x + 61., strip.top());
        ui.painter().circle_filled(c, 44., tones().panel);
        app.photo.draw(ui, c, 80., draft.profile.avatar);
        app.photo_controls(ui, strip);
        let name = clean_name(&self.name).unwrap_or_else(|| draft.profile.name.clone());
        text(
            ui,
            pos2(x + 122., strip.center().y),
            Align2::LEFT_CENTER,
            &fit(ui, &name, (w - 372.).max(65.), HEAVY, 19.),
            HEAVY,
            19.,
            tones().fg,
        );
        let top = preview.bottom() + 29.;
        caption(ui, x, top, tr("NOME DE EXIBIÇÃO"));
        let field = input(
            ui,
            rect(x, top + 16., w, 43.),
            "nick",
            &mut self.name,
            tr("Seu apelido"),
            MAX_NAME,
        );
        #[cfg(debug_assertions)]
        qa::target("prefs-nick", field.rect.center());
        ui.ctx()
            .accesskit_node_builder(field.id, |node| node.set_label(tr("NOME DE EXIBIÇÃO")));
        if field.changed() {
            self.renaming = true;
        }
        let valid = clean_name(&self.name).is_some();
        let count = format!("{} / {MAX_NAME}", self.name.chars().count());
        text(
            ui,
            pos2(r.right(), top),
            Align2::RIGHT_CENTER,
            &count,
            BOLD,
            12.,
            tones().muted,
        );
        label(
            ui,
            pos2(x, top + 77.),
            if valid {
                tr("O nome é atualizado ao pressionar Enter ou sair do campo.")
            } else {
                tr("Digite um nome válido. Seu nome anterior foi mantido.")
            },
            12.5,
            if valid { tones().muted } else { GOLD },
        );
        caption(ui, x, top + 116., tr("AVATAR PADRÃO"));
        let step = (w - 64.) / 7.;
        for i in 0..8 {
            let c = pos2(x + 32. + i as f32 * step, top + 166.);
            let a = action(ui, square(c, 60.), ("ava", i));
            if a.clicked() {
                draft.profile.avatar = i;
            }
            let current = draft.profile.avatar == i;
            a.widget_info(|| {
                WidgetInfo::selected(
                    Role::RadioButton,
                    a.enabled(),
                    current,
                    format!("{} {}", tr("AVATAR PADRÃO"), i + 1),
                )
            });
            avatar(ui, c, 51., i);
            if current || a.hovered() || a.has_focus() {
                ui.painter().circle_stroke(
                    c,
                    29.,
                    Stroke::new(
                        2.,
                        if a.has_focus() {
                            tones().fg
                        } else if current {
                            accent_ink()
                        } else {
                            tones().dim
                        },
                    ),
                );
            }
            if current {
                let tick = c + vec2(20., 19.);
                ui.painter().circle_filled(tick, 11., tones().panel);
                solid(ui, tick, ic::CHECK_CIRCLE, 19., accent_ink());
            }
        }
        field.lost_focus()
    }
}

pub(super) fn video(ui: &Ui, r: Rect, draft: &mut Settings) {
    let (x, y, w) = (r.left(), r.top(), r.width());
    caption(ui, x, y + 12., tr("CODIFICADOR H.264"));
    let mut index = Codec::ALL
        .iter()
        .position(|v| *v == draft.codec)
        .unwrap_or(0);
    cycle(
        ui,
        rect(x, y + 30., w, 43.),
        "codec",
        draft.codec.label(),
        Codec::ALL.len(),
        &mut index,
    );
    draft.codec = Codec::ALL[index];
    label(
        ui,
        pos2(x, y + 94.),
        if cfg!(target_os = "macos") {
            tr("A codificação de vídeo usa o VideoToolbox do macOS.")
        } else {
            tr("Se o codificador da placa de vídeo não iniciar, o Manga tenta usar a CPU.")
        },
        13.,
        tones().sub,
    );
    let left = (w - 20.) * 0.56;
    caption(ui, x, y + 139., tr("RESOLUÇÃO"));
    caption(ui, x + left + 20., y + 139., tr("TAXA DE QUADROS"));
    let mut res = match draft.quality.height {
        720 => 0,
        1440 => 2,
        _ => 1,
    };
    let mut fps = usize::from(draft.quality.fps == 60);
    tabs(
        ui,
        rect(x, y + 156., left, 42.),
        "resolution",
        &["720p", "1080p", "1440p"],
        &mut res,
    );
    tabs(
        ui,
        rect(x + left + 20., y + 156., w - left - 20., 42.),
        "fps",
        &["30 FPS", "60 FPS"],
        &mut fps,
    );
    draft.quality = Quality {
        height: [720, 1080, 1440][res],
        fps: [30, 60][fps],
    };
    line(
        ui,
        pos2(x, y + 228.),
        pos2(r.right(), y + 228.),
        tones().line,
    );
    toggle(
        ui,
        rect(x, y + 246., w, 32.),
        "video-cursor",
        tr("Mostrar o cursor na transmissão"),
        &mut draft.cursor,
    );
    label(
        ui,
        pos2(x, y + 292.),
        if cfg!(any(target_os = "linux", target_os = "macos")) {
            tr("A mudança vale para a próxima seleção de tela ou janela.")
        } else {
            tr("Os participantes veem o ponteiro da janela ou tela compartilhada.")
        },
        13.,
        tones().sub,
    );
    toggle(
        ui,
        rect(x, y + 323., w, 32.),
        "video-chat",
        tr("Mostrar o chat na chamada"),
        &mut draft.chat,
    );
    label(
        ui,
        pos2(x, y + 369.),
        tr("Exibe as mensagens ao lado do vídeo na sua janela."),
        13.,
        tones().sub,
    );
}

pub(super) fn voice(ui: &Ui, r: Rect, profile: &mut audio::VoiceProfile) -> bool {
    use audio::VoiceMode::{Custom, Direct, Focused};
    let (x, y, w) = (r.left(), r.top(), r.width());
    let modes = [Focused, Direct, Custom];
    let mut index = modes.iter().position(|mode| *mode == profile.mode).unwrap();
    tabs(
        ui,
        rect(x, y, w, 44.),
        "voice-profile",
        &[tr("Voz focada"), tr("Entrada direta"), tr("Personalizado")],
        &mut index,
    );
    profile.mode = modes[index];
    let description = match profile.mode {
        Focused => tr("Padrão para conversas. Reduz sons do ambiente e equilibra a voz."),
        Direct => tr("Transmite o sinal do microfone sem os filtros do Manga."),
        Custom => tr("Escolha os filtros. O Manga lembra sua combinação ao trocar de perfil."),
    };
    label(ui, pos2(x, y + 70.), description, 13., tones().sub);
    let mut effects = profile.processing();
    for (i, (title, hint, setting)) in [
        (
            tr("Isolamento de ruídos"),
            tr("Reduz vento, ventilador, teclas e cliques."),
            &mut effects.isolation,
        ),
        (
            tr("Cancelamento de eco"),
            tr("Reduz o retorno da chamada quando você usa alto-falantes."),
            &mut effects.echo,
        ),
        (
            tr("Ganho automático"),
            tr("Equilibra sua voz quando você se aproxima ou se afasta do microfone."),
            &mut effects.gain,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let top = y + 100. + 78. * i as f32;
        line(
            ui,
            pos2(x, top - 6.),
            pos2(r.right(), top - 6.),
            tones().line,
        );
        let id = ["voice-isolation", "voice-echo", "voice-gain"][i];
        toggle(ui, rect(x, top + 3., w, 33.), id, title, setting);
        label(ui, pos2(x, top + 49.), hint, 12.8, tones().sub);
    }
    profile.edit(effects);
    line(
        ui,
        pos2(x, y + 330.),
        pos2(r.right(), y + 330.),
        tones().line,
    );
    label(
        ui,
        pos2(x, y + 361.),
        tr("Mudar um filtro ativa o perfil Personalizado."),
        12.5,
        tones().muted,
    );
    button(
        ui,
        rect(r.right() - 188., y + 343., 188., 36.),
        "test-voice",
        ic::MICROPHONE,
        tr("Testar microfone"),
        Btn::Soft,
    )
}

pub(super) fn shortcuts(ui: &Ui, r: Rect, draft: &mut Settings) {
    let (x, y, w) = (r.left(), r.top(), r.width());
    toggle(
        ui,
        rect(x, y, w, 32.),
        "game-shortcuts",
        tr("Usar atalhos com o jogo em foco"),
        &mut draft.game_keys,
    );
    label(
        ui,
        pos2(x, y + 46.),
        tr("Os atalhos do jogo controlam a chamada ativa em qualquer servidor."),
        13.,
        tones().sub,
    );
    line(ui, pos2(x, y + 65.), pos2(r.right(), y + 65.), tones().line);
    toggle(
        ui,
        rect(x, y + 75., w, 32.),
        "talk-enabled",
        tr("Apertar para falar"),
        &mut draft.talk.enabled,
    );
    let mut selected = TalkKey::ALL
        .iter()
        .position(|k| *k == draft.talk.key)
        .unwrap();
    let key_control = rect(r.right() - 229., y + 74., 158., 34.);
    #[cfg(debug_assertions)]
    qa::target("talk-key-prev", key_control.left_center() + vec2(18., 0.));
    cycle(
        ui,
        key_control,
        "talk-key",
        draft.talk.key.name(),
        TalkKey::ALL.len(),
        &mut selected,
    );
    draft.talk.key = TalkKey::ALL[selected];
    label(
        ui,
        pos2(x, y + 126.),
        if cfg!(any(target_os = "linux", target_os = "macos")) {
            tr("Com o Manga em foco, segure a tecla para falar e solte para silenciar.")
        } else {
            tr("Segure a tecla para falar, inclusive no jogo. Solte para silenciar.")
        },
        13.,
        tones().sub,
    );
    let microphone = if draft.talk.enabled {
        tr("Pausar ou retomar a tecla de fala")
    } else {
        tr("Ligar ou desligar o microfone")
    };
    for (i, (action, global, local)) in [
        (microphone, "F8", "M"),
        (tr("Ativar ou silenciar o som"), "F9", "D"),
        (tr("Encerrar sua transmissão"), "F10", ""),
        (tr("Transmitir ou encerrar"), "", "S"),
        (tr("Sair da chamada"), "", "H"),
    ]
    .into_iter()
    .enumerate()
    {
        let top = y + 179. + i as f32 * 36.;
        if i == 0 {
            caption(ui, x, top - 23., tr("AÇÃO"));
            caption(ui, x + w - 268., top - 23., tr("NO JOGO"));
            caption(ui, x + w - 124., top - 23., tr("NO MANGA"));
        }
        line(
            ui,
            pos2(x, top - 5.),
            pos2(r.right(), top - 5.),
            tones().line,
        );
        label(ui, pos2(x, top + 16.), action, 13.5, tones().fg);
        for (key, left, color) in [
            (
                global,
                r.right() - 268.,
                if draft.game_keys {
                    accent_ink()
                } else {
                    tones().muted
                },
            ),
            (local, r.right() - 124., tones().sub),
        ] {
            if key.is_empty() {
                label(ui, pos2(left + 8., top + 16.), "—", 13., tones().muted);
            } else {
                let keycap = rect(left, top + 2., 124., 28.);
                bg(ui, keycap, 6, tones().field);
                middle(
                    ui,
                    keycap.center(),
                    &format!("Ctrl + Shift + {key}"),
                    BOLD,
                    12.5,
                    color,
                );
            }
        }
    }
    line(
        ui,
        pos2(x, y + 354.),
        pos2(r.right(), y + 354.),
        tones().line,
    );
    label(
        ui,
        pos2(x, y + 374.),
        tr("Ctrl + F busca ajustes. F1 na janela principal mostra os demais atalhos."),
        12.5,
        tones().sub,
    );
}
