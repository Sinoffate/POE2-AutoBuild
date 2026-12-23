//! A problem report before it is saved, and the offer of one after a crash.

use super::*;

/// The report's text, which the person can read and change. Gives back whether to go on to the Feedback page.
pub(super) fn page(ui: &mut Ui, s: &mut State) -> bool {
    let Some(mut text) = s.report.text.take() else { return false };
    let (mut open, mut feedback) = (true, false);
    title(ui, "Problem report", "This is everything the file will hold. You can change or remove anything first.");
    card(ui, |ui| {
        ScrollArea::vertical().id_salt("report").max_height(420.0).show(ui, |ui| {
            let r = ui.add(TextEdit::multiline(&mut text).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY));
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Problem report"));
        });
        ui.label(dim("It has no names of characters or accounts, no chat, no lines from the game's log and no update key. Your home folder is written as ~.").size(14.0));
        ui.horizontal_wrapped(|ui| {
            s.report.text = Some(text);
            if ui.button("Save").clicked() {
                s.save_report();
            }
            if ui.button("Copy").clicked() {
                ui.ctx().copy_text(s.report.text.clone().unwrap_or_default());
                s.report.said = ("Copied.".into(), false);
            }
            open = !ui.button("Close").clicked();
        });
        let (said, bad) = &s.report.said;
        if !said.is_empty() {
            ui.label(RichText::new(said).color(if *bad { BAD } else { look().ink }));
        }
        if !said.is_empty() && !bad {
            ui.label("To send it, open the Feedback page and add it to your feedback on GitHub.");
            feedback = ui.button("Open Feedback").clicked();
        }
    });
    if !open || feedback {
        s.report.text = None;
    }
    feedback
}

/// Says that the app stopped by itself the last time. Gives back whether to show the report.
pub(super) fn offer(ui: &mut Ui, s: &mut State) -> bool {
    let mut show = false;
    ui.horizontal_wrapped(|ui| {
        ui.label("The app stopped by itself last time. A report can help to fix that.");
        show = ui.button("See the report").clicked();
        if ui.button("No thanks").clicked() {
            s.report.drop_crash();
        }
    });
    show
}
