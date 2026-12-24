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
                ui.horizontal(|ui| {
                    const PICTURE: f32 = 36.0;
                    ui.add_sized([10.0, PICTURE], egui::Label::new(head(format!("{}", i + 1), 15.5).color(NEXT)));
                    let (r, picture) = ui.allocate_exact_size(vec2(PICTURE, PICTURE), Sense::hover());
                    if let Some(g) = t.data.gem(gem) {
                        pictures::of(ui.ctx()).draw(ui.painter(), Pic::Gem(g), r.center(), PICTURE, false);
                    }
                    let name = ui
                        .vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let name = ui.label(head(gem, 15.5));
                            ui.label(dim(what).size(14.0));
                            name
                        })
                        .inner;
                    picture.union(name).on_hover_ui(|ui| gems::gem_tip(ui, t, gem));
                });
            }
        });
    }
}

pub(super) fn fixes(ui: &mut Ui, b: &Build) {
    ui.label(head("If something feels wrong", 24.0));
    for (h, p) in b.guide.iter().flat_map(|g| &g.fixes) {
        pictured(ui, Pic::Symbol("fixes"), (look().panel, false), h, p, Room { lines: usize::MAX, right: 0.0 }, |_| {});
    }
}
