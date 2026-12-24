//! What would help the character most: one change at a time, measured against the character as it was saved in Path of Building.
//!
//! This makes the changes and puts them in order. What each one does is worked out by the `engine` crate, in the app.

use crate::build::{Build, Set};
use crate::crafting;
use crate::damage::{Effect, Totals, effects, effects_of_round};
use crate::data::{GameData, GemKind, NodeKind, family, rank};
use crate::gear::{Gear, SLOTS, in_two_hands, slot_name};
use crate::market::base_of;
use crate::pob::{self, Import, Item, Result};
use crate::rotation::{From, Plan, Uses, round};
use crate::tracker::Tracker;
use crate::waystone::{Defences, Waystones};
use regex::{Captures, Regex};
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::sync::LazyLock;

/// Named passives to look at for the points of both weapon sets, and for those of one.
const GOALS: usize = 4;
const GOALS_OF_SET: usize = 1;
/// The most changes to try. Real builds have about 30.
const MOST: usize = 60;
/// Together, less than this many percent is not worth a line of its own.
const SMALL: f64 = 2.0;
/// The resistance that counts as full.
const FULL: f64 = 75.0;
const ELEMENTS: [&str; 3] = ["Fire", "Cold", "Lightning"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Gear,
    Gems,
    Passives,
}

/// What to give the engine.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// An item to put on.
    Wear { slot: String, item: String },
    /// The whole save, with the change in it.
    Save(String),
}

/// One change to try.
#[derive(Clone, Debug, PartialEq)]
pub struct Idea {
    pub area: Area,
    /// The kind of item, the gem, or the number of the passive it is about.
    pub about: String,
    pub title: String,
    /// What to do for it.
    pub act: String,
    /// What it is compared with.
    pub against: String,
    pub change: Change,
    /// What an item adds to or takes from the fire, cold and lightning resistance.
    resist: [f64; 3],
}

/// What is wrong without having to work anything out.
#[derive(Clone, Debug, PartialEq)]
pub struct Gap {
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ideas {
    pub gaps: Vec<Gap>,
    pub ideas: Vec<Idea>,
    /// What cannot be worked out, and why.
    pub unknown: Vec<String>,
    /// Skills of the build that the save does not have.
    pub missing: Vec<String>,
}

/// An idea and what it does.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub area: Area,
    /// The kind of item, the gem, or the number of the passive it is about.
    pub about: String,
    pub title: String,
    pub act: String,
    pub against: String,
    pub effects: Vec<Effect>,
    /// Damage and survival together, in percent. Only for the order.
    pub score: f64,
}
impl Found {
    pub fn helps(&self) -> bool {
        self.score >= SMALL
    }
}

/// The character and the build it follows, apart from everything that can change meanwhile.
#[derive(Clone, Debug)]
pub struct Subject {
    build: Build,
    import: Import,
    level: u8,
    /// What it has by now, which can be more than the save knows.
    have: HashSet<u32>,
    worn: BTreeMap<String, Gear>,
    plan: Plan,
    boss: bool,
    low: Vec<String>,
}
impl Subject {
    /// None without a character for this build that is saved in Path of Building.
    pub fn new(t: &Tracker, worn: BTreeMap<String, Gear>, plan: Plan) -> Option<Subject> {
        let import = t.save()?.clone();
        let me = t.me.as_ref().filter(|m| t.build().fits_class(&m.class, t.data))?;
        let boss = match plan.from {
            From::Bosses => true,
            From::Maps => false,
            _ => t.boss,
        };
        Some(Subject { build: t.build().clone(), level: import.level, have: me.have.clone(), low: t.low_resistances(me), import, worn, plan, boss })
    }

    /// Everything to try on this save, what is likely to matter most first.
    pub fn ideas(&self, xml: &str, data: &GameData) -> Result<Ideas> {
        let doc = pob::open(xml)?;
        let mut out = Ideas::default();
        self.gear(&doc, &mut out);
        self.gaps(&mut out);
        self.passives(&doc, xml, data, &mut out);
        self.gems(&doc, xml, data, &mut out);
        out.ideas.truncate(MOST);
        if !out.missing.is_empty() {
            out.unknown.push(format!("Not on your character when you saved: {}.", out.missing.join(", ")));
        }
        Ok(out)
    }

    /// The build's items for the ordinary slots, with the slot of each. Not the off hand while the weapon needs both, except for a quiver.
    fn wanted(&self) -> impl Iterator<Item = (&'static str, &Item)> {
        let both = self.worn.get("Weapon 1").is_some_and(|w| in_two_hands(&w.kind));
        let quiver = |i: &Item| i.search.as_ref().map_or_else(|| base_of(i).is_some_and(|b| b.kind == "Quiver"), |w| w.kind == "Quiver");
        let slots = SLOTS.into_iter().filter(|s| !s.ends_with("Swap"));
        slots.filter_map(|s| Some((s, self.build.items.iter().find(|i| i.slot == s)?))).filter(move |(s, i)| *s != "Weapon 2" || !both || quiver(i))
    }

    fn gaps(&self, out: &mut Ideas) {
        if !self.low.is_empty() {
            // Which of the build's items bring some of it.
            let lacking: Vec<usize> = (0..3).filter(|i| self.low.iter().any(|l| l.starts_with(ELEMENTS[*i]))).collect();
            let mut brings: Vec<(f64, &str)> = out.ideas.iter().map(|i| (lacking.iter().map(|k| i.resist[*k]).sum(), i.title.as_str())).filter(|b| b.0 >= 1.0).collect();
            brings.sort_by(|a, b| b.0.total_cmp(&a.0));
            let slots: Vec<_> = brings.iter().take(3).map(|b| b.1).collect();
            let from = if slots.is_empty() { String::new() } else { format!(" Your build's items add the most in: {}.", slots.join(", ")) };
            out.gaps.push(Gap { title: "Raise your resistances to 75%".into(), detail: format!("When you saved: {}.{from}", self.low.join(", ")) });
        }
        let defences = Defences::new(self.import.level, &self.import.stats).filter(Defences::for_maps);
        if let Some(chaos) = defences.as_ref().filter(|d| d.life != Some(1.0)).and_then(|d| d.resist[3])
            && chaos < Waystones::get().low.chaos
        {
            out.gaps.push(Gap { title: "Raise your chaos resistance".into(), detail: format!("When you saved: {chaos:.0}%.") });
        }
        let empty: Vec<_> = self.wanted().map(|w| w.0).filter(|s| !self.worn.contains_key(*s)).map(slot_name).collect();
        if !empty.is_empty() {
            out.gaps.push(Gap { title: format!("Wear something in: {}", empty.join(", ")), detail: "Your save has nothing there, and your build uses it.".into() });
        }
    }

    fn gear(&self, doc: &Document, out: &mut Ideas) {
        let texts: HashMap<_, _> = pob::worn(doc, &pob::item_texts(doc)).into_iter().collect();
        for (slot, item) in self.wanted() {
            let (worn, name) = (self.worn.get(slot), slot_name(slot));
            if worn.is_some_and(|w| w.name == item.name && (item.base.is_empty() || w.base == item.base)) {
                continue;
            }
            // The same for both, because the build's items are read without theirs.
            let quality = worn.map(|w| if w.text.is_empty() { texts.get(slot).map_or(0, |t| quality(t)) } else { quality(&w.text) }).unwrap_or(0);
            let new = match example(item, self.level, quality) {
                Ok(new) => new,
                Err(why) => {
                    out.unknown.push(format!("{name}: {why}"));
                    continue;
                }
            };
            let resist = Gear::from_pob(&new.text).map(|g| {
                let of = |g: &Gear| ELEMENTS.map(|e| g.facts().0.get(&format!("#% to {e} Resistance")).copied().unwrap_or(0.0));
                let (a, b) = (of(&g), worn.map(of).unwrap_or_default());
                [0, 1, 2].map(|i| f64::from(a[i] - b[i]))
            });
            out.ideas.push(Idea {
                area: Area::Gear,
                about: new.kind.unwrap_or_else(|| slot.into()),
                title: name,
                act: new.act,
                against: worn.map_or("Compared with nothing there".into(), |w| format!("Compared with your {}", w.name)),
                change: Change::Wear { slot: slot.into(), item: new.text },
                resist: resist.unwrap_or_default(),
            });
        }
    }

    fn passives(&self, doc: &Document, xml: &str, data: &GameData, out: &mut Ideas) {
        let start = self.build.start(data);
        let saved: HashSet<u32> = self.import.have.iter().copied().chain([start]).collect();
        let newer = self.have.iter().filter(|i| data.node(**i).is_some() && !saved.contains(i)).count();
        if newer > 0 {
            out.unknown.push(format!("{newer} passives you took after you saved. Save again to count them."));
        }
        let mut goals: Vec<_> = self.build.route.iter().filter(|(i, _)| !saved.contains(i) && !self.have.contains(i)).map(|(i, r)| (r.1, *i, r.0)).collect();
        goals.sort_by_key(|g| (g.0, g.1));
        for set in [Set::Shared, Set::One, Set::Two] {
            let most = if set == Set::Shared { GOALS } else { GOALS_OF_SET };
            let mut used: Vec<u32> = vec![];
            for (level, goal, _) in goals.iter().filter(|g| g.2 == set) {
                if used.len() == most {
                    break;
                }
                // The points of a weapon set come from quests, so only those the build has by now.
                if set != Set::Shared && (*level > self.level || set == Set::Two && self.level < self.build.w2_from) {
                    continue;
                }
                let Some(n) = data.node(*goal).filter(|n| n.kind != NodeKind::Small) else { continue };
                let Some(path) = self.path(&saved, *goal, set, data) else { continue };
                // One behind another goal would count that one twice, and one behind newer points would count those.
                if path.iter().any(|i| used.contains(i) || self.have.contains(i)) {
                    continue;
                }
                used.push(*goal);
                let Some(new) = take(doc, xml, &path, set, &self.build.attributes) else { continue };
                let of_set = match set {
                    Set::Shared => "",
                    Set::One => " of weapon set 1",
                    Set::Two => " of weapon set 2",
                };
                let points = if path.len() == 1 { format!("1 point{of_set}") } else { format!("{} points{of_set}", path.len()) };
                out.ideas.push(Idea {
                    area: Area::Passives,
                    about: goal.to_string(),
                    title: n.name.clone(),
                    act: format!("Takes {points}{}.", if path.len() == 1 { "" } else { ", with the nodes on the way" }),
                    against: "Compared with your tree without them".into(),
                    change: Change::Save(new),
                    resist: [0.0; 3],
                });
            }
        }
    }
    /// The shortest way to a goal from what is taken, through nodes of the build for the same points.
    fn path(&self, have: &HashSet<u32>, goal: u32, set: Set, data: &GameData) -> Option<Vec<u32>> {
        let mut from: HashMap<u32, Option<u32>> = HashMap::from([(goal, None)]);
        let mut queue = VecDeque::from([goal]);
        while let Some(i) = queue.pop_front() {
            for j in data.links(i) {
                if have.contains(j) {
                    let (mut out, mut at) = (vec![], Some(i));
                    while let Some(k) = at {
                        out.push(k);
                        at = from[&k];
                    }
                    return Some(out);
                }
                if !from.contains_key(j) && self.build.route.get(j).is_some_and(|r| r.0 == set) {
                    from.insert(*j, Some(i));
                    queue.push_back(*j);
                }
            }
        }
        None
    }

    fn gems(&self, doc: &Document, xml: &str, data: &GameData, out: &mut Ideas) {
        let on = |n: &Node| n.attribute("enabled") != Some("false");
        let groups: Vec<Vec<Node>> =
            pob::gem_set(doc).into_iter().flat_map(|s| s.descendants()).filter(|n| n.has_tag_name("Skill") && on(n)).map(|s| s.children().filter(|g| g.has_tag_name("Gem") && on(g)).collect()).collect();
        let name = |g: &Node| g.attribute("nameSpec").unwrap_or_default().to_owned();
        let optional = self.build.guide.as_ref().map_or(&[][..], |g| &g.optional_supports);
        let other = |s: &str| self.build.guide.as_ref().and_then(|g| g.alternatives.get(s));
        // The skills that count come first.
        let mut rows: Vec<_> = self.build.gems.iter().collect();
        rows.sort_by_key(|r| !self.plan.skills.iter().any(|s| s.0 == r.skill));
        for row in rows {
            let Some(info) = data.gem(&row.skill).filter(|g| g.tier > 0) else { continue };
            let Some((group, gem)) = groups.iter().find_map(|g| Some((g, g.iter().find(|x| name(x) == row.skill)?))) else {
                if data.skill_level(&row.skill) <= self.level {
                    out.missing.push(row.skill.clone());
                }
                continue;
            };
            let idea = |about: &str, title: String, act: String, against: String, new: String| Idea { area: Area::Gems, about: about.into(), title, act, against, change: Change::Save(new), resist: [0.0; 3] };
            let (now, best) = (gem.attribute("level").and_then(|l| l.parse::<u8>().ok()), data.gem_level(self.level));
            if let Some((now, at)) = now.filter(|n| *n < best).zip(gem.attribute_node("level")) {
                let uncut = if info.kind == GemKind::Spirit { "Uncut Spirit Gem" } else { "Uncut Skill Gem" };
                out.ideas.push(idea(
                    &row.skill,
                    format!("{} to level {best}", row.skill),
                    format!("Use an {uncut} (Level {best})."),
                    format!("Compared with your level {now}"),
                    put(xml, &[(at.range_value(), best.to_string())]),
                ));
            }

            let mut supports: Vec<(Node, String)> = group.iter().map(|g| (*g, name(g))).filter(|(_, n)| data.gem(n).is_some_and(|g| g.kind == GemKind::Support)).collect();
            // The same number that the steps ask for at this level.
            let most = if self.level < 45 { 3 } else { 5 };
            let wanted: Vec<_> = row.supports(self.boss).iter().filter(|z| data.gem(z).is_some()).filter_map(|z| Some((z, data.version_at(z, self.level)?))).take(most).collect();
            let (mut left, free) = (vec![], supports.len() < most);
            for (z, v) in &wanted {
                if let Some(i) = supports.iter().position(|(_, n)| family(n) == family(z)) {
                    let (node, had) = supports.swap_remove(i);
                    if rank(&had) < rank(&v.name) {
                        left.push((v, Some((node, had))));
                    }
                } else if let Some(i) = supports.iter().position(|(_, n)| other(z).is_some_and(|o| o.contains(n))) {
                    supports.swap_remove(i);
                } else if !optional.contains(z) {
                    left.push((v, None));
                }
            }
            // One of the character's own that is not in the build can make place. Every change is tried alone, so it can be the same one.
            let spare = supports.into_iter().rfind(|(_, n)| !row.supports(self.boss).iter().any(|z| family(z) == family(n)));
            for (v, old) in left {
                let old = old.or_else(|| spare.clone().filter(|_| !free));
                let (new, place, against) = match &old {
                    Some((node, had)) => (put(xml, &[(node.range(), support(&v.name))]), format!("in the place of {had}"), format!("Compared with {had}")),
                    None if free => {
                        let end = group.last().unwrap_or(gem).range().end;
                        (put(xml, &[(end..end, support(&v.name))]), "in a free socket".into(), "Compared with an empty socket".into())
                    }
                    None => continue,
                };
                let from = if v.tier > 0 { format!("Cut it from an Uncut Support Gem (Level {}).", v.tier) } else { "A lineage support, found as a drop.".into() };
                out.ideas.push(idea(&v.name, format!("{} with {}", row.skill, v.name), format!("{from} It goes {place}."), against, new));
            }
        }
    }

    /// The skills of the rotation that do not count, by what the engine knows about the character. `missing` are those already named.
    pub fn not_counted(&self, uses: &Uses, missing: &[String]) -> Vec<String> {
        round(&self.plan, uses, uses).parts.iter().filter(|p| !missing.contains(&p.name)).filter_map(|p| Some(format!("{}: {}.", p.name, p.out?.told()))).collect()
    }

    /// What an idea does, from the totals and the skills of the rotation before and after it. Not when they are about different skills.
    pub fn judge(&self, idea: &Idea, skill: &str, before: (&Totals, &Uses), after: (&Totals, &Uses)) -> Result<Found> {
        let mut r = round(&self.plan, before.1, after.1);
        let damages = |t: &Totals| ["DPS", "PerUse", "MinionCombinedDPS"].iter().any(|k| t.contains_key(*k));
        if r.before <= 0.0 && damages(before.0) && !damages(after.0) {
            return Err("it changes which skill counts, so its damage can't be compared.".into());
        }
        r.parts.clear(); // what is left out is said once for all
        let mut all = if r.before > 0.0 { effects_of_round(&self.plan, &r, before.0, after.0) } else { effects(skill, before.0, after.0) };
        let damage = all.first().and_then(|e| e.change).map_or(0.0, f64::from);

        // How much larger a hit can be, for physical damage and each element. Life, armour and the like count for all four.
        let hit = |t: &Totals| t.get("PhysicalMaximumHitTaken").copied().filter(|v| *v > 0.0);
        let body = hit(before.0).zip(hit(after.0)).map_or(1.0, |(a, b)| b / a);
        let (mut elements, mut resists) = (0.0, vec![]);
        for (e, by) in ELEMENTS.iter().zip(idea.resist) {
            let Some(now) = self.import.stats.get(&format!("{e}Resist")) else { continue };
            let over = self.import.stats.get(&format!("{e}ResistOverCap")).copied().unwrap_or(0.0).max(0.0);
            let full = if over > 0.0 { *now } else { now.max(FULL) };
            let then = (now + over + by).min(full);
            elements += body * (100.0 - now).max(1.0) / (100.0 - then).max(1.0) - 1.0;
            if by.abs() >= 1.0 {
                resists.push((by, format!("{}{:.0}% {}", if by > 0.0 { "+" } else { "−" }, by.abs(), e.to_lowercase())));
            }
        }
        let survival = body - 1.0 + elements;
        if !resists.is_empty() {
            // This is what puts an item in its place that has only resistances.
            let hits = elements / ELEMENTS.len() as f64 * 100.0;
            if hits.abs() >= 1.0 {
                let text = format!("{}{:.0}% elemental hits you survive, on average", if hits > 0.0 { "+" } else { "−" }, hits.abs());
                all.push(Effect { text, good: Some(hits > 0.0), change: Some(hits as f32) });
            }
            let good = if resists.iter().all(|r| r.0 > 0.0) {
                Some(true)
            } else if resists.iter().all(|r| r.0 < 0.0) {
                Some(false)
            } else {
                None
            };
            let each: Vec<_> = resists.into_iter().map(|r| r.1).collect();
            all.push(Effect { text: format!("{} resistance", each.join(", ")), good, change: None });
        }
        // Lines without a change only matter when there is none at all.
        let same = |e: &Effect| e.text.starts_with("About the same");
        if !all.iter().all(same) {
            all.retain(|e| !same(e));
        }
        let score = damage.clamp(-100.0, 300.0) + (survival / 4.0 * 100.0).clamp(-100.0, 300.0);
        Ok(Found { area: idea.area, about: idea.about.clone(), title: idea.title.clone(), act: idea.act.clone(), against: idea.against.clone(), effects: all, score })
    }
}

/// Puts one more in its place, the one that helps most first.
pub fn insert(all: &mut Vec<Found>, new: Found) {
    let at = all.partition_point(|f| f.score >= new.score);
    all.insert(at, new);
}

/// The quality of an item, as Path of Building or the game writes it.
fn quality(text: &str) -> u32 {
    let digits = |v: &str| v.chars().filter(char::is_ascii_digit).take(3).collect::<String>().parse().ok();
    text.lines().find_map(|l| digits(l.trim().strip_prefix("Quality: ")?.split('%').next()?)).unwrap_or(0)
}

struct Example {
    /// As Path of Building reads it.
    text: String,
    act: String,
    kind: Option<String>,
}
/// The build's item for a slot, or one like it that the character can wear already.
fn example(i: &Item, level: u8, quality: u32) -> std::result::Result<Example, String> {
    let quality = if quality > 0 { format!("Quality: {quality}\n") } else { String::new() };
    let needs = base_of(i).map_or(0, |b| b.level);
    if i.search.is_none() && needs <= level {
        let named = if i.base.is_empty() { format!("MAGIC\n{}", i.name) } else { format!("{}\n{}\n{}", if i.unique { "UNIQUE" } else { "RARE" }, i.name, i.base) };
        let text = format!("Rarity: {named}\n{quality}Implicits: {}\n{}\n", i.implicits, i.mods.join("\n"));
        let what = if i.base.is_empty() || i.base == i.name { i.name.clone() } else { format!("{} ({})", i.name, i.base) };
        return Ok(Example { text, kind: base_of(i).map(|b| b.kind.clone()), act: if i.unique { format!("Get {what}, the unique your build uses.") } else { format!("Get one like your build's {what}.") } });
    }
    if i.unique {
        return Err(format!("your build uses {}, which needs level {needs}.", i.name));
    }
    let plan = crafting::plan(i, Some(level)).ok_or("the app does not know what your build's item adds.")?;
    let given: Vec<String> = plan.base.implicit.iter().map(|l| middle(l)).collect();
    let own: Vec<String> = plan.wants.iter().flat_map(|w| &w.modifier.stats).map(|s| middle(&s.0)).collect();
    let text = format!("Rarity: RARE\nExample\n{}\n{quality}Implicits: {}\n{}\n", plan.base.name, given.len(), given.iter().chain(&own).cloned().collect::<Vec<_>>().join("\n"));
    Ok(Example { text, kind: Some(plan.base.kind.clone()), act: format!("Look for this base: {}. With the best modifiers for your level, it has about: {}.", plan.base.name, own.join(", ")) })
}
/// A modifier with the middle of every range, such as "+65 to maximum Life" for "+(60-69) to maximum Life".
fn middle(line: &str) -> String {
    static RANGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\((-?\d+(?:\.\d+)?)-(-?\d+(?:\.\d+)?)\)").unwrap());
    let text = RANGE.replace_all(line, |c: &Captures| {
        let v = (c[1].parse::<f64>().unwrap_or(0.0) + c[2].parse::<f64>().unwrap_or(0.0)) / 2.0;
        if c[0].contains('.') { format!("{}", (v * 100.0).round() / 100.0) } else { format!("{v:.0}") }
    });
    text.into_owned()
}

fn support(name: &str) -> String {
    let name = name.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    format!(r#"<Gem nameSpec="{name}" level="1" quality="0" enabled="true" enableGlobal1="true" enableGlobal2="true" count="1"/>"#)
}
/// The text with these parts replaced.
fn put(xml: &str, parts: &[(Range<usize>, String)]) -> String {
    let mut parts: Vec<_> = parts.iter().collect();
    parts.sort_by_key(|p| std::cmp::Reverse(p.0.start));
    parts.into_iter().fold(xml.to_owned(), |mut x, (at, new)| {
        x.replace_range(at.clone(), new);
        x
    })
}
/// The save with more passives in the tree that is in use. None when it has no place for them.
fn take(doc: &Document, xml: &str, path: &[u32], set: Set, attributes: &BTreeMap<u32, String>) -> Option<String> {
    let (specs, active) = pob::specs(doc);
    let spec = specs.get(active).or(specs.first())?;
    let add = |n: Node, key: &str, ids: &[u32]| {
        let a = n.attribute_node(key)?;
        let more = ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        Some((a.range_value().end..a.range_value().end, if a.value().trim().is_empty() { more } else { format!(",{more}") }))
    };
    let child = |tag: &str| spec.children().find(|c| c.has_tag_name(tag));
    let mut parts = vec![add(*spec, "nodes", path)?];
    match set {
        Set::Shared => {}
        Set::One => parts.push(add(child("WeaponSet1")?, "nodes", path)?),
        Set::Two => parts.push(add(child("WeaponSet2")?, "nodes", path)?),
    }
    // An attribute node gives nothing until one is chosen.
    let chosen = spec.descendants().find(|n| n.has_tag_name("AttributeOverride"));
    let mut new = String::new();
    for (key, name) in [("strNodes", "Strength"), ("dexNodes", "Dexterity"), ("intNodes", "Intelligence")] {
        let ids: Vec<u32> = path.iter().copied().filter(|i| attributes.get(i).is_some_and(|a| a == name)).collect();
        match chosen.and_then(|c| add(c, key, &ids)) {
            Some(part) if !ids.is_empty() => parts.push(part),
            Some(_) => {}
            None => new += &format!(r#" {key}="{}""#, ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",")),
        }
    }
    if chosen.is_none()
        && let Some(first) = spec.first_child()
    {
        parts.push((first.range().start..first.range().start, format!("<Overrides><AttributeOverride{new}/></Overrides>")));
    }
    Some(put(xml, &parts))
}
