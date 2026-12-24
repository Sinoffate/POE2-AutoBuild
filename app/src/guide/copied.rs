//! What the app says about something copied in the game that is not worn, on the card in the game and on the Gear page.

use super::*;
use autobuild_core::stack::Stack;

#[derive(Clone, Debug, PartialEq)]
pub enum Copied {
    /// Currency, a rune or something else that comes in stacks.
    Stack(Stack),
}

/// The card in the game.
pub fn small(ui: &mut Ui, s: &State, c: &Copied) {
    match c {
        Copied::Stack(k) => {
            ui.label(RichText::new(name(k)).size(13.0).color(Color32::from_rgb(0x9f, 0xd4, 0xfa)));
            stack(ui, s, k);
        }
    }
}
/// The same on the Gear page.
pub fn large(ui: &mut Ui, s: &State, c: &Copied) {
    card(ui, |ui| match c {
        Copied::Stack(k) => {
            ui.label(dim(name(k)));
            stack(ui, s, k);
        }
    });
}

fn name(k: &Stack) -> String {
    if k.count > 1 { format!("{} × {}", k.count, k.name) } else { k.name.clone() }
}
/// Worked out for each drawing, so that new prices and another league count at once.
fn stack(ui: &mut Ui, s: &State, k: &Stack) {
    let w = k.worth(&s.prices.list, &s.settings.league, time::now());
    ui.label(head(w.title, 17.0));
    for l in w.lines {
        ui.label(dim(l).size(14.0));
    }
    if w.old {
        ui.label(RichText::new("This price is old.").size(14.0).color(BAD));
    }
}
