use super::*;
use onboarding::{Event, Tour};

impl Desktop {
    pub(super) fn begin_tour(&mut self, entering: bool) {
        let preferences = self.home.prefs.appearance;
        let language = moxim::i18n::language();
        self.first_frame = entering;
        self.tour = Some(if entering {
            Tour::opening(language, preferences.palette, preferences.reduced)
        } else {
            Tour::new(language, preferences.palette, preferences.reduced)
        });
    }

    pub(super) fn show_tour(&mut self, ui: &mut Ui, root: Rect) {
        let Some(tour) = self.tour.as_mut() else {
            return;
        };
        let options = self.home.prefs.appearance;
        tour.sync_options(moxim::i18n::language(), options.palette, options.reduced);
        let profile = &self.home.prefs.profile;
        tour.set_profile(&profile.name, profile.avatar, self.home.photo.id());
        let mut layer = ui.new_child(UiBuilder::new().max_rect(root).id_salt("welcome"));
        if self.home.dialog.is_some() {
            layer.disable();
        }
        let event = tour.show(&mut layer, root, self.home.art.id());
        self.home
            .frame_controls(&layer, rect(root.left(), root.top(), root.width(), 32.));
        self.home.resize(ui, root);
        // Startup has finished by the first submitted frame. Do not wait on
        // an animation, a timer or the availability of network peers.
        if std::mem::take(&mut self.first_frame) {
            tour.start();
            ui.ctx().request_repaint();
        }
        let Some(event) = event else {
            return;
        };
        match event {
            Event::Language(n) => self.home.prefs.appearance.language = Some(n),
            Event::Palette(n) => self.home.prefs.appearance.palette = n,
            Event::Reduced(v) => self.home.prefs.appearance.reduced = v,
            Event::Profile => return self.home.settings_dialog(),
            Event::Microphone => return self.home.microphone_dialog(),
            Event::Output => return self.home.output_dialog(),
            Event::Create | Event::Join | Event::Explore => {
                self.tour = None;
                self.home.prefs.appearance.welcomed = true;
                if event == Event::Create {
                    self.home.create_peer();
                }
                if event == Event::Join {
                    self.home.join_dialog();
                }
            }
        }
        let appearance = self.home.prefs.appearance;
        appearance.activate(ui.ctx());
        for page in self.open.values_mut() {
            page.prefs.appearance = appearance;
        }
        self.last_motion_check = None;
        self.home.save_prefs();
        ui.ctx().request_repaint();
    }
}
