//! The overlay: what it shows, the keys it listens to, and the box around the next node.

use super::loot::LOAD;
use super::{Monitor, Msg, State};
use crate::guide::setup;
use crate::overlay_ui::CARD;
use crate::platform::{self, Seen};
use crate::time::minutes_since;
use autobuild_core::data::NodeKind;
use autobuild_core::gear;
use autobuild_core::overlay::{self, Panel, Point, Side, Signal};
use autobuild_core::tracker::Lacking;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Guide,
    Hide,
    CopyName,
    /// Copies the chat command that loads a new loot filter.
    CopyLoad,
    LineUp,
    ToggleBox,
    SetUp,
    Done,
    MoveCard,
    Wear,
    Names,
}

/// How long the line about a death shows. It should still be there after the way back to the fight.
const DIED_FOR: Duration = Duration::from_secs(45);

pub struct SetUp {
    pub nodes: [u32; 2],
    pub first: Option<Point>,
}

pub struct Overlay {
    pub panel: Panel,
    pub set_up: Option<SetUp>,
    pub hidden: bool,
    /// The game does not run, so there is nothing to show it over. False as long as that is not known.
    pub(super) game_closed: bool,
    /// Its top left corner in pixels, and its pixels per point.
    pub at: Option<(Point, f32)>,
    /// The name of the screen where an item was last copied in the game.
    pub(super) game_on: Option<String>,
    /// What it tells the person.
    pub note: String,
    pub keys_watched: bool,
    /// Points are being spent without the tree key being noticed, so it may be another key.
    ask_key: bool,
    pub box_until: Option<Instant>,
    /// What the character was missing when it last died, and until when that shows.
    pub died: Option<(String, Instant)>,
    pub glow_from: Option<Instant>,
    /// The side where the pointer rests, so the card is not there.
    pub used: Option<Side>,
    /// The screen on which the watcher looks where the pointer rests. None while the card is in nobody's way.
    looks: platform::Looks,
    /// This system cannot watch keys.
    pub no_keys: bool,
    /// When chat was opened, as far as the keys say.
    pub(super) typing_from: Option<Instant>,
    keys_run: Arc<AtomicU64>,
    last_title: String,
    started: Instant,
}
impl Default for Overlay {
    fn default() -> Self {
        Overlay {
            panel: Panel::default(),
            set_up: None,
            hidden: false,
            game_closed: false,
            at: None,
            game_on: None,
            note: String::new(),
            keys_watched: false,
            ask_key: false,
            box_until: None,
            died: None,
            glow_from: None,
            used: None,
            looks: Arc::default(),
            no_keys: false,
            typing_from: None,
            keys_run: Arc::default(),
            last_title: String::new(),
            started: Instant::now(),
        }
    }
}
impl Overlay {
    /// Closes the box and takes the line about a death away when their time is over.
    pub(super) fn close_in_time(&mut self) {
        if self.box_until.is_some_and(|t| t <= Instant::now()) {
            self.box_until = None;
            self.panel.open = false;
        }
        self.died.take_if(|d| d.1 <= Instant::now());
    }
    /// Lights up the card when the step is a new one. `news` is false while the app catches up with the log.
    pub(super) fn step_is(&mut self, title: String, news: bool, live: bool) {
        if title != self.last_title {
            if news && (!self.last_title.is_empty() || live) {
                self.glow_from = Some(Instant::now());
            }
            self.last_title = title;
        }
    }
    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }
}

#[cfg(test)]
impl Overlay {
    pub fn watched_near(&self) -> Option<(Point, f32, Instant)> {
        self.looks.lock().unwrap().near
    }
}

/// After Enter, Ctrl+C is taken for copying chat this long.
const TYPING: Duration = Duration::from_secs(20);

impl State {
    pub fn set_overlay(&mut self, on: bool) {
        self.settings.overlay = on;
        self.watch_keys();
        if on {
            self.overlay.note = if self.settings.placement.scale.is_some() { String::new() } else { "Press Alt+Shift+K with the passive tree open to set up the box.".into() };
        }
        self.touch();
    }
    /// Whether the overlay is on the screen: it is on, and the game is there.
    pub fn overlay_shows(&self) -> bool {
        self.settings.overlay && !self.waits_for_game()
    }
    /// Whether the overlay is on, but not on the screen, because the game is closed. Its setup needs something to place.
    pub fn waits_for_game(&self) -> bool {
        self.settings.overlay && self.overlay.game_closed && self.settings.setup != Some(setup::OVERLAY)
    }
    /// The game was started or closed. What was open in it is not open the next time.
    pub(super) fn game_runs(&mut self, on: bool) {
        self.overlay.game_closed = !on;
        if !on {
            self.items.until = None;
            self.overlay.panel.signal(Signal::Zone);
            (self.overlay.set_up, self.overlay.box_until, self.overlay.died) = (None, None, None);
        }
    }
    pub fn tree_key(&self) -> u8 {
        self.settings.tree_key.unwrap_or(b'P')
    }
    pub fn choose_tree_key(&mut self, key: u8) {
        self.settings.tree_key = Some(key);
        if std::mem::take(&mut self.overlay.ask_key) {
            self.overlay.note.clear();
        }
        self.watch_keys();
        self.touch();
    }
    /// Watches the keys as they are set now, or stops when nothing needs them.
    pub fn watch_keys(&mut self) {
        let mine = self.overlay.keys_run.fetch_add(1, Ordering::Relaxed) + 1; // stops the watcher that is running
        self.watch_near(None);
        if !self.settings.overlay && self.settings.no_compare {
            return;
        }
        self.overlay.used = None; // a new watcher starts from nothing
        let (run, post) = (self.overlay.keys_run.clone(), self.post.clone());
        platform::watch_keys(self.tree_key(), self.worth_key(), self.overlay.looks.clone(), move |s| {
            let current = run.load(Ordering::Relaxed) == mine;
            if current {
                post.send(match s {
                    Seen::Key(s) => Msg::Key(s),
                    Seen::Rests(side) => Msg::Rests(side),
                    Seen::Left => Msg::LeftItem,
                    Seen::Runs(on) => Msg::Game(on),
                });
            }
            current
        });
    }
    /// Has the pointer watched only while the card can be in the way of a menu. `size` is the screen's, in points.
    pub fn watch_sides(&mut self, m: &Monitor, size: Point) {
        let s = &self.settings;
        let need = s.overlay && !s.card_stays && !self.overlay.hidden && !self.overlay.panel.open && overlay::in_the_way(s.card_place, size, CARD);
        let k = if platform::POINTER_IN_POINTS { m.scale } else { 1.0 };
        let on = need.then_some(((m.origin.0 / k, m.origin.1 / k), (m.size.0 / k, m.size.1 / k)));
        self.overlay.looks.lock().unwrap_or_else(PoisonError::into_inner).sides = on;
        // Otherwise the watcher says when the pointer has left. Until then it would not say again that it is there.
        if s.card_stays {
            self.overlay.used = None;
        }
    }
    /// Has it said when the pointer goes this far away from a place.
    pub(super) fn watch_near(&self, near: Option<(Point, f32, Instant)>) {
        self.overlay.looks.lock().unwrap_or_else(PoisonError::into_inner).near = near;
    }
    /// The pointer is only looked at for as long as the answer shows.
    pub(super) fn watch_near_while_shown(&mut self) {
        let until = self.items.until.filter(|_| self.items.in_sight());
        if let Some(near) = &mut self.overlay.looks.lock().unwrap_or_else(PoisonError::into_inner).near
            && let Some(t) = until
        {
            near.2 = t;
        }
        if std::mem::replace(&mut self.items.showed, until.is_some()) && until.is_none() {
            self.watch_near(None);
        }
    }
    /// Where the pointer is on the overlay, in points.
    fn pointer(&self) -> Option<Point> {
        self.on_overlay(platform::pointer()?)
    }
    /// Where a place on the desktop is on the overlay, in points.
    pub fn on_overlay(&self, p: Point) -> Option<Point> {
        let (at, scale) = self.overlay.at?;
        // The system's points do not grow with the text size.
        let k = if platform::POINTER_IN_POINTS { scale / self.settings.zoom.unwrap_or(1.0) } else { 1.0 };
        Some(((p.0 * k - at.0) / scale, (p.1 * k - at.1) / scale))
    }
    /// Shows what the character was missing when it died. With nothing missing, a line from an earlier death goes away too.
    pub(super) fn died(&mut self, l: &Lacking) {
        let ago = minutes_since(&l.saved).map(gear::ago).unwrap_or_default();
        self.overlay.died = l.line(&ago).map(|line| (line, Instant::now() + DIED_FOR));
    }
    pub(super) fn took(&mut self, id: u32) {
        // A point can only be spent with the tree open, so its key was missed.
        self.overlay.ask_key |= self.overlay.keys_watched && !self.overlay.panel.open && self.settings.tree_key.is_none();
        self.overlay.panel.signal(Signal::Spent);
        let (now, data) = (self.overlay.now(), self.tracker.data);
        if let Some(p) = self.pointer() {
            self.settings.placement.took(data, id, p, now);
        }
        if !self.overlay.keys_watched {
            self.overlay.box_until = Some(Instant::now() + Duration::from_secs(10));
        }
        if self.settings.placement.scale.is_some() {
            self.overlay.note.clear();
            if self.overlay.ask_key {
                self.overlay.note = format!("Does {} open your passive tree? If not, choose your key in the guide, under Settings. Then the box shows by itself.", platform::key_name(self.tree_key()));
            }
        }
    }
    pub fn shortcut(&mut self, s: Shortcut) {
        match s {
            Shortcut::Guide => self.raise = true,
            Shortcut::Hide => self.overlay.hidden = !self.overlay.hidden,
            Shortcut::MoveCard => {
                self.settings.card_place = overlay::next_place(self.settings.card_place);
                self.touch();
            }
            Shortcut::Done => match self.tracker.steps.first().and_then(|s| s.tick.clone()) {
                Some(k) => self.done(&k),
                None => self.overlay.note = "This step finishes by itself when the game log shows it.".into(),
            },
            Shortcut::CopyName => {
                if let Some(id) = self.tracker.next_path.first() {
                    let name = self.node_label(*id);
                    self.post.ctx.copy_text(name.clone());
                    self.overlay.note = format!("Copied \"{name}\". Paste it into the tree search in game.");
                }
            }
            Shortcut::CopyLoad => {
                self.post.ctx.copy_text(LOAD.to_owned());
                self.loot.load_until = None;
                self.overlay.note = format!("Copied {LOAD}. Paste it into the game's chat.");
            }
            Shortcut::ToggleBox => {
                self.overlay.panel.signal(Signal::Toggle);
                if self.overlay.panel.open && !self.settings.placement.known() {
                    self.overlay.note = "Point at your last node and press Alt+Shift+A.".into();
                }
            }
            Shortcut::Wear => match self.items.compared.as_ref().and_then(|r| r.wear_in().map(str::to_owned)) {
                Some(slot) => {
                    self.wear(&slot);
                    self.items.until = None;
                }
                None => self.overlay.note = "Point at an item and press Ctrl+C first.".into(),
            },
            Shortcut::Names => self.hide_names(!self.settings.hide_names),
            Shortcut::LineUp => self.line_up(),
            Shortcut::SetUp => self.set_up_step(),
        }
    }
    fn line_up(&mut self) {
        if self.settings.placement.scale.is_none() {
            return self.set_up_step();
        }
        let (Some(id), Some(p)) = (self.tracker.last_taken(), self.pointer()) else {
            self.overlay.note = "No allocated node is known yet.".into();
            return;
        };
        self.settings.placement.line_up(id, p, self.overlay.now());
        self.overlay.panel.open = true;
        self.overlay.note = format!("Lined up on {}.", self.node_label(id));
    }
    /// Asks for two nodes the character owns, far enough apart to measure the tree's size.
    fn set_up_step(&mut self) {
        let Some(p) = self.pointer() else {
            self.overlay.note = "The pointer's position cannot be read on this desktop, so the box is not available.".into();
            return;
        };
        self.overlay.note.clear();
        match self.overlay.set_up.take() {
            None => {
                let t = &self.tracker;
                let dist = |a: u32, b: u32| {
                    let (Some(a), Some(b)) = (t.data.node(a), t.data.node(b)) else { return 0.0 };
                    (a.x - b.x).hypot(a.y - b.y)
                };
                let named: Vec<u32> = t.me.iter().flat_map(|m| m.have.iter().copied()).chain([t.build().start(t.data)]).filter(|i| t.data.node(*i).is_some_and(|n| n.kind != NodeKind::Small)).collect();
                let last = t.last_taken();
                let first = named.iter().copied().min_by(|a, b| last.map_or(0.0, |l| dist(*a, l)).total_cmp(&last.map_or(0.0, |l| dist(*b, l))));
                let second = first.and_then(|a| named.iter().copied().filter(|b| dist(a, *b) > 500.0).min_by(|x, y| dist(a, *x).total_cmp(&dist(a, *y))));
                match (first, second) {
                    (Some(a), Some(b)) => self.overlay.set_up = Some(SetUp { nodes: [a, b], first: None }),
                    _ => self.overlay.note = "You need two named nodes first.".into(),
                }
            }
            Some(SetUp { nodes, first: None }) => self.overlay.set_up = Some(SetUp { nodes, first: Some(p) }),
            Some(SetUp { nodes, first: Some(a) }) => {
                let (now, data) = (self.overlay.now(), self.tracker.data);
                if self.settings.placement.calibrate(data, (nodes[0], a), (nodes[1], p), now) {
                    self.overlay.panel.open = true;
                    self.overlay.note = "The box is set up. It shows while the passive tree is open.".into();
                    self.touch();
                } else {
                    self.overlay.note = "Those two points did not match the tree. Press Alt+Shift+K to try again.".into();
                }
            }
        }
    }
    /// A key was pressed in the game. Nothing when keys cannot be watched here.
    pub(super) fn key(&mut self, s: Option<Signal>) {
        let Some(s) = s else {
            (self.overlay.keys_watched, self.overlay.no_keys) = (false, true);
            self.overlay.game_closed = false; // nobody would say that it is back
            self.overlay.note = "The tree key cannot be watched here, so the box shows for 10 seconds after each point. Alt+Shift+T shows it again.".into();
            return;
        };
        self.overlay.keys_watched = true;
        self.overlay.ask_key &= s != Signal::TreeKey;
        self.overlay.panel.signal(s);
        if s == Signal::Enter {
            self.overlay.typing_from = self.overlay.panel.chat().then(Instant::now);
        }
        // Enter also starts the game or closes a question, and a click closes chat. So this does not count for long.
        let typing = self.overlay.panel.chat() && self.overlay.typing_from.is_some_and(|t| t.elapsed() < TYPING);
        match s {
            Signal::Copy if !self.settings.no_compare && !typing => self.compare(None),
            // Only while the item shows, so that a stray press later on opens nothing.
            Signal::Similar if self.items.until.is_some() && self.items.no_item.is_none() => self.see_similar(),
            Signal::Escape => self.items.until = None,
            // Without the overlay nothing of the app belongs over another program.
            Signal::Front(false) if !self.settings.overlay && self.items.in_game => self.items.until = None,
            _ => {}
        }
    }
}
