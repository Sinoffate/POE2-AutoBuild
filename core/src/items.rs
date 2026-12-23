//! Item data for the current patch: bases, the modifiers they can have, essences and runes.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::LazyLock;

#[derive(Debug, Deserialize)]
pub struct Base {
    #[serde(rename = "n")]
    pub name: String,
    /// The kind of item, such as `Helmet`.
    #[serde(rename = "t")]
    pub kind: String,
    /// Such as `Armour/Evasion`, or `Warstaff` for a staff.
    #[serde(rename = "u", default)]
    pub sub_kind: String,
    /// Character level needed.
    #[serde(rename = "l", default)]
    pub level: u8,
    /// Strength, dexterity and intelligence needed.
    #[serde(rename = "r", default)]
    pub needs: [u16; 3],
    #[serde(rename = "i", default)]
    pub implicit: Vec<String>,
    /// The most rune sockets it can have.
    #[serde(rename = "q", default)]
    pub sockets: u8,
    /// Defences, damage, charges and so on, by Path of Building's names.
    #[serde(rename = "v", default)]
    pub values: BTreeMap<String, f32>,
    /// Decides which modifiers fit.
    #[serde(rename = "f")]
    pub tags: Vec<String>,
    /// Does not drop as such: it is made from another base, or belongs to a unique.
    #[serde(rename = "x", default, deserialize_with = "crate::data::flag")]
    pub special: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Item,
    Jewel,
    Flask,
    Charm,
    Desecrated,
    /// Only from an essence.
    Essence,
}

/// A line of text, and the number the trade site knows it by.
#[derive(Debug, PartialEq, Deserialize)]
pub struct Stat(pub String, pub u32);

#[derive(Debug, Deserialize)]
pub struct Modifier {
    #[serde(rename = "k")]
    pub id: String,
    #[serde(rename = "o")]
    pub origin: Origin,
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "x", default, deserialize_with = "crate::data::flag")]
    pub suffix: bool,
    /// Item level it needs.
    #[serde(rename = "l")]
    pub level: u8,
    /// An item has at most one modifier of a group.
    #[serde(rename = "g")]
    pub group: String,
    #[serde(rename = "s")]
    pub stats: Vec<Stat>,
    #[serde(rename = "f", default)]
    fits: Vec<String>,
}
impl Modifier {
    /// The first of its tags that the item has decides.
    pub fn fits(&self, base: &Base) -> bool {
        let has = |t: &str| t == "default" || base.tags.iter().any(|b| b == t);
        self.fits.iter().find_map(|f| match f.strip_prefix('-') {
            Some(t) => has(t).then_some(false),
            None => has(f).then_some(true),
        }) == Some(true)
    }
    pub(crate) fn is_like(&self, other: &Modifier) -> bool {
        self.suffix == other.suffix && self.group == other.group && self.stats.iter().map(|s| s.1).eq(other.stats.iter().map(|s| s.1))
    }
}

#[derive(Debug, Deserialize)]
pub struct Essence {
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "l")]
    pub level: u8,
    /// Modifier, and the kinds of item it is added to.
    #[serde(rename = "m")]
    pub mods: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct Rune {
    #[serde(rename = "n")]
    pub name: String,
    /// Such as `Rune` or `SoulCore`.
    #[serde(rename = "t")]
    pub kind: String,
    #[serde(rename = "l")]
    pub level: u8,
    /// How many of it can be used at once.
    #[serde(rename = "q", default)]
    pub limit: Option<u8>,
    #[serde(rename = "e")]
    pub effects: Vec<RuneEffect>,
}

/// What a rune does in some kinds of item.
#[derive(Debug, Deserialize)]
pub struct RuneEffect {
    #[serde(rename = "f")]
    pub items: Vec<String>,
    #[serde(rename = "s")]
    pub stats: Vec<Stat>,
    /// Bonded effects, which only some characters get.
    #[serde(rename = "b", default)]
    pub bonded: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ItemData {
    pub bases: Vec<Base>,
    pub mods: Vec<Modifier>,
    pub essences: Vec<Essence>,
    pub runes: Vec<Rune>,
}

static DATA: LazyLock<ItemData> = LazyLock::new(|| serde_json::from_str(include_str!("../data/items.json")).expect("item data"));

impl ItemData {
    /// Read when it is first needed.
    pub fn get() -> &'static ItemData {
        &DATA
    }

    pub fn base(&self, name: &str) -> Option<&Base> {
        self.bases.iter().find(|b| b.name == name)
    }

    /// Finds a modifier that an essence names.
    pub fn modifier(&self, id: &str) -> Option<&Modifier> {
        self.mods.iter().find(|m| m.id == id)
    }

    /// Every modifier an item can have, with its tier. Tier 1 is the best one.
    pub fn mods_for(&self, base: &Base, origin: Origin) -> Vec<(&Modifier, usize)> {
        let mut mods: Vec<_> = self.mods.iter().filter(|m| m.origin == origin && m.fits(base)).collect();
        mods.sort_by_key(|m| std::cmp::Reverse(m.level));
        let tier = |i: usize| mods[..=i].iter().filter(|m| m.is_like(mods[i])).count();
        (0..mods.len()).map(|i| (mods[i], tier(i))).collect()
    }
}
