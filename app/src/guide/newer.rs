//! One line that says that the author of the followed build has a newer version of it.

use super::*;

/// What the player answers.
pub(super) enum Answer {
    Compare(String),
    NotThis(String),
}

/// The line, or nothing when there is no newer version.
fn line(ui: &mut Ui, s: &State) -> Option<Answer> {
    let b = s.newer_version()?;
    let by = b.credit.as_ref()?;
    let mut answer = None;
    ui.horizontal_wrapped(|ui| {
        match &by.page {
            Some(p) => _ = ui.hyperlink_to(&by.author, p),
            None => _ = ui.label(&by.author),
        }
        ui.label(match s.tracker.own_copy() {
            Some(_) => "has a newer version of the build you copied. Your own changes are not in it.",
            None => "has a newer version of your build.",
        });
        if ui.button("Compare").clicked() {
            answer = Some(Answer::Compare(b.id.clone()));
        }
        if ui.button("Not this one").on_hover_text("Keeps your build and does not suggest this version again").clicked() {
            answer = Some(Answer::NotThis(b.id.clone()));
        }
    });
    answer
}

impl Guide {
    /// Shows the line. True when the page of the newer version, with the comparison, is to be opened.
    pub(super) fn newer(&mut self, ui: &mut Ui, s: &mut State) -> bool {
        match line(ui, s) {
            Some(Answer::Compare(id)) => {
                self.opened = Some(id);
                true
            }
            Some(Answer::NotThis(id)) => {
                s.decline_version(id);
                false
            }
            None => false,
        }
    }
}
