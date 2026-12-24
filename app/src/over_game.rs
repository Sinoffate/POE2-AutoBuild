//! What the overlay's window needs on X11 to show over the game without hiding it.

use autobuild_core::overlay::Point;
use eframe::egui::{self, Color32, Rect, Shape, pos2};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{Atom, AtomEnum, ClipOrdering, ConnectionExt as _, CreateWindowAux, Rectangle, WindowClass};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// A part of the window in pixels: left, top, width and height.
type Part = (i16, i16, u16, u16);

/// The overlay's window as the X server knows it.
pub struct Window {
    c: RustConnection,
    id: u32,
    /// Belongs to the program that makes see-through windows work, if there is one.
    compositor: Atom,
    /// What it was cut to. None while it is whole.
    cut: Option<Vec<Part>>,
}
impl Window {
    /// The one of this program with that title. It is looked up because egui does not say which one it is.
    pub fn find(title: &str) -> Option<Self> {
        let (c, screen) = x11rb::connect(None).ok()?;
        let root = c.setup().roots[screen].root;
        let atom = |name: &str| Some(c.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom);
        let (compositor, name, pid) = (atom(&format!("_NET_WM_CM_S{screen}"))?, atom("_NET_WM_NAME")?, atom("_NET_WM_PID")?);
        let has = |w: u32| {
            let named = c.get_property(false, w, name, AtomEnum::ANY, 0, 64).ok()?.reply().ok()?.value == title.as_bytes();
            Some(named && c.get_property(false, w, pid, AtomEnum::CARDINAL, 0, 1).ok()?.reply().ok()?.value32()?.next()? == std::process::id())
        };
        // No window manager puts a frame around it, so it is right under the root. The newest is last.
        let id = c.query_tree(root).ok()?.reply().ok()?.children.into_iter().rev().find(|w| has(*w) == Some(true))?;
        Some(Window { c, id, compositor, cut: None })
    }
    /// Without a compositor nothing is see-through, and the overlay would turn the whole game black. Then only the parts
    /// with something on them stay. It is asked each time, because some desktops stop theirs while a game fills the screen.
    pub fn fit(&mut self, ctx: &egui::Context) {
        let Some(owner) = self.c.get_selection_owner(self.compositor).ok().and_then(|r| r.reply().ok()) else { return };
        let want = (owner.owner == x11rb::NONE).then(|| drawn(ctx));
        if want == self.cut {
            return;
        }
        let _ = match &want {
            Some(parts) => {
                let parts: Vec<_> = parts.iter().map(|&(x, y, width, height)| Rectangle { x, y, width, height }).collect();
                self.c.shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::UNSORTED, self.id, 0, 0, &parts)
            }
            None => self.c.shape_mask(SO::SET, SK::BOUNDING, self.id, 0, 0, x11rb::NONE),
        };
        // Before anything is drawn, so that the game is never covered.
        if self.c.sync().is_ok() {
            self.cut = want;
        }
    }
}

/// Brings a window that just opened in front of the game on KDE. KWin before Plasma 6.4 leaves one like ours below a full
/// screen game until any other closes (https://bugs.kde.org/show_bug.cgi?id=483163), so this opens and closes one that
/// nobody sees, in this corner of the screen. Outside of the screen it does not help.
pub fn come_up(corner: Point) {
    let _ = blink(corner);
}
fn blink(corner: Point) -> Result<(), Box<dyn std::error::Error>> {
    let (c, screen) = x11rb::connect(None)?;
    let root = c.setup().roots[screen].root;
    let atom = |name: &str| c.intern_atom(false, name.as_bytes());
    let (check, name) = (atom("_NET_SUPPORTING_WM_CHECK")?.reply()?.atom, atom("_NET_WM_NAME")?.reply()?.atom);
    let manager = c.get_property(false, root, check, AtomEnum::WINDOW, 0, 1)?.reply()?.value32().and_then(|mut w| w.next()).unwrap_or(root);
    if c.get_property(false, manager, name, AtomEnum::ANY, 0, 64)?.reply()?.value != b"KWin" {
        return Ok(());
    }
    let w = c.generate_id()?;
    // Without a background it would have no picture, and KWin would not count it.
    let aux = CreateWindowAux::new().override_redirect(1).background_pixel(0);
    c.create_window(x11rb::COPY_DEPTH_FROM_PARENT, w, root, corner.0 as i16, corner.1 as i16, 1, 1, 0, WindowClass::INPUT_OUTPUT, 0, &aux)?;
    c.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, w, 0, 0, &[])?; // no click ends there
    c.map_window(w)?;
    c.sync()?;
    std::thread::sleep(Duration::from_millis(60)); // KWin has to see it first
    c.destroy_window(w)?;
    c.sync()?;
    Ok(())
}

/// The parts of the window with something on them.
fn drawn(ctx: &egui::Context) -> Vec<Part> {
    let layers: Vec<_> = std::iter::once(egui::LayerId::background()).chain(ctx.memory(|m| m.layer_ids().collect::<Vec<_>>())).collect();
    let mut parts = vec![];
    ctx.graphics(|g| {
        for s in layers.iter().filter_map(|l| g.get(*l)).flat_map(|l| l.all_entries()) {
            cover(&s.shape, s.clip_rect, &mut parts);
        }
    });
    let k = ctx.pixels_per_point();
    let mut all: Vec<_> = parts.into_iter().map(|r| pixels(r, k)).collect();
    all.sort_unstable();
    all.dedup();
    all
}
fn pixels(r: Rect, k: f32) -> Part {
    let (x, y) = ((r.min.x * k).floor(), (r.min.y * k).floor());
    (x as i16, y as i16, ((r.max.x * k).ceil() - x) as u16, ((r.max.y * k).ceil() - y) as u16)
}
/// Adds what a shape covers. Of a frame that is only its sides, so that what it is around stays in sight.
fn cover(s: &Shape, clip: Rect, out: &mut Vec<Rect>) {
    /// Fainter than this is a glow, which would only be a dark ring here.
    const FAINT: u8 = 128;
    let mut add = |r: Rect| {
        let r = r.intersect(clip);
        if r.is_positive() {
            out.push(r);
        }
    };
    match s {
        Shape::Vec(all) => all.iter().for_each(|s| cover(s, clip, out)),
        Shape::Rect(r) if r.fill == Color32::TRANSPARENT => {
            if r.stroke.color.a() < FAINT {
                return;
            }
            let (o, w) = (r.visual_bounding_rect(), r.stroke.width.max(1.0));
            add(Rect::from_min_max(o.min, pos2(o.max.x, o.min.y + w)));
            add(Rect::from_min_max(pos2(o.min.x, o.max.y - w), o.max));
            add(Rect::from_min_max(o.min, pos2(o.min.x + w, o.max.y)));
            add(Rect::from_min_max(pos2(o.max.x - w, o.min.y), o.max));
        }
        _ => add(s.visual_bounding_rect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{CornerRadius, Stroke, StrokeKind};

    #[test]
    fn only_what_is_drawn_covers_the_game() {
        let screen = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 600.0));
        let at = Rect::from_min_max(pos2(100.0, 100.0), pos2(200.0, 150.0));
        let covers = |s: Shape| {
            let mut out = vec![];
            cover(&s, screen, &mut out);
            out
        };
        assert_eq!(covers(Shape::rect_filled(at, 8.0, Color32::BLACK)), [at]);
        assert!(covers(Shape::rect_filled(screen, 0.0, Color32::TRANSPARENT)).is_empty());
        assert!(covers(Shape::rect_filled(at.translate(egui::vec2(900.0, 0.0)), 0.0, Color32::BLACK)).is_empty());

        // The box around a passive node shows the node, and its glow is left out.
        let frame = |c: Color32| Shape::Vec(vec![Shape::rect_stroke(at, CornerRadius::same(8), Stroke::new(2.0, c), StrokeKind::Middle)]);
        let sides = covers(frame(Color32::WHITE));
        assert_eq!(sides.len(), 4);
        assert!(sides.iter().all(|r| !r.contains(at.center()) && r.width().min(r.height()) == 2.0));
        assert!(covers(frame(Color32::from_white_alpha(60))).is_empty());
    }
    #[test]
    fn a_part_of_a_pixel_counts_as_a_whole_one() {
        let r = pixels(Rect::from_min_max(pos2(10.3, 20.0), pos2(20.1, 30.0)), 1.5);
        assert_eq!(r, (15, 30, 16, 15));
    }
}
