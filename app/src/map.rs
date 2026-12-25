//! The passive tree map.

use crate::guide::passive::Looks;
use crate::pictures::{self, Pic};
use crate::theme::{self, MAP, NEXT, look};
use autobuild_core::build::Set;
use autobuild_core::data::{Node, NodeKind};
use autobuild_core::jewels::{self, Says};
use autobuild_core::tracker::Tracker;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Shape, Stroke, Vec2, pos2, vec2};
use std::collections::HashMap;

pub struct MapView {
    /// The tree position in the middle of the view, and points per tree unit.
    pub centre: Pos2,
    pub zoom: f32,
    pub search: String,
    /// Arcs, worked out once.
    arcs: HashMap<usize, Vec<Pos2>>,
    fit_next: bool,
    /// The node that was clicked. Its tooltip stays open.
    pub picked: Option<u32>,
    /// What the nodes with a tooltip do for the character.
    pub looks: Looks,
}
impl Default for MapView {
    fn default() -> Self {
        MapView { centre: Pos2::ZERO, zoom: 0.05, search: String::new(), arcs: HashMap::new(), fit_next: true, picked: None, looks: Looks::default() }
    }
}

fn at(n: &Node) -> Pos2 {
    pos2(n.x, n.y)
}
pub fn radius(k: NodeKind) -> f32 {
    match k {
        NodeKind::Small => 44.0,
        NodeKind::Notable => 80.0,
        NodeKind::Key => 105.0,
        NodeKind::Jewel => 78.0,
        NodeKind::Start => 115.0,
    }
}
/// The short way round a circle of radius `r` from `p` to `q`.
fn arc(p: Pos2, q: Pos2, r: f32, sweep: bool) -> Vec<Pos2> {
    let (d, mid) = (q - p, p + (q - p) * 0.5);
    let len = d.length();
    let h = (r * r - len * len / 4.0).max(0.0).sqrt() * if sweep { 1.0 } else { -1.0 };
    let c = mid + vec2(-d.y, d.x) / len * h;
    let (a, b) = ((p - c).angle(), (q - c).angle());
    let mut turn = b - a;
    if turn > std::f32::consts::PI {
        turn -= std::f32::consts::TAU;
    } else if turn < -std::f32::consts::PI {
        turn += std::f32::consts::TAU;
    }
    let n = (turn.abs() * 10.0).ceil().max(2.0) as usize;
    (0..=n).map(|i| c + Vec2::angled(a + turn * i as f32 / n as f32) * (p - c).length()).collect()
}

/// Where to put a box so that it is inside `view` and does not cover the node: right, left, below or above it.
/// When it fits nowhere, the side with the most room is used, and staying inside comes first.
fn beside(node: Pos2, gap: f32, size: Vec2, view: Rect) -> Pos2 {
    let into = |low: f32, high: f32, size: f32, x: f32| x.min(high - size).max(low);
    let (x, y) = (into(view.left(), view.right(), size.x, node.x - size.x / 2.0), into(view.top(), view.bottom(), size.y, node.y - size.y / 2.0));
    let sides = [
        (view.right() - node.x - gap - size.x, pos2(node.x + gap, y)),
        (node.x - gap - size.x - view.left(), pos2(node.x - gap - size.x, y)),
        (view.bottom() - node.y - gap - size.y, pos2(x, node.y + gap)),
        (node.y - gap - size.y - view.top(), pos2(x, node.y - gap - size.y)),
    ];
    let best = || sides.iter().max_by(|a, b| a.0.total_cmp(&b.0)).expect("four sides");
    let p = sides.iter().find(|s| s.0 >= 0.0).unwrap_or_else(best).1;
    pos2(into(view.left(), view.right(), size.x, p.x), into(view.top(), view.bottom(), size.y, p.y))
}

/// Remembers where labels are, so they do not cover each other.
#[derive(Default)]
struct Labels(Vec<Rect>);
impl Labels {
    #[allow(clippy::too_many_arguments)]
    fn put(&mut self, p: &egui::Painter, clip: Rect, text: &str, at: Pos2, gap: f32, size: f32, colour: Color32, boxed: bool) {
        let g = p.layout_no_wrap(text.to_owned(), if boxed { FontId::new(size, theme::bold()) } else { FontId::proportional(size) }, colour);
        let s = g.size();
        let spots = [vec2(gap, -s.y / 2.0), vec2(-gap - s.x, -s.y / 2.0), vec2(-s.x / 2.0, -gap - s.y), vec2(-s.x / 2.0, gap), vec2(gap, -s.y - 4.0), vec2(gap, 4.0), vec2(-gap - s.x, -s.y - 4.0), vec2(-gap - s.x, 4.0)];
        for o in spots {
            let r = Rect::from_min_size(at + o, s).expand2(vec2(4.0, 1.0));
            if clip.contains_rect(r) && !self.0.iter().any(|b| b.intersects(r)) {
                self.0.push(r);
                p.rect_filled(r, 3.0, if boxed { MAP } else { MAP.gamma_multiply(0.75) });
                p.galley(at + o, g, colour);
                return;
            }
        }
    }
}

impl MapView {
    pub fn show_nodes(&mut self, t: &Tracker, ids: impl IntoIterator<Item = u32>, view: Vec2, max_zoom: f32) {
        let mut r = Rect::NOTHING;
        ids.into_iter().filter_map(|i| t.data.node(i)).for_each(|n| r.extend_with(at(n)));
        if r.is_finite() {
            self.centre = r.center();
            self.zoom = (view.x / (r.width() + 1500.0)).min(view.y / (r.height() + 1500.0)).clamp(0.02, max_zoom);
        }
    }
    pub fn go_to(&mut self, t: &Tracker, id: u32) {
        if let Some(n) = t.data.node(id) {
            (self.centre, self.zoom, self.fit_next) = (at(n), 0.2, false);
        }
    }
    /// Goes to a node and opens its tooltip. When others share its name, `same` marks them all.
    pub fn find(&mut self, t: &Tracker, id: u32, same: Option<&str>) {
        self.go_to(t, id);
        self.picked = Some(id);
        self.search = same.unwrap_or_default().to_owned();
    }
    /// Where the map is, once it has been shown.
    pub fn place(&self) -> Option<(f32, f32, f32)> {
        Some((self.centre.x, self.centre.y, self.zoom)).filter(|p| !self.fit_next && p.0.is_finite() && p.1.is_finite() && p.2.is_finite())
    }
    pub fn put_back(&mut self, (x, y, zoom): (f32, f32, f32)) {
        (self.centre, self.zoom, self.fit_next) = (pos2(x, y), zoom.clamp(0.02, 0.6), false);
    }
    /// The whole route, or when following a character, what it has and what comes next.
    pub fn frame_progress(&mut self, t: &Tracker, view: Vec2) {
        match &t.me {
            Some(me) if t.own() => self.show_nodes(t, me.have.iter().chain(&t.next_ids).copied(), view, 0.14),
            _ => self.frame_route(t, view),
        }
    }
    pub fn frame_route(&mut self, t: &Tracker, view: Vec2) {
        self.show_nodes(t, t.build().route.keys().copied(), view, 0.14);
    }

    /// The full map, which can be moved and zoomed.
    pub fn ui(&mut self, ui: &mut egui::Ui, t: &Tracker, recentre: &mut bool, size: Vec2) -> Response {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        if std::mem::take(&mut self.fit_next) || std::mem::take(recentre) {
            self.frame_progress(t, size);
        }
        if resp.dragged() {
            self.centre -= resp.drag_delta() / self.zoom;
        }
        let hover = resp.hover_pos();
        if let Some(p) = hover {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let k = pinch * (scroll * 0.004).exp();
            if k != 1.0 {
                let world = self.to_world(rect, p);
                self.zoom = (self.zoom * k).clamp(0.02, 0.6);
                self.centre = world - (p - rect.center()) / self.zoom;
            }
        }
        let picked = self.picked.and_then(|id| t.data.node(id));
        let tip = picked.and_then(|n| self.pinned_tip(ui, t, rect, n));
        // The map can be moved and zoomed through the tooltip, but not the nodes under it clicked.
        let covered = hover.is_some_and(|p| tip.is_some_and(|r| r.contains(p)));
        let over = hover.filter(|_| !covered).and_then(|p| self.node_at(t, rect, p));
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos().filter(|p| !tip.is_some_and(|r| r.contains(*p)))
        {
            // Not `over`, because after a touch nothing is pointed at any more.
            self.picked = self.node_at(t, rect, p).map(|n| n.id).filter(|id| self.picked != Some(*id));
        }
        if self.picked.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.picked = None;
        }
        self.looks.at(ui, over.map(|n| n.id), self.picked);
        let marked: Vec<_> = [over.map(|n| n.id), self.picked].into_iter().chain(self.looks.way().map(Some)).collect();
        self.draw(ui, t, rect, &marked, true);
        if let Some(n) = over {
            ui.set_cursor_icon(egui::CursorIcon::PointingHand);
            if self.picked != Some(n.id) {
                let resp = resp.clone();
                resp.on_hover_ui_at_pointer(|ui| self.full_tip(ui, t, n));
            }
        }
        resp
    }
    /// The tooltip of the clicked node, next to it for as long as the node is in view. Gives the place it takes up.
    fn pinned_tip(&self, ui: &egui::Ui, t: &Tracker, rect: Rect, n: &Node) -> Option<Rect> {
        let (c, view) = (self.to_screen(rect, at(n)), rect.intersect(ui.clip_rect()));
        if !view.contains(c) {
            return None;
        }
        let id = ui.scope_id().with(("node", n.id));
        // The size is known from the second frame on. egui keeps the first one invisible.
        let size = egui::AreaState::load(ui.ctx(), id).and_then(|a| a.size).unwrap_or_default();
        let gap = (radius(n.kind) * self.zoom.max(0.055) + 6.0).max(27.0) + 8.0;
        let area = egui::Area::new(id).order(egui::Order::Foreground).interactable(false).constrain(false);
        let shown = area.fixed_pos(beside(c, gap, size, view.shrink(6.0))).show(ui.ctx(), |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            egui::Frame::popup(ui.style()).show(ui, |ui| self.full_tip(ui, t, n));
        });
        Some(shown.response.rect)
    }
    fn full_tip(&self, ui: &mut egui::Ui, t: &Tracker, n: &Node) {
        node_tip(ui, t, n);
        if n.kind != NodeKind::Start {
            self.looks.tip(ui, n.id, t.own().then(|| t.got(n.id)));
        }
    }
    /// A close-up of the next few nodes.
    pub fn close_up(ui: &mut egui::Ui, t: &Tracker, ids: &[u32], size: Vec2) -> Response {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        // A page can have many of these, most of them scrolled out of sight.
        if !ui.is_rect_visible(rect) {
            return resp;
        }
        let mut m = MapView::default();
        m.show_nodes(t, ids.iter().copied(), size, 0.2);
        // A socket is no next node, so nothing else on the map would point it out.
        let sockets: Vec<_> = ids.iter().filter(|i| t.data.node(**i).is_some_and(|n| n.kind == NodeKind::Jewel) && !t.next_path.contains(i)).map(|i| Some(*i)).collect();
        m.draw(ui, t, rect, &sockets, false);
        resp
    }

    fn to_screen(&self, r: Rect, p: Pos2) -> Pos2 {
        r.center() + (p - self.centre) * self.zoom
    }
    fn to_world(&self, r: Rect, p: Pos2) -> Pos2 {
        self.centre + (p - r.center()) / self.zoom
    }
    fn node_at<'a>(&self, t: &'a Tracker, rect: Rect, p: Pos2) -> Option<&'a Node> {
        t.data
            .nodes
            .iter()
            .map(|n| (self.to_screen(rect, at(n)).distance(p), n))
            .filter(|(d, n)| *d < (radius(n.kind) * self.zoom + 4.0).max(if t.build().route.contains_key(&n.id) { 13.0 } else { 7.0 }))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| x.1)
    }

    fn draw(&mut self, ui: &egui::Ui, t: &Tracker, rect: Rect, marked: &[Option<u32>], frame: bool) {
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, MAP);
        let (data, build, z) = (t.data, t.build(), self.zoom);
        let start = build.start(data);
        let set = |id: u32| build.route.get(&id).map(|r| r.0).or((id == start).then_some(Set::Shared));
        let seen = rect.expand(700.0 * z);

        // Links, plain ones first so the route is on top.
        let mut layers: [Vec<Shape>; 3] = Default::default();
        for (i, e) in data.edges.iter().enumerate() {
            let (Some(a), Some(b)) = (data.node(e.a), data.node(e.b)) else { continue };
            if !seen.contains(self.to_screen(rect, at(a))) && !seen.contains(self.to_screen(rect, at(b))) {
                continue;
            }
            let both = set(a.id).zip(set(b.id));
            let on = both.is_some() && t.got(a.id) && t.got(b.id);
            let (layer, width, colour) = match both {
                Some((x, y)) => {
                    let c = theme::set_colour(if x == Set::Shared { y } else { x });
                    if on { (2, 26.0, c) } else { (1, 18.0, c.gamma_multiply(0.4)) }
                }
                None => (0, 9.0, Color32::from_rgb(0x2f, 0x36, 0x41)),
            };
            let stroke = Stroke::new((width * z).max(if both.is_some() { 1.3 } else { 0.5 }), colour);
            let (pa, pb) = (at(a), at(b));
            layers[layer].push(match e.radius.filter(|r| *r * 2.0 > pa.distance(pb)) {
                Some(r) => {
                    let pts = self.arcs.entry(i).or_insert_with(|| arc(pa, pb, r, e.sweep));
                    Shape::line(pts.iter().map(|q| rect.center() + (*q - self.centre) * z).collect(), stroke)
                }
                None => Shape::line_segment([self.to_screen(rect, pa), self.to_screen(rect, pb)], stroke),
            });
        }
        p.extend(layers.into_iter().flatten());

        // Nodes
        let find = self.search.trim().to_lowercase();
        let mut order: Vec<_> = data.nodes.iter().filter(|n| seen.contains(self.to_screen(rect, at(n)))).collect();
        order.sort_by_key(|n| set(n.id).is_some());
        for n in &order {
            let (c, set, got) = (self.to_screen(rect, at(n)), set(n.id), t.got(n.id));
            let r = radius(n.kind) * if set.is_some() { z.max(0.055) } else { z };
            let colour = set.map(theme::set_colour);
            let fill = match (got, colour) {
                (true, c) => c.unwrap_or(Color32::WHITE),
                (false, Some(_)) => look().bg,
                (false, None) => Color32::from_rgb(0x2b, 0x32, 0x3d),
            };
            let line = match colour {
                Some(c) => Stroke::new(r * 0.3, c),
                None if n.kind != NodeKind::Small => Stroke::new((12.0 * z).max(0.6), Color32::from_rgb(0x59, 0x64, 0x74)),
                None => Stroke::NONE,
            };
            if n.kind == NodeKind::Jewel {
                p.add(Shape::convex_polygon(vec![c + vec2(0.0, -r), c + vec2(r, 0.0), c + vec2(0.0, r), c + vec2(-r, 0.0)], fill, line));
            } else if theme::clear() && got && set.is_none() {
                // White would pass for the light colour of shared nodes, so these are crossed out instead.
                let d = r.max(4.0);
                p.line_segment([c - vec2(d, d), c + vec2(d, d)], Stroke::new(2.0, Color32::WHITE));
                p.line_segment([c - vec2(d, -d), c + vec2(d, -d)], Stroke::new(2.0, Color32::WHITE));
            } else {
                match set.filter(|_| theme::clear() && n.kind != NodeKind::Start) {
                    Some(Set::One) => _ = p.rect(Rect::from_center_size(c, Vec2::splat(r * 1.8)), 0.0, fill, line, egui::StrokeKind::Middle),
                    Some(Set::Two) => _ = p.add(Shape::convex_polygon(vec![c + vec2(0.0, -r * 1.3), c + vec2(r * 1.2, r * 0.8), c + vec2(-r * 1.2, r * 0.8)], fill, line)),
                    _ => _ = p.circle(c, r, fill, line),
                }
            }
            if t.next_ids.contains(&n.id) && !t.next_path.contains(&n.id) {
                p.circle_stroke(c, r * 1.9, Stroke::new(r * 0.35, Color32::WHITE));
            }
            let hit = find.len() > 2 && (n.name.to_lowercase().contains(&find) || n.stats.iter().any(|s| s.to_lowercase().contains(&find)));
            if hit || marked.contains(&Some(n.id)) {
                p.circle_stroke(c, r + 6.0, Stroke::new(3.0, Color32::WHITE));
            }
        }

        // The very next node gets a solid blue marker, and the ones after it are numbered in order.
        let mut labels = Labels::default();
        let next: Vec<_> = t.next_path.iter().filter_map(|i| data.node(*i)).map(|n| (n, self.to_screen(rect, at(n)))).collect();
        let mut shown: Vec<(usize, &Node, Pos2)> = vec![];
        for (i, (n, c)) in next.iter().enumerate() {
            if i == 0 || !shown.iter().any(|s| s.2.distance(*c) < if s.0 == 0 { 28.0 } else { 23.0 }) {
                shown.push((i, n, *c));
                labels.0.push(Rect::from_center_size(*c, Vec2::splat(if i == 0 { 34.0 } else { 26.0 })));
            }
        }
        for (i, _, c) in shown.iter().rev() {
            let first = *i == 0;
            if first {
                p.circle_filled(*c, 27.0, NEXT.gamma_multiply(0.28));
            }
            p.circle(*c, if first { 15.0 } else { 11.0 }, if first { NEXT } else { MAP }, Stroke::new(if first { 3.0 } else { 2.5 }, if first { Color32::WHITE } else { NEXT }));
            p.text(*c, Align2::CENTER_CENTER, i + 1, FontId::new(if first { 17.0 } else { 13.0 }, theme::bold()), if first { Color32::from_rgb(0x0b, 0x1a, 0x26) } else { NEXT });
        }
        for (i, n, c) in &shown {
            if *i == 0 {
                labels.put(&p, rect, &format!("Next: {}", n.name), *c, 24.0, 16.0, NEXT, true);
            } else {
                labels.put(&p, rect, &n.name, *c, 17.0, 14.0, Color32::from_rgb(0xbf, 0xe2, 0xfb), true);
            }
        }
        // Names and levels. Small nodes on the route show theirs once there is room.
        for n in order.iter().rev() {
            let route = build.route.get(&n.id);
            let small = n.kind == NodeKind::Small;
            if t.next_path.contains(&n.id) || (small && (route.is_none() || z < 0.1)) || (route.is_none() && z < 0.13) {
                continue;
            }
            let text = match route {
                Some((_, l)) if small && z < 0.19 => l.to_string(),
                Some((_, l)) if n.kind == NodeKind::Jewel => t.socket_at(n.id).and_then(|s| s.wish).map_or_else(|| format!("{l} {}", n.name), |w| format!("{l} {} jewel", jewels::name(w))),
                Some((_, l)) => format!("{l} {}", n.name),
                None if n.id == start => format!("{} start", build.start_class(data)),
                None if n.kind == NodeKind::Start => continue,
                None => n.name.clone(),
            };
            let colour = if t.got(n.id) {
                set(n.id).map_or(Color32::WHITE, theme::set_colour)
            } else if route.is_some() {
                look().ink
            } else {
                look().dim
            };
            let r = radius(n.kind) * if route.is_some() { z.max(0.055) } else { z };
            labels.put(&p, rect, &text, self.to_screen(rect, at(n)), r + 6.0, 14.0, colour, false);
        }
        if frame {
            p.rect_stroke(rect, 0.0, Stroke::new(1.0, look().line), egui::StrokeKind::Inside);
        }
    }
}

pub fn node_tip(ui: &mut egui::Ui, t: &Tracker, n: &Node) {
    let b = t.build();
    let mut kind = match b.route.get(&n.id) {
        Some((s, l)) => format!("{}, take at level {l}", theme::set_name(*s)),
        None if n.kind == NodeKind::Start => "Where the tree begins".into(),
        None if t.got(n.id) => "Taken, but not on this route".into(),
        None => "Not on this route".into(),
    };
    if t.own() && b.route.contains_key(&n.id) {
        kind += if t.guessed.contains(&n.id) {
            ". You have this, judging by nearby points"
        } else if t.got(n.id) {
            ". You have this"
        } else {
            ". Not taken yet"
        };
    }
    kind += match n.kind {
        NodeKind::Key => ". Keystone",
        NodeKind::Notable => ". Notable",
        NodeKind::Jewel => ". Jewel socket",
        _ => "",
    };
    let socket = t.socket_at(n.id);
    let lines = match b.attributes.get(&n.id) {
        Some(a) if n.name == "Attribute" => vec![format!("This build picks {a}")],
        _ => match socket.as_ref().and_then(|s| s.wish.map(|w| (s, w))) {
            Some((s, w)) => {
                std::iter::once(if s.says == Says::Build { format!("This build has {} here:", jewels::name(w)) } else { format!("Suggested: {} with", jewels::name(w)) }).chain(w.mods.iter().cloned()).collect()
            }
            None => n.stats.clone(),
        },
    };
    if let Some(m) = socket.as_ref().filter(|s| s.taken).and_then(|s| s.mine) {
        kind += &format!(". You have {} in it", m.name);
    }
    let why = b.guide.as_ref().and_then(|g| g.node_notes.get(&n.name)).map_or("", String::as_str);
    tip(ui, Pic::node(n), &n.name, &kind, &lines, why);
}

/// Works something out for a tooltip and keeps the answer for as long as the same thing is asked for, because a tooltip is
/// drawn many times. Only the last answer to each `what` is kept.
pub fn kept<T: Clone + Send + Sync + 'static>(ui: &egui::Ui, what: &str, about: &str, level: u8, find: impl FnOnce() -> T) -> T {
    let id = egui::Id::unique(("kept", what));
    if let Some((a, l, known)) = ui.data(|d| d.get_temp::<(String, u8, T)>(id))
        && a == about
        && l == level
    {
        return known;
    }
    let new = find();
    ui.data_mut(|d| d.insert_temp(id, (about.to_owned(), level, new.clone())));
    new
}

/// The large popup used for nodes, gems and gear: its picture and name, what it does, and why this build has it.
pub fn tip(ui: &mut egui::Ui, pic: Pic, title: &str, kind: &str, lines: &[String], why: &str) {
    ui.set_max_width(ui.max_rect().width().min(400.0));
    ui.spacing_mut().item_spacing.y = 5.0;
    ui.horizontal_top(|ui| {
        if !matches!(pic, Pic::None) {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
            pictures::of(ui.ctx()).draw(ui.painter(), pic, r.center(), 44.0, false);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(theme::head(title, 18.0));
            ui.label(theme::dim(kind).size(14.0));
        });
    });
    if !lines.is_empty() {
        ui.separator();
    }
    for l in lines {
        ui.label(egui::RichText::new(l).color(theme::STAT));
    }
    if !why.is_empty() {
        ui.separator();
        ui.label(why);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tooltip_stays_in_view_and_off_its_node() {
        let view = Rect::from_min_max(pos2(200.0, 100.0), pos2(1000.0, 700.0));
        let (size, gap) = (vec2(380.0, 240.0), 35.0);
        for x in (200..=1000).step_by(20) {
            for y in (100..=700).step_by(20) {
                let node = pos2(x as f32, y as f32);
                let tip = Rect::from_min_size(beside(node, gap, size, view), size);
                assert!(view.expand(0.01).contains_rect(tip), "{node:?} {tip:?}");
                assert!(tip.distance_to_pos(node) >= gap - 0.01, "{node:?} {tip:?}");
            }
        }
    }

    #[test]
    fn a_tooltip_that_fits_nowhere_still_starts_in_view() {
        let view = Rect::from_min_max(pos2(0.0, 0.0), pos2(300.0, 200.0));
        assert_eq!(beside(pos2(150.0, 100.0), 35.0, vec2(400.0, 300.0), view), pos2(0.0, 0.0));
    }

    /// Touches or clicks the map at one place, one event a frame.
    fn press(ctx: &egui::Context, m: &mut MapView, t: &Tracker, events: Vec<egui::Event>) {
        for e in events.into_iter().map(|e| vec![e]).chain([vec![], vec![]]) {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))), events: e, ..Default::default() };
            ctx.run_ui(input, |ui| _ = m.ui(ui, t, &mut false, vec2(900.0, 700.0))).textures_delta.clear();
        }
    }

    #[test]
    fn a_node_is_picked_by_mouse_and_by_touch() {
        let (ctx, t, mut m) = (egui::Context::default(), Tracker::new(Default::default()), MapView::default());
        ctx.add_font(egui::epaint::text::FontInsert::new(
            "bold",
            egui::FontData::from_static(include_bytes!("../../assets/Inter-SemiBold.otf")),
            vec![egui::epaint::text::InsertFontFamily { family: theme::bold(), priority: egui::epaint::text::FontPriority::Highest }],
        ));
        press(&ctx, &mut m, &t, vec![]);
        let id = *t.build().route.keys().next().unwrap();
        m.go_to(&t, id);
        let (pos, away) = (pos2(450.0, 350.0), pos2(5.0, 695.0));
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        // A finger is gone as soon as it is lifted, so nothing is pointed at after that.
        let touch = |pos| [egui::Event::PointerMoved(pos), button(pos, true)];
        press(&ctx, &mut m, &t, vec![egui::Event::PointerMoved(pos), button(pos, true), button(pos, false)]);
        assert_eq!(m.picked, Some(id));
        press(&ctx, &mut m, &t, vec![egui::Event::PointerMoved(away), button(away, true), button(away, false)]);
        assert_eq!(m.picked, None);
        press(&ctx, &mut m, &t, touch(pos).to_vec());
        let input = egui::RawInput { events: vec![button(pos, false), egui::Event::PointerGone], ..Default::default() };
        ctx.run_ui(input, |ui| _ = m.ui(ui, &t, &mut false, vec2(900.0, 700.0))).textures_delta.clear();
        assert_eq!(m.picked, Some(id));
    }
}
