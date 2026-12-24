//! The part of the Campaign page about the way through the Fortress.

use super::*;
use autobuild_core::atlas::Atlas;

pub(super) fn atlas(ui: &mut Ui, t: &Tracker, fill: &dyn Fn(bool) -> Color32, todo: &mut Vec<Do>) {
    let a = Atlas::get();
    ui.label(dim(format!("The way through the Fortress, checked for patch {} on {}.", a.patch, a.checked)).small());
    for (s, on) in a.steps.iter().zip(&t.atlas) {
        let mut on = *on;
        pictured(ui, Pic::Symbol("campaign"), (fill(s.stands_in(t) && !on), on), &s.go, &s.why, Room { lines: 9, right: 24.0 }, |ui| {
            if tick(ui, &mut on, &s.go) {
                todo.push(Do::Tick(s.key(), on));
            }
        });
    }
    ui.add_space(4.0);
}
