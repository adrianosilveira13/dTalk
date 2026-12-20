//! Live call activity and transfer hints when no sound is being edited.
use super::*;

#[derive(Default)]
struct Mix {
    copies: usize,
    sounds: usize,
    names: Vec<String>,
}

impl Mix {
    fn add(&mut self, name: &str, count: usize) {
        if count == 0 {
            return;
        }
        self.copies += count;
        self.sounds += 1;
        if self.sounds <= 3 {
            self.names.push(name.to_owned());
        }
    }

    fn description(&self) -> String {
        if self.sounds <= 3 {
            self.names.join("  ·  ")
        } else {
            interpolate("{} sons diferentes", &[&self.sounds])
        }
    }
}

fn row(ui: &Ui, area: Rect, symbol: &str, ink: Color32, title: &str, detail: &str) {
    let c = area.left_center();
    let w = area.width() - 41.;
    glyph(ui, c + vec2(14., 0.), symbol, 22., ink);
    strong(
        ui,
        c + vec2(40., -8.),
        &fit(ui, title, w, BOLD, 13.),
        13.,
        tones().fg,
    );
    label(
        ui,
        c + vec2(40., 9.),
        &fit(ui, detail, w, NORMAL, 12.),
        12.,
        tones().sub,
    );
}

pub(super) fn show(app: &App, ui: &Ui, r: Rect, view: &View) {
    if view.soundboard.sounds.is_empty() {
        let area = rect(r.left(), r.top() + 26., r.width(), 51.);
        bg(ui, area, 10, accent_surface());
        row(
            ui,
            area,
            ic::SHIELD_CHECK,
            accent_ink(),
            tr("Permissões"),
            tr("Qualquer membro pode enviar um áudio de até 1 minuto."),
        );
        return;
    }
    let top = rect(r.left(), r.top() + 5., r.width(), 37.);
    let bottom = top.translate(vec2(0., 40.));
    let mut live = Mix::default();
    let mut held = Mix::default();
    for sound in &view.soundboard.sounds {
        let state = app.effects.activity(sound.id, view.device, app.voice);
        live.add(&sound.labels.name, state.playing);
        held.add(&sound.labels.name, state.held);
    }
    if live.copies > 0 || held.copies > 0 {
        if live.copies > 0 {
            let title = if live.copies == 1 {
                tr("1 som na chamada").to_owned()
            } else {
                interpolate("{} sons na chamada", &[&live.copies])
            };
            row(ui, top, ic::WAVEFORM, GREEN, &title, &live.description());
        }
        if held.copies > 0 {
            let title = tr("Som pausado");
            let description = held.description();
            row(
                ui,
                if live.copies > 0 { bottom } else { top },
                ic::PAUSE_CIRCLE,
                GOLD,
                title,
                &description,
            );
        } else {
            row(
                ui,
                bottom,
                ic::PAUSE_CIRCLE,
                accent_ink(),
                tr("Pausar na chamada"),
                tr("A pausa controla só o seu último som."),
            );
        }
        if live.copies == 0 {
            row(
                ui,
                bottom,
                ic::WAVEFORM,
                accent_ink(),
                tr("Novo disparo"),
                tr("Clique no cartão para substituir seu último som."),
            );
        }
        return;
    }

    // A cached sound's author may be offline. Show the actual source from
    // the current room separately from the member credited with the sound.
    let find = |state| {
        view.soundboard
            .sounds
            .iter()
            .find(|s| availability(view, s.id) == state)
    };
    let source = find(Availability::Downloading).or_else(|| find(Availability::Remote));
    if let Some(sound) = source {
        let detail = format!(
            "{}  ·  {}",
            credit(view, sound.id.author),
            location(view, sound.id)
        );
        row(
            ui,
            top,
            ic::CLOUD_ARROW_DOWN,
            accent_ink(),
            &sound.labels.name,
            &detail,
        );
    } else {
        row(
            ui,
            top,
            ic::WAVEFORM,
            accent_ink(),
            tr("Na chamada"),
            tr("Clique no cartão para tocar no canal"),
        );
    }
    if let Some(sound) = find(Availability::Unavailable) {
        row(
            ui,
            bottom,
            ic::WARNING_CIRCLE,
            GOLD,
            &sound.labels.name,
            availability_text(Availability::Unavailable),
        );
    } else if source.is_some_and(|s| availability(view, s.id) == Availability::Remote) {
        row(
            ui,
            bottom,
            ic::DOWNLOAD_SIMPLE,
            accent_ink(),
            tr("Baixar som"),
            availability_text(Availability::Remote),
        );
    } else {
        row(
            ui,
            bottom,
            ic::HEADPHONES,
            accent_ink(),
            tr("Prévia privada"),
            tr("Use os fones à direita para ouvir só neste PC."),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn participants_share_a_label_and_skip_inactive_sounds() {
        let mut group = Mix::default();
        group.add("Sino", 4);
        group.add("Magia", 0);
        group.add("Voo", 1);
        assert_eq!((group.copies, group.sounds), (5, 2));
        assert_eq!(group.description(), "Sino  ·  Voo");
    }
}
