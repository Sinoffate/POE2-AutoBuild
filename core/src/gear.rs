//! Reads an item copied in game, and says whether it suits the build better than what is worn.
//!
//! The answer goes by the modifiers the build asks for in that slot. It is not a damage calculation.

use crate::items::{Base, ItemData};
use crate::log::Stamp;
use crate::market::{self, Search, kind_of, matched, rank};
use crate::pob::{Item, read_item};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// No item in the game comes near this, and the clipboard can hold anything.
const MAX_TEXT: usize = 8000;
pub(crate) const MAX_LINES: usize = 40;

/// The parts of a text that the game copied, each with its lines. Nothing when it is too long for an item.
pub(crate) fn sections(text: &str) -> Option<Vec<Vec<&str>>> {
    (text.len() <= MAX_TEXT).then(|| text.split("--------").map(|s| s.lines().map(str::trim).filter(|l| !l.is_empty()).collect()).collect())
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gear {
    pub name: String,
    pub base: String,
    /// The kind of item, as in the item data.
    pub kind: String,
    pub unique: bool,
    pub level: u8,
    /// Strength, dexterity and intelligence needed.
    pub needs: [u16; 3],
    /// What the game itself marked as not met: `Level` or an attribute.
    pub unmet: Vec<String>,
    pub unidentified: bool,
    /// As it was copied from the game.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Its own damage, defences and so on, with its modifiers in them.
    pub values: BTreeMap<String, f32>,
    pub mods: Vec<String>,
    /// The runes in it, by name. Only Path of Building writes them down.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runes: Vec<String>,
}

const PHYSICAL: &str = "Physical Damage";
const ELEMENTAL: &str = "Elemental Damage";
const CHAOS: &str = "Chaos Damage";
const CRITICAL: &str = "Critical Hit Chance";
const SPEED: &str = "Attacks per Second";
const ARMOUR: &str = "Armour";
const EVASION: &str = "Evasion Rating";
const SHIELD: &str = "Energy Shield";
const WARD: &str = "Runic Ward";
const BLOCK: &str = "Block chance";

fn is_weapon(kind: &str) -> bool {
    market::KINDS.iter().any(|k| k.0 == kind && k.1.starts_with("weapon"))
}
fn is_armour(kind: &str) -> bool {
    market::KINDS.iter().any(|k| k.0 == kind && k.1.starts_with("armour"))
}
pub(crate) fn in_two_hands(kind: &str) -> bool {
    kind.starts_with("Two Hand") || ["Bow", "Crossbow", "Staff", "Quarterstaff", "Talisman", "Fishing Rod"].contains(&kind)
}
/// Every slot that [`slots`] can name.
pub const SLOTS: [&str; 12] = ["Weapon 1", "Weapon 2", "Weapon 1 Swap", "Weapon 2 Swap", "Helmet", "Body Armour", "Gloves", "Boots", "Amulet", "Ring 1", "Ring 2", "Belt"];
/// The slots an item of this kind can go in.
pub(crate) fn slots(kind: &str) -> &'static [&'static str] {
    match kind {
        "Helmet" => &["Helmet"],
        "Body Armour" => &["Body Armour"],
        "Gloves" => &["Gloves"],
        "Boots" => &["Boots"],
        "Belt" => &["Belt"],
        "Amulet" => &["Amulet"],
        "Ring" => &["Ring 1", "Ring 2"],
        "Shield" | "Buckler" | "Focus" | "Quiver" => &["Weapon 2", "Weapon 2 Swap"],
        k if in_two_hands(k) => &["Weapon 1", "Weapon 1 Swap"],
        k if is_weapon(k) => &["Weapon 1", "Weapon 2", "Weapon 1 Swap", "Weapon 2 Swap"],
        _ => &[],
    }
}
/// A slot's name for people.
pub fn slot_name(slot: &str) -> String {
    match slot {
        "Weapon 1" => "Main hand".into(),
        "Weapon 2" => "Off hand".into(),
        "Weapon 1 Swap" => "Main hand, second set".into(),
        "Weapon 2 Swap" => "Off hand, second set".into(),
        s => s.into(),
    }
}

/// The same inside a sentence.
pub fn slot_in_text(slot: &str) -> String {
    let name = slot_name(slot);
    if slot.starts_with("Weapon") { name.to_lowercase() } else { name }
}

/// Finds a base by its name, which can have more words around it.
fn find_base(name: &str) -> Option<&'static Base> {
    let data = ItemData::get();
    data.base(name).or_else(|| data.bases.iter().filter(|b| name.contains(&b.name)).max_by_key(|b| b.name.len()))
}
/// `Item Class` is in the plural.
fn kind_of_class(class: &str) -> String {
    let one = match class {
        "Foci" => "Focus",
        "Quarterstaves" => "Quarterstaff",
        "Staves" => "Staff",
        "Targes" => "Shield",
        c => c,
    };
    let known = |k: &str| market::KINDS.iter().find(|x| x.0 == k).map(|x| x.0.to_owned());
    known(one).or_else(|| known(one.trim_end_matches('s'))).unwrap_or_default()
}

fn numbers(text: &str) -> Vec<f32> {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+(?:\.\d+)?").unwrap());
    NUMBER.find_iter(&text.replace(',', "")).filter_map(|m| m.as_str().parse().ok()).filter(|v: &f32| v.is_finite()).collect()
}
/// Damage is written as ranges, and the middle of them counts.
fn damage(text: &str) -> f32 {
    numbers(text).chunks(2).map(|c| c.iter().sum::<f32>() / c.len() as f32).sum()
}

static SOURCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" \((implicit|rune|enchant|crafted|desecrated|fractured|mutated)\)$").unwrap());
/// A modifier without its range and without where it comes from.
pub(crate) fn plain(line: &str) -> String {
    static RANGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d)\(-?\d[\d.]*(?:-+\d[\d.]*)?\)").unwrap());
    let l = RANGE.replace_all(line, "$1");
    let l = l.split(" — ").next().unwrap_or(&l);
    SOURCE.replace(l, "").into_owned()
}

impl Gear {
    /// Reads what the game copies with Ctrl+C, or with Ctrl+Alt+C, which adds each modifier's name and range.
    /// Gives None for any other text.
    pub fn copied(text: &str) -> Option<Gear> {
        if !text.trim_start().starts_with("Item Class: ") {
            return None;
        }
        let sections = sections(text)?;
        let mut head = sections.first()?.iter();
        let class = head.next()?.strip_prefix("Item Class: ")?;
        let rarity = head.next()?.strip_prefix("Rarity: ")?;
        if !["Normal", "Magic", "Rare", "Unique"].contains(&rarity) {
            return None;
        }
        let name = head.next()?.trim_start_matches("Superior ");
        let base_line = head.next().unwrap_or(&name).trim_start_matches("Superior ");
        let base = find_base(base_line);
        let mut g = Gear {
            name: name.into(),
            base: base.map_or(base_line, |b| &b.name).into(),
            kind: base.map_or_else(|| kind_of_class(class), |b| kind_of(b).to_owned()),
            unique: rarity == "Unique",
            text: text.into(),
            ..Default::default()
        };
        let mut own = false;
        for s in &sections[1..] {
            let mut lines = vec![];
            let mut marked = false;
            for l in s {
                if l.starts_with('{') {
                    marked = true;
                } else if let Some(needs) = l.strip_prefix("Requires: ") {
                    g.read_needs(needs);
                } else if *l == "Unidentified" {
                    g.unidentified = true;
                } else if let Some((k, v)) = l.split_once(": ").filter(|(k, _)| !k.contains(|c: char| c.is_ascii_digit() || c == '%')) {
                    g.read_value(k, v);
                } else if !l.starts_with('(') && !["Corrupted", "Twice Corrupted", "Mirrored", "Sanctified", "Split", "Fractured Item"].contains(l) {
                    marked |= SOURCE.is_match(l);
                    lines.push(plain(l));
                }
            }
            // The story of a unique and the hints on how to use an item look like modifiers, but come after them.
            if marked || !own || lines.iter().any(|l| matched(l, base.as_slice()).is_some()) {
                own |= !lines.is_empty() && !s.iter().any(|l| l.contains("(implicit)") || l.contains("(rune)") || l.contains("(enchant)") || l.starts_with("{ Implicit"));
                g.mods.extend(lines);
            }
        }
        g.mods.truncate(MAX_LINES);
        Some(g)
    }

    /// The modifiers that come from its base, a rune or an enchantment, as the game marks them.
    pub fn given(&self) -> Vec<String> {
        let mut given = vec![];
        let mut implicit = false;
        for l in self.text.lines().map(str::trim) {
            if l.starts_with('{') || l.starts_with("--------") {
                implicit = l.starts_with("{ Implicit");
                continue;
            }
            if implicit || ["(implicit)", "(rune)", "(enchant)"].iter().any(|m| l.ends_with(m)) {
                let l = plain(l);
                if self.mods.contains(&l) {
                    given.push(l);
                }
            }
        }
        given
    }
    /// The other modifiers. A line that is there twice is only left out as often as it is in `given`.
    pub fn own_mods<'a>(&'a self, given: &[String]) -> impl Iterator<Item = &'a String> {
        let mut given = given.to_vec();
        self.mods.iter().filter(move |m| match given.iter().position(|g| g == *m) {
            Some(i) => {
                given.swap_remove(i);
                false
            }
            None => true,
        })
    }

    fn read_needs(&mut self, text: &str) {
        for part in text.split(',') {
            let Some(n) = numbers(part).first().copied() else { continue };
            let name = if part.contains("Level") {
                self.level = n as u8;
                "Level"
            } else if let Some(i) = ["Str", "Dex", "Int"].iter().position(|a| part.contains(a)) {
                self.needs[i] = n as u16;
                ATTRIBUTES[i]
            } else {
                continue;
            };
            if part.contains("(unmet)") {
                self.unmet.push(name.into());
            }
        }
    }

    fn read_value(&mut self, key: &str, text: &str) {
        let (key, v) = match key {
            PHYSICAL | CHAOS => (key, damage(text)),
            ELEMENTAL | "Fire Damage" | "Cold Damage" | "Lightning Damage" => (ELEMENTAL, damage(text)),
            CRITICAL | SPEED | ARMOUR | EVASION | SHIELD | WARD | BLOCK => (key, numbers(text).first().copied().unwrap_or(0.0)),
            "Evasion" => (EVASION, numbers(text).first().copied().unwrap_or(0.0)),
            _ => return,
        };
        *self.values.entry(key.into()).or_default() += v;
    }

    /// Reads an item from a Path of Building save, which leaves most of its values to be worked out.
    pub fn from_pob(text: &str) -> Option<Gear> {
        let i = read_item(text);
        let base = find_base(if i.base.is_empty() { &i.name } else { &i.base })?;
        let mut g = Gear { name: i.name, base: base.name.clone(), kind: kind_of(base).into(), unique: i.unique, level: base.level, needs: base.needs, mods: i.mods, ..Default::default() };
        if slots(&g.kind).is_empty() {
            return None;
        }
        let mut quality = 0.0;
        for (k, v) in text.lines().filter_map(|l| l.trim().split_once(": ")) {
            match k {
                "Rune" if v != "None" && g.runes.len() < MAX_LINES => g.runes.push(v.into()),
                "Quality" => quality = numbers(v).first().copied().unwrap_or(0.0),
                "LevelReq" => g.level = numbers(v).first().map_or(g.level, |v| *v as u8).max(g.level),
                _ => {}
            }
        }
        g.work_out(base, quality);
        // It does write down the defences, and knows more ways to change them.
        for (k, v) in text.lines().filter_map(|l| l.trim().split_once(": ")) {
            if let Some(k) = [("Armour", ARMOUR), ("Evasion", EVASION), ("Energy Shield", SHIELD), ("Runic Ward", WARD)].iter().find(|x| x.0 == k)
                && let Some(v) = numbers(v).first()
            {
                g.values.insert(k.1.into(), *v);
            }
        }
        Some(g)
    }

    /// The item's own values, from its base, its modifiers and its quality.
    fn work_out(&mut self, base: &Base, quality: f32) {
        let mut flat: BTreeMap<&str, f32> = BTreeMap::new();
        let mut more: BTreeMap<&str, f32> = BTreeMap::new();
        for l in &self.mods {
            let Some(m) = matched(l, &[base]) else { continue };
            for k in inside(m.text, &self.kind) {
                *if m.text.contains("increased") { &mut more } else { &mut flat }.entry(k).or_default() += m.value.unwrap_or(0.0);
            }
        }
        let b = |k: &str| base.values.get(k).copied().unwrap_or(0.0);
        let middle = |k: &str| (b(&format!("{k}Min")) + b(&format!("{k}Max"))) / 2.0;
        let from = [
            (PHYSICAL, middle("Physical"), quality),
            (ELEMENTAL, middle("Fire") + middle("Cold") + middle("Lightning"), 0.0),
            (CHAOS, middle("Chaos"), 0.0),
            (CRITICAL, b("CritChanceBase"), 0.0),
            (SPEED, b("AttackRateBase"), 0.0),
            (ARMOUR, b("Armour"), quality),
            (EVASION, b("Evasion"), quality),
            (SHIELD, b("EnergyShield"), quality),
            (WARD, b("Ward"), quality),
            (BLOCK, b("BlockChance"), 0.0),
        ];
        for (k, start, quality) in from {
            let v = (start + flat.get(k).unwrap_or(&0.0)) * (1.0 + more.get(k).unwrap_or(&0.0) / 100.0) * (1.0 + quality / 100.0);
            if v > 0.0 {
                self.values.insert(k.into(), (v * 100.0).round() / 100.0);
            }
        }
    }

    /// Everything that can be compared: its own values, and each modifier that is not in those already.
    /// The second part is the lines that nothing is known about.
    pub(crate) fn facts(&self) -> (BTreeMap<String, f32>, BTreeSet<String>) {
        let base = ItemData::get().base(&self.base);
        let (mut facts, mut other) = (self.values.clone(), BTreeSet::new());
        for l in &self.mods {
            if l.starts_with("Bonded:") {
                continue; // only some characters get these
            }
            match matched(l, base.as_slice()) {
                Some(m) if !inside(m.text, &self.kind).is_empty() => {}
                Some(m) if m.value.is_some() => {
                    for k in split(m.text) {
                        *facts.entry(k).or_default() += m.value.unwrap_or(0.0);
                    }
                }
                _ => _ = other.insert(l.clone()),
            }
        }
        (facts, other)
    }
}

/// The values of the item that a modifier is already part of.
fn inside(stat: &str, kind: &str) -> Vec<&'static str> {
    static DEFENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^#%? (?:to|increased) (?:maximum )?(?:armour|evasion rating|evasion|energy shield|runic ward|, | and )+(?: \(local\))?$").unwrap());
    static ADDED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^adds # to # (physical|fire|cold|lightning|chaos) damage$").unwrap());
    let has = |w: &str| stat.to_lowercase().contains(w);
    if is_weapon(kind) {
        if let Some(c) = ADDED.captures(stat) {
            return vec![match c[1].to_lowercase().as_str() {
                "physical" => PHYSICAL,
                "chaos" => CHAOS,
                _ => ELEMENTAL,
            }];
        }
        return match stat {
            "#% increased Physical Damage" => vec![PHYSICAL],
            "#% increased Attack Speed (Local)" => vec![SPEED],
            "#% increased Critical Hit Chance" | "#% to Critical Hit Chance" => vec![CRITICAL],
            _ => vec![],
        };
    }
    if is_armour(kind) && DEFENCE.is_match(stat) {
        return [(ARMOUR, "armour"), (EVASION, "evasion"), (SHIELD, "energy shield"), (WARD, "runic ward")].into_iter().filter(|(_, w)| has(w)).map(|x| x.0).collect();
    }
    vec![]
}

const ATTRIBUTES: [&str; 3] = ["Strength", "Dexterity", "Intelligence"];
/// One stat for each thing it gives, so that "Fire and Cold" can be compared with Fire.
pub(crate) fn split(stat: &str) -> Vec<String> {
    let stat = stat.replace(" (Local)", "").replace(" (Global)", "");
    let each = |names: Vec<&str>, before: &str, after: &str| names.into_iter().map(|n| format!("{before}{n}{after}")).collect::<Vec<_>>();
    if stat == "#% to all Elemental Resistances" {
        return each(vec!["Fire", "Cold", "Lightning"], "#% to ", " Resistance");
    }
    if stat == "# to all Attributes" {
        return each(ATTRIBUTES.to_vec(), "# to ", "");
    }
    if let Some((a, b)) = stat.strip_prefix("#% to ").and_then(|s| s.strip_suffix(" Resistances")).and_then(|s| s.split_once(" and ")) {
        return each(vec![a, b], "#% to ", " Resistance");
    }
    if let Some((a, b)) = stat.strip_prefix("# to ").and_then(|s| s.split_once(" and ")).filter(|(a, b)| ATTRIBUTES.contains(a) && ATTRIBUTES.contains(b)) {
        return each(vec![a, b], "# to ", "");
    }
    vec![stat]
}

/// Less of these is better.
fn unwanted(stat: &str) -> bool {
    let stat = stat.to_lowercase();
    ["attribute requirements", "damage taken", "charges used", "cost of", "duration of bleeding on you", "effect of curses on you"].iter().any(|w| stat.contains(w)) && !stat.contains("recouped")
}

/// How long ago something was, in words. A clock that was set back counts as just now.
pub fn ago(minutes: i64) -> String {
    let (n, unit) = match minutes {
        ..1 => return "just now".into(),
        1..60 => (minutes, "minute"),
        60..1440 => (minutes / 60, "hour"),
        _ => (minutes / 1440, "day"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// What the character wears, by character and slot. The newest word on a slot counts, from a copy or from Path of Building.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Worn(pub BTreeMap<String, BTreeMap<String, (Stamp, Gear)>>);
impl Worn {
    pub fn wear(&mut self, character: &str, slot: &str, at: Stamp, gear: Gear) {
        self.0.entry(character.into()).or_default().insert(slot.into(), (at, gear));
    }
    /// What was marked as worn before the game's log was connected belongs to the first character seen after that.
    pub fn name(&mut self, character: &str) {
        if !character.is_empty()
            && let Some(before) = self.0.remove("")
        {
            let now = self.0.entry(character.into()).or_default();
            for (slot, w) in before {
                now.entry(slot).or_insert(w);
            }
        }
    }
    /// Everything known about one character. `saved` is from Path of Building, with its time.
    pub fn of<'a>(&'a self, character: &str, saved: Option<(&'a Stamp, &'a BTreeMap<String, Gear>)>) -> BTreeMap<&'a str, &'a Gear> {
        let mut all: BTreeMap<&str, &Gear> = saved.iter().flat_map(|s| s.1).map(|(k, g)| (k.as_str(), g)).collect();
        for (k, (at, g)) in self.0.get(character).into_iter().flatten() {
            if saved.is_none_or(|s| at >= s.0) || !all.contains_key(k.as_str()) {
                all.insert(k, g);
            }
        }
        all
    }
    /// The items that were copied in game and are newer than the save, as the game wrote them.
    pub fn newer(&self, character: &str, saved: Option<(&Stamp, &BTreeMap<String, Gear>)>) -> BTreeMap<String, String> {
        let all = self.0.get(character).into_iter().flatten();
        all.filter(|(slot, (_, g))| !g.text.is_empty() && self.copied_at(character, slot, saved).is_some()).map(|(slot, (_, g))| (slot.clone(), g.text.clone())).collect()
    }
    /// When a worn item was copied in game. Nothing for an item that comes from Path of Building.
    pub fn copied_at(&self, character: &str, slot: &str, saved: Option<(&Stamp, &BTreeMap<String, Gear>)>) -> Option<&Stamp> {
        let (at, _) = self.0.get(character)?.get(slot)?;
        saved.is_none_or(|s| at >= s.0 || !s.1.contains_key(slot)).then_some(at)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Swap,
    Keep,
    /// Too close to call.
    Same,
    /// The damage says one thing and the build's modifiers the other.
    Either,
    /// It is the item that is worn.
    Wearing,
    /// Not known what is worn.
    Unknown,
    /// The build has no use for this kind of item.
    WrongKind,
    Unidentified,
    /// An item without a slot of its own, such as a jewel. It can still be worth something.
    NotCompared,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub text: String,
    /// The build asks for it.
    pub wanted: bool,
    /// The difference as a part of the better item's value, from -1 to 1 and above zero for a gain. None if the line has no number of its own.
    pub part: Option<f32>,
}

/// What the app says about a copied item.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub gear: Gear,
    /// The slot it was compared for. Empty if there is none.
    pub slot: String,
    /// Every slot it can be worn in.
    pub slots: Vec<String>,
    /// The first of them that nothing is known about.
    pub free: Option<String>,
    pub verdict: Verdict,
    /// The item it was compared with.
    pub worn: Option<String>,
    pub gains: Vec<Change>,
    pub losses: Vec<Change>,
    /// Why it cannot be worn yet.
    pub needs: Vec<String>,
    pub notes: Vec<String>,
    /// What to search the market for to see what it is worth.
    pub similar: Option<Search>,
    /// The same for the other slot that it could go in, such as the off hand, if it is known what is worn there.
    pub other: Option<Box<Report>>,
}
impl Report {
    /// The slots to work the damage out for, the most likely one first.
    pub fn to_try(&self) -> Vec<String> {
        [Some(self.slot.clone()), self.other.as_ref().map(|o| o.slot.clone())].into_iter().flatten().collect()
    }
    /// Makes it about this slot, if that is the other one.
    pub fn choose(&mut self, slot: &str) {
        if let Some(mut best) = self.other.take_if(|o| o.slot == slot) {
            std::mem::swap(self, &mut best);
            self.other = Some(best);
        }
    }
    /// Lets the damage have its say, once it is known. `better` is nothing when it stays about the same.
    pub fn with_damage(&mut self, better: Option<bool>) {
        self.verdict = match (self.verdict, better) {
            (Verdict::Swap, Some(false)) | (Verdict::Keep, Some(true)) => Verdict::Either,
            (Verdict::Same | Verdict::Unknown, Some(true)) => Verdict::Swap,
            (Verdict::Same | Verdict::Unknown, Some(false)) => Verdict::Keep,
            (v, _) => v,
        };
    }
    /// The slot it most likely goes in when the person says they wear it: one that nothing is known about, or else the compared one.
    /// Nothing for an item that is not compared.
    pub fn wear_in(&self) -> Option<&str> {
        if self.slot.is_empty() { self.free.as_ref().or(self.slots.first()) } else { self.free.as_ref().or(Some(&self.slot)) }.map(String::as_str)
    }
    pub fn title(&self) -> String {
        let slot = slot_name(&self.slot);
        match self.verdict {
            Verdict::Swap if !self.needs.is_empty() => "Better, but you can't wear it yet".into(),
            Verdict::Swap => format!("Swap it in: {slot}"),
            Verdict::Keep => format!("Keep what you wear: {slot}"),
            Verdict::Either => format!("Gives and takes: {slot}"),
            Verdict::Same => "About the same, so keep what you wear".into(),
            Verdict::Wearing => "You are wearing this one".into(),
            Verdict::Unknown => "Nothing to compare it with yet".into(),
            Verdict::WrongKind => format!("This build doesn't use a {}", self.gear.kind),
            Verdict::Unidentified => "Identify it first".into(),
            Verdict::NotCompared => "Not compared with your gear".into(),
        }
    }
}

/// How much something matters, the higher the more, and a good amount of it.
type Wants = BTreeMap<String, (f32, f32)>;
fn wants(build: &[Item], slot: &str, kind: &str) -> Wants {
    let mut wants = Wants::new();
    // Anyone can use these, even when the example item has none.
    for (k, w) in [("# to maximum Life", (1.5, 80.0)), ("#% to Fire Resistance", (1.0, 30.0)), ("#% to Cold Resistance", (1.0, 30.0)), ("#% to Lightning Resistance", (1.0, 30.0)), ("#% to Chaos Resistance", (0.7, 20.0))]
    {
        wants.insert(k.to_owned(), w);
    }
    if is_armour(kind) {
        wants.extend([ARMOUR, EVASION, SHIELD, WARD, BLOCK].map(|k| (k.to_owned(), (0.7, 0.0))));
    }
    let plain = slot.trim_end_matches(" Swap");
    let same = |i: &&Item| i.slot == plain || (i.slot.starts_with("Ring") && plain.starts_with("Ring"));
    for i in build.iter().filter(same).filter(|i| kind_in(i).is_none_or(|k| k == kind)) {
        let base = ItemData::get().base(&i.base);
        let bases: Vec<&Base> = match base {
            Some(b) => vec![b],
            None => ItemData::get().bases.iter().filter(|b| !b.special && kind_of(b) == kind).collect(),
        };
        for l in i.search.as_ref().map_or(&i.mods, |w| &w.stats) {
            let Some(m) = matched(l, &bases) else { continue };
            let weight = rank(m.text).map_or(1.0, |r| 6.0 - r as f32);
            let parts = inside(m.text, kind);
            // How much of the item's own damage or defence is good depends on the base, so the two items set the scale.
            let amount = if parts.is_empty() { m.value.unwrap_or(0.0) } else { 0.0 };
            let keys = if parts.is_empty() { split(m.text) } else { parts.into_iter().map(str::to_owned).collect() };
            for k in keys {
                let w = wants.entry(k).or_insert((0.0, 0.0));
                *w = (w.0.max(weight), w.1.max(amount));
            }
        }
    }
    if is_weapon(kind) && [PHYSICAL, ELEMENTAL, CHAOS].iter().any(|k| wants.contains_key(*k)) {
        // A faster weapon hits with that damage more often, whether or not the example has more speed.
        wants.entry(SPEED.into()).or_insert((2.0, 0.0));
    }
    wants
}
/// The kind of item that a build has in a slot.
pub fn kind_of_build<'a>(build: &'a [Item], slot: &str) -> Option<&'a str> {
    build.iter().find(|i| i.slot == slot).and_then(kind_in)
}
/// The kind of a build's item, if that can be told.
fn kind_in(i: &Item) -> Option<&str> {
    i.search.as_ref().map(|w| w.kind.as_str()).or_else(|| find_base(if i.base.is_empty() { &i.name } else { &i.base }).map(kind_of))
}

fn round(v: f32) -> f32 {
    if v.abs() < 10.0 { (v * 100.0).round() / 100.0 } else { v.round() }
}
/// A difference in words, such as "+35 to maximum Life".
fn say(stat: &str, by: f32) -> String {
    let by = round(by);
    let n = format!("{}{}", if by < 0.0 { "−" } else { "+" }, by.abs());
    if let Some(rest) = stat.strip_prefix("Adds # to # ") {
        format!("{n} {rest}")
    } else if stat.contains('#') {
        stat.replacen('#', &n, 1)
    } else {
        format!("{n}{} {stat}", if stat == CRITICAL || stat == BLOCK { "%" } else { "" })
    }
}

struct Weighed {
    score: f32,
    /// How much was at stake, to tell a close call.
    stake: f32,
    gains: Vec<(f32, Change)>,
    losses: Vec<(f32, Change)>,
}
fn weigh(new: &Gear, old: Option<&Gear>, wants: &Wants) -> Weighed {
    let (a, more) = new.facts();
    let (b, less) = old.map(Gear::facts).unwrap_or_default();
    let mut w = Weighed { score: 0.0, stake: 0.0, gains: vec![], losses: vec![] };
    for k in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
        let (x, y) = (a.get(k).copied().unwrap_or(0.0), b.get(k).copied().unwrap_or(0.0));
        let by = x - y;
        let size = x.abs().max(y.abs());
        if size == 0.0 {
            continue;
        }
        let good = if unwanted(k) { -by } else { by };
        let (weight, amount) = wants.get(k).copied().unwrap_or_default();
        let full = size;
        // A little of something counts for little, even when the other item has none.
        let size = size.max(amount);
        w.score += weight * good / size;
        w.stake += weight;
        if round(by) != 0.0 {
            let c = Change { text: say(k, by), wanted: weight >= 2.0, part: Some(good / full) };
            if good > 0.0 { &mut w.gains } else { &mut w.losses }.push((weight * by.abs() / size, c));
        }
    }
    w.gains.extend(more.difference(&less).map(|l| (0.0, Change { text: l.clone(), wanted: false, part: None })));
    w.losses.extend(less.difference(&more).map(|l| (0.0, Change { text: l.clone(), wanted: false, part: None })));
    for list in [&mut w.gains, &mut w.losses] {
        list.sort_by(|a, b| b.0.total_cmp(&a.0));
    }
    w
}
/// Below this part of what was at stake, two items are about the same.
const CLOSE: f32 = 0.05;

/// Compares a copied item with what is worn, for a build with these items. `level` is the character's, if it is known.
pub fn compare(gear: Gear, build: &[Item], worn: &BTreeMap<&str, &Gear>, level: Option<u8>) -> Option<Report> {
    let all = slots(&gear.kind);
    let similar = Search::similar(&gear);
    if all.is_empty() && similar.is_none() {
        return None;
    }
    let mut r = Report { similar, slot: String::new(), slots: vec![], free: None, verdict: Verdict::Unknown, worn: None, gains: vec![], losses: vec![], needs: vec![], notes: vec![], other: None, gear };
    if all.is_empty() {
        r.verdict = Verdict::NotCompared;
        return Some(r);
    }
    let g = &r.gear;
    if let Some(l) = level.filter(|l| *l < g.level) {
        r.needs.push(format!("level {}. You are level {l}.", g.level));
    } else if level.is_none() && g.unmet.iter().any(|u| u == "Level") {
        r.needs.push(format!("level {}.", g.level));
    }
    for (name, n) in ATTRIBUTES.iter().zip(g.needs) {
        if g.unmet.iter().any(|u| u == name) {
            r.needs.push(format!("{n} {name}. You have less."));
        }
    }
    let of_build = |s: &str| kind_of_build(build, s.trim_end_matches(" Swap"));
    let fits = |s: &&&str| {
        let there = worn.get(**s).map(|w| w.kind.as_str());
        // The second weapon set only counts once something is known to be in it.
        if s.ends_with("Swap") { there == Some(&g.kind) } else { of_build(s).map_or(there.is_none_or(|k| k == g.kind) || !s.starts_with("Weapon"), |k| k == g.kind) }
    };
    r.slots = all.iter().filter(fits).map(|s| s.to_string()).collect();
    if r.slots.is_empty() {
        r.verdict = Verdict::WrongKind;
        if let Some(k) = of_build(all[0]) {
            r.notes.push(format!("It uses a {k} there."));
        }
        // It can still be what the person wears now.
        r.slots = all.iter().filter(|s| !s.ends_with("Swap")).map(|s| s.to_string()).collect();
        return Some(r);
    }
    r.free = r.slots.iter().find(|s| !worn.contains_key(s.as_str())).cloned();
    if g.unidentified {
        r.verdict = Verdict::Unidentified;
        return Some(r);
    }
    if let Some(s) = r.slots.iter().find(|s| worn.get(s.as_str()).is_some_and(|w| w.name == g.name && w.base == g.base && alike(w, g))) {
        (r.verdict, r.slot) = (Verdict::Wearing, s.clone());
        return Some(r);
    }
    // With two slots, it should take the place of the worse item.
    let mut known: Vec<_> = r.slots.iter().filter_map(|s| Some((s.clone(), *worn.get(s.as_str())?))).map(|(s, w)| (weigh(g, Some(w), &wants(build, &s, &g.kind)).score, s, w)).collect();
    known.sort_by(|a, b| a.0.total_cmp(&b.0)); // of equal ones the last counts
    let best = known.pop().map(|k| (k.1, k.2));
    // Only one of the same weapon set, because the damage is that of one set.
    let other = best.as_ref().and_then(|(s, _)| known.into_iter().rev().map(|k| (k.1, k.2)).find(|o| o.0.ends_with("Swap") == s.ends_with("Swap")));
    let other = other.map(|o| Box::new(in_slot(r.clone(), Some(o), build, worn)));
    let mut r = in_slot(r, best, build, worn);
    r.other = other;
    Some(r)
}
/// Compares the item with the one in this slot. Without one, it only says what the item has.
fn in_slot(mut r: Report, there: Option<(String, &Gear)>, build: &[Item], worn: &BTreeMap<&str, &Gear>) -> Report {
    let g = &r.gear;
    let w = match there.map(|(s, w)| (weigh(g, Some(w), &wants(build, &s, &g.kind)), s, w)) {
        Some((w, slot, old)) => {
            r.verdict = match w.score {
                s if s > CLOSE * w.stake => Verdict::Swap,
                s if s < -CLOSE * w.stake => Verdict::Keep,
                _ => Verdict::Same,
            };
            r.worn = Some(old.name.clone());
            r.slot = slot;
            let unknown: Vec<_> = r.slots.iter().filter(|s| !worn.contains_key(s.as_str())).map(|s| slot_name(s)).collect();
            if !unknown.is_empty() {
                r.notes.push(format!("Not known what you wear in: {}.", unknown.join(", ")));
            }
            w
        }
        None => {
            r.slot = r.slots[0].clone();
            r.notes.push("Copy the item you wear there, then mark it as worn.".into());
            weigh(g, None, &wants(build, &r.slot, &g.kind))
        }
    };
    if in_two_hands(&g.kind)
        && let Some(off) = worn.get(if r.slot.ends_with("Swap") { "Weapon 2 Swap" } else { "Weapon 2" }).filter(|o| o.kind != "Quiver")
    {
        r.notes.push(format!("It needs both hands, so {} would have to go. That is not counted here.", off.name));
    }
    if let Some(u) = build.iter().find(|i| i.unique && g.unique && i.name == g.name) {
        r.notes.push(format!("{} is one of the build's own suggestions.", u.name));
    }
    r.gains = w.gains.into_iter().map(|x| x.1).collect();
    r.losses = w.losses.into_iter().map(|x| x.1).collect();
    r
}
/// The same item, though Path of Building and the game write it a little differently.
fn alike(a: &Gear, b: &Gear) -> bool {
    let mods = |g: &Gear| {
        let (f, _) = g.facts();
        f.into_iter().filter(|(k, _)| k.contains('#')).map(|(k, v)| (k, v.round() as i64)).collect::<BTreeMap<_, _>>()
    };
    mods(a) == mods(b)
}
