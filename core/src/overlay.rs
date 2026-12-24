//! Decides when and where the overlay draws a box around the next passive node.
//!
//! It never looks at the game's screen or memory. It knows the tree's shape, and where the pointer was
//! when a point was spent, so it can work out where the next node is from there.

use crate::data::GameData;
use serde::{Deserialize, Serialize};

pub type Point = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// The game came to the front, or left it.
    Front(bool),
    TreeKey,
    Escape,
    Enter,
    /// The game's own copy keys, Ctrl and C.
    Copy,
    /// The key that shows what the copied item sells for.
    Similar,
    /// A point was just spent, so the tree must be open.
    Spent,
    Zone,
    /// The person corrected it by hand.
    Toggle,
}

/// Whether the passive tree is open, going by key presses and corrected by what the log proves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Panel {
    pub open: bool,
    pub front: bool,
    chat: bool,
}
impl Default for Panel {
    fn default() -> Self {
        Panel { open: false, front: true, chat: false }
    }
}
impl Panel {
    pub fn signal(&mut self, s: Signal) {
        match s {
            Signal::Front(f) => self.front = f,
            Signal::Copy | Signal::Similar => {}
            Signal::Enter => self.chat = !self.chat, // typing in chat must not count as the tree key
            Signal::Escape if self.chat => self.chat = false,
            Signal::Escape => self.open = false,
            Signal::TreeKey if self.chat => {}
            Signal::TreeKey => self.open = !self.open,
            Signal::Spent => (self.open, self.chat) = (true, false),
            Signal::Zone => (self.open, self.chat) = (false, false),
            Signal::Toggle => (self.open, self.chat) = (!self.open, false),
        }
    }
    /// Whether the person is typing in chat, as far as the keys say.
    pub fn chat(&self) -> bool {
        self.chat
    }
    pub fn visible(&self) -> bool {
        self.open && self.front
    }
}

/// The two sides of the screen where the game opens its menus. The stash, shops, skills and the character open on the
/// left, and the inventory on the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}
/// How wide the menu on a side is, for this height of the screen. The game sizes it by the height alone.
pub fn menu_width(height: f32) -> f32 {
    height * 986.0 / 1600.0
}
/// The side that a place across the screen is on, if a menu can be there. On a narrow screen both can reach the
/// middle, and then the nearer one counts.
pub fn side(x: f32, screen: Point) -> Option<Side> {
    let menu = menu_width(screen.1).min(screen.0 / 2.0);
    match x {
        x if !(0.0..screen.0).contains(&x) => None,
        x if x < menu => Some(Side::Left),
        x if x >= screen.0 - menu => Some(Side::Right),
        _ => None,
    }
}

/// How high up the card sits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Up {
    Middle,
    /// This far below the top.
    Top(f32),
}
/// The places that the card can have, by the numbers they are saved under. The first is the usual one.
/// Up to 0.22.0, 0 was the left side and 3 the top.
pub const PLACES: [(u8, &str); 4] = [(0, "Top"), (4, "Left"), (1, "Top left"), (2, "Right")];
/// The number that a saved place goes by now.
pub fn place(saved: u8) -> u8 {
    PLACES.iter().find(|p| p.0 == saved).map_or(0, |p| p.0)
}
pub fn next_place(now: u8) -> u8 {
    let i = PLACES.iter().position(|p| p.0 == place(now)).unwrap_or(0);
    PLACES[(i + 1) % PLACES.len()].0
}

/// The space between the card and the edge of the screen.
const EDGE: f32 = 26.0;
fn home(place: u8, screen: Point, width: f32) -> (f32, Up) {
    match place {
        4 => (EDGE, Up::Middle),
        1 => (EDGE, Up::Top(90.0)),
        2 => (screen.0 - EDGE - width, Up::Middle),
        _ => ((screen.0 - width) / 2.0, Up::Top(110.0)),
    }
}
/// Whether a menu on this side would be under the card.
fn covers(x: f32, screen: Point, width: f32, side: Side) -> bool {
    let menu = menu_width(screen.1);
    match side {
        Side::Left => x < menu,
        Side::Right => x + width > screen.0 - menu,
    }
}
/// Whether the card can be in the way of a menu at all.
pub fn in_the_way(place: u8, screen: Point, width: f32) -> bool {
    let (x, _) = home(place, screen, width);
    covers(x, screen, width, Side::Left) || covers(x, screen, width, Side::Right)
}
/// Where the card's left edge is and how high it sits. `used` is the side where the pointer rests: the card leaves
/// that one, for the free strip between the menus or, where there is none, for the other side.
pub fn card_at(place: u8, screen: Point, width: f32, used: Option<Side>) -> (f32, Up) {
    let (x, up) = home(place, screen, width);
    match used {
        Some(s) if covers(x, screen, width, s) => {
            let middle = home(0, screen, width);
            match s {
                _ if !in_the_way(0, screen, width) => middle,
                Side::Left => (screen.0 - EDGE - width, up),
                Side::Right => (EDGE, up),
            }
        }
        _ => (x, up),
    }
}

/// The top left corner of a card about the item under the pointer. The game puts its own text above the item or beside
/// it, so the card goes below. `size` is the size of the card.
pub fn beside(pointer: Point, screen: Point, size: Point) -> Point {
    // An item is at most this far away from the pointer, for this height of the screen.
    let item = screen.1 * 0.09;
    let (most_x, most_y) = ((screen.0 - EDGE - size.0).max(EDGE), (screen.1 - EDGE - size.1).max(EDGE));
    let y = pointer.1 + item;
    if y <= most_y {
        return ((pointer.0 - size.0 / 2.0).clamp(EDGE, most_x), y);
    }
    // There is no room below, so it goes beside, on the side with more room.
    let x = if pointer.0 > screen.0 / 2.0 { pointer.0 - item - size.0 } else { pointer.0 + item };
    (x.clamp(EDGE, most_x), most_y)
}

/// Which side the pointer rests on. Crossing one for a moment does not count, and neither does leaving it for a moment.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rests {
    pub on: Option<Side>,
    seen: Option<Side>,
    since: f64,
}
impl Rests {
    /// The pointer is there at this time, in seconds. True when that changes where it rests.
    pub fn see(&mut self, side: Option<Side>, time: f64) -> bool {
        const COMES: f64 = 0.35;
        const GOES: f64 = 1.5;
        if side != self.seen {
            (self.seen, self.since) = (side, time);
        }
        let changed = side != self.on && time - self.since >= if side.is_some() { COMES } else { GOES };
        if changed {
            self.on = side;
        }
        changed
    }
}

/// Whether the game runs. While its window is in front there is no question. Otherwise the running programs say it, and
/// those are looked at more often at first, because a game that closes has just been in front.
#[derive(Clone, Copy, Debug)]
pub struct Runs {
    said: Option<bool>,
    every: f64,
    next: f64,
    looks: u8,
}
impl Runs {
    /// `every` is the time between two looks when nothing happens, in seconds.
    pub fn new(every: f64) -> Self {
        Runs { said: None, every, next: 0.0, looks: 0 }
    }
    /// Whether the game is in front at this time, in seconds. `look` is only called when that is due. Gives back
    /// whether the game runs when that is news.
    pub fn see(&mut self, front: bool, time: f64, look: impl FnOnce() -> bool) -> Option<bool> {
        const SOON: f64 = 1.0;
        const LOOKS: u8 = 5;
        let runs = if front {
            (self.next, self.looks) = (time + SOON, 0);
            true
        } else if time >= self.next {
            self.looks = self.looks.saturating_add(1);
            self.next = time + if self.looks < LOOKS { SOON } else { self.every };
            look()
        } else {
            return None;
        };
        (self.said.replace(runs) != Some(runs)).then_some(runs)
    }
}

#[derive(Clone, Copy, Debug)]
struct Fix {
    id: u32,
    at: Point,
    time: f64,
}

/// Where the tree sits on screen: how big it is, and one node whose position is known.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Placement {
    /// Screen points per tree unit.
    pub scale: Option<f32>,
    #[serde(skip)]
    anchor: Option<Fix>,
    #[serde(skip)]
    last: Option<Fix>,
}

fn delta(data: &GameData, from: u32, to: u32) -> Option<Point> {
    let (a, b) = (data.node(from)?, data.node(to)?);
    Some((b.x - a.x, b.y - a.y))
}
/// Compares a step on the tree with one on screen: how far they agree in direction, and the scale.
fn compare(tree: Point, screen: Point) -> (f32, f32, f32, f32) {
    let (d, s) = (tree.0.hypot(tree.1), screen.0.hypot(screen.1));
    ((tree.0 * screen.0 + tree.1 * screen.1) / (d * s), s / d, d, s)
}

impl Placement {
    /// Screen points got `k` times as large, because the person changed the text size.
    pub fn rescale(&mut self, k: f32) {
        self.scale = self.scale.map(|s| s / k);
        for f in [&mut self.anchor, &mut self.last].into_iter().flatten() {
            f.at = (f.at.0 / k, f.at.1 / k);
        }
    }
    pub fn known(&self) -> bool {
        self.scale.is_some() && self.anchor.is_some()
    }
    fn set_scale(&mut self, k: f32) {
        if k > 0.005 && k < 1.0 {
            self.scale = Some(k);
        }
    }
    /// The pointer is on this node right now.
    pub fn line_up(&mut self, id: u32, at: Point, time: f64) {
        self.anchor = Some(Fix { id, at, time });
    }
    /// A point was just spent, so the pointer is on the node that was taken.
    pub fn took(&mut self, data: &GameData, id: u32, at: Point, time: f64) {
        if let Some(p) = self.last.filter(|p| p.id != id && time - p.time < 20.0)
            && let Some(d) = delta(data, p.id, id)
        {
            let (agree, k, dist, moved) = compare(d, (at.0 - p.at.0, at.1 - p.at.1));
            if dist > 150.0 && moved > 12.0 && agree > 0.985 {
                self.set_scale(k);
            }
        }
        // If the tree has not moved, the computed position is steadier than the pointer.
        let mut fix = Fix { id, at, time };
        if let Some(p) = self.position(data, id).filter(|p| (p.0 - at.0).hypot(p.1 - at.1) < 45.0) {
            fix.at = p;
        }
        self.last = Some(Fix { id, at, time });
        self.anchor = Some(fix);
    }
    /// Sets it up from two nodes the person pointed at. False when they do not match the tree.
    pub fn calibrate(&mut self, data: &GameData, a: (u32, Point), b: (u32, Point), time: f64) -> bool {
        let Some(d) = delta(data, a.0, b.0) else { return false };
        let (agree, k, _, moved) = compare(d, (b.1.0 - a.1.0, b.1.1 - a.1.1));
        if moved < 20.0 || agree.is_nan() || agree < 0.97 {
            return false;
        }
        self.set_scale(k);
        self.line_up(b.0, b.1, time);
        true
    }
    /// Where a node is on screen, if that can be worked out.
    pub fn position(&self, data: &GameData, id: u32) -> Option<Point> {
        let (k, a) = (self.scale?, self.anchor?);
        let d = delta(data, a.id, id)?;
        Some((a.at.0 + d.0 * k, a.at.1 + d.1 * k))
    }
}
