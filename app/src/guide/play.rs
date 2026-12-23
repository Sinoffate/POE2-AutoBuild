//! The two pages written for the sample build: How to play, and Fixes.

use super::*;

pub(super) fn play(ui: &mut Ui, t: &Tracker) {
    let Some(g) = &t.build().guide else { return };
    ui.label(head(&g.play.0, 24.0));
    ui.label(&g.play.1);
    for (name, list) in [("Maps and zones", &g.rotation.maps), ("Bosses", &g.rotation.bosses)] {
        let Some(r) = list.iter().rfind(|r| r.level <= t.level()) else { continue };
        card(ui, |ui| {
            ui.label(head(format!("{name}, at level {}", t.level()), 17.0));
            for (i, (gem, what)) in r.steps.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(head(format!("{}", i + 1), 15.5).color(NEXT));
                    ui.label(head(gem, 15.5)).on_hover_ui(|ui| gems::gem_tip(ui, t, gem));
                    ui.label(dim(what));
                });
            }
        });
    }
}

pub(super) fn fixes(ui: &mut Ui, b: &Build) {
    ui.label(head("If something feels wrong", 24.0));
    for (h, p) in b.guide.iter().flat_map(|g| &g.fixes) {
        card(ui, |ui| {
            ui.label(head(h, 17.0));
            ui.label(p);
        });
    }
}
