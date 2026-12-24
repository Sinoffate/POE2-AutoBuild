//! The flasks and charms a build uses.

use crate::items::ItemData;
use crate::market::base_in;
use crate::pob::Item;

pub fn is_kit(slot: &str) -> bool {
    is_flask(slot) || is_charm(slot)
}
pub fn is_flask(slot: &str) -> bool {
    slot.starts_with("Flask") || slot.ends_with(" flask")
}
pub fn is_charm(slot: &str) -> bool {
    slot.starts_with("Charm")
}

/// Flasks first, then charms, each with its base, which a magic item only has inside its name. A flask's slot says what it is for.
///
/// This reads the item data, so it is for when they are looked at and not for every build that is loaded.
pub fn kit(items: &[Item]) -> Vec<Item> {
    let mut kit: Vec<Item> = items.iter().filter(|i| is_kit(&i.slot)).cloned().collect();
    kit.sort_by_key(|i| (is_charm(&i.slot), i.slot.clone()));
    for i in &mut kit {
        let data = ItemData::get();
        let Some(base) = data.base(&i.base).or_else(|| base_in(&i.name)) else { continue };
        i.base = base.name.clone();
        if is_flask(&i.slot) && !base.sub_kind.is_empty() {
            i.slot = format!("{} flask", base.sub_kind);
        }
    }
    kit
}

/// The kind of an item, as in the item data. Its slot does not say which weapon it is.
///
/// This reads the item data too.
pub fn kind(i: &Item) -> Option<&str> {
    match &i.search {
        Some(s) => Some(&s.kind),
        None => ItemData::get().base(&i.base).or_else(|| base_in(&i.name)).map(|b| b.kind.as_str()),
    }
}
