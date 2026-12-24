//! The Ready for maps page: what is missing first, then what to look at, and what is fine folded away.

use super::*;
use autobuild_core::ready::{About, Goals, Line, Mark};

/// From this level on the end of the campaign is near.
const FROM: u8 = 60;

pub(super) fn fits(t: &Tracker) -> bool {
    t.me.as_ref().is_some_and(|m| m.level >= FROM) || t.after_campaign()
}

pub(super) fn ready(ui: &mut Ui, s: &State, todo: &mut Vec<Do>) {
    let all = s.tracker.ready();
    let of = |m: Mark| all.iter().filter(move |l| l.mark == m);
    let name = match (of(Mark::Missing).count(), of(Mark::Check).count()) {
        _ if all.is_empty() => "Ready for maps".to_owned(),
        (0, 0) => "You are ready for maps".to_owned(),
        (0, _) => "Almost ready for maps".to_owned(),
        (1, _) => "1 thing is missing for maps".to_owned(),
        (n, _) => format!("{n} things are missing for maps"),
    };
    let from = match s.source(None) {
        _ if all.is_empty() => "Connect your character first.".to_owned(),
        Some(from) => format!("Gear and resistances: {from}. Rewards: your game log."),
        None => "Rewards: your game log.".to_owned(),
    };
    title(ui, name, &from);
    ui.spacing_mut().item_spacing.y = 6.0;
    of(Mark::Missing).for_each(|l| line(ui, l, todo));
    if of(Mark::Check).next().is_some() {
        ui.add_space(8.0);
        ui.label(head("Look at these yourself", 17.0));
        of(Mark::Check).for_each(|l| line(ui, l, todo));
    }
    let fine = of(Mark::Fine).count();
    if fine > 0 {
        ui.add_space(8.0);
        egui::CollapsingHeader::new(dim(format!("{fine} fine"))).id_salt("fine").show(ui, |ui| of(Mark::Fine).for_each(|l| drop(ui.label(dim(&l.title)))));
    }
    let g = Goals::get();
    ui.add_space(8.0);
    ui.label(dim(format!("Maps take {:.0}% from fire, cold and lightning resistance. Checked for patch {} on {}.", g.penalty, g.patch, g.checked)).small());
}

/// Its whole text is shown, because it says what to do.
fn line(ui: &mut Ui, l: &Line, todo: &mut Vec<Do>) {
    let step = Step { tick: l.tick.clone(), go: l.go, ..Default::default() };
    let pic = Pic::Symbol(match l.about {
        About::Save => "warn",
        About::Fire => "flame",
        About::Cold => "frost",
        About::Lightning => "bolt",
        About::Chaos => "skull",
        About::Spirit => "aura",
        About::Boots => "item-boots",
        About::Flask => "item-flask",
        About::Charm => "item-charm",
        About::Reward => "gift",
    });
    let right = if l.tick.is_some() || l.go.is_some() { 74.0 } else { 0.0 };
    pictured(ui, pic, (look().panel, false), &l.title, &l.todo, Room { lines: 9, right }, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| step_buttons(ui, &step, todo));
    });
}
