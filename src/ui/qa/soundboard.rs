//! Real clicks against a fresh, isolated local server and disposable fixtures.
//! All playback data is silent. Guest contributions use the regular protocol.
use super::*;
use peer_rooms::soundboard::{Clip, Icon, Labels, RATE, Request};

pub(super) fn guest(control: &peer_rooms::Controller) -> Result<()> {
    let silence = Clip::encode(&vec![[0; 2]; RATE * 6])?;
    for (emoji, name, section) in [
        (13, "Acerto", "Jogos"),
        (12, "Bolhas", "Efeitos"),
        (8, "Buzina", "Reações"),
        (11, "Nível +1", "Jogos"),
        (6, "Magia", "Efeitos"),
        (1, "Vitória", "Jogos"),
        (4, "Sino", "Reações"),
        (5, "Decolar", "Efeitos"),
        (7, "Moeda", "Jogos"),
        (3, "Rufar", "Efeitos"),
        (2, "Aplausos", "Reações"),
    ] {
        let labels = Labels {
            name: name.into(),
            category: section.into(),
            icon: Icon::Emoji(emoji),
        };
        control
            .soundboard(Request::Add(labels, silence.clone()))?
            .recv_timeout(Duration::from_secs(5))??;
    }
    Ok(())
}

pub(super) fn library() -> Vec<(f32, Step)> {
    vec![
        (0.75, Click(364., 347.)),
        (1.18, Type("Equipe Norte")),
        (1.50, Click(502., 515.)),
        (1.90, Click(480., 347.)),
        (2.44, Click(919., 661.)),
        (3.45, Await(Await::Ready)),
        (3.76, JoinVoice),
        (4.30, Shot("board-dock")),
        (4.58, Click(744., 818.)),
        (5.05, Shot("board-library")),
        (5.43, Click(923., 364.)),
        (5.90, Type("Memes")),
        (6.24, Shot("board-category")),
        (6.47, Click(862., 742.)),
        (7.18, Shot("board-created")),
        (7.42, Click(815., 310.)),
        (7.80, Shot("board-add")),
        (8.05, Click(664., 400.)),
        (8.45, Await(Await::Import)),
        (8.70, Click(631., 501.)),
        (8.93, Modified(Key::A, Modifiers::COMMAND)),
        (9.17, Type("Lo-fi")),
        (9.45, Shot("board-emoji")),
        (9.73, Click(893., 548.)),
        (10.52, Click(1149., 368.)),
        (10.74, Press(538., 454.)),
        (10.97, Hover(464., 469.)),
        (11.18, Release(464., 469.)),
        (11.48, Shot("board-crop")),
        (11.69, Click(1072., 679.)),
        (12.35, Shot("board-photo")),
        (12.61, Click(845., 740.)),
        (12.97, Await(Await::Sounds(1))),
        (13.27, Shot("board-saved")),
        (13.58, Click(585., 367.)),
        (13.82, EnrollPair),
        (14.02, Await(Await::Invite)),
        (14.25, OpenGroup(2, 0)),
        (14.61, Await(Await::Three)),
        (14.90, Await(Await::Sounds(12))),
        (15.32, Shot("board-all")),
        (15.60, Click(896., 462.)),
        (15.95, Await(Await::Playing)),
        (16.53, Shot("board-playing")),
        (16.76, Click(896., 462.)),
        (16.87, Click(758., 400.)),
        (16.99, Click(731., 752.)),
        (17.12, Shot("board-paused")),
        (17.44, Click(896., 462.)),
        (18.02, Shot("board-resumed")),
        (18.26, Click(783., 462.)),
        (18.92, Shot("board-next")),
        (19.18, Click(894., 462.)),
        (19.68, Shot("board-restart")),
        (19.91, Click(894., 462.)),
        (20.17, Click(811., 697.)),
        (20.50, Shot("board-paused-seek")),
        (20.74, Click(783., 462.)),
        (21.01, Await(Await::Playing)),
        (21.28, Shot("board-swap-paused")),
        (21.51, Click(894., 462.)),
        (21.80, Await(Await::Playing)),
        (22.10, Shot("board-fresh")),
        (22.47, Click(894., 462.)),
        (22.61, Click(622., 752.)),
        (22.79, Shot("board-silent")),
        (22.90, Click(705., 752.)),
        (23.22, Click(925., 696.)),
        (23.59, Shot("board-edit-guest")),
        (23.84, Click(619., 501.)),
        (24.04, Modified(Key::A, Modifiers::COMMAND)),
        (24.26, Type("Voo")),
        (24.50, Click(848., 744.)),
        (25.42, Shot("board-edited-guest")),
        (25.70, Click(889., 309.)),
        (26.00, Shot("board-permissions")),
        (26.32, Click(916., 601.)),
        (26.65, Click(842., 744.)),
        (27.56, Shot("board-permissions-saved")),
        (27.87, Click(891., 622.)),
        (28.02, Await(Await::Playing)),
        (28.60, Click(891., 622.)),
        (29.05, Click(706., 697.)),
        (29.34, Hover(570., 680.)),
        (30.94, Shot("board-owner")),
        (31.17, Click(892., 697.)),
        (31.60, Click(850., 614.)),
        (32.22, Shot("board-adjust")),
        (32.46, Click(967., 437.)),
        (32.70, Hit(Key::Escape)),
        (33.17, Shot("board-unchanged")),
        (33.38, Hit(Key::Escape)),
        (33.80, Click(927., 694.)),
        (34.16, Shot("board-confirm")),
        (34.45, Click(846., 744.)),
        (34.83, Await(Await::Sounds(11))),
        (35.12, Shot("board-deleted")),
        (35.35, FirstSound),
        (35.61, Await(Await::Playing)),
        (35.92, Click(860., 753.)),
        (36.25, Await(Await::Effect)),
        (36.64, Shot("board-call")),
        (36.88, Hit(Key::Escape)),
        (37.14, GuestSound(1)),
        (37.43, Await(Await::Triggered(2))),
        (37.73, RightClick(148., 431.)),
        (38.02, Shot("board-person")),
        (38.20, Click(828., 554.)),
        (38.61, Shot("board-muted")),
        (39.00, GuestSound(1)),
        (39.26, Await(Await::Triggered(3))),
        (39.60, Shot("board-blocked")),
        (39.95, GuestSound(0)),
        (40.23, Await(Await::Effect)),
        (40.39, Shot("board-other")),
        (40.65, Click(828., 554.)),
        (41.05, GuestSound(1)),
        (41.26, Await(Await::Triggered(5))),
        (41.55, Shot("board-unmuted")),
        (41.81, Click(828., 554.)),
        (42.18, Shot("board-stopped")),
        (42.40, Hit(Key::Escape)),
        (42.78, ClickSoundboard),
        (43.02, FirstSound),
        (43.43, Shot("board-private")),
        // Caio is muted. Nina uses the same sound within the cooldown.
        // Her audio must start and must survive Caio's next trigger.
        (43.51, GuestSound(1)),
        (43.61, GuestSound(0)),
        (43.72, Hit(Key::Escape)),
        (43.91, Await(Await::Effect)),
        (44.08, ClickSoundboard),
        (44.40, Maximize(true)),
        (44.76, GuestSound(1)),
        (44.99, Await(Await::Triggered(8))),
        (45.12, Shot("board-expanded")),
        (45.45, Hit(Key::Escape)),
        (46.21, ClickSoundboard),
        (46.98, Shot("board-maximized")),
        (47.35, Hit(Key::Escape)),
        (47.60, Maximize(false)),
        (48.31, Click(1354., 63.)),
        (48.90, ClickSoundboard),
        (49.40, Maximize(true)),
        (50.14, Shot("board-no-chat")),
        (50.60, Maximize(false)),
        (51.33, Resize(930., 610.)),
        (51.98, Shot("board-small")),
        (52.31, Close),
    ]
}

pub(super) fn reopened() -> Vec<(f32, Step)> {
    vec![
        (0.6, Click(36., 129.)),
        (1.1, Await(Await::Ready)),
        (1.4, JoinVoice),
        (1.9, ClickSoundboard),
        (2.4, Shot("board-reopened")),
        (2.65, FirstSound),
        (3.05, Await(Await::Playing)),
        (3.43, Shot("board-cached")),
        (3.65, Hit(Key::Escape)),
        (3.97, RightClick(148., 469.)),
        (4.32, Shot("board-offline-person")),
        (4.63, Click(828., 502.)),
        (4.94, Shot("board-offline-unmuted")),
        (5.25, Click(828., 502.)),
        (5.57, Shot("board-offline-remuted")),
        (5.87, Close),
    ]
}

pub(super) fn sample(control: &peer_rooms::Controller) -> Result<()> {
    let silence = Clip::encode(&vec![[0; 2]; RATE * 2])?;
    let labels = Labels {
        name: "Campainha".into(),
        category: "Jogos".into(),
        icon: Icon::Emoji(4),
    };
    control
        .soundboard(Request::Add(labels, silence))?
        .recv_timeout(Duration::from_secs(5))??;
    Ok(())
}

pub(super) fn copy_state(
    control: &peer_rooms::Controller,
) -> Option<peer_rooms::soundboard::Availability> {
    let view = control.view();
    let id = view
        .soundboard
        .sounds
        .iter()
        .find(|s| s.labels.name == "Campainha")?
        .id;
    view.sound_status.get(&id).copied()
}
pub(super) fn recovery() -> Vec<(f32, Step)> {
    use peer_rooms::soundboard::Availability::*;
    vec![
        (0.6, Click(36., 129.)),
        (1.1, Await(Await::Ready)),
        (1.4, JoinVoice),
        (1.9, Click(285., 818.)),
        (2.2, Modified(Key::F, Modifiers::CTRL)),
        (2.46, Type("baixar sons")),
        (2.91, Hit(Key::Escape)),
        (3.18, Click(696., 731.)),
        (3.53, Shot("board-manual")),
        (3.85, Hit(Key::Escape)),
        (4.12, EnrollPair),
        (4.35, Await(Await::Invite)),
        (4.52, OpenGroup(2, 0)),
        (4.79, Await(Await::Three)),
        (5.05, Await(Await::Helper)),
        (5.25, Await(Await::Copy(Remote))),
        (5.54, ClickSoundboard),
        (6.00, Shot("board-remote")),
        (6.20, HelpSounds(false)),
        (6.62, Await(Await::Copy(Unavailable))),
        (7.02, Shot("board-offline")),
        (7.23, HelpSounds(true)),
        (7.53, Await(Await::Copy(Remote))),
        (7.87, Shot("board-helper")),
        (8.16, Hit(Key::Escape)),
        (8.45, Click(285., 818.)),
        (8.76, Modified(Key::F, Modifiers::CTRL)),
        (8.97, Type("baixar sons")),
        (9.37, Hit(Key::Escape)),
        (9.63, Click(696., 731.)),
        (9.89, Shot("board-auto")),
        (10.22, Hit(Key::Escape)),
        (10.45, ClickSoundboard),
        (10.64, Await(Await::Copy(Local))),
        (10.98, Shot("board-recovered")),
        (11.24, FirstSound),
        (11.48, Await(Await::Playing)),
        (11.80, Shot("board-hear-copy")),
        (12.20, Close),
    ]
}
