//! The Campaign page: rewards that last.

use super::*;

pub(super) fn campaign(ui: &mut Ui, t: &Tracker, todo: &mut Vec<Do>) {
    let left = t.data.rewards.iter().filter(|r| !t.has_reward(r)).count();
    ui.label(head(
        if t.me.is_none() {
            "Campaign rewards you keep forever".into()
        } else if left > 0 {
            format!("{left} permanent campaign rewards left")
        } else {
            "Every permanent reward collected".to_owned()
        },
        24.0,
    ));
    ui.label(dim("Ticked from your game log. Tick any it misses."));
    let (act, here) = (t.act(), t.here().map(|a| a.id.clone()));
    let mut acts: Vec<u8> = t.data.rewards.iter().map(|r| r.act()).collect();
    acts.sort_unstable();
    acts.dedup();
    acts.sort_by_key(|a| Some(*a) != act);
    for a in acts {
        ui.add_space(8.0);
        ui.label(head(if act == Some(a) { format!("Act {a}, you are here") } else { format!("Act {a}") }, 18.0));
        for r in t.data.rewards.iter().filter(|r| r.act() == a) {
            let mut on = t.has_reward(r);
            let now = here.as_ref() == Some(&r.area);
            theme::panel(if now { look().now } else { look().panel }).inner_margin(egui::Margin::symmetric(14, 9)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let text = RichText::new(format!("{}: {}", r.zone, r.reward)).color(if on { look().dim } else { look().ink });
                if ui.checkbox(&mut on, text).changed() {
                    todo.push(Do::Tick(r.id.clone(), on));
                }
                ui.label(dim(format!("Level {}. {}", r.level, r.task)).small());
            });
        }
    }
}
