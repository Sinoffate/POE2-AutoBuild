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
        ui.label(dim("Shows how to use this app with its buttons. It needs Steam.").size(14.0));
        return;
    }
    ui.label(dim("Answers about items now show low in the middle of the screen, above your skills, instead of next to the mouse pointer.").size(14.0));
    ui.label(dim("In Steam, open the game's controller settings, choose a button you do not need in the game, and give it one of these keys:").size(14.0));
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
        dim("One press, one action, as GGG asks for: give a button only one of these, without repeating it. All but Ctrl+C work while the overlay is on. Copying may not work while your stash or a merchant is open.")
            .size(14.0),
    );
    ui.label(dim("The app does not read the controller itself, so without Steam there are no buttons for it yet.").size(14.0));
}
