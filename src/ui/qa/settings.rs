//! Settings use only synthetic devices and profiles in this build.
use super::*;

pub(super) fn personal() -> Vec<(f32, Step)> {
    vec![
        (0.65, Tap("home-settings")),
        (1.04, Shot("painel-perfil")),
        (1.31, Tap("prefs-nick")),
        (1.61, Type(" Lima")),
        (1.99, Tap(r#"("ava", 2)"#)),
        (2.40, Shot("painel-nome")),
        (2.74, Modified(Key::F, Modifiers::CTRL)),
        (3.02, Type("isolamento de ruidos")),
        (3.38, Shot("painel-busca")),
        (3.61, Hit(Key::Escape)),
        (3.95, Tap(r#"("audio-device", false, "qa-0")"#)),
        (4.21, Tap("mic-isolation")),
        (4.53, Shot("painel-entrada")),
        (4.9, Tap("prefs-Output")),
        (5.2, Tap(r#"("audio-device", true, "out-0")"#)),
        (5.5, Tap("voice-volume-40")),
        (5.79, Tap("game-volume-50")),
        (6.1, Shot("painel-saida")),
        (6.45, Tap("prefs-Video")),
        (6.78, Tap(r#"("resolution", 0)"#)),
        (7.08, Tap(r#"("fps", 0)"#)),
        (7.36, Tap("video-cursor")),
        (7.65, Tap("video-chat")),
        (8.01, Shot("painel-video")),
        (8.32, Tap("prefs-Keys")),
        (8.60, Tap("game-shortcuts")),
        (8.91, Shot("painel-atalhos")),
        (9.23, Tap("prefs-Updates")),
        (9.58, Shot("painel-atualizacoes")),
        (9.92, Tap("prefs-done")),
        (10.2, Shot("painel-fechado")),
        (10.6, Close),
    ]
}
pub(super) fn compact() -> Vec<(f32, Step)> {
    vec![
        (0.65, Tap("home-settings")),
        (1.0, Shot("painel-reaberto")),
        (1.36, Tap("find-settings")),
        (1.66, Type("Saída")),
        (2.01, Shot("busca-compacta")),
        (2.34, Hit(Key::Escape)),
        (2.67, Tap("find-settings")),
        (2.90, Type("xyzxyz")),
        (3.23, Shot("busca-vazia")),
        (3.54, Tap("clear-filter")),
        (3.88, Tap("prefs-Mic")),
        (4.17, Shot("microfone-compacto")),
        (4.50, Tap("prefs-Video")),
        (4.84, Shot("video-compacto")),
        (5.18, Tap("prefs-Keys")),
        (5.51, Shot("atalhos-compactos")),
        (5.76, Hit(Key::Escape)),
        (6.05, Shot("compacto-fechado")),
        (6.38, Tap("home-settings")),
        (6.65, Modified(Key::F, Modifiers::CTRL)),
        (6.94, Type("audio")),
        (7.22, Shot("busca-audio")),
        (7.49, Hit(Key::ArrowDown)),
        (7.76, Shot("busca-proximo")),
        (8.04, Hit(Key::ArrowUp)),
        (8.33, Shot("busca-anterior")),
        (8.62, Hit(Key::Enter)),
        (8.91, Tap("prefs-Profile")),
        (9.20, Tap("prefs-nick")),
        (9.48, Type(" QA")),
        (9.77, Shot("editando-ao-sair")),
        (10.06, Close),
    ]
}
pub(super) fn live() -> Vec<(f32, Step)> {
    vec![
        (0.72, Tap("server-1")),
        (1.26, Await(Await::Ready)),
        (1.72, Tap("channel-Voice-0")),
        (2.28, StartDemo),
        (3.42, Shot("ajustes-ao-vivo")),
        (3.71, Secondary(r#"("profile-audio", BarMic)"#)),
        (3.86, Shot("rapido-transmitindo")),
        (3.97, Tap("quick-settings")),
        (4.14, Tap(r#"("audio-device", false, "qa-0")"#)),
        (4.52, Tap("mic-isolation")),
        (4.85, Shot("entrada-ao-vivo")),
        (5.15, Tap("prefs-Output")),
        (5.57, Tap(r#"("audio-device", true, "out-0")"#)),
        (5.86, Tap("voice-volume-50")),
        (6.22, Shot("saida-ao-vivo")),
        (6.52, Tap("prefs-Video")),
        (6.88, Tap(r#"("resolution", 0)"#)),
        (7.08, Tap(r#"("fps", 0)"#)),
        (9.18, Shot("video-ao-vivo")),
        (9.48, Tap("prefs-Profile")),
        (9.79, Tap("prefs-nick")),
        (10.06, Type(" Lima")),
        (10.4, Tap(r#"("ava", 2)"#)),
        (10.89, Shot("perfil-ao-vivo")),
        (11.20, Hit(Key::Escape)),
        (11.62, Shot("chamada-mantida")),
        (11.92, Tap("desktop-home")),
        (12.31, Tap("home-settings")),
        (12.71, Tap("prefs-Output")),
        (12.99, Tap("game-volume-25")),
        (13.32, Shot("padrao-durante-chamada")),
        (13.61, Hit(Key::Escape)),
        (13.93, Tap("back-to-call")),
        (14.35, Shot("volume-herdado")),
        (14.70, Close),
    ]
}
pub(super) fn saved() -> Vec<(f32, Step)> {
    vec![
        (0.7, Tap("server-1")),
        (1.30, Await(Await::Ready)),
        (1.71, Shot("sala-restaurada")),
        (2.04, Secondary(r#"("profile-audio", BarMic)"#)),
        (2.22, Tap("quick-settings")),
        (2.4, Tap("restore-category")),
        (2.74, Tap("prefs-Output")),
        (3.06, Tap("restore-category")),
        (3.39, Tap("prefs-Video")),
        (3.76, Tap("restore-category")),
        (4.11, Shot("padroes-restaurados")),
        (4.44, Hit(Key::Escape)),
        (4.77, Close),
    ]
}

pub(super) fn filters() -> Vec<(f32, Step)> {
    vec![
        (0.64, Tap("server-1")),
        (1.20, Await(Await::Ready)),
        (1.52, Tap("channel-Voice-0")),
        (1.76, Modified(Key::M, Modifiers::CTRL | Modifiers::SHIFT)),
        (1.95, Tap("group-settings")),
        (2.34, Modified(Key::F, Modifiers::CTRL)),
        (2.62, Type("ganho automatico")),
        (2.93, Shot("voz-focada")),
        (3.19, Hit(Key::Escape)),
        (3.50, Tap(r#"("voice-profile", 1)"#)),
        (3.82, Shot("voz-direta")),
        (4.14, Tap(r#"("voice-profile", 2)"#)),
        (4.46, Tap("voice-echo")),
        (4.76, Shot("voz-sem-eco")),
        (5.08, Tap("voice-gain")),
        (5.37, Shot("voz-sem-ganho")),
        (5.68, Tap(r#"("voice-profile", 0)"#)),
        (5.98, Shot("voz-padrao")),
        (6.30, Tap(r#"("voice-profile", 2)"#)),
        (6.61, Shot("voz-personalizada")),
        (6.93, Tap("test-voice")),
        (7.24, Shot("voz-teste")),
        (7.55, Hit(Key::Escape)),
        (7.90, Shot("voz-mantida")),
        (8.21, Close),
    ]
}

pub(super) fn filters_saved() -> Vec<(f32, Step)> {
    vec![
        (0.67, Tap("server-1")),
        (1.27, Await(Await::Ready)),
        (1.61, Tap("group-settings")),
        (1.94, Tap("prefs-Voice")),
        (2.27, Shot("voz-salva")),
        (2.6, Tap("restore-category")),
        (2.93, Shot("voz-restaurada")),
        (3.28, Hit(Key::Escape)),
        (3.59, Close),
    ]
}

pub(super) fn talk() -> Vec<(f32, Step)> {
    vec![
        (0.65, Tap("server-1")),
        (1.22, Await(Await::Ready)),
        (1.57, Tap("channel-Voice-0")),
        (1.94, Tap("group-settings")),
        (2.27, Tap("prefs-Keys")),
        (2.61, Shot("tecla-inicio")),
        (2.93, Tap(r#"("cycle", "talk-key")"#)),
        (3.31, Tap("talk-enabled")),
        (3.66, Shot("tecla-ativa")),
        (3.99, Hit(Key::Escape)),
        (4.35, Shot("tecla-chamada")),
        (4.66, Tap("server-2")),
        (5.31, Await(Await::Ready)),
        (5.68, Shot("tecla-outro")),
        (5.95, Close),
    ]
}

pub(super) fn talk_saved() -> Vec<(f32, Step)> {
    vec![
        (0.70, Tap("home-settings")),
        (1.16, Tap("prefs-Keys")),
        (1.52, Shot("tecla-salva")),
        (1.86, Tap("talk-enabled")),
        (2.21, Tap("talk-key-prev")),
        (2.57, Shot("tecla-desligada")),
        (2.88, Close),
    ]
}

pub(super) fn sounds() -> Vec<(f32, Step)> {
    let mut plan = vec![
        (0.70, Tap("home-settings")),
        (1.10, Tap("prefs-Sounds")),
        (1.48, Shot("sons-iniciais")),
        (1.80, Tap("alert-volume-25")),
    ];
    for (i, id) in [
        "sound-toggle-0",
        "sound-toggle-1",
        "sound-toggle-2",
        "sound-toggle-3",
        "sound-toggle-4",
        "sound-toggle-5",
        "sound-toggle-6",
        "sound-toggle-7",
    ]
    .into_iter()
    .enumerate()
    {
        plan.push((2.1 + i as f32 * 0.21, Tap(id)));
    }
    plan.extend([
        (4.05, Shot("sons-desligados")),
        (4.35, Tap("sound-toggle-0")),
        (4.65, Tap("sound-toggle-7")),
        (5.02, Shot("sons-ajustados")),
        (5.35, Close),
    ]);
    plan
}

pub(super) fn sounds_saved() -> Vec<(f32, Step)> {
    vec![
        (0.65, Tap("home-settings")),
        (1.10, Modified(Key::F, Modifiers::CTRL)),
        (1.45, Type("mensagem privada")),
        (1.86, Shot("sons-busca")),
        (2.20, Hit(Key::Escape)),
        (2.63, Shot("sons-salvos")),
        (3.00, Tap("alert-volume-0")),
        (3.40, Shot("sons-sem-volume")),
        (3.73, Close),
    ]
}

/// Visit every category directly, then via search, in both panel sizes.
pub(super) fn tour(compact: bool) -> Vec<(f32, Step)> {
    let mut plan = vec![(0.6, Tap("home-settings"))];
    let mut at = 1.1;
    for (id, query, page, search) in [
        ("prefs-Profile", "avatar", "tour-profile", "find-profile"),
        ("prefs-Mic", "microfone", "tour-mic", "find-mic"),
        ("prefs-Voice", "focada", "tour-voice", "find-voice"),
        ("prefs-Output", "saida", "tour-output", "find-output"),
        ("prefs-Video", "resolucao", "tour-video", "find-video"),
        ("prefs-Sounds", "avisos", "tour-sounds", "find-sounds"),
        ("prefs-Keys", "atalhos", "tour-keys", "find-keys"),
        ("prefs-Updates", "versao", "tour-updates", "find-updates"),
        ("prefs-Storage", "pasta", "tour-storage", "find-storage"),
        (
            "prefs-Network",
            "sem limite",
            "tour-network",
            "find-network",
        ),
        ("prefs-Privacy", "seguridad", "tour-privacy", "find-privacy"),
        (
            "prefs-Appearance",
            "reduce motion",
            "tour-appearance",
            "find-appearance",
        ),
        ("prefs-Language", "日本語", "tour-language", "find-language"),
    ] {
        plan.extend([
            (at, Tap(id)),
            (at + 0.30, Shot(page)),
            (at + 0.46, Modified(Key::F, Modifiers::CTRL)),
            (at + 0.60, Type(query)),
            (at + 0.92, Shot(search)),
            (at + 1.10, Hit(Key::Escape)),
        ]);
        at += if compact { 1.3 } else { 1.45 };
    }
    plan.push((at, Close));
    plan
}
