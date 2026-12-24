//! What a passive on the map changes for the character, below its stats in the tooltip.

use crate::damage::Told;
use crate::gear::scale;
use crate::state::State;
use crate::theme::{self, BAD, TEAL, dim, look};
use eframe::egui::{RichText, Ui};
use std::time::Duration;

/// How long the pointer has to stay on a passive, in seconds. On the way to another one, nothing is worked out.
const REST: f64 = 0.3;

/// A passive with a tooltip, and what is known about it.
#[derive(Default)]
struct Look {
    node: Option<u32>,
    since: f64,
    told: Option<Told>,
    /// Whether changes have bars, and where the numbers come from.
    bars: bool,
    source: String,
}
impl Look {
    /// The passive with a tooltip in this frame.
    fn at(&mut self, ui: &Ui, node: Option<u32>) {
        if self.node != node {
            (self.node, self.since, self.told) = (node, ui.input(|i| i.time), None);
            if node.is_some() {
                ui.ctx().request_repaint_after(Duration::from_secs_f64(REST));
            }
        }
    }
    /// Asks what the passive does, once the pointer has rested on it. Gives whether there is nothing to wait for.
    fn ask(&mut self, ui: &Ui, s: &mut State) -> bool {
        let Some(node) = self.node else { return true };
        let left = REST - (ui.input(|i| i.time) - self.since);
        if self.told.is_none() && left > 0.0 {
            ui.ctx().request_repaint_after(Duration::from_secs_f64(left));
            return true;
        }
        // Looked up each time, because a clicked passive stays while the character, its save or the build changes.
        self.told = s.passive(node);
        (self.bars, self.source) = (!s.settings.no_bars, s.source(None).map(|s| format!("Your save: {s}")).unwrap_or_default());
        self.told.is_some()
    }
    fn tip(&self, ui: &mut Ui, got: Option<bool>) {
        ui.separator();
        let Some(t) = &self.told else {
            ui.label(dim("Working out what it does for you"));
            return;
        };
        ui.label(dim(&t.title).size(14.0));
        if t.lines.is_empty() {
            return;
        }
        let bars = self.bars.then(|| scale(&t.lines));
        for e in &t.lines {
            let colour = e.good.map_or(look().ink, |good| if good { TEAL } else { BAD });
            theme::change(ui, bars.map(|most| e.change.map(|p| p / most)), RichText::new(&e.text).color(colour));
        }
        if let Some(got) = got.filter(|got| *got != t.taken) {
            ui.label(dim(if got { "Your save is older than this point and does not have it yet" } else { "Your save still has this point" }).size(14.0));
        }
        ui.label(dim(&self.source).size(14.0));
    }
}

/// The passive under the pointer, and the one that was clicked.
#[derive(Default)]
pub struct Looks([Look; 2]);
impl Looks {
    pub fn at(&mut self, ui: &Ui, pointed: Option<u32>, picked: Option<u32>) {
        self.0[0].at(ui, pointed.filter(|p| picked != Some(*p)));
        self.0[1].at(ui, picked);
    }
    /// Asks about one after the other, because only the newest question is answered.
    pub fn ask(&mut self, ui: &Ui, s: &mut State) {
        let _ = self.0.iter_mut().all(|l| l.ask(ui, s));
    }
    /// All the passives that count for the ones with a tooltip.
    pub fn way(&self) -> impl Iterator<Item = u32> {
        self.0.iter().filter_map(|l| l.told.as_ref()).flat_map(|t| &t.way).copied()
    }
    /// The part of the tooltip. `got` is whether the character has the passive now, if that is known. The save may be older.
    pub fn tip(&self, ui: &mut Ui, node: u32, got: Option<bool>) {
        if let Some(l) = self.0.iter().find(|l| l.node == Some(node)) {
            l.tip(ui, got);
        }
    }
}
