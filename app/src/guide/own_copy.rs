//! Leaving a passive out of the build, next to the map, and the list of what the player changed.

use super::*;
use autobuild_core::own_copy::{Around, Skip, What};

/// What was clicked.
enum Click {
    Change(What),
    Undo(usize),
    UndoAll,
}

/// The passive that was clicked on the map, and the changes so far. Nothing when there is neither.
pub fn panel(ui: &mut Ui, s: &mut State, picked: Option<u32>, todo: &mut Vec<Do>) {
    let t = &s.tracker;
    let mut click = None;
    if let Some(n) = picked.and_then(|i| t.data.node(i)).filter(|n| t.build().route.contains_key(&n.id)) {
        // The build and all of its changes, because each one can change what the next would do.
        let about = format!("{} {} {:?}", n.id, t.build().id, t.own_copy().map(|c| &c.changes));
        if let Some(skip) = map::kept(ui, "skip", &about, 0, || t.skip(n.id)) {
            card(ui, |ui| offer(ui, t, n.id, &skip, &mut click));
        }
    }
    if let Some(c) = t.own_copy().filter(|c| !c.changes.is_empty()) {
        card(ui, |ui| {
            ui.label(head("Your changes", 17.0));
            for (i, c) in c.changes.iter().enumerate() {
                let What::Skip { node, .. } = c.what;
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Undo").clicked() {
                            click = Some(Click::Undo(i));
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            let name = t.data.node(node).map_or("", |n| &n.name);
                            if ui.add(egui::Button::new(format!("Skip {name}")).frame(false).truncate()).on_hover_text("Show on the passive tree").clicked() {
                                todo.push(Do::Show(node));
                            }
                        });
                    });
                });
                for (what, ids) in [("Also skipped", &c.also), ("Taken instead", &c.instead)] {
                    if !ids.is_empty() {
                        ui.label(dim(format!("{what}: {}.", names(t, ids))).size(14.0));
                    }
                }
            }
            if c.changes.len() > 1 && ui.button("Undo all").clicked() {
                click = Some(Click::UndoAll);
            }
        });
    }
    match click {
        Some(Click::Change(what)) => s.change_build(what),
        Some(Click::Undo(i)) => s.undo_change(Some(i)),
        Some(Click::UndoAll) => s.undo_change(None),
        None => {}
    }
}

fn offer(ui: &mut Ui, t: &Tracker, node: u32, skip: &Skip, click: &mut Option<Click>) {
    ui.label(head(names(t, &[node]), 17.0));
    let mut choice = |ui: &mut Ui, text: &str, around| {
        if ui.button(text).clicked() {
            *click = Some(Click::Change(What::Skip { node, around }));
        }
    };
    if skip.cut.is_empty() {
        choice(ui, "Skip this passive", true);
    } else {
        ui.label(format!("Skipping it cuts off {}.", names(t, &skip.cut)));
        match &skip.around {
            Some(a) => {
                ui.label(format!("To keep the rest, take {} instead. {}", names(t, &a.instead), costs(a)));
                if !a.also.is_empty() {
                    ui.label(dim(format!("No longer needed: {}.", names(t, &a.also))).size(14.0));
                }
                choice(ui, "Skip and go around", true);
            }
            None => _ = ui.label("There is no other way to them that your points allow."),
        }
        choice(ui, "Skip all of these", false);
    }
    if t.own_copy().is_none() {
        ui.label(dim("This makes your own copy. The original stays as it is.").size(14.0));
    }
}
fn costs(a: &Around) -> String {
    let n = a.points.unsigned_abs();
    let points = if n == 1 { "point" } else { "points" };
    match a.points {
        0 => "It costs the same.".into(),
        1.. => format!("It costs {n} more {points}."),
        _ => format!("It saves {n} {points}."),
    }
}

/// Passives by name, with the small ones counted. A single small one has its name too.
fn names(t: &Tracker, ids: &[u32]) -> String {
    const MOST: usize = 4;
    let nodes: Vec<_> = ids.iter().filter_map(|i| t.data.node(*i)).collect();
    if let [n] = nodes[..] {
        return t.node_name(n);
    }
    let mut all: Vec<String> = nodes.iter().filter(|n| n.kind != NodeKind::Small).map(|n| n.name.clone()).collect();
    let small = nodes.len() - all.len();
    if all.len() > MOST {
        let more = all.len() - MOST;
        all.truncate(MOST);
        all.push(format!("{more} more"));
    }
    match small {
        0 => {}
        1 => all.push("1 small passive".into()),
        n => all.push(format!("{n} small passives")),
    }
    autobuild_core::text::listed(&all)
}
