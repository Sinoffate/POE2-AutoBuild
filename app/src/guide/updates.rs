//! The Updates page.

use super::*;

impl Guide {
    pub(super) fn updates(&mut self, ui: &mut Ui, s: &mut State) {
        s.updates.way_back.seen();
        let u = &s.updates;
        let (text, bad) = match &u.status {
            Status::Off(why) => (why.to_string(), false),
            Status::Checking => ("Checking for updates…".into(), false),
            Status::Current => ("This is the newest version.".into(), false),
            Status::Downloading(v) => (format!("Downloading version {v}…"), false),
            Status::Ready(v) => (format!("Version {v} is installed and starts the next time you open the app."), false),
            Status::Back(v) => (format!("Version {v} is back and starts the next time you open the app."), false),
            Status::Left(_) => ("There is no newer version yet.".into(), false),
            Status::Later(e) | Status::Failed(e) => (e.clone(), true),
        };
        title(ui, "Updates", "");
        card(ui, |ui| {
            ui.label(head(format!("Version {}", update::version()), 17.0));
            ui.label(RichText::new(text).color(if bad { BAD } else { look().ink }));
            if let Some(l) = &u.way_back.left {
                let why = if l.failed { format!("Version {} did not start twice in a row, so this version is back.", l.version) } else { format!("You went back from version {}.", l.version) };
                ui.label(format!("{why} It is not installed again by itself, but the next version is."));
            }
            if matches!(u.status, Status::Off(_)) {
                return;
            }
            let busy = matches!(u.status, Status::Checking | Status::Downloading(_));
            if let Status::Ready(_) = u.status {
                s.restart |= ui.button("Restart now").clicked();
            } else {
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(!busy, egui::Button::new("Check now")).clicked() {
                        u.ask(Ask::Check);
                    }
                    if let Status::Left(v) = &u.status
                        && ui.button(format!("Install {v} anyway")).clicked()
                    {
                        u.ask(Ask::Again);
                    }
                });
            }
            ui.label(dim("Checks when the app opens and every four hours. Updates install by themselves and keep your builds and settings.").size(14.0));
        });
        if matches!(u.status, Status::Off(_)) {
            return;
        }
        if let Some(v) = u.way_back.to.as_ref().filter(|_| !matches!(u.status, Status::Downloading(_) | Status::Ready(_) | Status::Back(_))) {
            let mine = update::version();
            card(ui, |ui| {
                ui.label(head("If this version gives you trouble", 17.0));
                if !self.going_back {
                    ui.label(dim(format!("The version you had before, {v}, is kept until the next update.")).size(14.0));
                    self.going_back = ui.button(format!("Go back to {v}")).clicked();
                    return;
                }
                ui.label(format!("The app closes and opens again as version {v}. Your builds and settings stay. If that version cannot read them, it uses what you had before the update. Version {mine} is not installed again by itself. The next version is."));
                ui.horizontal_wrapped(|ui| {
                    // First, so that a double click on the button before it changes nothing.
                    self.going_back = !ui.button("Cancel").clicked();
                    if ui.button(format!("Go back to {v}")).clicked() {
                        self.going_back = false;
                        u.ask(Ask::Back);
                    }
                });
            });
        }
    }
}
