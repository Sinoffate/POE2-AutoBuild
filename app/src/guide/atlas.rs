//! The part of the Campaign page about the way to the first Atlas points.

use super::*;
use autobuild_core::atlas::Atlas;

pub(super) fn atlas(ui: &mut Ui, t: &Tracker, fill: &dyn Fn(bool) -> Color32, todo: &mut Vec<Do>) {
    let a = Atlas::get();
    ui.label(dim(format!("The way to your first Atlas points, checked for patch {} on {}.", a.patch, a.checked)).small());
    for (i, s) in a.steps.iter().enumerate() {
        let mut on = a.has(i, t);
        let now = t.here().is_some_and(|h| s.areas.contains(&h.id));
        pictured(ui, Pic::Symbol("campaign"), (fill(now), on), &s.go, &s.why, Room { lines: 4, right: 24.0 }, |ui| {
            if tick(ui, &mut on, &s.go) {
                todo.push(Do::Tick(s.key(), on));
            }
        });
    }
    ui.add_space(4.0);
}
