//! Settings use only synthetic devices and profiles in this build.
use super::*;

pub(super) fn personal() -> Vec<(f32, Step)> {
    vec![
        (0.65, Click(36., 826.)),
        (1.04, Shot("painel-perfil")),
        (1.31, Click(779., 506.)),
        (1.61, Type(" Lima")),
        (1.99, Click(673., 635.)),
        (2.40, Shot("painel-nome")),
        (2.74, Modified(Key::F, Modifiers::CTRL)),
        (3.02, Type("isolamento de ruidos")),
        (3.38, Shot("painel-busca")),
        (3.61, Hit(Key::Escape)),
        (3.95, Click(603., 323.)),
        (4.21, Click(1145., 506.)),
        (4.53, Shot("painel-entrada")),
        (4.9, Click(304., 415.)),
        (5.2, Click(611., 323.)),
        (5.5, Click(742., 582.)),
        (5.79, Click(811., 649.)),
        (6.1, Shot("painel-saida")),
        (6.45, Click(318., 448.)),
        (6.78, Click(523., 372.)),
        (7.08, Click(939., 372.)),
        (7.36, Click(1145., 457.)),
        (7.65, Click(1145., 534.)),
        (8.01, Shot("painel-video")),
        (8.32, Click(317., 547.)),
        (8.60, Click(1145., 211.)),
        (8.91, Shot("painel-atalhos")),
        (9.23, Click(330., 592.)),
        (9.58, Shot("painel-atualizacoes")),
        (9.92, Click(1105., 715.)),
        (10.2, Shot("painel-fechado")),
        (10.6, Close),
    ]
}
pub(super) fn compact() -> Vec<(f32, Step)> {
    vec![
        (0.65, Click(36., 576.)),
        (1.0, Shot("painel-reaberto")),
        (1.36, Click(130., 107.)),
        (1.66, Type("Saída")),
        (2.01, Shot("busca-compacta")),
        (2.34, Hit(Key::Escape)),
        (2.67, Click(130., 107.)),
        (2.90, Type("xyzxyz")),
        (3.23, Shot("busca-vazia")),
        (3.54, Click(586., 390.)),
        (3.88, Click(120., 244.)),
        (4.17, Shot("microfone-compacto")),
        (4.50, Click(114., 325.)),
        (4.84, Shot("video-compacto")),
        (5.18, Click(112., 416.)),
        (5.51, Shot("atalhos-compactos")),
        (5.76, Hit(Key::Escape)),
        (6.05, Shot("compacto-fechado")),
        (6.38, Click(36., 576.)),
        (6.65, Modified(Key::F, Modifiers::CTRL)),
        (6.94, Type("audio")),
        (7.22, Shot("busca-audio")),
        (7.49, Hit(Key::ArrowDown)),
        (7.76, Shot("busca-proximo")),
        (8.04, Hit(Key::ArrowUp)),
        (8.33, Shot("busca-anterior")),
        (8.62, Hit(Key::Enter)),
        (8.91, Click(122., 179.)),
        (9.20, Click(579., 338.)),
        (9.48, Type(" QA")),
        (9.77, Shot("editando-ao-sair")),
        (10.06, Close),
    ]
}
pub(super) fn live() -> Vec<(f32, Step)> {
    vec![
        (0.72, Click(36., 129.)),
        (1.26, Await(Await::Ready)),
        (1.72, Click(164., 249.)),
        (2.28, StartDemo),
        (3.42, Shot("ajustes-ao-vivo")),
        (3.71, RightClick(216., 825.)),
        (3.86, Shot("rapido-transmitindo")),
        (3.97, Click(207., 766.)),
        (4.14, Click(620., 323.)),
        (4.52, Click(1145., 506.)),
        (4.85, Shot("entrada-ao-vivo")),
        (5.15, Click(338., 415.)),
        (5.57, Click(625., 358.)),
        (5.86, Click(811., 582.)),
        (6.22, Shot("saida-ao-vivo")),
        (6.52, Click(342., 448.)),
        (6.88, Click(523., 372.)),
        (7.08, Click(939., 372.)),
        (9.18, Shot("video-ao-vivo")),
        (9.48, Click(315., 262.)),
        (9.79, Click(779., 506.)),
        (10.06, Type(" Lima")),
        (10.4, Click(673., 635.)),
        (10.89, Shot("perfil-ao-vivo")),
        (11.20, Hit(Key::Escape)),
        (11.62, Shot("chamada-mantida")),
        (11.92, Click(36., 64.)),
        (12.31, Click(36., 826.)),
        (12.71, Click(320., 415.)),
        (12.99, Click(638., 649.)),
        (13.32, Shot("padrao-durante-chamada")),
        (13.61, Hit(Key::Escape)),
        (13.93, Click(364., 347.)),
        (14.35, Shot("volume-herdado")),
        (14.70, Close),
    ]
}
pub(super) fn saved() -> Vec<(f32, Step)> {
    vec![
        (0.7, Click(36., 129.)),
        (1.30, Await(Await::Ready)),
        (1.71, Shot("sala-restaurada")),
        (2.04, RightClick(216., 825.)),
        (2.22, Click(207., 766.)),
        (2.4, Click(936., 715.)),
        (2.74, Click(330., 415.)),
        (3.06, Click(936., 715.)),
        (3.39, Click(338., 448.)),
        (3.76, Click(936., 715.)),
        (4.11, Shot("padroes-restaurados")),
        (4.44, Hit(Key::Escape)),
        (4.77, Close),
    ]
}

pub(super) fn filters() -> Vec<(f32, Step)> {
    vec![
        (0.64, Click(36., 129.)),
        (1.20, Await(Await::Ready)),
        (1.52, Click(160., 216.)),
        (1.76, Modified(Key::M, Modifiers::CTRL | Modifiers::SHIFT)),
        (1.95, Click(262., 575.)),
        (2.34, Modified(Key::F, Modifiers::CTRL)),
        (2.62, Type("ganho automatico")),
        (2.93, Shot("voz-focada")),
        (3.19, Hit(Key::Escape)),
        (3.50, Click(590., 142.)),
        (3.82, Shot("voz-direta")),
        (4.14, Click(780., 142.)),
        (4.46, Click(855., 317.)),
        (4.76, Shot("voz-sem-eco")),
        (5.08, Click(855., 395.)),
        (5.37, Shot("voz-sem-ganho")),
        (5.68, Click(390., 142.)),
        (5.98, Shot("voz-padrao")),
        (6.30, Click(780., 142.)),
        (6.61, Shot("voz-personalizada")),
        (6.93, Click(780., 481.)),
        (7.24, Shot("voz-teste")),
        (7.55, Hit(Key::Escape)),
        (7.90, Shot("voz-mantida")),
        (8.21, Close),
    ]
}

pub(super) fn filters_saved() -> Vec<(f32, Step)> {
    vec![
        (0.67, Click(36., 129.)),
        (1.27, Await(Await::Ready)),
        (1.61, Click(262., 575.)),
        (1.94, Click(122., 268.)),
        (2.27, Shot("voz-salva")),
        (2.6, Click(640., 550.)),
        (2.93, Shot("voz-restaurada")),
        (3.28, Hit(Key::Escape)),
        (3.59, Close),
    ]
}

pub(super) fn talk() -> Vec<(f32, Step)> {
    vec![
        (0.65, Click(36., 129.)),
        (1.22, Await(Await::Ready)),
        (1.57, Click(160., 216.)),
        (1.94, Click(262., 575.)),
        (2.27, Click(115., 416.)),
        (2.61, Shot("tecla-inicio")),
        (2.93, Click(790., 210.)),
        (3.31, Click(855., 210.)),
        (3.66, Shot("tecla-ativa")),
        (3.99, Hit(Key::Escape)),
        (4.35, Shot("tecla-chamada")),
        (4.66, Click(36., 183.)),
        (5.31, Await(Await::Ready)),
        (5.68, Shot("tecla-outro")),
        (5.95, Close),
    ]
}

pub(super) fn talk_saved() -> Vec<(f32, Step)> {
    vec![
        (0.70, Click(36., 826.)),
        (1.16, Click(318., 547.)),
        (1.52, Shot("tecla-salva")),
        (1.86, Click(1145., 286.)),
        (2.21, Click(955., 286.)),
        (2.57, Shot("tecla-desligada")),
        (2.88, Close),
    ]
}

pub(super) fn sounds() -> Vec<(f32, Step)> {
    let mut plan = vec![
        (0.70, Click(36., 826.)),
        (1.10, Click(318., 480.)),
        (1.48, Shot("sons-iniciais")),
        (1.80, Click(638., 235.)),
    ];
    for i in 0..8 {
        plan.push((2.1 + i as f32 * 0.21, Click(1145., 284. + i as f32 * 51.)));
    }
    plan.extend([
        (4.05, Shot("sons-desligados")),
        (4.35, Click(1145., 284.)),
        (4.65, Click(1145., 641.)),
        (5.02, Shot("sons-ajustados")),
        (5.35, Close),
    ]);
    plan
}

pub(super) fn sounds_saved() -> Vec<(f32, Step)> {
    vec![
        (0.65, Click(36., 576.)),
        (1.10, Modified(Key::F, Modifiers::CTRL)),
        (1.45, Type("mensagem privada")),
        (1.86, Shot("sons-busca")),
        (2.20, Hit(Key::Escape)),
        (2.63, Shot("sons-salvos")),
        (3.00, Click(288., 155.)),
        (3.40, Shot("sons-sem-volume")),
        (3.73, Close),
    ]
}

/// Visit every category directly, then via search, in both panel sizes.
pub(super) fn tour(compact: bool) -> Vec<(f32, Step)> {
    let mut plan = vec![(0.6, Click(36., 826.))];
    let mut at = 1.1;
    for (small, y, query, page, search) in [
        (180., 262., "avatar", "tour-profile", "find-profile"),
        (243., 334., "microfone", "tour-mic", "find-mic"),
        (271., 371., "focada", "tour-voice", "find-voice"),
        (300., 408., "saida", "tour-output", "find-output"),
        (328., 445., "resolucao", "tour-video", "find-video"),
        (357., 483., "avisos", "tour-sounds", "find-sounds"),
        (419., 554., "atalhos", "tour-keys", "find-keys"),
        (448., 591., "versao", "tour-updates", "find-updates"),
        (476., 629., "pasta", "tour-storage", "find-storage"),
        (505., 666., "sem limite", "tour-network", "find-network"),
    ] {
        let hit = if compact {
            Click(119., small)
        } else {
            Click(312., y)
        };
        plan.extend([
            (at, hit),
            (at + 0.30, Shot(page)),
            (at + 0.46, Modified(Key::F, Modifiers::CTRL)),
            (at + 0.60, Type(query)),
            (at + 0.92, Shot(search)),
            (at + 1.10, Hit(Key::Escape)),
        ]);
        at += 1.3;
    }
    plan.push((at, Close));
    if compact {
        plan[0].1 = Click(36., 576.);
    }
    plan
}
