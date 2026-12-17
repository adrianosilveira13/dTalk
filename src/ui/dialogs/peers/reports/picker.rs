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
                format!("Esta sessão · {}", tag(run)),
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
                (self.scope.clone(), format!("Indisponível · {}", tag(run))),
            );
        }
        if !saved.is_empty() || self.scope == Scope::All {
            choices.push((Scope::All, "Todas deste PC".into()));
        }
        choices
    }

    pub(super) fn show(&mut self, ui: &Ui, r: Rect, saved: &[SavedReport], active: Option<String>) {
        let choices = self.options(saved, active);
        if let Some(position) = choices.iter().position(|(scope, _)| *scope == self.scope) {
            let mut current = position;
            cycle(
                ui,
                r,
                "export-scope",
                &choices[position].1,
                choices.len(),
                &mut current,
            );
            self.scope = choices[current].0.clone();
        } else {
            text(
                ui,
                r.right_center() - vec2(8., 0.),
                Align2::RIGHT_CENTER,
                "Até 30 sessões por até 30 dias",
                NORMAL,
                12.7,
                MUTED,
            );
        }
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
