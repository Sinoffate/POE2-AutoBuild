//! Follows a character against a build and decides what to do next.
//! The guide window and the overlay both read this one object, so they can never disagree.

use crate::bosses::{Boss, Bosses};
use crate::build::{Build, GemRow, Set};
use crate::character::{self, Character, Characters};
use crate::check::{ACTS, Stage};
use crate::data::{ENDGAME, GameData, Node, NodeKind, Reward, act_of, family, rank};
use crate::history::{self, Run, area_name};
use crate::items::Base;
use crate::kit::is_flask;
use crate::log::{Area, Event, Log, Read, Stamp};
use crate::pob::{Import, Weapon};
use crate::roster::Roster;
use crate::route::{Route, capital};
use crate::sources;
use crate::warnings::{self, Zone};
use serde::{Deserialize, Serialize};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet, VecDeque};

/// What is remembered between runs.
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Saved {
    /// Builds the person added. The sample is not in here.
    pub builds: Vec<Build>,
    pub build: String,
    /// Steps ticked or unticked by hand, per character.
    pub ticks: HashMap<String, HashMap<String, bool>>,
    /// Newest Path of Building import per class.
    pub imports: HashMap<String, Import>,
    pub weapons: [Option<Weapon>; 2],
    /// The character that was chosen by hand, and the one being played at that time.
    pub(crate) chosen: Option<(String, Option<String>)>,
    /// The gem and item sets that were chosen by hand, by build.
    pub sets: HashMap<String, Choice>,
    /// The character for whom a build was picked by hand.
    pub(crate) picked_for: Option<Option<String>>,
    /// The build of each character, and the groups. In a file of its own, because an earlier version would drop it.
    #[serde(skip)]
    pub roster: Roster,
}

/// The gem set and the item set that were chosen by hand for a build. None follows the level. The name comes along, because
/// the same number can be another set when the build is added again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub gems: Option<(usize, String)>,
    pub items: Option<(usize, String)>,
}

/// What just happened in the game. Empty for lines that were written while the app was not following.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct News {
    /// The node that was just taken.
    pub took: Option<u32>,
    pub zone: bool,
    /// The followed character died, and this is what it was missing.
    pub died: Option<Lacking>,
}

/// What a character was missing when it died, as far as the app can tell. Points to spend are left out on purpose.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lacking {
    /// How far it was below the zone.
    levels: Option<u8>,
    /// Its low resistances, such as "Fire 40%".
    resistances: Vec<String>,
    /// When the character with those resistances was saved in Path of Building.
    pub saved: Stamp,
    gem: Option<String>,
}
impl Lacking {
    /// All of it in one line, or nothing when nothing is missing. `ago` says how old the saved character is.
    pub fn line(&self, ago: &str) -> Option<String> {
        let levels = self.levels.map(|n| format!("{n} levels below the zone"));
        let low = (!self.resistances.is_empty()).then(|| format!("{} resistance (Path of Building, {ago})", listed(&self.resistances)));
        let gem = self.gem.as_ref().map(|g| format!("you could already use {g}"));
        let all: Vec<String> = [levels, low, gem].into_iter().flatten().collect();
        (!all.is_empty()).then(|| format!("When you died: {}", all.join(", ")))
    }
}

/// How many levels below a zone count as a reason for a death. The campaign's own zones are often one or two above the character.
const FAR_BELOW: u8 = 4;

/// The town after the last act.
const ENDGAME_TOWN: &str = "G_Endgame_Town";

/// The character being followed.
#[derive(Clone, Debug)]
pub struct Me {
    pub name: String,
    /// Class or ascendancy.
    pub class: String,
    pub level: u8,
    pub have: HashSet<u32>,
    /// Nodes on the tree, without the start.
    pub known: usize,
    /// The log has followed it since level 2, so no points in the log means that none were spent.
    pub from_start: bool,
    /// It levelled up where the app could not see it, so some of its points are not known.
    pub missed: bool,
    /// Unspent points, when that can be worked out.
    pub free: Option<i32>,
    pub rewards: HashSet<String>,
    pub gems: Option<Vec<Vec<String>>>,
    pub stats: HashMap<String, f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Builds,
    Campaign,
    Connect,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub title: String,
    pub detail: String,
    /// Why a passive node cannot be taken yet, such as "With your next point". Empty when there is a point for it.
    pub when: &'static str,
    /// Where a small node is, as seen from a named one.
    pub place: String,
    /// Names of the nodes to take, in order.
    pub path: Vec<String>,
    pub ids: Vec<u32>,
    /// A node to show on the map.
    pub node: Option<u32>,
    /// Set when the step can be ticked by hand.
    pub tick: Option<String>,
    /// The log may simply have missed this one.
    pub maybe_owned: bool,
    pub go: Option<Section>,
    /// A gem or ascendancy node to explain.
    pub about: Option<String>,
    /// Where the campaign's route goes from here.
    pub route: bool,
}

/// What a character from Path of Building is called until the game's log gives its name.
pub const IMPORTED: &str = "Imported character";

/// How the person plays. Both are off until they say so, because the log does not tell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Modes {
    /// Solo self-found: no trading, so nothing offers the market or a price.
    pub solo: bool,
    /// A death ends the run, so the warnings about levels and resistances come earlier.
    pub hardcore: bool,
}

/// The level from which low resistances are named, before Act 4 is over.
const RESIST_FROM: u8 = 45;
/// In hardcore it is where Act 3 begins, a whole act earlier. Every act takes another 10% of the elemental resistances (Path of
/// Building's list of penalties), and guides ask for them from about there. The exact level is a judgement, not a rule of the game.
const RESIST_FROM_HARDCORE: u8 = ACTS[2];

pub struct Tracker {
    pub data: &'static GameData,
    pub saved: Saved,
    pub modes: Modes,
    pub log: Log,
    /// The log has been read to its end.
    pub live: bool,
    pub characters: Characters,
    /// Only worked out when something asks for it, because it goes through the whole log.
    runs: OnceCell<Vec<Run>>,
    /// How many events that is made of, and the last one, so that it is only worked out again when there are new ones.
    runs_of: (usize, Option<Event>),
    pub me: Option<Me>,
    /// Nodes worked out because the log is missing them.
    pub guessed: HashSet<u32>,
    pub steps: Vec<Step>,
    /// The very next nodes, in order.
    pub next_path: Vec<u32>,
    /// Every node named in a current step.
    pub next_ids: HashSet<u32>,
    /// Which gem the current gem step is about.
    pub next_gem: Option<(String, Option<String>)>,
    /// Look at the plan for this level instead of following the character.
    pub browse: Option<u8>,
    pub boss: bool,
    build: Build,
    /// The gem set and the item set of the build that are in use.
    using: [usize; 2],
    sample: Build,
}

impl Tracker {
    pub fn new(saved: Saved) -> Self {
        Self::resume(saved, Log::default())
    }
    /// Starts with what the log had said the last time.
    pub fn resume(saved: Saved, log: Log) -> Self {
        Self::with(GameData::get(), saved, log)
    }
    /// The same, with other game data than the app's own.
    pub fn with(data: &'static GameData, saved: Saved, log: Log) -> Self {
        let sample = Build::sample();
        let build = saved.builds.iter().find(|b| b.id == saved.build).unwrap_or(&sample).fitted(data);
        let mut t = Tracker {
            data,
            saved,
            modes: Modes::default(),
            log,
            live: false,
            characters: Characters::default(),
            runs: OnceCell::new(),
            runs_of: Default::default(),
            me: None,
            guessed: HashSet::new(),
            steps: vec![],
            next_path: vec![],
            next_ids: HashSet::new(),
            next_gem: None,
            browse: None,
            boss: false,
            using: build.open_sets(),
            build,
            sample,
        };
        t.refresh();
        t
    }

    // ---- builds ----
    /// The build being followed, without what the present tree no longer has.
    pub fn build(&self) -> &Build {
        &self.build
    }
    pub fn builds(&self) -> impl Iterator<Item = &Build> {
        std::iter::once(&self.sample).chain(&self.saved.builds)
    }
    fn find_build(&self, id: &str) -> Build {
        self.saved.builds.iter().find(|b| b.id == id).unwrap_or(&self.sample).fitted(self.data)
    }
    pub(crate) fn load(&mut self, id: &str) {
        self.build = self.find_build(id);
        self.using = self.build.open_sets();
    }
    /// The gem set and the item set that are in use.
    pub fn using(&self) -> [usize; 2] {
        self.using
    }
    /// The sets of the followed build that were chosen by hand and are still there.
    pub fn chosen_sets(&self) -> [Option<usize>; 2] {
        let (Some(c), Some(check)) = (self.saved.sets.get(&self.build.id), &self.build.check) else { return [None; 2] };
        let there = |chosen: &Option<(usize, String)>, names: &[Stage]| chosen.as_ref().filter(|(i, name)| names.get(*i).is_some_and(|s| s.name == *name)).map(|c| c.0);
        [there(&c.gems, &check.gems), there(&c.items, &check.items)]
    }
    /// The names of the build's gem sets and item sets. Empty where there is nothing to choose.
    pub fn set_names(&self) -> [Vec<String>; 2] {
        let b = &self.build;
        let Some(c) = &b.check else { return Default::default() };
        let names = |stages: &[Stage], sets: usize| {
            let name = |(i, s): (usize, &Stage)| if s.name.is_empty() { format!("Set {} (no name)", i + 1) } else { s.name.clone() };
            stages.iter().take(sets).enumerate().map(name).collect()
        };
        [names(&c.gems, b.gem_sets.len()), names(&c.items, b.item_sets.len())]
    }
    /// Which gem set or item set is in use and why, in one line. None when the build has only one.
    pub fn set_in_use(&self, kind: usize) -> Option<String> {
        let name = self.set_names()[kind].get(self.using[kind])?.clone();
        let why = if self.chosen_sets()[kind].is_some() {
            "chosen by you"
        } else if self.build.sets_for(self.level())[kind].is_some() {
            "for your level"
        } else {
            "the one its author left open"
        };
        Some(format!("Set in use: {name}, {why}. You can choose another on the Builds page."))
    }
    /// Chooses the sets by hand. None goes by the level again.
    pub fn choose_sets(&mut self, [gems, items]: [Option<usize>; 2]) {
        let Some(check) = &self.build.check else { return };
        let named = |i: Option<usize>, names: &[Stage]| i.and_then(|i| Some((i, names.get(i)?.name.clone())));
        let c = Choice { gems: named(gems, &check.gems), items: named(items, &check.items) };
        if c == Choice::default() {
            self.saved.sets.remove(&self.build.id);
        } else {
            self.saved.sets.insert(self.build.id.clone(), c);
        }
        self.remember_sets();
        self.refresh();
    }
    /// Puts the sets for the level in use, or the ones that were chosen by hand. What was ticked goes by name, so it stays.
    fn use_sets(&mut self) {
        let (chosen, level, open) = (self.chosen_sets(), self.build.sets_for(self.level()), self.build.open_sets());
        let now = [0, 1].map(|k| chosen[k].or(level[k]).unwrap_or(open[k]));
        if now != self.using {
            self.build.use_sets(now);
            self.using = now;
        }
    }
    /// Follows a build because the person picked it.
    pub fn pick(&mut self, id: &str) {
        self.switch(id);
        self.remember();
    }
    /// Follows a build until another character is played, without remembering it for one.
    fn switch(&mut self, id: &str) {
        self.saved.picked_for = Some(self.characters.current.clone());
        self.load(id);
        self.saved.build = self.build.id.clone();
        // The chosen character stays when the build is for it.
        self.saved.chosen = self.saved.chosen.take().filter(|(n, _)| self.characters.get(n).is_some_and(|c| self.build.fits_class(&c.class, self.data)));
        self.browse = None;
        self.refresh();
    }
    /// Puts builds, ticked steps and chosen sets from a backup in the place of the ones here.
    pub fn restore(&mut self, builds: Vec<Build>, build: &str, ticks: HashMap<String, HashMap<String, bool>>, sets: HashMap<String, Choice>) {
        (self.saved.builds, self.saved.ticks, self.saved.sets) = (builds, ticks, sets);
        self.switch(build);
    }
    /// Saves a build and follows it.
    pub fn add(&mut self, build: Build) {
        let id = build.id.clone();
        self.saved.builds.retain(|b| b.id != id);
        self.saved.builds.push(build);
        self.pick(&id);
    }
    /// Names the authors of saved builds that were followed before their author was known. True when that changed one.
    pub fn credit(&mut self, listed: &[Build]) -> bool {
        let mut changed = false;
        for b in self.saved.builds.iter_mut().chain([&mut self.build]).filter(|b| b.url.is_some()) {
            // What the person typed stays.
            if b.found_on.is_empty() && b.credit.is_some() {
                continue;
            }
            // A link that was pasted in can be written in another way than the listed one.
            let url = b.url.as_deref().and_then(sources::resolve).map(|l| l.url);
            let Some(l) = listed.iter().find(|l| url.is_some() && l.url == url) else { continue };
            if b.found_on != l.found_on || (l.credit.is_some() && b.credit != l.credit) {
                b.found_on = l.found_on.clone();
                b.credit = l.credit.clone().or(b.credit.take());
                changed = true;
            }
        }
        changed
    }
    /// Gives saved builds their flasks, which were left out when a build was read before version 0.12.0. True when that changed one.
    pub fn add_flasks(&mut self, listed: &[Build]) -> bool {
        let mut changed = false;
        for b in self.saved.builds.iter_mut().chain([&mut self.build]).filter(|b| b.url.is_some()) {
            // A build with sets was read later than that, and the set in use can be without flasks.
            if !b.item_sets.is_empty() || b.items.iter().any(|i| is_flask(&i.slot)) {
                continue;
            }
            let url = b.url.as_deref().and_then(sources::resolve).map(|l| l.url);
            let Some(l) = listed.iter().find(|l| url.is_some() && l.url == url) else { continue };
            let before = b.items.len();
            b.items.extend(l.items.iter().filter(|i| is_flask(&i.slot)).cloned());
            changed |= b.items.len() > before;
        }
        changed
    }
    /// Gives saved builds what the app did not read yet when they were followed: their stages, the gems and items of each, and how well
    /// they are protected. True when that changed one.
    pub fn add_sets(&mut self, listed: &[Build]) -> bool {
        let mut changed = false;
        for b in self.saved.builds.iter_mut().filter(|b| b.url.is_some()) {
            let url = b.url.as_deref().and_then(sources::resolve).map(|l| l.url);
            let Some(l) = listed.iter().find(|l| url.is_some() && l.url == url) else { continue };
            if b.check.is_none() || (b.gem_sets.is_empty() && !l.gem_sets.is_empty()) || (b.item_sets.is_empty() && !l.item_sets.is_empty()) {
                (b.check, b.gem_sets, b.item_sets) = (l.check.clone(), l.gem_sets.clone(), l.item_sets.clone());
                changed = true;
            }
            if b.defences.is_none() && l.defences.is_some() {
                b.defences.clone_from(&l.defences);
                changed = true;
            }
        }
        if changed {
            self.load(&self.build.id.clone());
            self.refresh();
        }
        changed
    }
    pub fn remove(&mut self, id: &str) {
        self.saved.sets.remove(id);
        self.saved.builds.retain(|b| b.id != id);
        if self.build.id == id {
            self.switch("sample"); // whoever followed it is still remembered with it, and shows it as missing
        }
    }

    // ---- input ----
    /// Forgets what the log said, for a different one.
    pub fn reset_log(&mut self) {
        self.log = Log::default();
        self.characters.start_over();
        self.live = false;
    }
    /// Applies new log lines. Returns the node that was just taken, if any.
    pub fn feed(&mut self, events: Vec<Event>) -> Option<u32> {
        let mut took = None;
        for e in events {
            if let Event::Take { key, .. } = &e {
                took = self.data.by_key(key);
            }
            self.log.push(e);
        }
        self.refresh();
        took
    }
    /// Applies what was read from the log. Only lines written while the app was following are news.
    pub fn read(&mut self, r: Read) -> News {
        self.live &= !r.whole;
        if r.whole {
            self.characters.start_over();
        }
        let zone = r.events.iter().any(|e| matches!(e, Event::Area { .. }));
        let took = r.events.iter().rev().find_map(|e| if let Event::Take { key, .. } = e { Some(self.data.by_key(key)) } else { None }).flatten();
        let quiet = r.events.is_empty() && !r.whole;
        let deaths = if self.live { self.deaths(&r.events) } else { vec![] };
        self.log.read(r);
        if !quiet {
            self.refresh();
        }
        if !self.live {
            return News::default();
        }
        // Party members die too.
        let died = self.me.as_ref().and_then(|me| Some(self.lacking(me, deaths.iter().rfind(|d| d.0 == me.name)?.1.as_ref())));
        News { took, zone, died }
    }
    /// Who died in these new lines, and in which zone.
    fn deaths(&self, new: &[Event]) -> Vec<(String, Option<(String, u8)>)> {
        let mut zone = self.log.area.as_ref().map(|a| (a.id.clone(), a.level));
        let mut all = vec![];
        for e in new {
            match e {
                Event::Area { id, level, .. } => zone = Some((id.clone(), *level)),
                Event::Death { name, .. } => all.push((name.clone(), zone.clone())),
                _ => {}
            }
        }
        all
    }
    /// What the character is missing for its level, and for the zone it died in.
    fn lacking(&self, me: &Me, zone: Option<&(String, u8)>) -> Lacking {
        let levels = zone.filter(|z| warnings::has_monsters(&z.0)).map(|z| z.1.saturating_sub(me.level)).filter(|n| *n >= FAR_BELOW);
        // The saved character and the gems belong to the build.
        let import = self.saved.imports.get(&self.build.class);
        if !self.build.is_for(&me.class, self.data) {
            return Lacking { levels, ..Default::default() };
        }
        // Without a saved character or a ticked gem the app does not know which gems are there.
        let knows_gems = me.gems.as_ref().is_some_and(|g| !g.is_empty()) || self.saved.ticks.get(&me.name).is_some_and(|t| t.keys().any(|k| k.starts_with("g:")));
        let gem = self.gem_step(me.level).filter(|_| knows_gems).and_then(|(_, (skill, support))| {
            let Some(s) = support else { return Some(skill) };
            // A lineage support has to drop first.
            let v = self.data.version_at(&s, me.level).filter(|v| v.tier > 0)?;
            Some(format!("{} with {skill}", v.name))
        });
        Lacking { levels, resistances: self.low_resistances(me), saved: import.map(|i| i.at.clone()).unwrap_or_default(), gem }
    }
    /// Forgets the characters from the log, which one was chosen and which build each follows. Builds, groups, ticks and imports stay.
    pub fn forget(&mut self) {
        (self.saved.chosen, self.saved.picked_for) = (None, None);
        self.saved.roster.follows.clear();
        self.reset_log();
        self.refresh();
    }
    /// Uses a saved Path of Building character if it is newer than the last one. Returns whether it was.
    pub fn import(&mut self, i: Import) -> bool {
        if i.have.len() < 2 || self.saved.imports.get(&i.class).is_some_and(|old| old.at > i.at || old.at == i.at && old.origin == i.origin) {
            return false;
        }
        self.saved.imports.insert(i.class.clone(), i);
        self.refresh();
        true
    }
    pub fn tick(&mut self, key: &str, on: Option<bool>) {
        let who = self.who();
        let t = self.saved.ticks.entry(who).or_default();
        match on {
            Some(on) => t.insert(key.to_owned(), on),
            None => t.remove(key),
        };
        self.refresh();
    }
    /// Follows a character because the person chose it, with the build it had.
    pub fn choose_character(&mut self, name: &str) {
        self.saved.chosen = Some((name.to_owned(), self.characters.current.clone()));
        self.browse = None;
        if let Some(f) = self.theirs(name) {
            self.put_on(f);
            self.saved.picked_for = Some(self.characters.current.clone());
        }
        self.refresh();
    }

    /// Everyone the app knows by name: the player's characters, and party members whose level-ups were in the log.
    pub fn names(&self) -> Vec<&str> {
        let log = self.log.events.iter().filter_map(|e| if let Event::Level { name, .. } | Event::Death { name, .. } = e { Some(name.as_str()) } else { None });
        let ticked = self.saved.ticks.keys().map(String::as_str).filter(|n| ![IMPORTED, "plan"].contains(n));
        let r = &self.saved.roster;
        let grouped = r.groups.iter().map(|g| &g.members).chain([&r.follows]).flat_map(|m| m.keys()).map(String::as_str);
        let mut all: Vec<&str> = log.chain(ticked).chain(self.saved.chosen.iter().map(|c| c.0.as_str())).chain(grouped).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    // ---- state ----
    /// Where the time of every character went, the oldest first.
    pub fn runs(&self) -> &[Run] {
        self.runs.get_or_init(|| history::runs(&self.log, &self.characters))
    }
    /// Where the time of this character went, and that of the player's character before it.
    pub fn run(&self) -> Option<(&Run, Option<&Run>)> {
        let me = self.me.as_ref()?;
        let runs = self.runs();
        let i = runs.iter().rposition(|r| r.name == me.name)?;
        Some((&runs[i], runs[..i].last()))
    }
    fn who(&self) -> String {
        self.me.as_ref().map_or("plan", |m| &m.name).to_owned()
    }
    pub fn ticked(&self, key: &str) -> Option<bool> {
        self.saved.ticks.get(&self.who())?.get(key).copied()
    }
    pub fn level(&self) -> u8 {
        self.browse.or(self.me.as_ref().map(|m| m.level)).unwrap_or(1).clamp(1, 100)
    }
    /// Whether the map shows the character's real tree instead of the plan.
    pub fn own(&self) -> bool {
        self.browse.is_none() && self.me.as_ref().is_some_and(|m| (m.known > 0 || m.from_start) && self.build.fits_class(&m.class, self.data))
    }
    pub fn got(&self, id: u32) -> bool {
        if self.own() {
            return id == self.build.start(self.data) || self.me.as_ref().unwrap().have.contains(&id);
        }
        id == self.build.start(self.data) || self.build.route.get(&id).is_some_and(|r| r.1 <= self.level())
    }
    pub fn has_gem(&self, skill: &str, support: Option<&str>) -> bool {
        if let Some(t) = self.ticked(&gem_key(skill, support)) {
            return t;
        }
        let Some(group) = self.me.as_ref().and_then(|m| m.gems.as_ref()).and_then(|g| g.iter().find(|g| g.iter().any(|x| x == skill))) else { return false };
        let Some(s) = support else { return true };
        let other = self.build.guide.as_ref().and_then(|g| g.alternatives.get(s));
        group.iter().any(|x| (family(x) == family(s) && (self.level() < 65 || rank(x) >= rank(s))) || other.is_some_and(|o| o.contains(x)))
    }
    pub fn has_ascendancy(&self, id: u32) -> bool {
        self.ticked(&format!("a:{id}")).unwrap_or_else(|| self.me.as_ref().is_some_and(|m| m.have.contains(&id)))
    }
    pub fn has_reward(&self, r: &Reward) -> bool {
        if let Some(t) = self.ticked(&r.id) {
            return t;
        }
        let Some(me) = &self.me else { return false };
        let asc = || self.build.ascendancy_nodes.iter().filter(|i| self.has_ascendancy(**i)).count();
        match r.kind.as_str() {
            "asc1" => asc() > 0,
            "asc2" => asc() > 1,
            "asc3" => self.ascendancy_points() > 4,
            "asc4" => self.ascendancy_points() > 6,
            _ => me.rewards.contains(&r.id),
        }
    }
    /// Points the character has spent on any ascendancy, whether or not the build wants them there.
    fn ascendancy_points(&self) -> usize {
        self.data.ascendancy_nodes().filter(|a| !a.is_start() && !a.is_free() && self.has_ascendancy(a.id)).count()
    }
    /// Whether the log has seen the character in the town after the last act, or in a map.
    pub fn after_campaign(&self) -> bool {
        let Some(c) = self.me.as_ref().and_then(|me| self.characters.get(&me.name)) else { return false };
        self.here().is_some() && c.zones.iter().rev().any(|z| z == ENDGAME_TOWN || z.starts_with("Map"))
    }
    /// Where the character is, when it is the one being played.
    pub fn here(&self) -> Option<&Area> {
        let me = self.me.as_ref()?;
        self.log.area.as_ref().filter(|_| self.live && self.characters.current.as_ref() == Some(&me.name))
    }
    /// Whether a zone still has something to earn. The later ascendancy trials are in the same places as the first two.
    fn reward_in(&self, area: &str) -> bool {
        let trial = self.data.rewards.iter().any(|r| r.area == area && r.kind.starts_with("asc"));
        self.data.rewards.iter().any(|r| (r.area == area || trial && ["asc3", "asc4"].contains(&r.kind.as_str())) && !self.has_reward(r))
    }
    pub fn act(&self) -> Option<u8> {
        act_of(&self.here()?.id)
    }
    /// The last node the log saw this character take and keep.
    pub fn last_taken(&self) -> Option<u32> {
        let me = self.me.as_ref()?;
        self.characters.get(&me.name)?.points.iter().rev().filter(|p| p.2).find_map(|p| self.data.by_key(&p.1).filter(|i| me.have.contains(i)))
    }
    pub fn node_name(&self, n: &Node) -> String {
        if n.name != "Attribute" {
            return n.name.clone();
        }
        let hint = self.build.guide.as_ref().map_or("whichever you need", |g| &g.attribute_hint);
        format!("Attribute: {}", self.build.attributes.get(&n.id).map_or(hint, String::as_str))
    }
    /// One line on what the tree is based on.
    pub fn diagnosis(&self) -> String {
        if !self.live {
            return String::new();
        }
        let (known, free) = self.me.as_ref().map_or((0, None), |m| (m.known, m.free));
        let mut t = format!("From your log: {} passive lines, {known} nodes on your tree now", self.log.points);
        if let Some(f) = free.filter(|f| *f > 0) {
            t += &format!(", {f} unspent");
        }
        if !self.guessed.is_empty() {
            t += &format!(", {} of them worked out from the points around them", self.guessed.len());
        }
        t += ".";
        if let Some(p) = self.saved.imports.get(&self.build.class) {
            t += &match &p.file {
                Some(f) => format!(" Starting point: Path of Building file {f}, {}.", p.at),
                None => format!(" Starting point: the code you pasted, {}.", p.at),
            };
        }
        t
    }

    // ---- working it out ----
    pub fn set_modes(&mut self, modes: Modes) {
        if self.modes != modes {
            self.modes = modes;
            self.refresh();
        }
    }
    pub fn refresh(&mut self) {
        self.characters.update(&self.log, self.data, |c| self.build.fits_class(c, self.data));
        let now = (self.log.events.len(), self.log.events.last());
        if (self.runs_of.0, self.runs_of.1.as_ref()) != now {
            self.runs = OnceCell::new();
            self.runs_of = (now.0, now.1.cloned());
        }
        self.follow();
        self.find_me();
        self.remember_new();
        self.use_sets();
        self.plan();
    }

    /// Switches to the build of the character being played. For one that has none yet, that is one for its class, if the followed one is not.
    fn follow(&mut self) {
        if self.saved.picked_for.as_ref().is_some_and(|p| *p != self.characters.current) {
            self.saved.picked_for = None;
        }
        let Some(c) = self.characters.current.as_ref().and_then(|n| self.characters.get(n)) else { return };
        if !self.live || self.saved.picked_for.is_some() {
            return;
        }
        if let Some(f) = self.saved.roster.follows.get(&c.name) {
            if let Some(f) = self.theirs(&c.name).filter(|_| !self.chose_another()) {
                return self.put_on(f);
            }
            if self.chose_another() || !self.has_build(&f.build) {
                return; // a deleted build is not replaced by a guess
            }
        }
        if self.build.fits_class(&c.class, self.data) {
            return;
        }
        let class = c.class.clone();
        let hit = self.builds().find(|b| b.ascendancy == class).or_else(|| self.builds().find(|b| b.fits_class(&class, self.data)));
        if let Some(id) = hit.map(|b| b.id.clone()) {
            self.load(&id);
            self.saved.build = id;
            self.saved.chosen = None;
        }
    }

    fn find_me(&mut self) {
        let (data, build) = (self.data, &self.build);
        let fits = |c: &&Character| build.fits_class(&c.class, data);
        let mut list: Vec<&Character> = self.characters.all.iter().collect();
        list.sort_by(|a, b| b.at.cmp(&a.at));
        let import = self.saved.imports.get(&build.class);
        let current = self.characters.current.as_ref();
        let c = self
            .saved
            .chosen
            .as_ref()
            .filter(|(_, cur)| cur.as_ref() == current)
            .and_then(|(n, _)| self.characters.get(n))
            .or(current.and_then(|n| self.characters.get(n)).filter(fits))
            .or(list.iter().copied().find(fits))
            .or(list.first().copied().filter(|_| import.is_none()));
        self.guessed.clear();
        if c.is_none() && import.is_none() {
            self.me = None;
            return;
        }
        let name = c.map_or(IMPORTED, |c| &c.name).to_owned();
        let id = |k: &str| data.by_key(k).or_else(|| data.ascendancy_nodes().find(|a| a.key == k).map(|a| a.id));
        // An import is the baseline. Later log lines are applied on top of it.
        let mut have: HashSet<u32> = match import {
            Some(p) => {
                let mut have: HashSet<u32> = p.have.iter().copied().collect();
                for (at, key, on) in c.iter().flat_map(|c| &c.points).filter(|x| x.0 > p.at) {
                    let _ = at;
                    if let Some(i) = id(key) {
                        if *on {
                            have.insert(i)
                        } else {
                            have.remove(&i)
                        };
                    }
                }
                have
            }
            None => c.unwrap().have.iter().filter_map(|k| id(k)).collect(),
        };
        have.extend(self.saved.ticks.get(&name).into_iter().flatten().filter(|(_, on)| **on).filter_map(|(k, _)| k.strip_prefix("t:")?.parse::<u32>().ok()));
        have.retain(|i| data.node(*i).is_some() || data.ascendancy_node(*i).is_some()); // saved with an older tree
        let start = build.start(data);
        if !have.is_empty() && c.is_none_or(|c| fits(&c)) {
            self.guessed = character::fill(&have, start, data, |i| build.route.contains_key(&i));
            have.extend(&self.guessed);
        }
        let newer = |c: &Character| import.is_none_or(|p| c.at > p.at);
        let level = match (import, c) {
            (Some(p), c) => p.level.max(c.filter(|c| newer(c)).map_or(0, |c| c.level)),
            (None, c) => c.unwrap().level,
        };
        let known = have.iter().filter(|i| data.node(**i).is_some() && **i != start).count();
        let class = match (c, import) {
            (Some(c), _) if c.class != build.class => c.class.clone(),
            (_, Some(p)) if !p.ascendancy.is_empty() => p.ascendancy.clone(),
            (Some(c), _) => c.class.clone(),
            (None, p) => p.map(|p| p.class.clone()).unwrap_or_default(),
        };
        let missed = c.is_some_and(|c| self.log.missed(&c.name, import.map(|p| p.at.as_str())));
        let from_start = !missed && c.is_some_and(|c| self.log.events.iter().any(|e| matches!(e, Event::Level { name, level: 2, .. } if *name == c.name)));
        let free = c.filter(|c| !missed && (known > 0 || from_start) && self.guessed.is_empty() && newer(c)).and_then(|c| unspent(build, data, &have, known, level, c));
        self.me = Some(Me {
            name,
            class,
            level,
            known,
            from_start,
            missed,
            free,
            rewards: c.map(|c| c.rewards.clone()).unwrap_or_default(),
            gems: import.map(|p| p.gems.clone()),
            stats: import.map(|p| p.stats.clone()).unwrap_or_default(),
            have,
        });
    }

    fn set_of(&self, id: u32) -> Option<Set> {
        self.build.route.get(&id).map(|r| r.0)
    }
    /// Shortest real path from what is allocated to a goal, through route nodes of that weapon set.
    fn path_to(&self, goal: u32, set: Set) -> Option<Vec<u32>> {
        let me = self.me.as_ref()?;
        let start = self.build.start(self.data);
        let mut from = HashMap::from([(goal, None)]);
        let mut queue = VecDeque::from([goal]);
        while let Some(i) = queue.pop_front() {
            for &j in self.data.links(i) {
                if me.have.contains(&j) || j == start {
                    let (mut out, mut at) = (vec![], Some(i));
                    while let Some(k) = at {
                        out.push(k);
                        at = from[&k];
                    }
                    return Some(out);
                }
                if !from.contains_key(&j) && self.set_of(j) == Some(set) {
                    from.insert(j, Some(i));
                    queue.push_back(j);
                }
            }
        }
        None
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

    fn plan(&mut self) {
        self.next_ids.clear();
        self.next_path.clear();
        self.next_gem = None;
        let (data, level) = (self.data, self.level());
        let mut out: Vec<Step> = vec![];
        let (mut now, mut later) = (vec![], vec![]);
        let step = |title: String, detail: String| Step { title, detail, ..Default::default() };

        let Some(me) = self.me.clone() else {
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
            out.push(Step { go: Some(Section::Connect), ..step(title, detail) });
            self.upcoming(level, false, &mut later);
            out.append(&mut later);
            self.steps = out;
            return;
        };
        if !self.build.is_for(&me.class, data) {
            let fits = self.build.fits_class(&me.class, data);
            let below = if fits { "They share a class, so the tree works, but its ascendancy does not." } else { "Its tree and gear will not fit. Pick or add a build for your class." };
            out.push(Step { go: Some(Section::Builds), ..step(format!("This build is for {}, and you are playing {}", self.build.title(), me.class), below.into()) });
            if !fits {
                self.steps = out;
                return;
            }
        }

        // Passive points
        if self.own() {
            self.tree_steps(&me, level, &mut now, &mut later);
        } else {
            self.upcoming(level, me.known == 0, &mut later);
        }
        out.append(&mut now);

        // Rewards where the character is standing
        let (here, act) = (self.here().map(|a| a.id.clone()), self.act());
        if let Some(area) = &here {
            for r in data.rewards.iter().filter(|r| r.area == *area && !self.has_reward(r)) {
                out.push(Step { tick: Some(r.id.clone()), ..step(format!("Here in {}: {}", r.zone, r.task), format!("Reward: {}.", r.reward)) });
            }
        }
        // The boss of this zone, or of the next one
        let boss = |b: &Boss, title: String| Step { go: Some(Section::Campaign), ..step(title, format!("{} {}", b.damage_line(|r| me.stats.get(&format!("{r}Resist")).copied()), b.avoid.join(" "))) };
        let bosses = Bosses::get();
        let area = self.here().filter(|a| !matches!(warnings::zone(level, a.level), Some(Zone::Below(_)))).map(|a| a.id.as_str());
        out.extend(area.and_then(|a| bosses.of(a)).map(|b| boss(b, format!("Boss here: {}", b.name))));
        let mut next_boss = area.and_then(|a| bosses.after(a)).map(|b| boss(b, format!("Boss in the next zone: {}", b.name)));
        // Where the route goes from here
        let route = Route::get();
        let entered = self.characters.get(&me.name).map_or(&[][..], |c| &c.zones);
        if let Some((_, leg)) = area.and_then(|a| route.leg(a, entered)).filter(|(_, l)| !l.task.is_empty()) {
            let key = leg.key();
            let optional = if leg.optional.is_empty() { String::new() } else { format!(" Optional: {}.", leg.optional.join(". ")) };
            let done = leg.until_reward && data.rewards.iter().filter(|r| r.area == leg.area).all(|r| self.has_reward(r));
            out.push(if self.ticked(&key).unwrap_or(done) {
                Step { route: true, ..step(capital(&leg.go), optional.trim_start().into()) }
            } else {
                Step { tick: Some(key), route: true, ..step(format!("Here in {}: {}", area_name(&leg.area), leg.task), format!("Then {}.{optional}", leg.go)) }
            });
            out.extend(next_boss.take());
        }
        // Ascendancy
        if level >= 22
            && let Some((n, id)) = self.build.ascendancy_nodes.iter().enumerate().find(|(_, i)| !self.has_ascendancy(**i))
        {
            let key = format!("a:{id}");
            let first = n == 0;
            let s = Step {
                about: Some(key.clone()),
                tick: Some(key),
                ..step(format!("Ascendancy: take {}", self.ascendancy_name(*id)), if first { "Earn them in the Trial of the Sekhemas in Act 2." } else { "For the two points from your next trial." }.into())
            };
            if first { out.push(s) } else { later.push(s) }
        }
        // Resistances
        let low = self.low_resistances(&me);
        if !low.is_empty() {
            out.push(step("Raise your resistances to 75%".into(), format!("At your last import: {}.", low.join(", "))));
        }
        // Gems
        if let Some((s, gem)) = self.gem_step(level) {
            out.push(s);
            self.next_gem = Some(gem);
        }
        out.append(&mut later);
        out.extend(next_boss);
        // Warnings, behind everything there is to do
        out.extend(self.zone_step(&me));
        out.extend(self.attribute_step(&me));
        // The rest of the campaign
        let after = self.after_campaign();
        if let Some(act) = act.or(after.then_some(ENDGAME)) {
            if let Some(r) = data.rewards.iter().find(|r| act != ENDGAME && r.act() == act && here.as_ref() != Some(&r.area) && !self.has_reward(r) && (!route.covers(act) || route.past(&r.area, entered))) {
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
        // What comes after it
        if after {
            let open = data.rewards.iter().filter(|r| r.act() == ENDGAME && here.as_ref() != Some(&r.area) && !self.has_reward(r));
            let third = data.rewards.iter().any(|r| r.kind == "asc3" && !self.has_reward(r));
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
        // Weapons
        if let (Some(g), [Some(a), Some(b)]) = (&self.build.guide, &self.saved.weapons) {
            let w = if a.physical_dps < b.physical_dps { a } else { b };
            if let Some(goal) = g.weapon_goals.iter().find(|x| **x > w.physical_dps) {
                out.push(step("Replace your weaker weapon".into(), format!("{} has {} physical DPS. Look for {goal} or more.", w.name, w.physical_dps)));
            }
        }
        self.steps = out;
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
        let sure = !me.missed && (self.saved.imports.contains_key(&self.build.class) || self.guessed.is_empty());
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

    fn gem_step(&self, level: u8) -> Option<(Step, (String, Option<String>))> {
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
            let next = row
                .supports(self.boss)
                .iter()
                .filter(|z| self.data.gem(z).is_some())
                .filter_map(|z| Some((z, self.data.version_at(z, level)?)))
                .take(if level < 45 { 3 } else { 5 })
                .find(|(z, _)| !self.has_gem(&row.skill, Some(z)) && !optional.contains(z));
            if let Some((z, v)) = next {
                let from = if v.tier > 0 {
                    format!("Cut from an Uncut Support Gem (Level {}) or higher.", v.tier)
                } else {
                    if self.modes.solo { "A lineage support, found as a drop." } else { "A lineage support, found as a drop or by trading." }.into()
                };
                let s = Step {
                    title: format!("Support {} with {}", row.skill, v.name),
                    detail: format!("{from} {}", why(z)).trim_end().into(),
                    tick: Some(gem_key(&row.skill, Some(z))),
                    about: Some(z.clone()),
                    ..Default::default()
                };
                return Some((s, (row.skill.clone(), Some(z.clone()))));
            }
        }
        None
    }
    /// Resistances that were not full when the character was saved, such as "Fire 40%", once its level needs them.
    fn low_resistances(&self, me: &Me) -> Vec<String> {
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
            Zone::Below(_) if self.reward_in(&a.id) => return None,
            Zone::Below(l) => ("This zone is far below your level", format!("Move on to zones of level {l} or higher.")),
        };
        Some(Step { title: title.into(), detail: format!("It is level {} and you are {}, so its monsters give you less experience. {end}", a.level, me.level), ..Default::default() })
    }
    /// Says which attributes the next gem or item needs. Only a saved character has them.
    fn attribute_step(&self, me: &Me) -> Option<Step> {
        let import = self.saved.imports.get(&self.build.class)?;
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
        let import = self.saved.imports.get(&self.build.class)?;
        let m = warnings::lacks(import, &self.me.as_ref()?.have, base, self.data)?;
        let list: Vec<String> = m.short.iter().map(|s| format!("{} {}", s.2, s.0)).collect();
        Some(format!("You had only {} in your Path of Building save from {}.", list.join(" and "), day(&m.at)))
    }
    pub fn ascendancy_name(&self, id: u32) -> String {
        let note = self.build.guide.as_ref().and_then(|g| g.ascendancy_notes.get(&id)).and_then(|n| n.name.clone());
        note.or_else(|| Some(self.data.ascendancy_node(id)?.name.clone())).unwrap_or_default()
    }
    pub fn gem_rows(&self) -> &[GemRow] {
        &self.build.gems
    }
}

/// Points left to spend, or `None` when the log does not say enough.
/// One point pays for a node in each weapon set, so only the set with more nodes counts.
fn unspent(build: &Build, data: &GameData, have: &HashSet<u32>, known: usize, level: u8, c: &Character) -> Option<i32> {
    let of = |set| have.iter().filter(|i| build.route.get(i).is_some_and(|r| r.0 == set)).count() as i32;
    let (one, two) = (of(Set::One), of(Set::Two));
    // The log does not name the set a point went in, so off the route it could be either kind.
    let off = have.iter().any(|i| data.node(*i).is_some() && *i != build.start(data) && !build.route.contains_key(i));
    if one.max(two) > c.set_points || (off && c.set_points > 0) {
        return None;
    }
    let spent = known as i32 - one - two + one.max(two);
    Some(level as i32 - 1 + c.quest_points + c.set_points - spent).filter(|f| *f >= 0)
}

/// `a, b and c`
fn listed(all: &[String]) -> String {
    match all {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => all.concat(),
    }
}

/// How a gem is remembered when it is ticked by hand.
pub fn gem_key(skill: &str, support: Option<&str>) -> String {
    match support {
        Some(s) => format!("g:{skill}/{s}"),
        None => format!("g:{skill}"),
    }
}
/// `2026/12/20 10:00:00` as `December 20`.
fn day(at: &str) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let mut p = at.split(['/', ' ']).skip(1).map_while(|n| n.parse::<usize>().ok());
    match (p.next().and_then(|m| MONTHS.get(m.wrapping_sub(1))), p.next()) {
        (Some(m), Some(d)) => format!("{m} {d}"),
        _ => at.to_owned(),
    }
}
pub fn first_sentence(t: &str) -> &str {
    t.find(". ").map_or(t, |i| &t[..=i])
}
