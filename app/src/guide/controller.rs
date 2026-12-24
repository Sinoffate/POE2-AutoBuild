//! The part of the Settings page for players with a controller.

use super::*;

/// What to set in Steam, and where the answer about an item shows. The app itself reads no controller.
pub(super) fn draw(ui: &mut Ui, s: &mut State) {
    ui.label(head("Controller", 17.0));
    let mut on = s.settings.controller;
    if tick_row(ui, "I play with a controller", &mut on).changed() {
        s.settings.controller = on;
        s.touch();
    }
    if !on {
        theme::note(ui, "Shows how to use this app with its buttons. The app does not read the controller itself, so it needs Steam.");
        return;
    }
    theme::note(ui, "Answers about items now show low in the middle of the screen, above your skills.");
    ui.label(dim("In Steam, open the game's controller settings and give one of these keys to a button you do not need:").size(14.0));
    let list = [
        ("Alt+Shift+H", "Hide or show the overlay"),
        ("Alt+Shift+D", "Mark the step done"),
        ("Alt+Shift+P", "Move the card"),
        ("Alt+Shift+W", "Wear the item you just copied"),
        ("Ctrl+C", "Compare the item you have selected"),
    ];
    for (keys, what) in list {
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 26.0;
            Frame::new().fill(look().raised).corner_radius(6).show(ui, |ui| ui.add_sized([104.0, 24.0], egui::Label::new(head(keys, 13.5)).selectable(false)));
            ui.add(egui::Label::new(RichText::new(what).size(14.5)).wrap());
        });
    }
    ui.label(
        dim("Give a button only one of these, without repeating it: GGG asks for one action per press. All but Ctrl+C need the overlay to be on. Copying may not work while your stash or a merchant is open.").size(14.0),
    );
}
