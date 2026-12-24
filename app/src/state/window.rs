//! The guide window and the monitors: where it was, and where it can come back to.

use super::State;
use crate::platform;
use autobuild_core::overlay::Point;
use std::time::Instant;

/// A monitor, in points on its own scale.
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub name: String,
    /// In pixels.
    pub origin: Point,
    pub size: Point,
    pub scale: f32,
}

/// Whether a window here can be seen and dragged: enough of its title bar is on one of the screens.
pub fn reachable(at: (i32, i32), width: f32, monitors: &[Monitor]) -> bool {
    let (x, y) = (at.0 as f32, at.1 as f32);
    monitors.iter().any(|m| {
        let (left, top) = m.origin;
        let seen = (x + width).min(left + m.size.0) - x.max(left);
        // Windows puts the frame of a window at the edge a few pixels off the screen.
        seen >= 100.0 * m.scale && y >= top - 10.0 * m.scale && y + 40.0 * m.scale <= top + m.size.1
    })
}

impl State {
    /// Remembers the page and the map's position.
    pub fn keep_view(&mut self, page: String, map: Option<(f32, f32, f32)>) {
        let page = Some(page);
        if self.settings.page != page || self.settings.map != map {
            (self.settings.page, self.settings.map) = (page, map);
            self.files.view_unsaved.get_or_insert_with(Instant::now);
        }
    }
    /// Remembers where the window is. `at` is empty where the system does not say.
    /// While it fills `screen`, the last size and corner stay, unless that corner is on another one.
    pub fn keep_window(&mut self, at: Option<(i32, i32)>, size: Point, maximized: bool, screen: Option<Monitor>) {
        let s = &mut self.settings;
        let (place, window) = match (maximized, screen) {
            (false, _) => (at, Some(size)),
            (true, Some(m)) if !s.place.is_some_and(|p| reachable(p, s.window.unwrap_or(size).0 * m.scale, std::slice::from_ref(&m))) => {
                let inside = 40.0 * m.scale;
                (Some(((m.origin.0 + inside) as i32, (m.origin.1 + inside) as i32)), s.window)
            }
            _ => (s.place, s.window),
        };
        if (s.place, s.window, s.maximized) != (place, window, maximized) {
            (s.place, s.window, s.maximized) = (place, window, maximized);
            self.files.view_unsaved.get_or_insert_with(Instant::now);
        }
    }
    /// The screen for the overlay: the chosen one, or else the one where the game was last seen.
    /// While the overlay is off it only shows copied items, and those belong next to the pointer whatever was chosen.
    pub fn monitor(&self) -> Option<&Monitor> {
        let named = |n: &Option<String>| n.as_ref().and_then(|n| self.monitors.iter().find(|m| m.name == *n));
        let (chosen, game) = (named(&self.settings.monitor), named(&self.overlay.game_on));
        if self.settings.overlay { chosen.or(game) } else { game.or(chosen) }.or(self.monitors.first())
    }
    /// Remembers the screen that the game is on, going by the pointer when an item was copied there. Gives the place on
    /// that screen and its size, in pixels.
    pub(super) fn game_is_at(&mut self, p: Point) -> Option<(Point, Point)> {
        let (m, at) = self.monitors.iter().find_map(|m| {
            let k = if platform::POINTER_IN_POINTS { m.scale } else { 1.0 };
            let (x, y) = (p.0 * k - m.origin.0, p.1 * k - m.origin.1);
            ((0.0..m.size.0).contains(&x) && (0.0..m.size.1).contains(&y)).then_some((m, (x, y)))
        })?;
        self.overlay.game_on = Some(m.name.clone());
        Some((at, m.size))
    }
}
