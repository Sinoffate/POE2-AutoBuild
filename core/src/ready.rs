//! What a character still lacks when the campaign is over and maps begin: one list, with what is missing first.
//!
//! What it wears and its numbers come from its Path of Building save, so they are as old as that. The rewards come from the
//! game's log and need no save.

use crate::data::{ENDGAME, GemKind, Reward};
use crate::items::ItemData;
use crate::kit::{is_charm, is_flask, kit};
use crate::log::is_map;
use crate::pob::{ForMaps, Import};
use crate::text::listed;
use crate::tracker::{Me, Section, Step, Tracker};
use crate::waystone::Defences;
use serde::Deserialize;
use std::sync::LazyLock;

/// The numbers to reach. They are typed by hand, with where they come from.
#[derive(Debug, Deserialize)]
pub struct Goals {
    pub patch: String,
    /// The day they were last checked.
    pub checked: String,
    pub sources: Vec<String>,
    pub unverified: Vec<String>,
    /// What maps take from the resistances to fire, cold and lightning.
    pub penalty: f32,
    /// The usual maximum of a resistance.
    pub resistance: f32,
    pub chaos: f32,
    pub chaos_hardcore: f32,
    /// Movement speed on boots.
    pub boots: f32,
}
impl Goals {
    pub fn get() -> &'static Goals {
        static DATA: LazyLock<Goals> = LazyLock::new(|| serde_json::from_str(include_str!("../data/ready.json")).expect("goals for maps"));
        &DATA
    }
}

/// How a line of the list stands. They are listed in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    Missing,
    /// The app cannot tell, so the player has to look.
    Check,
    Fine,
}

/// What a line is about, which decides its picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum About {
    Save,
    Fire,
    Cold,
    Lightning,
    Chaos,
    Spirit,
    Boots,
    Flask,
    Charm,
    Reward,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub mark: Mark,
    pub about: About,
    pub title: String,
    /// The one thing to do about it. Empty when it is fine.
    pub todo: String,
    /// Set when it can be ticked by hand.
    pub tick: Option<String>,
    pub go: Option<Section>,
}
impl Line {
    fn new(mark: Mark, about: About, title: impl Into<String>, todo: impl Into<String>) -> Line {
        Line { mark, about, title: title.into(), todo: todo.into(), tick: None, go: None }
    }
    fn fine(about: About, title: impl Into<String>) -> Line {
        Line::new(Mark::Fine, about, title, "")
    }
    fn opens(self, go: Section) -> Line {
        Line { go: Some(go), ..self }
    }
}

/// How the step at the end of the campaign is remembered once it is done.
pub const DONE: &str = "maps";
/// A save this many levels behind the character says little about it.
const OLD: u8 = 3;
/// More rewards than this are one line, because the Campaign page lists them better.
const LISTED: usize = 5;
const ELEMENTS: [(&str, About); 3] = [("Fire", About::Fire), ("Cold", About::Cold), ("Lightning", About::Lightning)];

/// The number in front of `% increased Movement Speed`.
fn speed(line: &str) -> Option<f32> {
    line.strip_suffix("% increased Movement Speed")?.parse().ok()
}

impl Tracker {
    /// Everything to look at before maps, with what is missing first.
    pub fn ready(&self) -> Vec<Line> {
        let Some(me) = &self.me else { return vec![] };
        let mut all = vec![];
        let import = self.save().filter(|_| self.build().fits_class(&me.class, self.data));
        match import {
            Some(i) => {
                if i.level.saturating_add(OLD) <= me.level {
                    all.push(Line::new(
                        Mark::Missing,
                        About::Save,
                        format!("Your saved character is level {}, and you are {}", i.level, me.level),
                        "Import and save it in Path of Building again. Until then, what is said about gear here is old.",
                    ));
                }
                self.resistances(i, &mut all);
                self.spirit(i, me, &mut all);
                self.boots(i, &mut all);
                if let Some(m) = &i.for_maps {
                    self.flasks(m, me, &mut all);
                    self.charms(i, m, me, &mut all);
                }
            }
            None if self.unclear().any(|(_, names)| names.contains(&me.name)) => {
                all.push(Line::new(Mark::Check, About::Save, "The app does not know whose save it has", "Say on Next steps which of your characters it is."));
            }
            // A save cannot be held against a build of another class, so asking for one would not help.
            None if !self.build().fits_class(&me.class, self.data) => {
                all.push(Line::new(Mark::Check, About::Save, "The build you follow is for another class", "Pick one for yours, and the list says what your gear lacks.").opens(Section::Builds));
            }
            None => all.push(Line::new(Mark::Check, About::Save, "The app does not know your gear", "Import and save your character in Path of Building, and the app picks it up by itself.")),
        }
        self.rewards(me, &mut all);
        all.sort_by_key(|l| l.mark);
        all
    }

    fn resistances(&self, i: &Import, all: &mut Vec<Line>) {
        let goals = Goals::get();
        let Some(d) = Defences::new(i.level, &i.stats).filter(|d| d.resist[..3].iter().all(Option::is_some)) else {
            let todo = "Look at them in the game. Fire, cold and lightning should be 75%.";
            return all.push(Line::new(Mark::Check, About::Fire, "Your save does not say your resistances", todo));
        };
        // During the campaign Path of Building can count less than maps take.
        let more = goals.penalty + i.for_maps.as_ref().map_or(-goals.penalty, |m| m.penalty);
        let before = all.len();
        for (k, (name, about)) in ELEMENTS.iter().enumerate() {
            let (now, spare) = (d.resist[k].unwrap_or(0.0), d.spare[k].unwrap_or(0.0));
            // With some to spare it is at its maximum, which can be another one than usual.
            let goal = if spare > 0.0 { now.min(goals.resistance) } else { goals.resistance };
            let there = now + spare - more;
            if there.floor() < goal {
                let counted = if more > 0.0 { format!(" Your save says {now:.0}%, but maps take {more:.0}% more than it counted.") } else { String::new() };
                all.push(
                    Line::new(
                        Mark::Missing,
                        *about,
                        format!("{name} resistance is {:.0}% in maps, not {goal:.0}%", there.floor()),
                        format!("Find {:.0}% more on a ring, a piece of armour or a rune.{counted}", goal - there.floor()),
                    )
                    .opens(Section::Gear),
                );
            }
        }
        if all.len() == before {
            all.push(Line::fine(About::Fire, "Fire, cold and lightning resistance are full"));
        }
        let goal = if self.modes.hardcore { goals.chaos_hardcore } else { goals.chaos };
        match d.resist[3].map(f32::floor).filter(|_| !d.immune()) {
            Some(chaos) if chaos < goal => {
                let why = if self.modes.hardcore { " That is a safer start in hardcore." } else { "" };
                all.push(Line::new(Mark::Missing, About::Chaos, format!("Chaos resistance is {chaos:.0}%"), format!("Bring it to {goal:.0}% or more with a ring, a piece of armour or a rune.{why}")).opens(Section::Gear));
            }
            Some(chaos) => all.push(Line::fine(About::Chaos, format!("Chaos resistance is {chaos:.0}%"))),
            None => {}
        }
    }

    /// What the character's buffs reserve is Path of Building's number. Only buffs of the build that it lacks are added here.
    fn spirit(&self, i: &Import, me: &Me, all: &mut Vec<Line>) {
        let Some(free) = i.stats.get("SpiritUnreserved").filter(|f| f.is_finite()) else { return };
        if *free < 0.0 {
            let title = format!("Your buffs need {:.0} more Spirit than you have", -free);
            return all.push(self.more_spirit(title));
        }
        let lacks: Vec<(&str, u32)> = self
            .build()
            .gems
            .iter()
            .filter_map(|r| self.data.gem(&r.skill))
            .filter(|g| g.kind == GemKind::Spirit && g.spirit > 0 && self.data.skill_level(&g.name) <= me.level && !self.has_gem(&g.name, None))
            .map(|g| (g.name.as_str(), g.spirit))
            .collect();
        let need: u32 = lacks.iter().map(|l| l.1).sum();
        if f64::from(need) <= *free {
            return all.push(Line::fine(About::Spirit, "Your Spirit is enough for your build's buffs"));
        }
        let names = listed(&lacks.iter().map(|l| l.0.to_owned()).collect::<Vec<_>>());
        if self.lines(i, me).any(|l| l.contains("Reservation")) {
            let title = format!("{names} may need more Spirit than you have");
            let todo = format!("You have {free:.0} free, and it takes {need} without what you have that changes reservation. Look at the gem in the game.");
            return all.push(Line::new(Mark::Check, About::Spirit, title, todo));
        }
        all.push(self.more_spirit(format!("You are {:.0} Spirit short for {names}", f64::from(need) - free)));
    }
    fn more_spirit(&self, title: String) -> Line {
        match self.data.rewards.iter().find(|r| r.kind == "spirit" && !self.has_reward(r)) {
            Some(r) => Line::new(Mark::Missing, About::Spirit, title, format!("Collect {} in {} first, if you do not have it yet.", r.reward, r.zone)).opens(Section::Campaign),
            None => Line::new(Mark::Missing, About::Spirit, title, "Look for Spirit on a body armour, an amulet or a sceptre.").opens(Section::Gear),
        }
    }
    /// Every line on the character's tree and on what it wears.
    fn lines<'a>(&'a self, i: &'a Import, me: &'a Me) -> impl Iterator<Item = &'a String> {
        let tree = me.have.iter().filter_map(|n| self.data.node(*n).map(|n| &n.stats).or_else(|| self.data.ascendancy_node(*n).map(|n| &n.stats)));
        tree.chain(i.gear.values().map(|g| &g.mods)).flatten()
    }

    fn boots(&self, i: &Import, all: &mut Vec<Line>) {
        // Without any gear the save is only a tree.
        if i.gear.is_empty() {
            return;
        }
        let goal = Goals::get().boots;
        let Some(boots) = i.gear.get("Boots") else {
            return all.push(Line::new(Mark::Missing, About::Boots, "You wear no boots", format!("Look for ones with {goal:.0}% movement speed or more.")).opens(Section::Gear));
        };
        let has: f32 = boots.mods.iter().filter_map(|m| speed(m)).sum();
        // A unique that the build asks for is worth more than its speed.
        let wanted = boots.unique && self.build().items.iter().any(|x| x.unique && x.name == boots.name);
        if has >= goal || wanted {
            return all.push(Line::fine(About::Boots, if wanted { format!("Your build wants {}", boots.name) } else { format!("Your boots have {has:.0}% movement speed") }));
        }
        let title = if has > 0.0 { format!("Your boots have only {has:.0}% movement speed") } else { "Your boots have no movement speed".into() };
        all.push(Line::new(Mark::Missing, About::Boots, title, format!("Look for boots with {goal:.0}% or more.")).opens(Section::Gear));
    }

    fn flasks(&self, m: &ForMaps, me: &Me, all: &mut Vec<Line>) {
        let (worn, wanted) = (kit(&m.kit), kit(&self.build().items));
        let before = all.len();
        for of in ["Life", "Mana"] {
            let slot = format!("{of} flask");
            let known = wanted.iter().any(|w| is_flask(&w.slot));
            let uses = if known { wanted.iter().any(|w| w.slot == slot) } else { of == "Life" };
            let mut sizes: Vec<_> = ItemData::get().bases.iter().filter(|b| b.kind == "Flask" && b.sub_kind == of && !b.special && b.level <= me.level).collect();
            sizes.sort_by_key(|b| b.level);
            let Some(best) = sizes.last() else { continue };
            let mine: Vec<_> = worn.iter().filter(|w| w.slot == slot).collect();
            if mine.is_empty() {
                if uses {
                    all.push(Line::new(Mark::Missing, About::Flask, format!("You have no {} flask", of.to_lowercase()), format!("Put in {}, the best one for your level.", an(&best.name))));
                }
                continue;
            }
            // One size below the best is nearly as good.
            let place = |name: &str| sizes.iter().position(|b| b.name == name);
            let small = mine.iter().filter(|w| !w.unique).filter_map(|w| Some((place(&w.base)?, *w))).max_by_key(|w| w.0);
            if let Some((_, w)) = small.filter(|(at, _)| at + 2 < sizes.len() && !mine.iter().any(|w| w.unique)) {
                all.push(Line::new(Mark::Missing, About::Flask, format!("Your {} is too small for maps", w.base), format!("Replace it with {}.", an(&best.name))));
            }
        }
        if all.len() == before {
            all.push(Line::fine(About::Flask, "Your flasks are large enough"));
        }
    }

    fn charms(&self, i: &Import, m: &ForMaps, me: &Me, all: &mut Vec<Line>) {
        // Some passives count empty charm slots, so those are left empty on purpose.
        let Some(belt) = m.charm_slots.filter(|_| !self.lines(i, me).any(|l| l.contains("Empty Charm Slot"))) else { return };
        // The slot from the campaign is not in the log, so it only counts once it is ticked.
        let slots = usize::from(belt) + self.data.rewards.iter().filter(|r| r.reward.ends_with("charm slot") && self.has_reward(r)).count();
        let empty = slots.saturating_sub(m.kit.iter().filter(|k| is_charm(&k.slot)).count());
        if empty == 0 {
            return all.push(Line::fine(About::Charm, if slots == 0 { "You have no charm slots to fill" } else { "Every charm slot is filled" }));
        }
        let title = if empty == 1 { "A charm slot is empty".into() } else { format!("{empty} charm slots are empty") };
        let wanted = kit(&self.build().items).into_iter().find(|w| is_charm(&w.slot) && !m.kit.iter().any(|k| k.name.contains(&w.base) || k.base == w.base));
        let todo = wanted.filter(|w| !w.base.is_empty()).map_or("Any charm is better than none.".into(), |w| format!("Your build uses {}.", an(&w.base)));
        all.push(Line::new(Mark::Missing, About::Charm, title, todo).opens(Section::Gear));
    }

    fn rewards(&self, me: &Me, all: &mut Vec<Line>) {
        let campaign = || self.data.rewards.iter().filter(|r| r.act() != ENDGAME && !self.has_reward(r));
        let (mut left, unsaid): (Vec<&Reward>, Vec<&Reward>) = campaign().partition(|r| !r.kind.is_empty());
        // The ones that help most come first.
        left.sort_by_key(|r| ["spirit", "asc1", "asc2", "fire", "cold", "light", "pts"].iter().position(|k| *k == r.kind).unwrap_or(9));
        // A log that did not see the whole campaign can have missed them.
        let mark = if me.from_start { Mark::Missing } else { Mark::Check };
        if left.is_empty() && unsaid.is_empty() {
            return all.push(Line::fine(About::Reward, "You have every reward from the campaign"));
        }
        if left.len() > LISTED {
            let title = format!("{} campaign rewards are not in your log", left.len());
            all.push(Line::new(mark, About::Reward, title, "Go back for the ones you do not have, and tick the others.").opens(Section::Campaign));
        } else {
            all.extend(left.iter().map(|r| Line { tick: Some(r.id.clone()), ..Line::new(mark, About::Reward, format!("Not collected: {}", r.reward), format!("Act {}, {}: {}.", r.act(), r.zone, r.task)) }));
        }
        if !unsaid.is_empty() {
            let title = match unsaid.len() {
                1 => "The log never says whether you have one reward".to_owned(),
                n => format!("The log never says whether you have {n} rewards"),
            };
            let names: Vec<String> = unsaid.iter().map(|r| r.reward.clone()).collect();
            all.push(Line::new(Mark::Check, About::Reward, title, format!("Tick the ones you have: {}.", listed(&names))).opens(Section::Campaign));
        }
    }

    /// The step that opens the list. It comes once, at the end of the campaign, and goes when it is done or with the first map.
    pub(crate) fn ready_step(&self) -> Option<Step> {
        let zones = &self.characters.get(&self.me.as_ref()?.name)?.zones;
        if !self.after_campaign() || self.ticked(DONE) == Some(true) || zones.iter().any(|z| is_map(z)) {
            return None;
        }
        let all = self.ready();
        let of = |m: Mark| all.iter().filter(move |l| l.mark == m);
        let (title, first) = match (of(Mark::Missing).count(), of(Mark::Check).count()) {
            (0, 0) => ("You are ready for maps".into(), None),
            (0, n) => (format!("Get ready for maps: {n} {} to check", if n == 1 { "thing" } else { "things" }), of(Mark::Check).next()),
            (1, _) => ("Get ready for maps: 1 thing is missing".into(), of(Mark::Missing).next()),
            (n, _) => (format!("Get ready for maps: {n} things are missing"), of(Mark::Missing).next()),
        };
        let detail = first.map_or("Everything the app can check is in place.".into(), |l| format!("{}. {}", l.title, l.todo));
        Some(Step { title, detail, tick: Some(DONE.into()), go: Some(Section::Ready), ..Default::default() })
    }
}
/// With `a` or `an` in front of it.
fn an(name: &str) -> String {
    format!("{} {name}", if name.starts_with(['A', 'E', 'I', 'O', 'U']) { "an" } else { "a" })
}
