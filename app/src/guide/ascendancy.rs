//! The Ascendancy page.

use super::*;

pub(super) fn ascendancy(ui: &mut Ui, t: &Tracker, todo: &mut Vec<Do>) {
    let b = t.build();
    if b.ascendancy.is_empty() || b.ascendancy_nodes.is_empty() {
        ui.label(head("Ascendancy", 24.0));
        ui.label("This build does not list any ascendancy nodes.");
        return;
    }
    ui.label(head(format!("{}, in this order", b.ascendancy), 24.0));
    ui.label(dim("Two points each."));
    let next = b.ascendancy_nodes.iter().position(|i| !t.has_ascendancy(*i));
    for (i, id) in b.ascendancy_nodes.iter().enumerate() {
        let mut on = t.has_ascendancy(*id);
        let node = t.data.ascendancy_node(*id);
        let note = b.guide.as_ref().and_then(|g| g.ascendancy_notes.get(id));
        let lines: &[String] = note.map(|n| &n.lines[..]).or(node.map(|n| &n.stats[..])).unwrap_or(&[]);
        theme::panel(if next == Some(i) { look().now } else { look().panel }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let when = if on {
                "Taken".into()
            } else if next == Some(i) {
                "Take this next".into()
            } else {
                format!("Points {} and {}", i * 2 + 1, i * 2 + 2)
            };
            ui.horizontal(|ui| {
                ui.set_min_width(ui.available_width());
                const PICTURE: f32 = 54.0;
                let (r, _) = ui.allocate_exact_size(vec2(PICTURE, PICTURE), Sense::hover());
                pictures::of(ui.ctx()).draw(ui.painter(), Pic::Node(*id, NodeKind::Notable), r.center(), PICTURE, false);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new(when).small().color(if next == Some(i) { NEXT } else { look().dim }));
                    ui.set_max_width(ui.available_width() - 32.0);
                    ui.label(head(t.ascendancy_name(*id), 17.0));
                });
                if tick(ui, &mut on, &t.ascendancy_name(*id)) {
                    todo.push(Do::Tick(format!("a:{id}"), on));
                }
            });
            for l in lines {
                ui.label(RichText::new(l).color(theme::STAT));
            }
            if let Some(n) = note {
                ui.label(dim(&n.why));
            }
        });
    }
}

pub(super) fn node_tip(ui: &mut Ui, t: &Tracker, id: u32) {
    let note = t.build().guide.as_ref().and_then(|g| g.ascendancy_notes.get(&id));
    let node = t.data.ascendancy_node(id);
    let lines = note.map(|n| &n.lines[..]).or(node.map(|n| &n.stats[..])).unwrap_or(&[]);
    let kind = node.map_or("Ascendancy".into(), |n| format!("{} ascendancy", n.ascendancy));
    map::tip(ui, Pic::Node(id, NodeKind::Notable), &t.ascendancy_name(id), &kind, lines, note.map_or("", |n| &n.why));
}
