//! The ascendancy trials on the Campaign page: the key for the next points, what to bring, and the rest in a fold.

use super::*;
use autobuild_core::trials::{Trial, Trials};

const PAIRS: [&str; 4] = ["Points 1 and 2", "Points 3 and 4", "Points 5 and 6", "Points 7 and 8"];

pub(super) fn trials(ui: &mut Ui, t: &Tracker) {
    let next = t.next_trial();
    // Nothing is left to earn.
    if t.me.is_some() && next.is_none() {
        return;
    }
    let all = Trials::get();
    ui.add_space(8.0);
    ui.label(head("Ascendancy trials", 18.0));
    let own = |stat: &str| t.me.as_ref()?.stats.get(stat).copied();
    let mut more = vec![];
    for (i, trial) in all.trials.iter().enumerate() {
        let its = next.filter(|n| n.trial.is_some_and(|x| x.name == trial.name));
        // Until the campaign's own trials are done, one comes after the other.
        let pair = match next {
            Some(n) if its.is_some() || n.trial.is_none() => n.pair,
            Some(n) => (n.pair + 1).min(4),
            None => i as u8 + 1,
        };
        let again = its.is_some_and(|n| n.again);
        let fill = if its.is_some_and(|n| n.here) { look().now } else { look().panel };
        let below = format!("{}: {}\n{}", PAIRS[usize::from(pair) - 1], trial.key(pair, again), trial.bring_line(own));
        pictured(ui, Pic::Symbol("ascendancy"), (fill, false), &trial.name, &below, Room { lines: 9, right: 0.0 }, |_| {});
        more.push((trial, pair));
    }
    egui::CollapsingHeader::new("Later points and rules").id_salt("trials").show(ui, |ui| {
        for (trial, pair) in more {
            ui.label(head(&trial.name, 15.0));
            later(ui, trial, pair);
        }
    });
    ui.label(dim(format!("Trials: guides and game data for patch {}, checked on {}.", all.patch, all.checked)).small());
}

fn later(ui: &mut Ui, trial: &Trial, pair: u8) {
    for (name, p) in PAIRS.iter().zip(1..).filter(|(_, p)| *p > pair) {
        paragraph(ui, name, trial.key(p, false));
    }
    paragraph(ui, "Rules", &format!("{} {}", trial.ends, Trials::get().low_key));
}

fn paragraph(ui: &mut Ui, name: &str, text: &str) {
    let mut job = LayoutJob::default();
    job.append(&format!("{name}: "), 0.0, egui::TextFormat::simple(FontId::new(14.0, theme::bold()), look().ink));
    job.append(text, 0.0, egui::TextFormat::simple(FontId::proportional(14.0), look().dim));
    ui.label(job);
}
