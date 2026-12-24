//! The line about each friend in the party who needs what was just copied, in their colour and with its shape.

use super::*;
use autobuild_core::loot::COLOURS;

pub fn ui(ui: &mut Ui, s: &State) {
    let all = s.friends();
    if all.is_empty() {
        return;
    }
    ui.add_space(4.0);
    for (line, colour) in all {
        let [r, g, b] = COLOURS[usize::from(colour) % COLOURS.len()].rgb;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (at, _) = ui.allocate_exact_size(vec2(16.0, 18.0), Sense::hover());
            party::mark(ui.painter(), at.center(), 5.5, colour);
            ui.add(egui::Label::new(RichText::new(line).size(14.0).color(Color32::from_rgb(r, g, b))).wrap());
        });
    }
}
