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
    pub fn visible(&self) -> bool {
        self.open && self.front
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
