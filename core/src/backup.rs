//! A backup: one file with the person's settings, builds, ticked steps and worn items, to keep or to move to another computer.
//!
//! It never has what the log said, or a path in it. A file that is loaded can come from anyone, so
//! everything in it is checked, and what the app can work out itself is worked out again.

use crate::build::{Build, Credit, plain};
use crate::data::{GameData, NodeKind};
use crate::gear::{Gear, Worn};
use crate::over_time::OverTime;
use crate::own_copy::{self, Copies};
use crate::own_notes::OwnNotes;
use crate::roster::Roster;
use crate::rotation::{self, Fight};
use crate::sources;
use crate::text::listed;
use crate::tracker::{Choice, Modes, Saved};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// The largest file, in bytes. A build takes about 20,000.
pub const MOST: u64 = 8 << 20;
/// The largest of the app's own copy of what was there before. It has more room, so that whatever could be loaded,
/// and some builds added after that, can be put aside again.
pub const MOST_KEPT: u64 = 2 * MOST;
const APP: &str = "POE2 AutoBuild backup";
/// Goes up when an older app could no longer read the file rightly.
const FORMAT: u64 = 1;
/// The most characters in a text, and entries in a list. Notes and copied items are the longest texts.
const TEXT: usize = 8000;
const LIST: usize = 5000;
const NAME: usize = 100;

const NOT_ONE: &str = "That is not a backup from this app.";
const DAMAGED: &str = "This backup is damaged, so nothing was changed.";

/// The settings that make sense on another computer too. The monitor, the window and every path stay behind.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Portable {
    pub tree_key: Option<u8>,
    pub overlay: bool,
    pub card_place: u8,
    pub card_stays: bool,
    pub race: bool,
    pub zoom: Option<f32>,
    pub contrast: bool,
    pub clear: bool,
    pub no_bars: bool,
    pub league: String,
    pub no_compare: bool,
    pub controller: bool,
    pub worth_key: Option<u8>,
    pub modes: Modes,
}

pub type Ticks = HashMap<String, HashMap<String, bool>>;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Backup {
    app: String,
    format: u64,
    /// The app's version that made it, and when, in seconds since 1970.
    pub version: String,
    pub at: i64,
    pub settings: Portable,
    pub builds: Vec<Build>,
    /// The build that was followed.
    pub build: String,
    pub ticks: Ticks,
    /// The gem and item sets that were chosen by hand, by build.
    #[serde(default)]
    pub sets: HashMap<String, Choice>,
    pub worn: Worn,
    /// The player's own notes. Nothing in a file from before there were any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<OwnNotes>,
    /// The build of each character, and the groups. Nothing in a file from before there were any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roster: Option<Roster>,
    /// What the player set about how a build is played, by build. Nothing in a file from before it was in one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotations: Option<HashMap<String, rotation::Choice>>,
    /// What the player's own copies of builds were made from, and what they changed. Nothing in a file from before there were any.
    #[serde(default, skip_serializing_if = "Copies::is_empty")]
    pub copies: Copies,
    /// The numbers of each save in Path of Building. Nothing in a file from before there were any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over_time: Option<OverTime>,
}

impl Backup {
    /// `build` is the followed one, which can be the sample.
    pub fn new(version: &str, at: i64, settings: Portable, saved: &Saved, build: String, worn: Worn) -> Self {
        let (builds, ticks, sets) = (saved.builds.clone(), saved.ticks.clone(), saved.sets.clone());
        Backup {
            app: APP.into(),
            format: FORMAT,
            version: version.into(),
            at,
            settings,
            builds,
            build,
            ticks,
            sets,
            worn,
            notes: None,
            roster: Some(saved.roster.clone()),
            rotations: None,
            copies: saved.copies.clone(),
            over_time: None,
        }
    }
    /// The file. Fails when it could not be loaded again.
    pub fn write(&self, most: u64) -> Result<Vec<u8>, String> {
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > most {
            return Err("There is too much for one file. Remove builds you no longer need.".into());
        }
        Self::open(&bytes, most).map_err(|_| "What the app has saved is damaged.")?;
        Ok(bytes)
    }
    fn open(bytes: &[u8], most: u64) -> Result<Self, String> {
        if bytes.len() as u64 > most {
            return Err(NOT_ONE.into());
        }
        let all: Value = serde_json::from_slice(bytes).map_err(|_| if bytes.starts_with(b"{\"app\":\"POE2 AutoBuild backup") { DAMAGED } else { NOT_ONE })?;
        if all["app"] != APP {
            return Err(NOT_ONE.into());
        }
        match all["format"].as_u64() {
            Some(FORMAT) => {}
            Some(f) if f > FORMAT => return Err("This backup is from a newer version of the app. Update the app first, then load it again.".into()),
            _ => return Err(DAMAGED.into()),
        }
        if !small(&all) {
            return Err(DAMAGED.into());
        }
        serde_json::from_value(all).map_err(|_| DAMAGED.into())
    }
    /// Reads a file that can be from anyone. Also gives back how many builds were left out, because they do not fit
    /// the game's passive tree as this app knows it.
    pub fn read(bytes: &[u8], most: u64, data: &GameData) -> Result<(Self, usize), String> {
        let mut b = Self::open(bytes, most)?;
        // An added build cannot take the place of the sample.
        let (before, mut ids) = (b.builds.len(), HashSet::from([Build::sample().id]));
        b.builds = std::mem::take(&mut b.builds).into_iter().filter_map(|b| fit(b, data)).filter(|b| ids.insert(b.id.clone())).collect();
        b.copies = std::mem::take(&mut b.copies).into_iter().filter_map(|(id, c)| Some((id, c.checked(|b| fit(b, data))?))).collect();
        own_copy::remake(&mut b.copies, &mut b.builds, data);
        for slots in b.worn.0.values_mut() {
            // From the text the game copied, as when it was marked as worn.
            slots.retain(|_, (_, g)| match Gear::copied(&g.text) {
                Some(new) => {
                    *g = new;
                    true
                }
                None => false,
            });
        }
        b.worn.0.retain(|_, slots| !slots.is_empty());
        b.version = b.version.chars().filter(|c| c.is_ascii_graphic()).take(20).collect();
        b.settings.league = plain(&b.settings.league, 80).unwrap_or_default();
        b.notes = b.notes.map(OwnNotes::checked);
        b.roster = b.roster.map(Roster::checked);
        b.over_time = b.over_time.map(OverTime::checked);
        b.sets.retain(|id, _| ids.contains(id));
        b.rotations = b.rotations.map(|all| all.into_iter().filter(|(id, _)| ids.contains(id)).map(|(id, c)| (id, c.checked())).collect());
        let left_out = before - b.builds.len();
        // Items can take more room now than in the file. What could not be put aside again would stay for good.
        b.write(most).map_err(|_| "There is too much in this backup, so nothing was changed.")?;
        Ok((b, left_out))
    }
    /// What is in it, such as "2 added builds, ticked steps of 1 character and 5 worn items".
    pub fn says(&self) -> String {
        let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        let worn = self.worn.0.values().map(|s| s.len()).sum();
        let ticks = self.ticks.values().filter(|t| !t.is_empty()).count();
        let mut all = vec![count(self.builds.len(), "added build"), format!("ticked steps of {}", count(ticks, "character")), count(worn, "worn item")];
        let (notes, groups) = (self.notes.as_ref().map_or(0, |n| n.all().len()), self.roster.as_ref().map_or(0, |r| r.groups.len()));
        all.extend([(notes, "note"), (groups, "group")].into_iter().filter(|n| n.0 > 0).map(|(n, one)| count(n, one)));
        listed(&all)
    }
}

/// Whether every text and list in it is of a size this app could have written.
fn small(v: &Value) -> bool {
    let text = |t: &str| t.len() <= TEXT || t.chars().count() <= TEXT;
    match v {
        Value::String(s) => text(s),
        Value::Array(a) => a.len() <= LIST && a.iter().all(small),
        Value::Object(o) => o.len() <= LIST && o.iter().all(|(k, v)| k.len() <= 4 * NAME && small(v)),
        _ => true,
    }
}

/// The build as it could have come from a shared one, or nothing if it cannot be followed.
fn fit(mut b: Build, data: &GameData) -> Option<Build> {
    let class = data.classes.iter().any(|c| c.name == b.class);
    let start = b.starts_at.is_none_or(|s| data.classes.iter().any(|c| c.start == s));
    // Nodes that the present tree does not have stay, as in a saved build: the next tree may have them again.
    let known: Vec<_> = b.route.keys().filter_map(|i| data.node(*i)).collect();
    let route = !known.is_empty() && known.iter().all(|n| n.kind != NodeKind::Start) && b.route.values().all(|r| (1..=100).contains(&r.1));
    let own = !b.id.is_empty();
    if !(class && start && route && own) {
        return None;
    }
    b.name = plain(&b.name, NAME).unwrap_or_default();
    b.limit();
    if let Some(c) = &mut b.check {
        c.limit();
    }
    // Otherwise it could name any site as the one that listed it.
    if !sources::is_directory(&b.found_on) {
        b.found_on.clear();
    }
    b.fight = b.fight.map(Fight::checked);
    // Only the sample has these.
    b.guide = None;
    b.item_sets.iter_mut().flatten().chain(&mut b.items).chain(b.jewels.iter_mut().flat_map(|j| j.values_mut())).for_each(|i| i.search = None);
    // Links open in the browser, so they may only lead to where builds come from.
    b.url = b.url.and_then(|u| sources::resolve(&u)).map(|l| l.url);
    b.credit = b.credit.and_then(|c| {
        let page = |u: Option<String>| u.filter(|u| sources::known_page(u));
        Some(Credit { author: Credit::name(&c.author)?, page: page(c.page), guide: page(c.guide) })
    });
    Some(b)
}
