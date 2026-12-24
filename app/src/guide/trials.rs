//! The ascendancy trials on the Campaign page: their keys, what ends a run and what to bring.

use super::*;
use autobuild_core::trials::Trials;

const PAIRS: [&str; 4] = ["Points 1 and 2", "Points 3 and 4", "Points 5 and 6", "Points 7 and 8"];

pub(super) fn trials(ui: &mut Ui, t: &Tracker) {
    let all = Trials::get();
    let next = t.next_trial();
    ui.add_space(8.0);
    ui.label(head("Ascendancy trials", 18.0));
    ui.label(dim("Each gives two points at a time. For points 5 to 8 you can take either."));
    for trial in &all.trials {
        let now = next.is_some_and(|n| n.here && n.trial.is_some_and(|x| x.name == trial.name));
        theme::panel(if now { look().now } else { look().panel }).inner_margin(egui::Margin::symmetric(14, 9)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(&trial.name);
            for (i, name) in PAIRS.iter().enumerate() {
                let pair = i as u8 + 1;
                let again = next.is_some_and(|n| n.pair == 2 && n.again && n.trial.is_some_and(|x| x.name == trial.name));
                let line = format!("{name}: {}", trial.key(pair, again));
                let ink = if next.is_some_and(|n| n.pair == pair) { look().ink } else { look().dim };
                ui.label(RichText::new(line).small().color(ink));
            }
            let own = |stat: &str| t.me.as_ref()?.stats.get(stat).copied();
            ui.label(dim(format!("{} {}", trial.ends, trial.bring_line(own))).small());
        });
    }
    ui.label(dim(format!("{} This comes from guides and game data for patch {}, checked on {}.", all.low_key, all.patch, all.checked)).small());
}
