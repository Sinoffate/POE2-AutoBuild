//! The Updates page.

use super::*;

impl Guide {
    pub(super) fn updates(&mut self, ui: &mut Ui, s: &mut State) {
        let u = &s.updates;
        let (text, bad) = match &u.status {
            Status::Off(why) => (why.to_string(), false),
            Status::Checking => ("Checking for updates…".into(), false),
            Status::Current => ("This is the newest version.".into(), false),
            Status::NeedsKey => ("The releases are private, so updates need a key. Add one below.".into(), false),
            Status::Downloading(v) => (format!("Downloading version {v}…"), false),
            Status::Ready(v) => (format!("Version {v} is installed and starts the next time you open the app."), false),
            Status::Later(e) | Status::Failed(e) => (e.clone(), true),
        };
        title(ui, "Updates", "");
        card(ui, |ui| {
            ui.label(head(format!("Version {}", update::version()), 17.0));
            ui.label(RichText::new(text).color(if bad { BAD } else { look().ink }));
            if matches!(u.status, Status::Off(_)) {
                return;
            }
            let busy = matches!(u.status, Status::Checking | Status::Downloading(_));
            if let Status::Ready(_) = u.status {
                s.restart |= ui.button("Restart now").clicked();
            } else if ui.add_enabled(!busy, egui::Button::new("Check now")).clicked() {
                u.ask(Ask::Check);
            }
            ui.label(dim("Checks when the app opens and every four hours. Updates install by themselves and keep your builds and settings.").size(14.0));
        });
        if matches!(u.status, Status::Off(_)) {
            return;
        }
        card(ui, |ui| {
            ui.label(head("Update key", 17.0));
            ui.label(dim("Needed while the project is private on GitHub. It lets the app read the releases and nothing else.").size(14.0));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label("1.");
                ui.hyperlink_to("Open this page on GitHub", "https://github.com/settings/personal-access-tokens/new?name=POE2-AutoBuild+updates&expires_in=366&contents=read");
            });
            ui.label("2. Under Repository access, choose Only select repositories, then POE2-AutoBuild.");
            ui.label("3. Check that the only permission is Contents, Read-only. Then generate the key.");
            ui.label("4. Paste the key here.");
            ui.horizontal_wrapped(|ui| {
                ui.add(TextEdit::singleline(&mut self.key).password(true).hint_text("github_pat_…").desired_width(340.0));
                if ui.add_enabled(!self.key.trim().is_empty(), egui::Button::new("Save")).clicked() {
                    u.ask(Ask::Key(std::mem::take(&mut self.key)));
                }
                if u.has_key && ui.button("Remove saved key").clicked() {
                    u.ask(Ask::Key(String::new()));
                }
            });
            ui.label(dim(format!("{} in this system's password store and only sent to GitHub.", if u.has_key { "Your key is saved" } else { "It is kept" })).size(14.0));
        });
    }
}
