//! The Feedback page: an idea or a problem, sent as an issue on GitHub from the person's own browser.

use super::*;
use autobuild_core::feedback::{Kind, about, link};
use autobuild_core::graphics::Graphics;

#[derive(Default)]
pub(super) struct Feedback {
    kind: Kind,
    text: String,
    /// The browser was opened with the text as it is now.
    opened: bool,
}

impl Feedback {
    /// Gives back whether to write a problem report.
    pub(super) fn ui(&mut self, ui: &mut Ui, graphics: &Graphics) -> bool {
        let mut report = false;
        title(ui, "Feedback", "Suggest an idea, or say what went wrong.");
        card(ui, |ui| {
            ui.horizontal(|ui| {
                for (kind, name) in [(Kind::Idea, "Idea"), (Kind::Problem, "Problem")] {
                    self.opened &= !ui.selectable_value(&mut self.kind, kind, name).changed();
                }
            });
            let hint = match self.kind {
                Kind::Idea => "What should the app do, and when would it help you?",
                Kind::Problem => "What happened, and what did you expect?",
            };
            let label = ui.label("Your feedback").id;
            let edit = ui.add(TextEdit::multiline(&mut self.text).hint_text(hint).desired_rows(8).desired_width(f32::INFINITY)).labelled_by(label);
            self.opened &= !edit.changed();

            let about = about(update::version(), graphics);
            ui.label(dim(format!("Sent with it: {about}")).size(14.0));
            if self.kind == Kind::Problem {
                ui.horizontal_wrapped(|ui| {
                    ui.label(dim("A problem report helps to find the cause. Save one and add the file on GitHub.").size(14.0));
                    report = ui.button("Save a report").clicked();
                });
            }
            let written = !self.text.trim().is_empty();
            let link = link(self.kind, &self.text, &about);
            if link.is_none() {
                ui.label(RichText::new("This is too long to send. Please shorten it.").color(BAD));
            }
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(written && link.is_some(), egui::Button::new("Continue on GitHub")).clicked()
                    && let Some(link) = link
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(link));
                    self.opened = true;
                }
                if written && ui.button("Clear").clicked() {
                    (self.text, self.opened) = (String::new(), false);
                }
            });
            ui.label(if self.opened {
                RichText::new("Opened in your browser. It is sent once you submit it there.").color(look().ink)
            } else {
                dim("Your browser opens with this filled in, and you send it from there.").size(14.0)
            });
        });
        ui.label(dim("You need a GitHub account. While the project is private, that account also needs access to it.").size(14.0));
        report
    }
}
