//! The Campaign page: rewards that last, and the boss at the end of each act.

use super::*;
use autobuild_core::bosses::Bosses;
use autobuild_core::data::ENDGAME;
use autobuild_core::route::Route;

pub(super) fn campaign(ui: &mut Ui, t: &Tracker, todo: &mut Vec<Do>) {
    let left = t.data.rewards.iter().filter(|r| !t.has_reward(r)).count();
    ui.label(head(
        if t.me.is_none() {
            "Rewards you keep forever".into()
        } else if left > 0 {
            format!("{left} permanent rewards left")
        } else {
            "Every permanent reward collected".to_owned()
        },
        24.0,
    ));
    ui.label(dim("Ticked from your game log. Tick any it misses."));
    // Where the button of the step leads
    let close = t.trial_is_close();
    if close {
        trials::trials(ui, t);
    }
    let bosses = Bosses::get();
    let (act, here) = (t.act().or(t.after_campaign().then_some(ENDGAME)), t.here().map(|a| a.id.clone()));
    let mut acts: Vec<u8> = t.data.rewards.iter().map(|r| r.act()).chain(bosses.bosses.iter().map(|b| b.act())).collect();
    acts.sort_unstable();
    acts.dedup();
    acts.sort_by_key(|a| Some(*a) != act);
    for a in acts {
        ui.add_space(8.0);
        let name = if a == ENDGAME { "After the campaign".to_owned() } else { format!("Act {a}") };
        ui.label(head(if act == Some(a) { format!("{name}, you are here") } else { name }, 18.0));
        ui.spacing_mut().item_spacing.y = 6.0;
        let fill = |now: bool| if now { look().now } else { look().panel };
        if a == ENDGAME {
            atlas::atlas(ui, t, &fill, todo);
        }
        for r in t.data.rewards.iter().filter(|r| r.act() == a) {
            let mut on = t.has_reward(r);
            let pic = Pic::Symbol(match r.kind.as_str() {
                k if k.starts_with("asc") => "ascendancy",
                "pts" => "tree",
                _ if r.reward.contains("charm") => "item-charm",
                "spirit" => "aura",
                _ => "gift",
            });
            let name = format!("{}: {}", r.zone, r.reward);
            pictured(ui, pic, (fill(here.as_ref() == Some(&r.area)), on), &name, &format!("Level {}. {}", r.level, r.task), Room { lines: usize::MAX, right: 24.0 }, |ui| {
                if tick(ui, &mut on, &name) {
                    todo.push(Do::Tick(r.id.clone(), on));
                }
            });
        }
        for b in bosses.bosses.iter().filter(|b| b.act() == a) {
            let own = |r: &str| t.me.as_ref()?.stats.get(&format!("{r}Resist")).copied();
            let about = format!("{} {}", b.damage_line(own), b.avoid.join(" "));
            pictured(ui, Pic::Symbol("skull"), (fill(here.as_ref() == Some(&b.area)), false), &format!("Boss: {}", b.name), &about, Room { lines: usize::MAX, right: 0.0 }, |_| {});
        }
    }
    if !close {
        trials::trials(ui, t);
    }
    ui.add_space(8.0);
    ui.label(dim(format!("The boss advice comes from guides and game data for patch {}, checked on {}.", bosses.patch, bosses.checked)).small());
    let route = &Route::get().0;
    let acts = if let [_, .., last] = &route[..] { format!("Acts 1 to {}", last.act) } else { "Act 1".to_owned() };
    // They are always for one patch, but not always checked on one day.
    let (patch, checked) = (&route[0].patch, route.iter().map(|a| &a.checked).min().expect("Act 1 has one"));
    ui.label(dim(format!("The route on Next steps covers {acts}, checked for patch {patch} on {checked}. The game's log says which zone you are in, but not what you have done there, so press Done yourself.")).small());
}
