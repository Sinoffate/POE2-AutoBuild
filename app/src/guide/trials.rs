//! The ascendancy trials on the Campaign page: their keys, what ends a run and what to bring.

use super::*;
use autobuild_core::trials::Trials;

const PAIRS: [&str; 4] = ["Points 1 and 2", "Points 3 and 4", "Points 5 and 6", "Points 7 and 8"];

pub(super) fn trials(ui: &mut Ui, t: &Tracker) {
    let all = Trials::get();
    let next = t.next_trial();
    ui.add_space(8.0);
    ui.label(head("Ascendancy trials", 18.0));
    ui.label(dim("Two points each time. For points 5 to 8 you can take either trial."));
    for trial in &all.trials {
        let its = next.filter(|n| n.trial.is_some_and(|x| x.name == trial.name));
        let again = its.is_some_and(|n| n.again);
        let mut lines = vec![];
        // The points that are there already need no key.
        for (name, pair) in PAIRS.iter().zip(1..).filter(|(_, pair)| next.is_none_or(|n| n.pair <= *pair)) {
            let key = trial.key(pair, again);
            let mark = if next.is_some_and(|n| n.pair == pair && (n.trial.is_none() || its.is_some())) { "Next: " } else { "" };
            // The Trial of Chaos has the same key for the first and the second time.
            if pair == 2 && !lines.is_empty() && key == trial.key(1, false) {
                lines = vec![format!("{mark}The first or the second two points: {key}")];
            } else {
                lines.push(format!("{mark}{name}: {key}"));
            }
        }
        let own = |stat: &str| t.me.as_ref()?.stats.get(stat).copied();
        lines.push(format!("{} {}", trial.ends, trial.bring_line(own)));
        let fill = if its.is_some_and(|n| n.here) { look().now } else { look().panel };
        pictured(ui, Pic::Symbol("ascendancy"), (fill, false), &trial.name, &lines.join("\n"), Room { lines: 30, right: 0.0 }, |_| {});
    }
    ui.label(dim(format!("{} This comes from guides and game data for patch {}, checked on {}.", all.low_key, all.patch, all.checked)).small());
}
