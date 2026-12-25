//! Follows a character against a build and decides what to do next.
//! The guide window and the overlay both read this one object, so they can never disagree.

mod builds;
mod me;
mod saves;
mod steps;
mod trials;

use crate::build::{Build, GemRow};
use crate::character::Characters;
use crate::data::{GameData, GemKind, Node, Reward, act_of, family, rank, sockets_at};
use crate::history::{self, Race, Run};
use crate::log::{Area, Event, Log, Read, Stamp, is_map};
use crate::over_time::{OverTime, Shared};
use crate::own_copy::Copies;
use crate::pob::{Import, Weapon};
use crate::roster::Roster;
use crate::text::listed;
use crate::warnings;
pub use saves::{Fitting, Owned};
use serde::{Deserialize, Serialize};
use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};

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
    /// The newest of those that belongs to each character, by name.
    pub owned: HashMap<String, Owned>,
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
    /// What the player's own copies of builds were made from, and the changes in them. In a file of its own for the same reason.
    #[serde(skip)]
    pub copies: Copies,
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
pub(crate) const ENDGAME_TOWN: &str = "G_Endgame_Town";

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
    Gear,
    Jewels,
    Ready,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub title: String,
    pub detail: String,
    /// Why a passive node cannot be taken yet, such as "With your next point". Empty when there is a point for it.
    pub when: &'static str,
    /// Where a small node or a jewel socket is, as seen from a named one.
    pub place: String,
    /// The stats that a jewel should have. With them, what else there is to know is in `note`. All of it is in `detail` too.
    pub stats: Vec<String>,
    pub note: String,
    /// It asks for one particular item, which can take long to find.
    pub special: bool,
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

type Raced = ((String, u8, usize), Option<Race>);

pub struct Tracker {
    pub data: &'static GameData,
    pub saved: Saved,
    pub modes: Modes,
    /// Characters are called by their class on screen. See [`Tracker::shown`].
    pub hide_names: bool,
    pub log: Log,
    /// The log has been read to its end.
    pub live: bool,
    pub characters: Characters,
    /// Only worked out when something asks for it, because it goes through the whole log.
    runs: OnceCell<Vec<Run>>,
    /// How many events that is made of, and the last one, so that it is only worked out again when there are new ones.
    runs_of: (usize, Option<Event>),
    /// The race, and what it was worked out for: the character, its level, and how many areas it has been to.
    race: RefCell<Option<Raced>>,
    pub me: Option<Me>,
    /// Who the newest save of each class could belong to.
    pub fitting: Vec<Fitting>,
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
    /// The numbers of each save in Path of Building, and whether they changed since they were kept on disk.
    pub over_time: OverTime,
    pub over_time_changed: bool,
    pub(crate) shared: Shared,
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
            hide_names: false,
            log,
            live: false,
            characters: Characters::default(),
            runs: OnceCell::new(),
            runs_of: Default::default(),
            race: RefCell::default(),
            me: None,
            fitting: vec![],
            guessed: HashSet::new(),
            steps: vec![],
            next_path: vec![],
            next_ids: HashSet::new(),
            next_gem: None,
            browse: None,
            boss: false,
            over_time: OverTime::default(),
            over_time_changed: false,
            shared: Shared::default(),
            using: build.open_sets(),
            build,
            sample,
        };
        t.tidy_copies();
        t.refresh();
        t
    }

    // ---- input ----
    /// Forgets what the log said, for a different one.
    pub fn reset_log(&mut self) {
        self.race.take();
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
            self.race.take();
            self.characters.start_over();
        }
        let zone = r.events.iter().any(|e| matches!(e, Event::Area { .. }));
        let took = r.events.iter().rev().find_map(|e| if let Event::Take { key, .. } = e { Some(self.data.by_key(key)) } else { None }).flatten();
        let quiet = r.events.is_empty() && !r.whole;
        let others = if r.whole { vec![] } else { self.others(&r.events) };
        let deaths = if self.live { self.deaths(&r.events) } else { vec![] };
        self.log.read(r);
        if !quiet {
            self.refresh();
        }
        // Somebody else was played in between, also when it is the one from before again by now.
        if others.iter().any(|n| self.characters.get(n).is_some()) {
            (self.saved.chosen, self.saved.picked_for) = (None, None);
            self.refresh();
        }
        if !self.live {
            return News::default();
        }
        // Party members die too.
        let died = self.me.as_ref().and_then(|me| Some(self.lacking(me, deaths.iter().rfind(|d| d.0 == me.name)?.1.as_ref())));
        News { took, zone, died }
    }
    /// Who levelled up in these new lines besides the one that was played when a character or a build was chosen by hand.
    fn others(&self, new: &[Event]) -> Vec<String> {
        let Some(played) = self.saved.picked_for.as_ref().or(self.saved.chosen.as_ref().map(|c| &c.1)) else { return vec![] };
        new.iter().filter_map(|e| if let Event::Level { name, .. } = e { Some(name) } else { None }).filter(|n| played.as_ref() != Some(n)).cloned().collect()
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
        let import = self.save();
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
    /// Forgets the characters from the log, which one was chosen, which build each follows and whose each import is. Builds, groups, ticks and imports stay.
    pub fn forget(&mut self) {
        (self.saved.chosen, self.saved.picked_for) = (None, None);
        self.saved.roster.follows.clear();
        self.saved.owned.clear();
        self.reset_log();
        self.refresh();
    }
    /// Uses a saved Path of Building character if it is newer than the last one, or if an earlier version of the app read less of it.
    /// Returns whether it was used.
    pub fn import(&mut self, i: Import) -> bool {
        // The same save is only worth reading again when an earlier version left something out.
        let more = |old: &Import| old.for_maps.is_none() && i.for_maps.is_some() || old.owned.is_empty() && !i.owned.is_empty() || old.damage.is_none() && i.damage.is_some() || old.jewels.is_none() && i.jewels.is_some();
        if i.have.len() < 2 || self.saved.imports.get(&i.class).is_some_and(|old| old.at > i.at || old.at == i.at && old.origin == i.origin && !more(old)) {
            return false;
        }
        // It belongs to whom it did before, also when more was read of it.
        for o in self.saved.owned.values_mut().filter(|o| saves::same(&o.save, &i)) {
            o.save = i.clone();
        }
        self.take_point(&i);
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
        let mut all: Vec<&str> = log.chain(ticked).chain(self.saved.chosen.iter().map(|c| c.0.as_str())).chain(self.saved.owned.keys().map(String::as_str)).chain(grouped).chain(self.over_time.names()).collect();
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
    /// How far the character being played is ahead of the player's character before it, while it is in the campaign.
    /// This only changes in a new area, so the whole log is not gone through again for every line of it.
    pub fn race(&self) -> Option<Race> {
        self.here()?;
        let me = self.me.as_ref()?;
        let now = (me.name.clone(), me.level, self.characters.get(&me.name)?.zones.len());
        let mut kept = self.race.borrow_mut();
        if let Some((_, race)) = kept.as_ref().filter(|k| k.0 == now) {
            return race.clone();
        }
        // Levels that the log skipped are time that it does not have.
        let whole = |r: &Run| !self.log.missed(&r.name, None);
        let race = self.run().and_then(|(run, last)| run.race(last.filter(|l| whole(run) && whole(l))?));
        *kept = Some((now, race.clone()));
        race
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
    /// The supports that are in a skill as far as the app knows, from the last save and what was ticked by hand, and how many sockets
    /// it can have at this level. More if the save had more.
    fn supports_in(&self, row: &GemRow, level: u8) -> (Vec<String>, usize) {
        let group = self.me.as_ref().and_then(|m| m.gems.as_ref()).and_then(|g| g.iter().find(|g| g.contains(&row.skill)));
        let tick = |s: &str| self.ticked(&gem_key(&row.skill, Some(s)));
        let mut all: Vec<String> = group.into_iter().flatten().filter(|n| self.data.gem(n).is_some_and(|g| g.kind == GemKind::Support)).cloned().collect();
        let sockets = all.len().max(sockets_at(level));
        for s in row.supports(self.boss) {
            // What the guide allows in its place counts as the support itself, as in `has_gem`.
            let other = self.build.guide.as_ref().and_then(|g| g.alternatives.get(s));
            let there = all.iter().position(|n| family(n) == family(s) || other.is_some_and(|o| o.contains(n)));
            match (tick(s), there) {
                (Some(true), None) => all.push(s.clone()),
                (Some(false), Some(i)) => drop(all.remove(i)),
                _ => {}
            }
        }
        (all, sockets)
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
        // Only the few nodes that the character has or ticked. This runs after every line of the log, and there are hundreds of others.
        let ticks = self.saved.ticks.get(&self.who());
        let ticked: HashMap<u32, bool> = ticks.into_iter().flatten().filter_map(|(k, on)| Some((k.strip_prefix("a:")?.parse().ok()?, *on))).collect();
        let costs = |id: u32| self.data.ascendancy_node(id).is_some_and(|a| !a.is_start() && !a.is_free());
        let have = self.me.iter().flat_map(|m| &m.have).filter(|i| !ticked.contains_key(i));
        have.chain(ticked.iter().filter(|t| *t.1).map(|t| t.0)).filter(|i| costs(**i)).count()
    }
    /// Whether the log has seen the character in the town after the last act, or in a map.
    pub fn after_campaign(&self) -> bool {
        let Some(c) = self.me.as_ref().and_then(|me| self.characters.get(&me.name)) else { return false };
        self.here().is_some() && c.zones.iter().rev().any(|z| z == ENDGAME_TOWN || is_map(z))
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
        if let Some(p) = self.save() {
            t += &match &p.file {
                // Many people name the file after the character.
                Some(_) if self.hide_names => format!(" Starting point: a Path of Building save, {}.", p.at),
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
        self.give_saves();
        self.share_points(false);
        self.find_me();
        self.remember_new();
        self.use_sets();
        self.plan();
    }

    pub fn ascendancy_name(&self, id: u32) -> String {
        let note = self.build.guide.as_ref().and_then(|g| g.ascendancy_notes.get(&id)).and_then(|n| n.name.clone());
        note.or_else(|| Some(self.data.ascendancy_node(id)?.name.clone())).unwrap_or_default()
    }
    pub fn gem_rows(&self) -> &[GemRow] {
        &self.build.gems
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
pub(crate) fn day(at: &str) -> String {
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
