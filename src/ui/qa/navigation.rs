//! Scripted clicks are consumed by the test window only. Every server created
//! here uses the isolated loopback adapter and a disposable LOCALAPPDATA.
use super::*;

pub(super) fn create_and_switch() -> Vec<(f32, Step)> {
    vec![
        (0.6, Shot("inicio")),
        (0.9, Click(446., 347.)),
        (1.24, Type("Equipe Norte")),
        (1.55, Shot("criar")),
        (1.85, Click(502., 515.)),
        (2.15, Shot("avancado")),
        (2.42, Click(480., 347.)),
        (2.73, Shot("isolado")),
        (3.0, Click(919., 661.)),
        (3.85, Shot("primeiro")),
        (4.1, Click(670., 811.)),
        (4.32, Type("Vamos jogar hoje?")),
        (4.58, Hit(Key::Enter)),
        (4.96, Click(318., 249.)),
        (5.62, Shot("chamada")),
        (5.97, Click(87., 780.)),
        (6.26, Type("Equipe Sul")),
        (6.57, Click(501., 515.)),
        (6.88, Click(480., 347.)),
        (7.20, Click(918., 660.)),
        (8.10, Shot("outra-equipe")),
        (8.42, Click(704., 812.)),
        (8.66, Type("Rascunho da equipe Sul")),
        (9.07, Click(312., 249.)),
        (9.5, Shot("confirmar-troca")),
        (9.86, Hit(Key::Escape)),
        (10.18, Click(94., 173.)),
        (10.58, Shot("voltar-norte")),
        (10.93, Click(305., 158.)),
        (11.32, Shot("chat-norte")),
        (11.68, Click(99., 232.)),
        (12.08, Shot("rascunho-sul")),
        (12.37, Click(311., 249.)),
        (12.81, Click(830., 505.)),
        (13.58, Shot("mudou-chamada")),
        (13.93, Click(104., 65.)),
        (14.5, Shot("inicio-em-chamada")),
        (14.84, Click(430., 345.)),
        (15.33, Shot("retomou-chamada")),
        (15.61, Modified(Key::H, Modifiers::CTRL | Modifiers::SHIFT)),
        (16.26, Shot("saiu-da-voz")),
        (16.58, Close),
    ]
}

pub(super) fn resume() -> Vec<(f32, Step)> {
    vec![
        (0.6, Shot("salvos")),
        (1., Click(118., 231.)),
        (1.83, Shot("reabriu-sul")),
        (2.2, Click(88., 173.)),
        (3., Shot("reabriu-norte")),
        (3.31, Click(1033., 64.)),
        (3.74, Shot("convites")),
        (4.02, Hit(Key::Escape)),
        (4.38, Click(100., 824.)),
        (4.82, Shot("entrar")),
        (5.15, Hit(Key::Escape)),
        (5.54, Click(100., 64.)),
        (5.87, Shot("inicio-conectado")),
        (6.21, Click(1164., 81.)),
        (6.65, Shot("audio-inicio")),
        (7.05, Close),
    ]
}

pub(super) fn voice() -> Vec<(f32, Step)> {
    vec![
        (0.8, Click(102., 173.)),
        (1.4, Await(Await::Ready)),
        (1.8, Click(318., 249.)),
        (2.35, Click(851., 818.)),
        (2.70, Shot("audio-chamada")),
        (3.00, Click(864., 492.)),
        (3.35, Shot("audio-direto")),
        (3.65, Hit(Key::Escape)),
        (4.00, Click(405., 825.)),
        (4.40, Shot("audio-microfone")),
        (4.70, Click(551., 589.)),
        (5.35, Shot("audio-gravando")),
        (6.70, Click(551., 589.)),
        (7.12, Shot("audio-amostra")),
        (7.42, Click(551., 589.)),
        (7.88, Click(1106., 490.)),
        (8.23, Shot("audio-ouvindo")),
        (8.55, Click(551., 589.)),
        (8.99, Shot("audio-com-filtro")),
        (9.34, Click(1065., 589.)),
        (9.68, Shot("audio-descartado")),
        (10.0, Click(1065., 695.)),
        (10.4, Shot("audio-aplicado")),
        (10.75, Click(851., 818.)),
        (11.08, Click(864., 492.)),
        (11.42, Shot("audio-personalizado")),
        (11.80, Close),
    ]
}

pub(super) fn voice_saved() -> Vec<(f32, Step)> {
    vec![
        (0.70, Click(102., 173.)),
        (1.32, Await(Await::Ready)),
        (1.60, Click(405., 825.)),
        (1.95, Shot("audio-reaberto")),
        (2.25, Click(899., 695.)),
        (2.56, Click(1065., 695.)),
        (2.94, Shot("audio-padrao")),
        (3.30, Click(118., 231.)),
        (3.92, Await(Await::Ready)),
        (4.15, Shot("audio-outro-servidor")),
        (4.55, Close),
    ]
}

pub(super) fn clear_reports() -> Vec<(f32, Step)> {
    vec![
        (0.65, Click(112., 174.)),
        (1.35, Await(Await::Ready)),
        (1.55, Modified(Key::P, Modifiers::CTRL | Modifiers::SHIFT)),
        (1.86, Click(686., 246.)),
        (2.24, Click(957., 328.)),
        (2.6, Click(613., 554.)),
        (3.03, Hit(Key::Escape)),
        (3.43, Click(98., 234.)),
        (4.05, Await(Await::Ready)),
        (4.32, Modified(Key::P, Modifiers::CTRL | Modifiers::SHIFT)),
        (4.67, Click(686., 246.)),
        (5.02, Click(957., 328.)),
        (5.39, Click(763., 554.)),
        (5.83, Hit(Key::Escape)),
        (6.12, Click(107., 65.)),
        (6.5, Click(412., 708.)),
        (6.97, Shot("duas-coletas")),
        (7.26, Click(464., 619.)),
        (7.65, Shot("apagar-metricas")),
        (7.96, Click(886., 619.)),
        (8.93, Shot("metricas-apagadas")),
        (9.32, Close),
    ]
}

pub(super) fn manage() -> Vec<(f32, Step)> {
    vec![
        (0.68, Click(120., 174.)),
        (1.4, Click(196., 173.)),
        (1.82, Shot("opcoes-conectado")),
        (2.09, Click(692., 601.)),
        (2.79, Shot("desconectou")),
        (3.1, Click(258., 174.)),
        (3.51, Shot("opcoes")),
        (3.84, Click(687., 467.)),
        (4.22, Shot("preferencias")),
        (4.47, Hit(Key::Escape)),
        (4.77, Click(258., 174.)),
        (5.2, Click(697., 600.)),
        (5.51, Shot("esquecer")),
        (5.89, Click(826., 601.)),
        (6.29, Shot("nome-invalido")),
        (6.55, Click(661., 532.)),
        (6.91, Type("Equipe Norte")),
        (7.25, Click(826., 601.)),
        (7.87, Shot("esqueceu")),
        (8.2, Click(117., 175.)),
        (8.95, Shot("restante")),
        (9.28, Close),
    ]
}

pub(super) fn join() -> Vec<(f32, Step)> {
    vec![
        (0.6, Click(105., 751.)),
        (1.05, PasteOffer(Some(false))),
        (1.38, Click(841., 543.)),
        (1.83, Shot("conferir-convite")),
        (2.12, Click(916., 659.)),
        (2.70, Shot("conectando")),
        (2.96, Click(97., 62.)),
        (3.28, Shot("inicio-pendente")),
        (3.60, Click(110., 232.)),
        (3.92, Shot("retomou-pendente")),
        (4.20, Click(789., 525.)),
        (4.88, Shot("cancelou-convite")),
        (5.15, Click(108., 751.)),
        (5.48, PasteOffer(Some(true))),
        (5.88, Click(844., 543.)),
        (6.24, Click(919., 659.)),
        (6.81, Await(Await::Ready)),
        (7.35, Shot("entrou-convite")),
        (7.66, Click(93., 65.)),
        (7.99, Click(105., 751.)),
        (8.38, PasteOffer(None)),
        (8.74, Click(840., 543.)),
        (9.27, Shot("convite-repetido")),
        (9.63, Close),
    ]
}

pub(super) fn compact() -> Vec<(f32, Step)> {
    vec![
        (0.65, Shot("compacto")),
        (1., Click(99., 173.)),
        (1.87, Shot("compacto-chat")),
        (2.24, Click(285., 249.)),
        (2.88, Shot("compacto-voz")),
        (3.25, Click(34., 64.)),
        (3.72, Shot("compacto-inicio")),
        (4.08, Click(388., 418.)),
        (4.49, Shot("compacto-criar")),
        (4.83, Click(252., 386.)),
        (5.21, Shot("compacto-avancado")),
        (5.57, Close),
    ]
}
