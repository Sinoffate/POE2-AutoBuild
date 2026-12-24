//! Where the game shows what is worn, so that an item copied there is known to be worn.
//!
//! Measured on a picture of the game at 3440x1440, December 24, 2026. For other sizes it is worked out from that, as
//! the panel sits at the right edge and grows with the height of the screen.

use crate::gear::{Gear, slots};
use crate::overlay::Point;
use std::collections::BTreeMap;

/// The height of the picture that this was measured on.
const HEIGHT: f32 = 1440.0;
/// From 16:10 up to that picture. A wider screen has black bars, and nothing is known about narrower ones.
const SHAPES: std::ops::RangeInclusive<f32> = 1.59..=2.41;
/// The slot, how far its left and right edges are from the right edge of the screen, and its top and bottom.
const PLACES: [(&str, f32, f32, f32, f32); 10] = [
    ("Weapon 1", 790.0, 643.0, 163.0, 446.0),
    ("Weapon 2", 240.0, 94.0, 163.0, 446.0),
    ("Helmet", 515.0, 369.0, 145.0, 290.0),
    ("Body Armour", 515.0, 369.0, 302.0, 517.0),
    ("Belt", 515.0, 369.0, 530.0, 604.0),
    ("Amulet", 342.0, 267.0, 285.0, 362.0),
    ("Ring 1", 618.0, 542.0, 371.0, 447.0),
    ("Ring 2", 342.0, 267.0, 371.0, 447.0),
    ("Gloves", 688.0, 541.0, 460.0, 603.0),
    ("Boots", 342.0, 196.0, 460.0, 603.0),
];

/// Whether the places are known for a screen of this size.
pub fn known(screen: Point) -> bool {
    screen.1 > 0.0 && SHAPES.contains(&(screen.0 / screen.1))
}
/// The slot that is under the pointer if the inventory is open.
pub fn slot_at(pointer: Point, screen: Point) -> Option<&'static str> {
    if !known(screen) {
        return None;
    }
    let k = HEIGHT / screen.1;
    let (from_right, y) = ((screen.0 - pointer.0) * k, pointer.1 * k);
    PLACES.iter().find(|p| (p.2..=p.1).contains(&from_right) && (p.3..=p.4).contains(&y)).map(|p| p.0)
}
/// The slot that an item is worn in when it was copied over `slot`. Nothing when it cannot be there, or when it is not
/// clear which weapon set the inventory shows. `of_build` is the kind of item that the build has in a slot.
pub fn worn_in(slot: &str, gear: &Gear, worn: &BTreeMap<&str, &Gear>, of_build: Option<&str>) -> Option<String> {
    let fits = slots(&gear.kind);
    if !fits.contains(&slot) {
        return None;
    }
    let other = format!("{slot} Swap");
    if !fits.contains(&other.as_str()) {
        return Some(slot.into());
    }
    let (first, second) = (worn.get(slot), worn.get(other.as_str()));
    let same = |w: &&&Gear| w.name == gear.name && w.base == gear.base;
    let kind = |w: Option<&&Gear>| w.map(|w| w.kind == gear.kind);
    let exact = |w: Option<&&Gear>| w.is_some_and(|w| w.text == gear.text);
    match (first.filter(same), second.filter(same)) {
        // Such as one of the same unique in each set.
        (Some(_), Some(_)) if exact(first) => return Some(slot.into()),
        (Some(_), Some(_)) => return exact(second).then_some(other),
        (Some(_), None) => return Some(slot.into()),
        (None, Some(_)) => return Some(other),
        (None, None) => {}
    }
    match (kind(first), kind(second)) {
        (Some(true), None | Some(false)) => Some(slot.into()),
        (Some(false), Some(true)) => Some(other),
        (None, None | Some(false)) if of_build.is_none_or(|k| k == gear.kind) => Some(slot.into()),
        _ => None,
    }
}
