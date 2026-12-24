//! What the build wears, where it is on the character.

use super::{Shown, Thing};
use crate::map::{kept, tip};
use crate::pictures::{self, Pic, item_colour};
use crate::prices;
use crate::state::State;
use crate::theme::{self, BAD, dim, head, look};
use autobuild_core::gear::slot_name;
use autobuild_core::kit::is_charm;
use autobuild_core::pob::Item;
use autobuild_core::tips;
use eframe::egui::{self, Align, Align2, FontId, Frame, Rect, Sense, Stroke, StrokeKind, Ui, pos2, text::LayoutJob, vec2};
use std::sync::Arc;

/// Everything the build wears. Gives back the item that was clicked.
pub(super) fn overview(ui: &mut Ui, s: &State, all: &Shown, under: impl FnOnce(&mut Ui, &State)) -> Option<(Item, Pic<'static>)> {
    let mut clicked = None;
    let t = &s.tracker;
    let b = t.build();
    let (title, below) = match &b.guide {
        Some(g) => (g.gear.0.as_str(), g.gear.1.as_str()),
        None if s.settings.modes.solo => ("Gear this build uses", "Click a slot to see the build's item and how to craft it. Match its main stats, not every line."),
        None => ("Gear this build uses", "Click a slot to see the build's item and search the market. Match its main stats, not every line."),
    };
    theme::title(ui, title, below);
    if let Some(set) = t.set_in_use(1) {
        ui.label(dim(set).size(14.0));
    }
    if let Some(from) = s.source(None) {
        ui.label(dim(format!("Your gear: {from}")).size(14.0));
    }
    if let Some(st) = t.me.as_ref().map(|m| &m.stats).filter(|m| !m.is_empty()) {
        ui.horizontal_wrapped(|ui| {
            for (name, key, goal) in [
                ("Fire", "FireResist", 75.0),
                ("Cold", "ColdResist", 75.0),
                ("Lightning", "LightningResist", 75.0),
                ("Chaos", "ChaosResist", 0.0),
                ("Life", "Life", 0.0),
                ("Energy shield", "EnergyShield", 0.0),
                ("Evasion", "Evasion", 0.0),
                ("Armour", "Armour", 0.0),
                ("Spirit", "Spirit", 0.0),
            ] {
                if let Some(v) = st.get(key).filter(|v| **v != 0.0 || goal > 0.0) {
                    Frame::new().fill(look().panel).corner_radius(6).inner_margin(10).show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.label(head(format!("{v:.0}{}", if key.ends_with("Resist") { "%" } else { "" }), 18.0).color(if *v < goal { BAD } else { look().ink }));
                            ui.label(dim(name).small());
                        });
                    });
                }
            }
        });
    }
    let mut look_at = |x: Option<&Thing>| {
        if let Some(x) = x {
            clicked = Some((x.item.clone(), x.pic()));
        }
    };
    look_at(worn(ui, s, &all.worn));
    under(ui, s);
    if !all.kit.is_empty() {
        ui.add_space(8.0);
        let charms = all.kit.iter().any(|x| is_charm(&x.item.slot));
        ui.label(head(if charms { "Flasks and charms" } else { "Flasks" }, 17.0));
        if charms {
            ui.label(dim("Each charm needs a charm slot. Slots come from your belt and from the relic quest in act 2."));
        }
        look_at(grid(ui, s, &all.kit.iter().collect::<Vec<_>>()));
    }
    if !all.extra.is_empty() {
        ui.add_space(8.0);
        let (title, below) = b.guide.as_ref().map_or(("Other items", ""), |g| (&g.later.0, &g.later.1));
        ui.label(head(title, 17.0));
        if !below.is_empty() {
            ui.label(dim(below));
        }
        look_at(grid(ui, s, &all.extra.iter().collect::<Vec<_>>()));
    }
    clicked
}

/// Between the items.
const GAP: f32 = 8.0;

/// What is worn, where it is on the character. In a narrow window it is a list. Gives back the one that was clicked.
fn worn<'a>(ui: &mut Ui, s: &State, all: &'a [Thing]) -> Option<&'a Thing> {
    /// The slots of each column with their heights, and then those of the row below.
    const COLUMNS: [[(&str, f32); 2]; 3] = [[("Weapon 1", TALL), ("Gloves", LOW)], [("Helmet", LOW), ("Body Armour", TALL)], [("Weapon 2", TALL), ("Boots", LOW)]];
    const BELOW: [&str; 5] = ["Ring 1", "Amulet", "Belt", "Jewels", "Ring 2"];
    const TALL: f32 = 158.0;
    const LOW: f32 = 112.0;
    let placed = |slot: &str| COLUMNS.iter().flatten().any(|c| c.0 == slot) || BELOW.contains(&slot);
    // The first of a slot has the place. Another one, such as a second set of weapons, is in the list below.
    let find = |slot: &str| all.iter().find(|x| x.item.slot == slot);
    let wide = ui.available_width();
    if wide < 470.0 || !COLUMNS.iter().flatten().any(|c| find(c.0).is_some()) {
        return grid(ui, s, &all.iter().collect::<Vec<_>>());
    }
    let mut clicked = None;
    let below: Vec<_> = BELOW.into_iter().filter(|b| *b != "Jewels" || find(b).is_some()).collect();
    let (area, _) = ui.allocate_exact_size(vec2(wide, TALL + LOW + LOW + 2.0 * GAP), Sense::hover());
    let mut put = |ui: &mut Ui, slot: &str, at: Rect| match find(slot) {
        Some(x) => {
            if tile(ui, s, x, 0, at, true) {
                clicked = Some(x);
            }
        }
        None => {
            // The build says nothing about it.
            ui.painter().rect(at.shrink(0.5), 10.0, look().bg, Stroke::new(1.0, look().edge), StrokeKind::Middle);
            ui.painter().text(at.center(), Align2::CENTER_CENTER, slot_name(slot), FontId::proportional(13.0), look().faint);
        }
    };
    let w = (wide - 2.0 * GAP) / 3.0;
    for (i, column) in COLUMNS.iter().enumerate() {
        let mut at = area.min + vec2(i as f32 * (w + GAP), 0.0);
        for (slot, high) in column {
            put(ui, slot, Rect::from_min_size(at, vec2(w, *high)));
            at.y += high + GAP;
        }
    }
    let w = (wide - GAP * (below.len() - 1) as f32) / below.len() as f32;
    for (i, slot) in below.iter().enumerate() {
        put(ui, slot, Rect::from_min_size(pos2(area.left() + i as f32 * (w + GAP), area.bottom() - LOW), vec2(w, LOW)));
    }
    let first = |x: &&Thing| placed(&x.item.slot) && find(&x.item.slot).is_some_and(|f| std::ptr::eq(f, *x));
    let rest: Vec<_> = all.iter().filter(|x| !first(x)).collect();
    clicked.or(grid(ui, s, &rest))
}

/// Items next to each other. Gives back the one that was clicked.
fn grid<'a>(ui: &mut Ui, s: &State, list: &[&'a Thing]) -> Option<&'a Thing> {
    const HIGH: f32 = 58.0;
    if list.is_empty() {
        return None;
    }
    let mut clicked = None;
    let across = ((ui.available_width() + GAP) / 238.0).floor().max(1.0) as usize;
    let w = (ui.available_width() - GAP * (across - 1) as f32) / across as f32;
    let rows = list.len().div_ceil(across);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (HIGH + GAP) - GAP), Sense::hover());
    for (i, x) in list.iter().enumerate() {
        let at = area.min + vec2((i % across) as f32 * (w + GAP), (i / across) as f32 * (HIGH + GAP));
        if tile(ui, s, x, i, Rect::from_min_size(at, vec2(w, HIGH)), false) {
            clicked = Some(*x);
        }
    }
    clicked
}

/// An item: its symbol, its slot and its name. They are under each other when it is `tall`. Gives back whether it was clicked.
fn tile(ui: &mut Ui, s: &State, x: &Thing, nth: usize, at: Rect, tall: bool) -> bool {
    let i = &x.item;
    let small = if i.slot.is_empty() { i.base.clone() } else { slot_name(&i.slot) };
    let what = if i.slot.is_empty() || i.unique || i.base.is_empty() { &i.name } else { &i.base };
    let small = format!("{small}{}", prices::tag(s, i).map(|p| format!("  ·  {p}")).unwrap_or_default());
    // The same item can be there twice. Its place on screen is no way to tell them apart, because scrolling changes that.
    let r = ui.interact(at, ui.scope_id().with((&i.slot, &i.name, nth, tall)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{small}, {what}")));
    let on = r.hovered() || r.has_focus();
    let (p, l) = (ui.painter(), look());
    p.rect(at.shrink(0.5), 10.0, if on { l.raised } else { l.panel }, Stroke::new(1.0, if on { l.hover } else { l.edge }), StrokeKind::Middle);
    let pictures = pictures::of(ui.ctx());
    let line = |text: &str, font: FontId, colour, width, rows, halign| {
        let mut job = LayoutJob::simple(text.to_owned(), font, colour, width);
        (job.wrap.max_rows, job.halign) = (rows, halign);
        p.layout_job(job)
    };
    let ink = if i.unique { theme::GOLD } else { l.ink };
    if tall {
        let wide = at.width() - 12.0;
        let below = line(&small, FontId::proportional(13.0), l.dim, wide, 1, Align::Center);
        let name = line(what, FontId::new(14.5, theme::bold()), ink, wide, 2, Align::Center);
        let text = below.size().y + 1.0 + name.size().y;
        // The symbol gets what the text leaves.
        let size = (at.height() - text - 24.0).min(72.0);
        let top = at.top() + (at.height() - size - 6.0 - text) / 2.0;
        let x_ = at.center().x;
        pictures.symbol(p, x.symbol, pos2(x_, top + size / 2.0), size, item_colour(i.unique));
        p.galley(pos2(x_, top + size + 6.0), below.clone(), l.dim);
        p.galley(pos2(x_, top + size + 7.0 + below.size().y), name, ink);
    } else {
        pictures.symbol(p, x.symbol, pos2(at.left() + 30.0, at.center().y), 38.0, item_colour(i.unique));
        let (left, wide) = (at.left() + 60.0, at.width() - 70.0);
        let name = line(what, FontId::new(15.0, theme::bold()), ink, wide, 1, Align::LEFT);
        let below = line(&small, FontId::proportional(13.0), l.dim, wide, 1, Align::LEFT);
        p.galley(pos2(left, at.center().y - name.size().y), name, ink);
        p.galley(pos2(left, at.center().y + 1.5), below, l.dim);
    }
    let clicked = r.clicked();
    r.on_hover_ui(|ui| item_tip(ui, s, x));
    clicked
}

/// What an item does and why the build has it. A unique that a guide only names has the lines that the game gives it.
fn item_tip(ui: &mut Ui, s: &State, x: &Thing) {
    /// How many of the lines of which only some are on one.
    const SOME: usize = 4;
    let i = &x.item;
    let written = i.unique && s.tracker.build().guide.is_some();
    let about = written.then(|| kept(ui, "unique", &i.name, 0, || tips::unique(&i.name, &i.base).map(Arc::new))).flatten();
    let Some(u) = about else {
        let kind = [slot_name(&i.slot), i.base.clone()].into_iter().filter(|t| !t.is_empty() && *t != i.name).collect::<Vec<_>>().join(", ");
        return tip(ui, x.pic(), &i.name, &kind, &i.mods, &i.why);
    };
    let price = prices::tag(s, i).map(|p| format!(", {p}")).unwrap_or_default();
    let mut lines: Vec<String> = u.implicit.iter().chain(&u.lines).map(|l| l.replace('\n', " ")).collect();
    if !u.some_of.is_empty() {
        lines.push(format!("And some of {} others, such as:", u.some_of.len()));
        lines.extend(u.some_of.iter().take(SOME).map(|l| l.replace('\n', " ")));
    }
    tip(ui, x.pic(), &i.name, &format!("{}{price}", u.base), &lines, &i.why);
}
