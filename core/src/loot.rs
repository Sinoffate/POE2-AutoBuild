//! A loot filter that highlights what the followed build needs, on top of the filter the player already uses.
//!
//! What it relies on, checked on December 23, 2026 for patch 1.0:
//! - The game takes the first block that fits an item (<https://www.pathofexile.com/item-filter/about>).
//! - `Import` brings in another filter from the same folder. The game knows it since 0.3.0
//!   (<https://www.pathofexile.com/forum/view-thread/3826682>, under User Interface Changes).
//! - Filters that a player follows on the website are in the folder `OnlineFilters`, under names without an ending. Nothing
//!   says that `Import` reaches them, so their text is copied instead.
//! - Uncut skill and spirit gems go by `GemLevel`. NeverSink's filter for 1.0 never asks that of uncut support gems, so this does not either.
//!
//! A block that names an item the game does not know can stop the whole filter from loading, so all names come from the game data.
//! There are only `Show` blocks: this never hides anything.
//!
//! The members of a party can be marked too. What they need comes from another computer, so only names that the game data has
//! get into a rule, and a member's name only into a comment.

use crate::data::GemKind;
use crate::items::{Base, ItemData};
use crate::kit::{is_kit, kit};
use crate::market::{Market, base_in};
use crate::planner::replace;
use crate::pob::Item;
use crate::search_text::{needed_gems, rune_families, rune_family};
use crate::tracker::Tracker;
use std::fmt::Write;
use std::io::{self, Read};
use std::path::Path;
use std::{fs, str};

/// The one file this app writes in the folder for filters.
pub const FILE: &str = "POE2 AutoBuild.filter";
/// How it begins. Only a file that begins like this is ever replaced.
const MARK: &str = "# Written by POE2 AutoBuild.";
/// Where the game keeps the filters that are followed on the website.
const ONLINE: &str = "OnlineFilters";
/// The largest filter that is read. NeverSink's have less than one megabyte.
const MAX_SIZE: u64 = 16 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Unique,
    Gem,
    Rune,
    Base,
}
/// One thing to highlight.
#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub kind: Kind,
    /// The game's names for it.
    names: Vec<&'static str>,
    /// The lowest level of an uncut gem that will do.
    gem_level: Option<u8>,
    /// Which uniques on this base will do. Empty when not all of them are known.
    uniques: Vec<&'static str>,
    /// What it is and what for, for people.
    pub text: String,
}

impl Want {
    pub fn names(&self) -> &[&'static str] {
        &self.names
    }
    pub fn gem_level(&self) -> Option<u8> {
        self.gem_level
    }
    pub fn uniques(&self) -> &[&'static str] {
        &self.uniques
    }
    /// The same with the uniques that another player's app sent. When one of them is not known here, none counts, because the
    /// item could be that one.
    pub fn for_uniques(mut self, names: &[String]) -> Want {
        let of = |n: &String| unique(n, self.names.first().filter(|_| self.kind == Kind::Unique)?);
        let known: Vec<_> = names.iter().take(MAX_NAMES).map(of).collect::<Option<_>>().unwrap_or_default();
        self.uniques = known.iter().enumerate().filter(|(i, n)| !known[..*i].contains(n)).map(|(_, n)| *n).collect();
        if !self.uniques.is_empty() {
            self.text = format!("{} (unique {})", self.uniques.join(" or "), self.names[0]);
        }
        self
    }
    /// One that another player sent. None when it is not one that [`wants`] could have made. The names
    /// and the text are this app's own.
    pub fn shared(kind: Kind, names: &[String], gem_level: Option<u8>) -> Option<Want> {
        let data = ItemData::get();
        let known = |n: &String| match kind {
            // Some bases are only there for a unique, and a few are not in the game at all.
            Kind::Base => data.base(n).filter(|b| drops(b) && !b.special).map(|b| b.name.as_str()),
            Kind::Unique => data.base(n).filter(|b| drops(b) && (!b.tags.iter().any(|t| t == "not_for_sale") || Market::get().uniques.iter().any(|u| u.base == b.name))).map(|b| b.name.as_str()),
            Kind::Rune => data.runes.iter().find(|r| r.name == *n).map(|r| r.name.as_str()),
            Kind::Gem => UNCUT.into_iter().find(|u| u == n),
        };
        let names: Vec<&'static str> = names.iter().take(MAX_NAMES + 1).map(known).collect::<Option<_>>()?;
        // Only runes have more than one name, for the strengths of the same one.
        let fits = match kind {
            Kind::Rune => names.iter().enumerate().all(|(i, n)| rune_family(n) == rune_family(names[0]) && !names[..i].contains(n)),
            _ => names.len() == 1,
        };
        let level = match gem_level {
            Some(l) => kind == Kind::Gem && names.first() != Some(&SUPPORT) && (1..=20).contains(&l),
            None => kind != Kind::Gem || names.first() == Some(&SUPPORT),
        };
        if names.is_empty() || names.len() > MAX_NAMES || !fits || !level {
            return None;
        }
        let text = match (kind, gem_level) {
            (Kind::Unique, _) => format!("Unique {}", names[0]),
            (Kind::Gem, Some(l)) => format!("{}, level {l} or higher", names[0]),
            (Kind::Gem, None) => format!("{SUPPORT} of any level"),
            (Kind::Rune | Kind::Base, _) => names.join(", "),
        };
        Some(Want { kind, names, gem_level, uniques: vec![], text })
    }
}
/// The name of a unique on this base. Grand Spectrum is on three.
fn unique(name: &str, base: &str) -> Option<&'static str> {
    Market::get().uniques.iter().find(|u| u.name == name && u.base == base).map(|u| u.name.as_str())
}
pub(crate) const SUPPORT: &str = "Uncut Support Gem";
const UNCUT: [&str; 3] = ["Uncut Skill Gem", "Uncut Spirit Gem", SUPPORT];
/// More than there are strengths of a rune.
pub(crate) const MAX_NAMES: usize = 8;

/// Someone in the player's party.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub name: String,
    /// Which of [`COLOURS`] is theirs.
    pub colour: usize,
    pub wants: Vec<Want>,
}
/// A colour for the name of an item and its border, and the closest one that the game has for its icon on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colour {
    pub rgb: [u8; 3],
    pub icon: &'static str,
}
/// One for each player in a full party. They were chosen to be as far apart as they can be, also for colour-blind players, from
/// each other and from the colour of the player's own items. NeverSink's filter for 1.0 uses all of the names for icons.
pub const COLOURS: [Colour; 6] = [
    Colour { rgb: [237, 169, 77], icon: "Orange" },
    Colour { rgb: [146, 103, 242], icon: "Purple" },
    Colour { rgb: [178, 253, 207], icon: "Green" },
    Colour { rgb: [228, 70, 76], icon: "Red" },
    Colour { rgb: [198, 112, 164], icon: "Pink" },
    Colour { rgb: [248, 230, 83], icon: "Yellow" },
];

/// Whether an item with this name can lie on the ground. Path of Building has names of its own, for a kind of item or for
/// something that a skill makes, and some are made from an item that dropped.
fn drops(b: &Base) -> bool {
    b.name != b.kind && !b.name.starts_with("Energy Blade") && !MADE.iter().any(|p| b.name.starts_with(p))
}
const MADE: [&str; 2] = ["Runemastered ", "Runeforged "];

/// The base that an item drops as. None when the game would not know it by its name.
pub(crate) fn base(i: &Item) -> Option<&'static Base> {
    let data = ItemData::get();
    let listed = || Market::get().uniques.iter().find(|u| i.unique && u.name == i.name).and_then(|u| data.base(&u.base));
    let b = data.base(&i.base).or_else(listed).or_else(|| base_in(&i.name))?;
    // These are made from an item that drops with the rest of the name.
    let b = MADE.iter().find_map(|p| b.name.strip_prefix(p)).map_or(Some(b), |n| data.base(n))?;
    Some(b).filter(|b| drops(b))
}
/// The strongest base of the same kind that drops and can be worn at a level.
fn stand_in(b: &Base, level: u8) -> Option<&'static Base> {
    let same = |x: &&Base| !x.special && drops(x) && (&x.kind, &x.sub_kind) == (&b.kind, &b.sub_kind) && x.level <= level;
    ItemData::get().bases.iter().filter(same).max_by_key(|x| x.level)
}

/// What the build needs now, for the level and the sets in use.
pub fn wants(t: &Tracker) -> Vec<Want> {
    let (data, level) = (ItemData::get(), t.level());
    let worn: Vec<&Item> = t.build().items.iter().filter(|i| !i.slot.is_empty() && !is_kit(&i.slot)).collect();
    let mut out: Vec<Want> = vec![];
    let mut add = |w: Want| {
        if let Some(o) = out.iter_mut().find(|o| w.kind == Kind::Unique && (o.kind, &o.names) == (w.kind, &w.names)) {
            // Several uniques on one base. Without the name of one of them, no other can be told apart from it.
            if o.uniques.is_empty() || w.uniques.is_empty() || o.uniques.len() == MAX_NAMES {
                o.uniques.clear();
            } else if !o.uniques.contains(&w.uniques[0]) {
                o.uniques.extend(w.uniques);
            }
            return;
        }
        if !w.names.is_empty() && !out.iter().any(|o| o.kind == w.kind && o.names == w.names) {
            out.push(w);
        }
    };
    // A guide names some that are not in a slot.
    for i in t.build().items.iter().filter(|i| i.unique) {
        if let Some(b) = base(i) {
            let uniques = unique(&i.name, &b.name).into_iter().collect();
            add(Want { kind: Kind::Unique, names: vec![&b.name], gem_level: None, uniques, text: format!("Unique {}, which can be {}", b.name, i.name) });
        }
    }
    for (kind, tier, name) in needed_gems(t) {
        let (uncut, gem_level) = match kind {
            GemKind::Skill => ("Uncut Skill Gem", Some(tier)),
            GemKind::Spirit => ("Uncut Spirit Gem", Some(tier)),
            GemKind::Support => (SUPPORT, None),
        };
        let text = match gem_level {
            Some(tier) => format!("{uncut}, level {tier} or higher, for {name}"),
            None => format!("{uncut} of any level. For {name} you need level {tier}"),
        };
        add(Want { kind: Kind::Gem, names: vec![uncut], gem_level, uniques: vec![], text });
    }
    for family in worn.iter().filter_map(|i| Some(rune_families(i, base(i)?, level))).flatten() {
        // The strongest that can be used now, and the ones for later.
        let all = || data.runes.iter().filter(|r| rune_family(&r.name) == family);
        let Some(now) = all().filter(|r| r.level <= level).map(|r| r.level).max() else { continue };
        let names: Vec<&str> = all().filter(|r| r.level >= now).map(|r| r.name.as_str()).collect();
        let text = names.join(", ");
        add(Want { kind: Kind::Rune, names, gem_level: None, uniques: vec![], text });
    }
    for i in worn.into_iter().filter(|i| !i.unique).cloned().chain(kit(&t.build().items).into_iter().filter(|i| !i.unique)) {
        let Some(b) = base(&i) else { continue };
        if b.level <= level {
            add(Want { kind: Kind::Base, names: vec![&b.name], gem_level: None, uniques: vec![], text: b.name.clone() });
        } else if let Some(now) = stand_in(b, level) {
            add(Want { kind: Kind::Base, names: vec![&now.name], gem_level: None, uniques: vec![], text: format!("{}, until you can use {} at level {}", now.name, b.name, b.level) });
        }
    }
    out
}

/// How everything that one player needs looks, so that it stands apart from the other filter.
struct Look {
    text: [u8; 3],
    border: [u8; 3],
    back: [u8; 3],
    icon: &'static str,
}
const OWN: Look = Look { text: [226, 232, 240], border: [125, 190, 215], back: [30, 41, 59], icon: "Cyan" };
impl Look {
    fn of(m: &Member) -> Self {
        let c = COLOURS[m.colour % COLOURS.len()];
        Look { text: c.rgb, border: c.rgb, back: [18, 20, 26], icon: c.icon }
    }
    /// `icon` is its size on the map and its shape, which says what kind of item it is.
    fn write(&self, out: &mut String, size: u8, icon: Option<(u8, &str)>) {
        let rgb = |[r, g, b]: [u8; 3]| format!("{r} {g} {b}");
        let _ = write!(out, "\tSetFontSize {size}\n\tSetTextColor {}\n\tSetBackgroundColor {} 240\n\tSetBorderColor {}\n", rgb(self.text), rgb(self.back), rgb(self.border));
        if let Some((size, shape)) = icon {
            let _ = writeln!(out, "\tMinimapIcon {size} {} {shape}", self.icon);
        }
        out.push('\n');
    }
}
/// The blocks for what the build needs, and then for the members of the party. The game takes the first that fits, so what two
/// players need has the player's own look, or else that of the member who comes first.
pub fn rules(wants: &[Want], members: &[Member]) -> String {
    let mut out = String::new();
    blocks(&mut out, wants, &OWN);
    for m in members.iter().filter(|m| !m.wants.is_empty()) {
        // A line break would end the comment, so nothing but plain letters gets through.
        let name: String = m.name.chars().filter(|c| c.is_alphanumeric() || " _-'".contains(*c)).take(MAX_NAME).collect();
        let _ = writeln!(out, "# For a party member: {}\n", name.trim());
        blocks(&mut out, &m.wants, &Look::of(m));
    }
    out
}
const MAX_NAME: usize = 24;
fn blocks(out: &mut String, wants: &[Want], look: &Look) {
    let names = |kind| wants.iter().filter(move |w| w.kind == kind).flat_map(|w| &w.names).map(|n| format!(" \"{n}\"")).collect::<String>();
    let mut block = |title: &str, names: &str, more: &str, size, icon| {
        if !names.is_empty() {
            let _ = write!(out, "# {title}\nShow\n\tBaseType =={names}\n{more}");
            look.write(out, size, icon);
        }
    };
    block("Uniques. The game does not say which one it is before it is picked up.", &names(Kind::Unique), "\tRarity Unique\n", 45, Some((1, "Star")));
    block("Runes", &names(Kind::Rune), "", 42, Some((1, "Hexagon")));
    // Rare ones stand out more than those that are only worth crafting on.
    let bases = names(Kind::Base);
    block("Gear", &bases, "\tRarity Rare\n", 42, Some((2, "Circle")));
    block("Gear to craft on", &bases, "\tRarity <= Magic\n", 36, None);
    for w in wants.iter().filter(|w| w.kind == Kind::Gem) {
        let level = w.gem_level.map(|l| format!("\tGemLevel >= {l}\n")).unwrap_or_default();
        // Their full names have the level in them, so this goes by a part of the name.
        let _ = write!(out, "# Gems\nShow\n\tBaseType \"{}\"\n{level}", w.names[0]);
        look.write(out, 42, Some((1, "Diamond")));
    }
}

/// A filter that the player already has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theirs {
    /// Its name in the game.
    pub name: String,
    /// The file, from the folder for filters.
    pub file: String,
    online: bool,
}
/// Every filter in the folder but our own, in order of their names.
pub fn found(folder: &Path) -> Vec<Theirs> {
    let files = |d: &Path| {
        let all = fs::read_dir(d).into_iter().flatten().flatten().filter(|e| e.path().is_file());
        // A quote or a line break would end the name in the filter that imports it.
        all.filter_map(|e| e.file_name().into_string().ok()).filter(|n| !n.contains('"') && !n.contains(char::is_control)).take(MAX_FOUND).collect::<Vec<_>>()
    };
    let own = files(folder).into_iter().filter(|n| n != FILE).filter_map(|f| Some(Theirs { name: f.strip_suffix(".filter")?.to_owned(), file: f, online: false }));
    let online = files(&folder.join(ONLINE)).into_iter().filter_map(|f| {
        let file = format!("{ONLINE}/{f}");
        Some(Theirs { name: online_name(&folder.join(&file))?, file, online: true })
    });
    let mut all: Vec<Theirs> = own.chain(online).collect();
    all.sort_by_key(|t| (t.name.to_lowercase(), t.online));
    all
}
const MAX_FOUND: usize = 200;
/// The name of a followed filter is in one of its first lines.
fn online_name(file: &Path) -> Option<String> {
    let mut head = vec![];
    fs::File::open(file).ok()?.take(2000).read_to_end(&mut head).ok()?;
    let head = String::from_utf8_lossy(&head);
    let name = head.lines().find_map(|l| l.strip_prefix("#name:"))?;
    Some(name.chars().filter(|c| !c.is_control()).take(100).collect::<String>().trim().to_owned()).filter(|n| !n.is_empty())
}

/// What happened to a filter that is kept up to date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// It has other rules now, so the game has to load it again.
    Changed,
    Same,
    /// The player deleted it, and it stays that way.
    Gone,
}

/// Saves the filter in the folder: our rules, then the player's own filter. That one is only ever read.
pub fn save(folder: &Path, wants: &[Want], members: &[Member], about: &str, under: Option<&Theirs>) -> io::Result<()> {
    let _ = saved(folder)?;
    replace(&folder.join(FILE), &whole(folder, wants, members, about, under)?)
}
/// Brings a filter that was saved before up to date. It writes only when the game would do something else with the new one.
pub fn keep(folder: &Path, wants: &[Want], members: &[Member], about: &str, under: Option<&Theirs>) -> io::Result<Kept> {
    let Some(old) = saved(folder)? else { return Ok(Kept::Gone) };
    let new = whole(folder, wants, members, about, under)?;
    // The second line only says for whom it is, and at which level.
    let rules = |t: &[u8]| t.splitn(3, |b| *b == b'\n').nth(2).map(<[u8]>::to_vec);
    if rules(&old) == rules(new.as_bytes()) {
        return Ok(Kept::Same);
    }
    replace(&folder.join(FILE), &new)?;
    Ok(Kept::Changed)
}
/// The filter as it was saved the last time. A file with its name that this app did not write is a problem.
fn saved(folder: &Path) -> io::Result<Option<Vec<u8>>> {
    let file = folder.join(FILE);
    match fs::read(&file) {
        Ok(b) if b.starts_with(MARK.as_bytes()) => Ok(Some(b)),
        Ok(_) => Err(io::Error::other(format!("{} was not written by this app, so it was left alone", file.display()))),
        // A folder that is away, such as one on another drive, says nothing about the file.
        Err(e) if e.kind() == io::ErrorKind::NotFound && folder.is_dir() => Ok(None),
        Err(e) => Err(e),
    }
}
fn whole(folder: &Path, wants: &[Want], members: &[Member], about: &str, under: Option<&Theirs>) -> io::Result<String> {
    let about: String = about.chars().filter(|c| !c.is_control()).take(200).collect();
    let mut text = format!("{MARK} Your changes to this file are lost when it saves the filter again.\n# {about}\n# It hides nothing.\n\n{}", rules(wants, members));
    if let Some(t) = under {
        let problem = |what: &str| io::Error::other(format!("your own filter {what}"));
        // The game says little about a filter it cannot load, so what can go wrong is found here. Without the name, which can
        // be anything, because problems go in the reports that players send.
        let theirs = folder.join(&t.file);
        let size = fs::metadata(&theirs).map_err(|_| problem("is no longer there"))?.len();
        if size > MAX_SIZE {
            return Err(problem("is too large"));
        }
        let all = fs::read(&theirs)?;
        let theirs = str::from_utf8(&all).map_err(|_| problem("could not be read as text")).or_else(|e| if t.online { Err(e) } else { Ok("") })?;
        if theirs.lines().any(|l| l.trim_start().starts_with("Import") && l.contains(FILE)) {
            return Err(problem("already brings in the one from this app"));
        }
        let _ = match t.online {
            false => writeln!(text, "# Your own filter\nImport \"{}\"", t.file),
            true => write!(text, "# A copy of your own filter\n\n{}", theirs.trim_start_matches('\u{feff}')),
        };
    }
    Ok(text)
}
/// Whether a filter's file, as in [`Theirs`], is one whose text is copied.
pub fn is_copy(file: &str) -> bool {
    file.strip_prefix(ONLINE).is_some_and(|f| f.starts_with('/'))
}
impl Theirs {
    /// Whether the filter holds a copy, which does not change when the original does.
    pub fn is_copied(&self) -> bool {
        self.online
    }
}
