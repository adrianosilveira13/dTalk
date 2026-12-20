use super::*;
use platform::{SavedReport, report_time};

#[derive(Clone, PartialEq, Eq, Default)]
pub(super) enum Scope {
    #[default]
    Empty,
    One(String),
    All,
}

#[derive(Default)]
pub(super) struct Picker {
    active: Option<String>,
    expanded: bool,
    pub(super) scope: Scope,
}

fn tag(run: &str) -> &str {
    run.get(run.len().saturating_sub(6)..).unwrap_or(run)
}

impl Picker {
    /// Pin the selection to a recording, even when another window saves,
    /// expires or removes a file while this dialog is visible.
    fn options(&mut self, saved: &[SavedReport], active: Option<String>) -> Vec<(Scope, String)> {
        if self.active != active {
            self.active = active;
            self.scope = Scope::Empty;
        }
        let mut choices = Vec::new();
        if let Some(run) = &self.active {
            choices.push((
                Scope::One(run.clone()),
                interpolate("Esta sessão · {}", &[&tag(run)]),
            ));
        }
        for entry in saved {
            if self.active.as_ref() != Some(&entry.run) {
                let label = format!("{} · {}", report_time(entry.modified), tag(&entry.run));
                choices.push((Scope::One(entry.run.clone()), label));
            }
        }
        if self.scope == Scope::Empty
            && let Some((scope, _)) = choices.first()
        {
            self.scope = scope.clone();
        }
        if let Scope::One(run) = &self.scope
            && !choices.iter().any(|(scope, _)| *scope == self.scope)
        {
            choices.insert(
                0,
                (
                    self.scope.clone(),
                    interpolate("Indisponível · {}", &[&tag(run)]),
                ),
            );
        }
        if !saved.is_empty() || self.scope == Scope::All {
            choices.push((Scope::All, tr("Todas deste PC").into()));
        }
        choices
    }

    /// Picks only by recording identity. Rows contain the last local save time
    /// and a short code, never a server or participant name.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        saved: &[SavedReport],
        active: Option<String>,
    ) -> bool {
        let choices = self.options(saved, active);
        let current = choices.iter().find(|(scope, _)| *scope == self.scope);
        if current.is_none() {
            self.expanded = false;
        }
        let was_open = self.expanded;
        let row = rect(
            area.left(),
            area.top() + if was_open { 0. } else { 86. },
            area.width(),
            48.,
        );
        bg(ui, row, 9, tones().body);
        let count = if saved.len() == 1 {
            tr("1 sessão neste PC").to_owned()
        } else {
            interpolate("{} sessões neste PC", &[&saved.len()])
        };
        let width = row.width() * 0.57;
        strong(
            ui,
            row.left_center() + vec2(14., 0.),
            &fit(ui, &count, row.width() - width - 30., BOLD, 13.5),
            13.5,
            tones().fg,
        );
        let Some((_, selection)) = current else {
            text(
                ui,
                row.right_center() - vec2(15., 0.),
                Align2::RIGHT_CENTER,
                tr("Até 30 sessões por até 30 dias"),
                NORMAL,
                12.7,
                tones().muted,
            );
            return false;
        };
        let field = rect(row.right() - width - 5., row.top() + 5., width, 38.);
        if button(
            ui,
            field,
            "export-scope",
            if was_open {
                ic::CARET_UP
            } else {
                ic::CARET_DOWN
            },
            selection,
            if was_open { Btn::Soft } else { Btn::Sub },
        ) {
            self.expanded = !was_open;
        }
        if !was_open {
            return self.expanded;
        }
        let list = Rect::from_min_max(row.left_bottom() + vec2(0., 7.), area.max - vec2(0., 49.));
        bg(ui, list, 10, tones().base);
        let mut column = ui.new_child(
            UiBuilder::new()
                .max_rect(list.shrink(6.))
                .id_salt("recordings"),
        );
        column.set_clip_rect(list.shrink(5.));
        ScrollArea::vertical()
            .id_salt("recording-list")
            .auto_shrink([false, false])
            .show(&mut column, |ui| {
                for (scope, label) in &choices {
                    let (icon, id) = match scope {
                        Scope::One(run) if Some(run) == self.active.as_ref() => {
                            (ic::CHART_LINE_UP, "report-current".to_owned())
                        }
                        Scope::One(run) => (ic::TIMER, format!("report-{run}")),
                        Scope::All => (ic::DESKTOP, "report-all".to_owned()),
                        Scope::Empty => continue,
                    };
                    let (line, _) = ui
                        .allocate_exact_size(vec2(ui.available_width() - 10., 40.), Sense::hover());
                    #[cfg(debug_assertions)]
                    if ui.is_rect_visible(line)
                        && let Scope::One(run) = scope
                        && let Some(i) = saved.iter().position(|saved| saved.run == *run)
                    {
                        crate::ui::qa::target(("saved-report", i), line.center());
                    }
                    let selected = self.scope == *scope;
                    if button(
                        ui,
                        line,
                        &id,
                        if selected { ic::CHECK_CIRCLE } else { icon },
                        label,
                        if selected { Btn::Soft } else { Btn::Ghost },
                    ) {
                        self.scope = scope.clone();
                        self.expanded = false;
                    }
                }
            });
        label(
            ui,
            area.left_bottom() - vec2(0., 19.),
            tr("Até 30 sessões por até 30 dias"),
            12.7,
            tones().muted,
        );
        if button(
            ui,
            rect(area.right() - 119., area.bottom() - 38., 119., 38.),
            "report-back",
            ic::CARET_LEFT,
            tr("Voltar"),
            Btn::Sub,
        ) {
            self.expanded = false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn saved(run: &str) -> SavedReport {
        SavedReport {
            run: run.into(),
            modified: std::time::SystemTime::now(),
        }
    }

    #[test]
    fn a_saved_selection_survives_reordering_and_removal_without_exporting_a_neighbor() {
        let mut picker = Picker::default();
        let (x, y) = ("r0000000000000001", "r0000000000000002");
        picker.options(&[saved(x)], None);
        assert!(picker.scope == Scope::One(x.into()));
        picker.options(&[saved(y), saved(x)], None);
        assert!(picker.scope == Scope::One(x.into()));
        let rows = picker.options(&[saved(y)], None);
        assert!(rows[0].1.starts_with("Indisponível"));
        assert!(picker.scope == Scope::One(x.into()));
        assert!(rows.last().unwrap().0 == Scope::All);
    }

    #[test]
    fn live_collection_resets_a_previous_bulk_export_to_one_recording() {
        let mut picker = Picker::default();
        let x = "r0000000000000001";
        let rows = picker.options(&[], None);
        assert!(rows.is_empty() && picker.scope == Scope::Empty);
        picker.scope = Scope::All;
        let rows = picker.options(&[saved(x)], Some(x.into()));
        assert_eq!(rows.len(), 2);
        assert!(rows[0].1.ends_with("000001"));
        assert!(picker.scope == Scope::One(x.into()));
    }
}
