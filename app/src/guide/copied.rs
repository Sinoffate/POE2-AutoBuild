//! What the app says about something copied in the game that is not worn, on the card in the game and on the Gear page.

use super::*;
use autobuild_core::gem_check::{Answer, CopiedGem, Than};
use autobuild_core::stack::Stack;

#[derive(Clone, Debug, PartialEq)]
pub enum Copied {
    /// Currency, a rune or something else that comes in stacks.
    Stack(Stack),
    Gem(CopiedGem),
}

/// The card in the game.
pub fn small(ui: &mut Ui, s: &State, c: &Copied) {
    match c {
        Copied::Stack(k) => {
            ui.label(RichText::new(name(k)).size(13.0).color(Color32::from_rgb(0x9f, 0xd4, 0xfa)));
            stack(ui, s, k);
        }
        Copied::Gem(g) => {
            ui.label(RichText::new(&g.name).size(13.0).color(Color32::from_rgb(0x9f, 0xd4, 0xfa)));
            gem(ui, &g.answer(&s.tracker, time::minutes_since));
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
        Copied::Gem(g) => {
            ui.horizontal(|ui| {
                if let Some(known) = s.tracker.data.gem(&g.name) {
                    let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                    pictures::of(ui.ctx()).draw(ui.painter(), Pic::Gem(known), r.center(), 26.0, false);
                }
                ui.label(dim(&g.name));
            });
            gem(ui, &g.answer(&s.tracker, time::minutes_since));
        }
    });
}

/// Worked out for each drawing too, so that a new save or another build counts at once.
fn gem(ui: &mut Ui, a: &Answer) {
    let title = head(&a.title, 17.0);
    ui.label(match a.than {
        Than::Better if a.used == Some(true) => title.color(theme::LIVE),
        Than::Worse if a.used == Some(true) => title.color(BAD),
        _ => title,
    });
    for l in &a.lines {
        ui.label(dim(l).size(14.0));
    }
}
fn name(k: &Stack) -> String {
    if k.count > 1 { format!("{} {}", k.count, k.name) } else { k.name.clone() }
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
