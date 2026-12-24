//! What a copied item is worth: a search for similar ones on the game's trade site, which opens in the browser.
//! The app itself asks the site nothing, so it knows no prices.

use crate::platform::{WORTH_KEYS, key_name};
use crate::state::State;
use crate::theme::dim;
use autobuild_core::gear::Report;
use autobuild_core::market::NOT_KNOWN;
use eframe::egui::Ui;

impl State {
    pub fn worth_key(&self) -> u8 {
        let free = |k: &u8| *k != self.tree_key();
        self.settings.worth_key.filter(free).or(WORTH_KEYS.into_iter().find(free)).unwrap_or(WORTH_KEYS[0])
    }
    pub fn choose_worth_key(&mut self, key: u8) {
        self.settings.worth_key = Some(key);
        if self.settings.overlay {
            self.watch_keys();
        }
        self.touch();
    }
    /// Opens the search for items like the one that was copied last.
    pub fn see_similar(&self) {
        if self.settings.modes.solo {
            return;
        }
        if let Some(s) = self.items.compared.as_ref().and_then(|r| r.similar.as_ref()) {
            self.post.open(s.link(&self.settings.league));
        }
    }
}

/// What the key would search for, on the overlay.
pub fn hint(ui: &mut Ui, r: &Report, key: u8) {
    if let Some(s) = &r.similar {
        ui.label(dim(format!("Worth selling? {} searches for: {}", key_name(key), s.words())).size(14.0));
    }
}
/// The same in the window, with a button. Says whether it was clicked.
pub fn button(ui: &mut Ui, r: &Report) -> bool {
    let Some(s) = &r.similar else { return false };
    let clicked = ui.button("See similar items for sale").clicked();
    ui.label(dim(format!("Searches for: {}. The trade site opens in your browser and shows the prices.", s.words())).size(14.0));
    let unknown: Vec<&str> = s.left_out.iter().filter(|l| l.1 == NOT_KNOWN).map(|l| l.0.as_str()).collect();
    if !unknown.is_empty() {
        ui.label(dim(format!("Left out, because the site has no such stat that we know of: {}.", unknown.join(", "))).size(14.0));
    }
    clicked
}
