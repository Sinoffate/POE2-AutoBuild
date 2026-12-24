//! The Run history page: where the time went, and how that compares with the character before.

use super::*;
use autobuild_core::history::{PARTS, Race, Run, Zone};
use eframe::egui::Grid;

/// The most areas to list after the campaign, where every map is one.
const MAPS: usize = 30;
/// Lines of text need less height than buttons.
const ROW: f32 = 20.0;

/// Such as `2h 05m`.
fn time(secs: u32) -> String {
    match (secs / 3600, secs / 60 % 60) {
        (0, 0) if secs == 0 => "0m".into(),
        (0, 0) => "under 1m".into(),
        (0, m) => format!("{m}m"),
        (h, m) => format!("{h}h {m:02}m"),
    }
}
fn count(n: u32, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}
fn part_name(i: usize) -> String {
    if i + 1 == PARTS { "After the campaign".into() } else { format!("Act {}", i + 1) }
}

/// The line on the overlay about the character before this one, by the name it shows under.
pub fn race(r: &Race, name: &str) -> String {
    let by = r.ahead.unsigned_abs() as u32;
    let how = match r.ahead {
        _ if by < 60 => "Even with".into(),
        1.. => format!("{} ahead of", time(by)),
        _ => format!("{} behind", time(by)),
    };
    format!("{how} {name} at {}", r.zone)
}

pub(super) fn history(ui: &mut Ui, t: &Tracker) {
    let Some((run, last)) = t.run() else {
        title(ui, "Run history", "");
        ui.label("This page shows the time you spend in each act and area, and your deaths. It fills in from the game's log as you play.");
        return;
    };
    title(ui, "Run history", &format!("{}, level {} {}", t.shown(&run.name), run.level, run.class));
    card(ui, |ui| {
        ui.label(head(format!("{} played, {}", time(run.secs), count(run.deaths, "death")), 17.0));
        if let Some(l) = run.missing_before() {
            ui.label(dim(format!("The log starts at level {l}, so what came before is missing.")));
        }
        if let Some(l) = last {
            ui.label(compared(run, l, &t.shown(&l.name)));
        }
        ui.add_space(4.0);
        acts(ui, run, last);
        ui.label(dim("Counted from one area to the next. Time in the character selection or with the game closed is left out. Deaths are only counted when the game is in English.").size(14.0));
    });
    ui.add_space(8.0);
    ui.label(head("Areas", 17.0));
    for i in (0..PARTS).rev().filter(|i| run.parts[*i].reached.is_some()) {
        // The act being played is open.
        let open = (i + 1..PARTS).all(|later| run.parts[later].reached.is_none());
        egui::CollapsingHeader::new(format!("{}, {}", part_name(i), time(run.parts[i].secs))).id_salt(("areas", i)).default_open(open).show(ui, |ui| areas(ui, run, i));
    }
}

/// How fast the last character got to this level.
fn compared(run: &Run, last: &Run, name: &str) -> String {
    let who = format!("{name}, your {} before this one", last.class);
    // Without the start of one of them, the times do not say who was faster.
    let whole = run.missing_before().is_none() && last.missing_before().is_none();
    match (run.at_level(run.level), last.at_level(run.level)) {
        (Some(a), Some(b)) if whole => format!("You got to level {} after {}. {who}, took {}.", run.level, time(a), time(b)),
        _ => format!("Compared with {who}, which got to level {}.", last.level),
    }
}

fn acts(ui: &mut Ui, run: &Run, last: Option<&Run>) {
    let reached = |r: &Run, i: usize| r.parts[i].reached.is_some();
    let both = |r: &Run, i: usize| format!("{}, {}", time(r.parts[i].secs), count(r.parts[i].deaths, "death"));
    let all = (0..PARTS).filter(|i| reached(run, *i) || last.is_some_and(|l| reached(l, *i)));
    ui.spacing_mut().interact_size.y = ROW;
    if ui.available_width() < 420.0 {
        for i in all {
            ui.label(format!("{}: {}", part_name(i), if reached(run, i) { both(run, i) } else { "not yet".into() }));
            if let Some(l) = last.filter(|l| reached(l, i)) {
                ui.label(dim(format!("Last time {}", both(l, i))).size(14.0));
            }
        }
        return;
    }
    Grid::new("acts").num_columns(4).spacing([24.0, 6.0]).show(ui, |ui| {
        ui.label("");
        ui.label(dim("Time"));
        ui.label(dim("Deaths"));
        if last.is_some() {
            ui.label(dim("Last time"));
        }
        ui.end_row();
        for i in all {
            ui.label(part_name(i));
            if reached(run, i) {
                ui.label(time(run.parts[i].secs));
                ui.label(run.parts[i].deaths.to_string());
            } else {
                ui.label(dim("Not yet"));
                ui.label("");
            }
            if let Some(l) = last.filter(|l| reached(l, i)) {
                ui.label(dim(both(l, i)));
            }
            ui.end_row();
        }
    });
}

fn areas(ui: &mut Ui, run: &Run, part: usize) {
    ui.spacing_mut().interact_size.y = ROW;
    // An area before and after something happens in it can be two in the game, with one name.
    let mut zones: Vec<(String, Zone)> = vec![];
    for z in run.zones.iter().filter(|z| z.part() == part) {
        let name = z.name();
        match zones.iter_mut().find(|k| k.0 == name) {
            Some((_, k)) => (k.secs, k.deaths, k.visits) = (k.secs + z.secs, k.deaths + z.deaths, k.visits + z.visits),
            None => zones.push((name, z.clone())),
        }
    }
    let all = zones.len();
    if part + 1 == PARTS {
        zones.sort_by_key(|z| std::cmp::Reverse(z.1.secs));
        zones.truncate(MAPS);
    }
    for (name, z) in &zones {
        let mut line = format!("{}, {}", time(z.secs), count(z.visits, "visit"));
        if z.deaths > 0 {
            line += &format!(", {}", count(z.deaths, "death"));
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(name);
            ui.label(dim(line));
        });
    }
    if zones.len() < all {
        ui.label(dim(format!("And {} more with less time.", all - zones.len())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_race_says_who_is_faster() {
        let says = |ahead| race(&Race { name: "x".into(), zone: "Clearfell".into(), ahead }, "Witch 1");
        assert_eq!(says(4000), "1h 06m ahead of Witch 1 at Clearfell");
        assert_eq!(says(-60), "1m behind Witch 1 at Clearfell");
        assert_eq!([says(59), says(-59), says(0)], ["Even with Witch 1 at Clearfell"; 3]);
    }
}
