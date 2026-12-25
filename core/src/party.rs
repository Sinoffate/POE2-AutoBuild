//! What the linked apps of a party tell each other, and what is known about the others. Nothing here connects to anything or
//! touches a file. `docs/PARTY-SECURITY.md` has the reasons.
//!
//! A state comes from a stranger's computer, so it is refused unless this app could have written it. Who sent it is known
//! from the key that opened it and never read from the state, so that nobody can speak for somebody else.
//!
//! Only what is in [`Shared`] is ever sent. That is never a character's or a build's name, a note, a setting, a path or
//! anything from the chat. The name that a player chose for the party is the only free text. Everything else is a number, or
//! an id or a name from the game that is looked up here again, so nobody can put words of their own in somebody's app.

use crate::build::plain;
use crate::data::GameData;
use crate::history::known_area;
use crate::log::is_map;
use crate::loot::{self, Kind, Want, wants};
use crate::route::{Route, capital};
use crate::tracker::{Step, Tracker};
use serde::{Deserialize, Serialize};

/// The largest state, in bytes. The part that connects adds a counter and the time, which together stay below 8 KiB. The list of
/// members goes along with room of its own.
pub const MOST_BYTES: usize = 7684;
/// The most people in a party, with the player. The game has the same limit.
pub const MOST_PEOPLE: usize = 6;
/// How many colours there are. A state has the number of one, so nobody can bring a colour that cannot be read.
pub const COLOURS: u8 = loot::COLOURS.len() as u8;
/// The most characters in the name that a player chooses for the party.
pub const NAME: usize = 24;
/// The most bytes in the id of a zone, and in another id or a name from the game.
const ZONE: usize = 64;
const ID: usize = 80;
/// The most items that somebody needs, and names that one of them can have.
const NEEDS: usize = 60;
const NAMES: usize = 8;
/// The shortest time between two states of this app, the longest while it is open, and how old one can be for its sender to
/// count as online. All times are in milliseconds since 1970.
pub const PAUSE: u64 = 2_000;
pub const AGAIN: u64 = 60_000;
pub const ONLINE: u64 = 90_000;

const APP: &str = "POE2 AutoBuild party";
/// Goes up when an older app could no longer read a state rightly, also when one of the limits above goes up.
/// Something new that an older app can do without only needs a field of its own.
const FORMAT: u64 = 1;

/// Why a state was not used. What was known about the member before stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// It is not from this app, is broken, or has something in it that this app never sends.
    Damaged,
    /// It is from a newer version of the app, with a format that this one does not know.
    Newer,
    Older,
    /// They are not on the party's list of members.
    Stranger,
}
impl Refused {
    pub fn says(self) -> &'static str {
        match self {
            Refused::Damaged => "What their app sent could not be read.",
            Refused::Newer => "Their app is newer than yours. Update yours to play together.",
            Refused::Older => "Their app is older than yours. They have to update it to play together.",
            Refused::Stranger => "They are not in the party.",
        }
    }
}

/// Something to do next, as an id from the game's data. The one who reads it makes the sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Passive(u32),
    Ascendancy(u32),
    Gem(String),
    /// A permanent reward of the campaign.
    Reward(String),
    /// What the route needs in a zone.
    Task(String),
}
impl Next {
    /// None for a step that has no id, such as to raise the resistances.
    fn of(s: &Step, data: &GameData, level: u8) -> Option<Self> {
        let tick = s.tick.as_deref().unwrap_or_default();
        if let Some(id) = tick.strip_prefix("a:") {
            return Some(Next::Ascendancy(id.parse().ok()?));
        }
        if let Some(gem) = &s.about {
            // A build names the last version of a support, and the player needs the one that drops now.
            return Some(Next::Gem(data.version_at(gem, level)?.name));
        }
        if tick.starts_with("w:") {
            return Some(Next::Task(tick.to_owned()));
        }
        if data.rewards.iter().any(|r| r.id == tick) {
            return Some(Next::Reward(tick.to_owned()));
        }
        // A step to refund points has a node too, but not one to take.
        let node = data.node(s.node?)?;
        (!s.ids.is_empty() || s.title == format!("Head for {}", node.name)).then_some(Next::Passive(node.id))
    }
    fn sent(&self) -> Id {
        let (kind, id) = match self {
            Next::Passive(n) => ("passive", n.to_string()),
            Next::Ascendancy(n) => ("ascendancy", n.to_string()),
            Next::Gem(n) => ("gem", n.clone()),
            Next::Reward(n) => ("reward", n.clone()),
            Next::Task(n) => ("task", n.clone()),
        };
        Id { kind: kind.into(), id }
    }
    /// None when this version does not know it.
    fn read(i: Id) -> Option<Self> {
        let next = match i.kind.as_str() {
            "passive" => Next::Passive(i.id.parse().ok()?),
            "ascendancy" => Next::Ascendancy(i.id.parse().ok()?),
            "gem" => Next::Gem(i.id),
            "reward" => Next::Reward(i.id),
            "task" => Next::Task(i.id),
            _ => return None,
        };
        next.says().is_some().then_some(next)
    }
    /// Such as "Take Coursing Energy", from our own data.
    pub fn says(&self) -> Option<String> {
        let data = GameData::get();
        Some(match self {
            Next::Passive(n) => format!("Take {}", data.node(*n)?.name),
            Next::Ascendancy(n) => format!("Ascendancy: take {}", data.ascendancy_node(*n)?.name),
            Next::Gem(n) => format!("Get {}", data.gem(n)?.name),
            Next::Reward(id) => {
                let r = data.rewards.iter().find(|r| r.id == *id)?;
                format!("{}: {}", r.zone, r.task)
            }
            Next::Task(key) => {
                let leg = Route::get().0.iter().flat_map(|a| &a.legs).find(|l| !l.task.is_empty() && l.key() == *key)?;
                format!("{}: {}", known_area(&leg.area)?, capital(&leg.task))
            }
        })
    }
}

/// Everything that one member tells the others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shared {
    /// The name they chose for the party.
    pub name: String,
    pub colour: u8,
    /// None until the app knows the character.
    pub level: Option<u8>,
    /// The game's id of the zone they are in. `place` has its name.
    pub zone: Option<String>,
    pub next: Option<Next>,
    pub needs: Vec<Want>,
    /// How many things in it this version does not know, which are left out. Never sent.
    pub unknown: usize,
}

#[derive(Serialize, Deserialize)]
struct Head {
    app: String,
    format: u64,
}
#[derive(Serialize, Deserialize)]
struct Wire {
    #[serde(flatten)]
    head: Head,
    member: Sent,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Sent {
    name: String,
    colour: u8,
    level: Option<u8>,
    zone: Option<String>,
    next: Option<Id>,
    needs: Vec<Need>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Id {
    kind: String,
    id: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Need {
    kind: String,
    names: Vec<String>,
    gem_level: Option<u8>,
    /// The uniques on this base that will do. Older apps neither send nor read it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    uniques: Vec<String>,
}

const KINDS: [(Kind, &str); 4] = [(Kind::Unique, "unique"), (Kind::Gem, "gem"), (Kind::Rune, "rune"), (Kind::Base, "base")];

/// Whether an id or a name from the game is on one line, not too long and without marks that do not show.
fn clean(id: &str) -> bool {
    id.len() <= ID && plain(id, ID).as_deref() == Some(id)
}
/// Whether this can be the name of a member: on one line, not too long and without marks that do not show.
pub fn is_name(name: &str) -> bool {
    name.len() <= 4 * NAME && plain(name, NAME).as_deref() == Some(name)
}
fn is_zone(id: &str) -> bool {
    (1..=ZONE).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// What a zone is called. Maps are not in our data, and what else somebody could send is not shown.
fn place(id: &str) -> Option<&'static str> {
    known_area(id).or_else(|| is_map(id).then_some("A map"))
}

impl Shared {
    /// The name of the zone they are in, from our own data.
    pub fn place(&self) -> Option<&'static str> {
        place(self.zone.as_deref()?)
    }
    /// What to tell the others now. None while the player only looks at another level or another character, because what
    /// the app shows then is not about the one being played. What was sent before still holds.
    pub fn of(t: &Tracker, name: &str, colour: u8) -> Option<Self> {
        if t.browse.is_some() || t.chose_another() {
            return None;
        }
        let new = Shared { name: name.to_owned(), colour, ..Default::default() };
        let Some(me) = &t.me else { return Some(new) };
        let next = t.steps.iter().find_map(|s| Next::of(s, t.data, me.level));
        // A hideout or a floor of a trial has no name in our data. Sent anyway, it would look like something from a newer version.
        let zone = t.here().map(|a| a.id.clone()).filter(|z| place(z).is_some());
        Some(Shared { level: Some(me.level), zone, next, needs: wants(t), ..new })
    }
    fn sent(&self) -> Sent {
        let owned = |names: &[&str]| names.iter().take(NAMES).map(|n| (*n).to_owned()).collect();
        let need = |w: &Want| Need { kind: KINDS.iter().find(|k| k.0 == w.kind).map_or("", |k| k.1).to_owned(), names: owned(w.names()), gem_level: w.gem_level(), uniques: owned(w.uniques()) };
        Sent {
            name: plain(&self.name, NAME).unwrap_or_else(|| "Someone".into()),
            colour: self.colour % COLOURS,
            level: self.level,
            zone: self.zone.clone().filter(|z| is_zone(z)),
            next: self.next.as_ref().map(Next::sent),
            needs: self.needs.iter().take(NEEDS).map(need).collect(),
        }
    }
}
impl Sent {
    /// None when this app would not have sent it.
    fn read(self) -> Option<Shared> {
        let fits = is_name(&self.name)
            && self.colour < COLOURS
            && self.level.is_none_or(|l| (1..=100).contains(&l))
            && self.zone.as_deref().is_none_or(is_zone)
            && self.next.as_ref().is_none_or(|n| clean(&n.kind) && clean(&n.id))
            && self.needs.len() <= NEEDS
            && self.needs.iter().all(|n| clean(&n.kind) && (1..=NAMES).contains(&n.names.len()) && n.uniques.len() <= NAMES && n.names.iter().chain(&n.uniques).all(|n| clean(n)));
        if !fits {
            return None;
        }
        // Another version can know things that this one does not, so those are left out and the rest is used.
        let known = |n: Need| Some(Want::shared(KINDS.iter().find(|k| k.1 == n.kind)?.0, &n.names, n.gem_level)?.for_uniques(&n.uniques));
        let sent = self.needs.len() + usize::from(self.zone.is_some()) + usize::from(self.next.is_some());
        let (zone, next) = (self.zone.filter(|z| place(z).is_some()), self.next.and_then(Next::read));
        let needs: Vec<Want> = self.needs.into_iter().filter_map(known).collect();
        let unknown = sent - needs.len() - usize::from(zone.is_some()) - usize::from(next.is_some());
        Some(Shared { name: self.name, colour: self.colour, level: self.level, zone, next, needs, unknown })
    }
}

/// The bytes to send. When it is too much, the needed items at the end are left out.
fn write(said: &Sent) -> Vec<u8> {
    let mut wire = Wire { head: Head { app: APP.into(), format: FORMAT }, member: said.clone() };
    loop {
        let bytes = serde_json::to_vec(&wire).expect("only texts and numbers");
        if bytes.len() <= MOST_BYTES || wire.member.needs.pop().is_none() {
            return bytes;
        }
    }
}
/// Reads what somebody sent, or says why it cannot be used.
pub fn read(bytes: &[u8]) -> Result<Shared, Refused> {
    if bytes.len() > MOST_BYTES {
        return Err(Refused::Damaged);
    }
    // The rest can look different in another format, so the number comes first.
    let head: Head = serde_json::from_slice(bytes).map_err(|_| Refused::Damaged)?;
    if head.app != APP {
        return Err(Refused::Damaged);
    }
    match head.format {
        FORMAT => {}
        f if f > FORMAT => return Err(Refused::Newer),
        _ => return Err(Refused::Older),
    }
    let wire: Wire = serde_json::from_slice(bytes).map_err(|_| Refused::Damaged)?;
    wire.member.read().ok_or(Refused::Damaged)
}

/// The public key of a member's app, which it made for this party.
pub type Key = [u8; 32];

/// Another member of the party.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub key: Key,
    /// The last thing they said. None until their app has been open since this one joined. The name is the first one they had,
    /// and the name and the colour can differ from what they sent, so that no two members have the same.
    pub said: Option<Shared>,
    /// The player does not want to see them, and their needs stay out of the filter.
    pub muted: bool,
    /// The colour they asked for.
    asked: u8,
    /// When they said it, by their own clock. 0 when they never did.
    at: u64,
}
impl Member {
    /// How old the last thing they said is, in milliseconds. A time in the future counts as now.
    pub fn age(&self, now: u64) -> u64 {
        now.saturating_sub(self.at)
    }
    pub fn is_online(&self, now: u64) -> bool {
        self.at > 0 && self.age(now) < ONLINE
    }
}

/// The party as this app knows it. It lasts until the player leaves it, so it can be saved.
///
/// Who is a member comes from the list that the party's owner signs. The part that connects checks that list and the keys.
#[derive(Clone, Debug, PartialEq)]
pub struct Party {
    name: String,
    colour: u8,
    members: Vec<Member>,
    /// What this app said last, and when.
    told: Option<(Sent, u64)>,
}
impl Party {
    /// `name` and `colour` are the player's own, which nobody else gets here. The name stays the same in this party.
    /// None when there is nothing left of the name.
    pub fn new(name: &str, colour: u8) -> Option<Self> {
        Some(Party { name: plain(name, NAME)?, colour: colour % COLOURS, members: vec![], told: None })
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn colour(&self) -> u8 {
        self.colour
    }
    /// The others, in the order of the list.
    pub fn members(&self) -> &[Member] {
        &self.members
    }
    /// Whose needs to mark in the loot filter, and in which colour.
    pub fn for_filter(&self) -> Vec<loot::Member> {
        let shown = self.members.iter().filter(|m| !m.muted).filter_map(|m| m.said.as_ref());
        shown.map(|s| loot::Member { name: s.name.clone(), colour: s.colour.into(), wants: s.needs.clone() }).collect()
    }
    /// Takes over the owner's list, without the player's own key. Whoever is no longer on it is forgotten at once.
    pub fn list(&mut self, keys: &[Key]) {
        let mut before = std::mem::take(&mut self.members);
        for &key in keys {
            if self.members.len() + 1 >= MOST_PEOPLE || self.members.iter().any(|m| m.key == key) {
                continue;
            }
            let known = before.iter().position(|m| m.key == key).map(|i| before.swap_remove(i));
            self.members.push(known.unwrap_or(Member { key, said: None, muted: false, asked: 0, at: 0 }));
        }
    }
    /// Takes in a state that `from` made at the time `at`, by their clock. It is newer than what came from them before, which the
    /// part that connects makes sure of. What was known stays when it is refused.
    pub fn receive(&mut self, from: Key, bytes: &[u8], at: u64, now: u64) -> Result<(), Refused> {
        let i = self.members.iter().position(|m| m.key == from).ok_or(Refused::Stranger)?;
        let mut said = read(bytes)?;
        let (asked, m) = (said.colour, &self.members[i]);
        // The name is fixed, and whoever did not ask for another colour keeps the one they have.
        said.name = m.said.as_ref().map_or_else(|| self.free_name(&said.name), |s| s.name.clone());
        said.colour = m.said.as_ref().filter(|_| m.asked == asked).map_or_else(|| self.free_colour(asked, from), |s| s.colour);
        let m = &mut self.members[i];
        // A time in the future counts as now, or they would look online for as long as they like.
        (m.asked, m.at, m.said) = (asked, at.min(now), Some(said));
        Ok(())
    }
    /// Hides a member from this player alone, or shows them again.
    pub fn mute(&mut self, key: Key, on: bool) {
        if let Some(m) = self.members.iter_mut().find(|m| m.key == key) {
            m.muted = on;
        }
    }
    /// What to send now. None so soon after the last time that the app has to ask again a little later, and also when nothing
    /// changed. The same goes out again once a minute, so that the others can tell that this app is still open.
    pub fn tell(&mut self, t: &Tracker, now: u64) -> Option<Vec<u8>> {
        // A clock that was set back does not keep the app quiet.
        let within = |time: u64| self.told.as_ref().is_some_and(|l| (l.1..l.1.saturating_add(time)).contains(&now));
        if within(PAUSE) {
            return None;
        }
        let last = self.told.as_ref().map(|l| &l.0);
        // While the player only looks around, the last one still holds.
        let new = Shared::of(t, &self.name, self.colour).map(|s| s.sent()).or_else(|| last.cloned())?;
        if last == Some(&new) && within(AGAIN) {
            return None;
        }
        self.told = Some((new, now));
        self.told()
    }
    /// What was sent last, for somebody who joined since.
    pub fn told(&self) -> Option<Vec<u8>> {
        self.told.as_ref().map(|(s, _)| write(s))
    }

    /// The name, with a number behind it when somebody else has it.
    fn free_name(&self, name: &str) -> String {
        let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
        let taken = |n: &str| same(&self.name, n) || self.members.iter().filter_map(|m| m.said.as_ref()).any(|s| same(&s.name, n));
        (1..).map(|n| if n == 1 { name.to_owned() } else { format!("{name} {n}") }).find(|n| !taken(n)).expect("there are few others")
    }
    /// The colour, or the next one that nobody has.
    fn free_colour(&self, asked: u8, key: Key) -> u8 {
        let others = || self.members.iter().filter(|m| m.key != key).filter_map(|m| m.said.as_ref());
        let taken = |c: &u8| self.colour == *c || others().any(|s| s.colour == *c);
        (0..COLOURS).map(|n| (asked + n) % COLOURS).find(|c| !taken(c)).unwrap_or(asked)
    }

    /// The party as it is saved. It belongs in the party's own file and never in a backup or a report.
    pub fn save(&self) -> Saved {
        let one = |m: &Member| Known { key: m.key, said: m.said.as_ref().map(Shared::sent), shown_as: m.said.as_ref().map(|s| s.name.clone()), muted: m.muted, asked: m.asked, at: m.at };
        Saved { name: self.name.clone(), colour: self.colour, members: self.members.iter().map(one).collect(), told: self.told.clone() }
    }
    /// None when the file is damaged.
    pub fn open(s: Saved) -> Option<Self> {
        let mut p = Party::new(&s.name, s.colour)?;
        for k in s.members.into_iter().take(MOST_PEOPLE - 1) {
            let mut said = k.said.and_then(Sent::read);
            if let (Some(s), Some(name)) = (&mut said, k.shown_as) {
                s.name = name;
            }
            p.members.push(Member { key: k.key, said, muted: k.muted, asked: k.asked, at: k.at });
        }
        p.told = s.told;
        Some(p)
    }
}

/// A [`Party`] in a file.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Saved {
    name: String,
    colour: u8,
    members: Vec<Known>,
    told: Option<(Sent, u64)>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Known {
    key: Key,
    said: Option<Sent>,
    /// The name with the number that was put behind it, which can make it longer than a name that is sent.
    shown_as: Option<String>,
    muted: bool,
    asked: u8,
    at: u64,
}
