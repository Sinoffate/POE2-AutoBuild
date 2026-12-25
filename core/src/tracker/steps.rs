//! What to do next, in the order it matters.

use super::{Me, Section, Step, Tracker, day, first_sentence, gem_key};
use crate::bosses::{Boss, Bosses};
use crate::build::Set;
use crate::check::ACTS;
use crate::data::{ENDGAME, NodeKind, Reward, family, next_socket};
use crate::history::area_name;
use crate::items::Base;
use crate::route::{Route, capital};
use crate::trials::Trials;
use crate::warnings::{self, Zone};
use std::collections::{HashMap, VecDeque};

/// The level from which low resistances are named, before Act 4 is over.
const RESIST_FROM: u8 = 45;
/// In hardcore it is where Act 3 begins, a whole act earlier. Every act takes another 10% of the elemental resistances (Path of
/// Building's list of penalties), and guides ask for them from about there. The exact level is a judgement, not a rule of the game.
const RESIST_FROM_HARDCORE: u8 = ACTS[2];

fn step(title: String, detail: String) -> Step {
    Step { title, detail, ..Default::default() }
}

impl Tracker {
    /// The way to a goal from what is allocated, or from the start of the class.
    fn path_to(&self, goal: u32, set: Set) -> Option<Vec<u32>> {
        let me = self.me.as_ref()?;
        let start = self.build.start(self.data);
        self.build.way(self.data, goal, set, |i| me.have.contains(&i) || i == start)
    }
    /// Plain directions to a small node: the nearest named node already taken.
    fn near(&self, id: u32) -> Option<String> {
        let me = self.me.as_ref()?;
        let start = self.build.start(self.data);
        let mut dist = HashMap::from([(id, 0)]);
        let mut queue = VecDeque::from([id]);
        while let Some(i) = queue.pop_front() {
            for &j in self.data.links(i) {
                if dist.contains_key(&j) || !(me.have.contains(&j) || j == start) {
                    continue;
                }
                let d = dist[&i] + 1;
                let n = self.data.node(j)?;
                if n.kind != NodeKind::Small {
                    let name = if j == start { format!("the {} start", self.build.class) } else { n.name.clone() };
                    return Some(format!("{d} {} from {name}", if d == 1 { "node" } else { "nodes" }));
                }
                dist.insert(j, d);
                queue.push_back(j);
            }
        }
        None
    }

    pub(super) fn plan(&mut self) {
        self.next_ids.clear();
        self.next_path.clear();
        self.next_gem = None;
        self.steps = self.ordered();
    }
    fn ordered(&mut self) -> Vec<Step> {
        let level = self.level();
        let mut out: Vec<Step> = vec![];
        let (mut now, mut later) = (vec![], vec![]);

        let Some(me) = self.me.clone() else {
            out.push(self.connect_step());
            self.upcoming(level, false, &mut out);
            return out;
        };
        if !self.build.is_for(&me.class, self.data) {
            let fits = self.build.fits_class(&me.class, self.data);
            let below = if fits { "They share a class, so the tree works, but its ascendancy does not." } else { "Its tree and gear will not fit. Pick or add a build for your class." };
            out.push(Step { go: Some(Section::Builds), ..step(format!("This build is for {}, and you are playing {}", self.build.title(), me.class), below.into()) });
            if !fits {
                return out;
            }
        }

        // It names low resistances and rewards that are left, so they are not steps of their own beside it.
        let ready = self.ready_step();
        let listed = ready.is_some();
        out.extend(ready);
        if self.own() {
            self.tree_steps(&me, level, &mut now, &mut later);
        } else {
            self.upcoming(level, me.known == 0, &mut later);
        }
        out.append(&mut now);
        let next_boss = self.here_steps(&me, level, &mut out);
        if let Some((s, first)) = self.ascendancy_step(level) {
            if first { out.push(s) } else { later.push(s) }
        }
        let mut trial = self.trial_step(&me);
        if let Some((s, _)) = trial.take_if(|t| t.1.here) {
            out.push(s);
        } else if let Some((s, _)) = trial.take_if(|t| t.1.pair < 3) {
            later.push(s);
        }
        let low = self.low_resistances(&me);
        if !low.is_empty() && !listed {
            out.push(step("Raise your resistances to 75%".into(), format!("At your last import: {}.", low.join(", "))));
        }
        if let Some((s, gem)) = self.gem_step(level) {
            out.push(s);
            self.next_gem = Some(gem);
        }
        let (jewel, next_jewel) = self.jewel_steps(level);
        self.next_ids.extend(jewel.iter().filter_map(|s| s.node));
        // A particular jewel can take long to find, so the next passive stays ahead of it.
        let (rare, special) = jewel.into_iter().partition::<Vec<_>, _>(|s| !s.special);
        out.extend(rare);
        out.append(&mut later);
        out.extend(special);
        out.extend(next_jewel);
        out.extend(next_boss);
        // Warnings, behind everything there is to do
        out.extend(self.zone_step(&me));
        out.extend(self.attribute_step(&me));
        if !listed {
            self.campaign_steps(&me, &mut out);
        }
        if self.after_campaign() {
            self.endgame_steps(&mut out);
        }
        out.extend(trial.map(|t| t.0));
        out.extend(self.weapon_step());
        out
    }

    /// Why there is no character to follow.
    fn connect_step(&self) -> Step {
        let others = crate::language::languages();
        // Points are spent after a level-up, so with points and no level-up at all the app cannot read this log.
        let (title, detail) = if self.live && self.log.points > 0 && self.characters.all.is_empty() {
            (
                "The app sees no level-ups in your game's log".into(),
                format!(
                    "It reads them in English{} and {}. If your game is in one of these, your next level-up connects your character. Other languages are not supported.",
                    others[..others.len() - 1].iter().map(|l| format!(", {}", l.name)).collect::<String>(),
                    others[others.len() - 1].name
                ),
            )
        } else {
            ("Connect your character".into(), "Until then, this shows the plan for the level you pick.".into())
        };
        Step { go: Some(Section::Connect), ..step(title, detail) }
    }
    /// What to do in the zone the character is in: rewards, the boss and where the route goes. Returns the boss of the next zone
    /// when the route did not lead to it, because then it can wait.
    fn here_steps(&self, me: &Me, level: u8, out: &mut Vec<Step>) -> Option<Step> {
        let data = self.data;
        if let Some(here) = self.here() {
            for r in data.rewards.iter().filter(|r| r.area == here.id && !self.has_reward(r)) {
                out.push(Step { tick: Some(r.id.clone()), ..step(format!("Here in {}: {}", r.zone, r.task), format!("Reward: {}.", r.reward)) });
            }
        }
        // Not for a zone the character has outgrown
        let area = self.here().filter(|a| !matches!(warnings::zone(level, a.level), Some(Zone::Below(_))))?.id.as_str();
        let boss = |b: &Boss, title: String| Step { go: Some(Section::Campaign), ..step(title, format!("{} {}", b.damage_line(|r| me.stats.get(&format!("{r}Resist")).copied()), b.avoid.join(" "))) };
        out.extend(Bosses::get().of(area).map(|b| boss(b, format!("Boss here: {}", b.name))));
        let next_boss = Bosses::get().after(area).map(|b| boss(b, format!("Boss in the next zone: {}", b.name)));
        let Some(leg) = Route::get().leg(area, self.entered(me)).filter(|l| !l.task.is_empty()) else { return next_boss };
        let key = leg.key();
        let optional = if leg.optional.is_empty() { String::new() } else { format!(" Optional: {}.", leg.optional.join(". ")) };
        let done = leg.until_reward && data.rewards.iter().filter(|r| r.area == leg.area).all(|r| self.has_reward(r));
        out.push(if self.ticked(&key).unwrap_or(done) {
            Step { route: true, ..step(capital(&leg.go), optional.trim_start().into()) }
        } else {
            Step { tick: Some(key), route: true, ..step(format!("Here in {}: {}", area_name(&leg.area), leg.task), format!("Then {}.{optional}", leg.go)) }
        });
        out.extend(next_boss);
        None
    }
    /// The zones the character has been in, in order.
    pub(super) fn entered(&self, me: &Me) -> &[String] {
        self.characters.get(&me.name).map_or(&[], |c| &c.zones)
    }
    /// The next ascendancy node, and whether it is the first one.
    fn ascendancy_step(&self, level: u8) -> Option<(Step, bool)> {
        let (n, id) = self.build.ascendancy_nodes.iter().enumerate().find(|(_, i)| level >= 22 && !self.has_ascendancy(**i))?;
        let key = format!("a:{id}");
        let detail = if n == 0 { "Earn them in the Trial of the Sekhemas in Act 2." } else { "For the two points from your next trial." };
        Some((Step { about: Some(key.clone()), tick: Some(key), ..step(format!("Ascendancy: take {}", self.ascendancy_name(*id)), detail.into()) }, n == 0))
    }
    /// The rest of this act, and what is not ticked from earlier ones.
    fn campaign_steps(&self, me: &Me, out: &mut Vec<Step>) {
        let Some(act) = self.act().or(self.after_campaign().then_some(ENDGAME)) else { return };
        let (data, here, route) = (self.data, self.here(), Route::get().act(act));
        let elsewhere = |r: &Reward| here.is_none_or(|a| a.id != r.area) && !self.has_reward(r);
        if let Some(r) = data.rewards.iter().find(|r| act != ENDGAME && r.act() == act && elsewhere(r) && route.is_none_or(|a| a.past(&r.area, self.entered(me)))) {
            out.push(Step { tick: Some(r.id.clone()), ..step(format!("Still in Act {act}: go to {}", r.zone), format!("{}. Reward: {}.", r.task, r.reward)) });
        }
        let old = data.rewards.iter().filter(|r| r.act() < act && !self.has_reward(r)).count();
        if old > 0 {
            out.push(Step {
                go: Some(Section::Campaign),
                ..step(format!("Check {old} {} from earlier acts", if old == 1 { "reward" } else { "rewards" }), "The log did not confirm them. Tick the ones you have.".into())
            });
        }
    }
    /// What there is to earn after the campaign.
    fn endgame_steps(&self, out: &mut Vec<Step>) {
        let here = self.here();
        let open = self.data.rewards.iter().filter(|r| r.act() == ENDGAME && here.is_none_or(|a| a.id != r.area) && !self.has_reward(r));
        let third = self.data.rewards.iter().any(|r| r.kind == "asc3" && !self.has_reward(r));
        for r in open.filter(|r| !(r.kind == "asc4" && third)) {
            let title = match r.kind.as_str() {
                "asc3" => "After the campaign: the third ascendancy trial".into(),
                "asc4" => "After the campaign: the fourth ascendancy trial".into(),
                "boon" => format!("After the campaign: {}", r.zone),
                _ => format!("After the campaign: go to {}", r.zone),
            };
            out.push(Step { tick: Some(r.id.clone()), ..step(title, format!("{}. Reward: {}.", r.task, r.reward)) });
        }
    }
    fn weapon_step(&self) -> Option<Step> {
        let (Some(g), [Some(a), Some(b)]) = (&self.build.guide, &self.saved.weapons) else { return None };
        let w = if a.physical_dps < b.physical_dps { a } else { b };
        let goal = g.weapon_goals.iter().find(|x| **x > w.physical_dps)?;
        Some(step("Replace your weaker weapon".into(), format!("{} has {} physical DPS. Look for {goal} or more.", w.name, w.physical_dps)))
    }

    /// The plan's next named node, for when the character's own tree is not known.
    fn upcoming(&mut self, level: u8, no_points: bool, later: &mut Vec<Step>) {
        let mut ahead: Vec<_> = self.build.route.iter().filter(|(_, r)| r.1 > level).map(|(i, r)| (r.1, r.0, *i)).collect();
        ahead.sort_by_key(|a| a.0);
        let named = |i: u32| self.data.node(i).filter(|n| n.kind != NodeKind::Small);
        let shared: Vec<u32> = ahead.iter().filter(|a| a.1 == Set::Shared).map(|a| a.2).collect();
        self.next_path = shared.iter().position(|i| named(*i).is_some()).map(|k| shared[..=k].to_vec()).unwrap_or_default();
        if let Some((l, n)) = ahead.into_iter().find_map(|a| Some((a.0, named(a.2)?))) {
            let more = if no_points { " Your log has no passive points for this character yet. Save it in Path of Building and the app picks it up by itself." } else { "" };
            later.push(Step { title: format!("Head for {}", n.name), detail: format!("Planned for level {l}.{more}"), node: Some(n.id), ..Default::default() });
        }
    }

    fn tree_steps(&mut self, me: &Me, level: u8, now: &mut Vec<Step>, later: &mut Vec<Step>) {
        let data = self.data;
        let mut miss: Vec<(u8, Set, u32)> = self.build.route.iter().filter(|(i, _)| !me.have.contains(i)).map(|(i, r)| (r.1, r.0, *i)).collect();
        miss.sort_by_key(|m| m.0);
        let free = me.free.unwrap_or(0);
        let due = |w: Set| miss.iter().any(|m| m.1 == w && m.0 <= level && (w != Set::Two || level >= self.build.w2_from));
        let lead = [Set::Shared, Set::One, Set::Two].into_iter().find(|w| due(*w)).unwrap_or(Set::Shared);
        let sure = !me.missed && (self.save().is_some() || self.guessed.is_empty());
        for set in [Set::Shared, Set::One, Set::Two] {
            if set == Set::Two && level < self.build.w2_from {
                continue;
            }
            let run: Vec<_> = miss.iter().filter(|m| m.1 == set).collect();
            if run.is_empty() || (set != Set::Shared && !run.iter().any(|m| m.0 <= level)) {
                continue;
            }
            let named = |i: u32| data.node(i).is_some_and(|n| n.kind != NodeKind::Small);
            let reach = |m: &&&(u8, Set, u32)| Some((m.2, self.path_to(m.2, set)?));
            let next = run.iter().filter(|m| named(m.2)).find_map(|m| reach(&m));
            // Behind a node that is gone from the tree, the rest cannot be reached. Then there is nothing to say.
            let next = next.or_else(|| if self.build.gone > 0 { run.iter().find_map(|m| reach(&m)) } else { Some((run[0].2, vec![run[0].2])) });
            let Some((goal, leg)) = next else { continue };
            let Some(first) = data.node(leg[0]) else { continue };
            self.next_ids.extend(&leg);
            if set == lead {
                self.next_path = leg.clone();
            }
            let unspent = set == lead && sure && free > 0;
            // The game asks which attribute to take, so the title says it.
            let what = self.node_name(first).strip_prefix("Attribute: ").map_or(first.name.clone(), |a| format!("an Attribute node ({a})"));
            let title = match set {
                Set::Shared => format!("Take {what}"),
                w => format!("Weapon set {}: take {what}", if w == Set::One { 1 } else { 2 }),
            };
            let when = match set {
                _ if unspent => "",
                Set::Shared => "With your next point",
                _ => "With your next weapon set point",
            };
            let mut place = String::new();
            if first.kind == NodeKind::Small
                && let Some(near) = self.near(first.id)
            {
                place = format!("Small node, {near}");
                if let Some(n) = data.node(goal).filter(|n| n.id != first.id) {
                    place += &format!(", toward {}", n.name);
                }
            }
            let mut detail: String = std::iter::once(&place).chain(&first.stats).filter(|l| !l.is_empty()).map(|l| format!("{}. ", l.trim_end_matches('.'))).collect();
            if !sure {
                detail += "Your log is missing some points, so press Have it if you already took this.";
            }
            let detail = detail.trim_end().to_owned();
            let s = Step {
                title,
                detail,
                when,
                place,
                path: leg.iter().filter_map(|i| data.node(*i)).map(|n| self.node_name(n)).collect(),
                node: Some(leg[0]),
                tick: (!sure).then(|| format!("t:{}", leg[0])),
                maybe_owned: !sure,
                ids: leg,
                ..Default::default()
            };
            if unspent { now.push(s) } else { later.push(s) }
        }
        let mut off: Vec<u32> = me.have.iter().copied().filter(|i| !self.build.route.contains_key(i) && data.node(*i).is_some_and(|n| n.kind != NodeKind::Start)).collect();
        off.sort_unstable();
        if off.len() > 2 {
            let names: Vec<_> = off.iter().filter_map(|i| data.node(*i)).filter(|n| n.kind != NodeKind::Small).take(3).map(|n| n.name.as_str()).collect();
            let including = if names.is_empty() { String::new() } else { format!("Including {}. ", names.join(", ")) };
            later.push(Step { title: format!("Refund {} points that are off the route", off.len()), detail: format!("{including}They are the solid white dots on the map."), node: Some(off[0]), ..Default::default() });
        }
    }

    pub(super) fn gem_step(&self, level: u8) -> Option<(Step, (String, Option<String>))> {
        let why = |n: &str| {
            let note = self.build.gem_note(n);
            note.map(|x| x.why.clone()).filter(|w| !w.is_empty()).or_else(|| Some(first_sentence(&self.data.gem(n)?.text).to_owned())).unwrap_or_default()
        };
        let optional = self.build.guide.as_ref().map_or(&[][..], |g| &g.optional_supports);
        for row in &self.build.gems {
            let Some(cut) = self.data.cut_from(&row.skill).filter(|_| self.data.skill_level(&row.skill) <= level) else { continue };
            if !self.has_gem(&row.skill, None) {
                let s = Step {
                    title: format!("Get {}", row.skill),
                    detail: format!("Cut from an {cut}. {}", why(&row.skill)).trim_end().into(),
                    tick: Some(gem_key(&row.skill, None)),
                    about: Some(row.skill.clone()),
                    ..Default::default()
                };
                return Some((s, (row.skill.clone(), None)));
            }
            let (planned, (held, sockets)) = (row.supports(self.boss), self.supports_in(row, level));
            let instead = |z: &str| self.build.guide.as_ref().and_then(|g| g.alternatives.get(z));
            // One that the build does not use can make place when every socket is in use. More supports than sockets are swaps that were
            // ticked by hand, so that many have made place already.
            let mut spare = held.iter().rev().filter(|h| !planned.iter().any(|z| family(z) == family(h) || instead(z).is_some_and(|o| o.contains(h))));
            let spare = held.len().checked_sub(sockets).and_then(|gone| spare.nth(gone));
            let next = planned
                .iter()
                .filter(|z| self.data.gem(z).is_some())
                .filter_map(|z| Some((z, self.data.version_at(z, level)?)))
                .take(sockets)
                .filter(|(z, _)| !self.has_gem(&row.skill, Some(z)) && !optional.contains(z))
                .find_map(|(z, v)| {
                    // A lower version of the same support is where the better one goes.
                    let old = held.iter().find(|h| family(h) == family(z)).or(spare);
                    (old.is_some() || held.len() < sockets).then_some((z, v, old))
                });
            if let Some((z, v, old)) = next {
                let from = if v.tier > 0 {
                    format!("Cut from an Uncut Support Gem (Level {}) or higher.", v.tier)
                } else {
                    if self.modes.solo { "A lineage support, found as a drop." } else { "A lineage support, found as a drop or by trading." }.into()
                };
                let title = match old {
                    Some(o) => format!("{}: swap {o} for {}", row.skill, v.name),
                    None => format!("Support {} with {}", row.skill, v.name),
                };
                // The app cannot see an empty socket, or a support that was put in after the last save.
                let place = next_socket(held.len()).filter(|_| old.is_none()).map_or(String::new(), |s| format!("It needs {s}, or the place of a support that is not in your build. "));
                let s = Step { title, detail: format!("{place}{from} {}", why(z)).trim_end().into(), tick: Some(gem_key(&row.skill, Some(z))), about: Some(z.clone()), ..Default::default() };
                return Some((s, (row.skill.clone(), Some(z.clone()))));
            }
        }
        None
    }
    /// Resistances that were not full when the character was saved, such as "Fire 40%", once its level needs them.
    pub(crate) fn low_resistances(&self, me: &Me) -> Vec<String> {
        if me.level < if self.modes.hardcore { RESIST_FROM_HARDCORE } else { RESIST_FROM } {
            return vec![];
        }
        let low = |r: &&str| me.stats.get(&format!("{r}Resist")).filter(|v| **v < 75.0).map(|v| format!("{r} {v:.0}%"));
        ["Fire", "Cold", "Lightning"].iter().filter_map(low).collect()
    }
    /// Says when the zone is so far from the character's level that it costs experience.
    fn zone_step(&self, me: &Me) -> Option<Step> {
        let a = self.here().filter(|a| warnings::has_monsters(&a.id))?;
        if self.modes.hardcore
            && let Some(l) = warnings::risky(me.level, a.level)
        {
            return Some(Step { title: "This zone is above your level".into(), detail: format!("It is level {} and you are {}. In hardcore, reach level {l} first.", a.level, me.level), ..Default::default() });
        }
        let (title, end) = match warnings::zone(me.level, a.level)? {
            Zone::Above(l) => ("This zone is far above your level", format!("Zones up to level {l} give you all of it.")),
            // Someone who came back for a reward knows why.
            Zone::Below(_) if self.reward_in(&a.id) || Trials::get().at(&a.id).is_some() && self.next_trial().is_some() => return None,
            Zone::Below(l) => ("This zone is far below your level", format!("Move on to zones of level {l} or higher.")),
        };
        Some(Step { title: title.into(), detail: format!("It is level {} and you are {}, so its monsters give you less experience. {end}", a.level, me.level), ..Default::default() })
    }
    /// Says which attributes the next gem or item needs. Only a saved character has them.
    fn attribute_step(&self, me: &Me) -> Option<Step> {
        let import = self.save()?;
        // A support gem has no needs of its own.
        let gem = self.next_gem.as_ref().filter(|g| g.1.is_none()).map(|g| g.0.as_str());
        let m = warnings::missing(import, &me.have, me.level, gem, &self.build, self.data)?;
        let list = |f: &dyn Fn(&(&str, u16, u16)) -> String| m.short.iter().map(f).collect::<Vec<_>>().join(" and ");
        Some(Step {
            title: format!("Get {}", list(&|s| format!("{} more {}", s.1 - s.2, s.0))),
            detail: format!("{} needs {}. You had {} in your Path of Building save from {}.", m.what, list(&|s| format!("{} {}", s.1, s.0)), list(&|s| s.2.to_string()), day(&m.at)),
            ..Default::default()
        })
    }
    /// Says which attributes a base needs that the character did not have when it was saved.
    pub fn lacks(&self, base: &Base) -> Option<String> {
        let import = self.save()?;
        let m = warnings::lacks(import, &self.me.as_ref()?.have, base, self.data)?;
        let list: Vec<String> = m.short.iter().map(|s| format!("{} {}", s.2, s.0)).collect();
        Some(format!("You had only {} in your Path of Building save from {}.", list.join(" and "), day(&m.at)))
    }
}
