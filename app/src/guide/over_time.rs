//! The Your character over time page: the numbers of each save in Path of Building, and what changed between them.
//! It opens from the Characters page.

use super::*;
use autobuild_core::over_time::{Damage, Numbers, Point, RESISTANCES};
use eframe::egui::{Align2, Rect, Shape, Tooltip};

/// How many saves the list shows at first.
const FIRST: usize = 8;
/// How high the part of a graph with the line is.
const PLOT: f32 = 84.0;
/// One colour for every graph, because each has a name and only one line. Readable for colour-blind players too.
const LINE: Color32 = theme::TEAL;

#[derive(Default)]
pub(super) struct OverTime {
    /// Whose numbers, when a character was chosen, which can have no name. Otherwise it is the one that is followed.
    who: Option<Option<String>>,
    /// The save that the pointer is on, in all the graphs.
    on: Option<usize>,
    /// The one that was removed last.
    removed: Option<Point>,
    all: bool,
}

/// One graph: its name, and the value of each save. There is no line between two values that can't be compared.
struct Graph {
    name: String,
    /// What the value of each save is called, where that is not the same for all of them.
    names: Vec<Option<String>>,
    /// The value, and whether it goes on from the one before.
    values: Vec<Option<(f64, bool)>>,
    percent: bool,
    /// What the numbers up and down start and end with.
    range: (f64, f64),
}

impl Graph {
    fn name(&self, i: usize) -> &str {
        self.names.get(i).and_then(Option::as_deref).unwrap_or(&self.name)
    }
}

/// Such as 1,204 or 1.20M.
fn short(v: f64) -> String {
    match v.abs() {
        ..1e5 => {
            let digits = format!("{:.0}", v.abs());
            let parts: Vec<&str> = digits.as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap_or_default()).collect();
            format!("{}{}", if v <= -0.5 { "−" } else { "" }, parts.join(","))
        }
        1e5..1e6 => format!("{:.0}K", v / 1e3),
        1e6..1e9 => format!("{:.2}M", v / 1e6),
        _ => format!("{:.2}B", v / 1e9),
    }
}
fn shown(v: f64, percent: bool) -> String {
    if percent { format!("{}%", short(v)) } else { short(v) }
}
/// The next round number, for the top of a graph.
fn round_up(v: f64) -> f64 {
    if v <= 0.0 {
        return 1.0;
    }
    let ten = 10f64.powf(v.log10().floor());
    [1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0].into_iter().map(|n| n * ten).find(|n| *n >= v).unwrap_or(v)
}

fn graphs(points: &[&Point]) -> Vec<Graph> {
    let one = |name: String, get: &dyn Fn(&Numbers) -> Option<f64>, goes_on: &dyn Fn(usize) -> bool| {
        let values: Vec<_> = points.iter().enumerate().map(|(i, p)| get(&p.numbers).map(|v| (v, i > 0 && goes_on(i) && get(&points[i - 1].numbers).is_some()))).collect();
        let top = round_up(values.iter().flatten().map(|v| v.0).fold(0.0, f64::max));
        Graph { name, names: vec![], values, percent: false, range: (0.0, top) }
    };
    let damage = |i: usize| points[i].numbers.damage.as_ref();
    let same = |i: usize| damage(i - 1).zip(damage(i)).is_some_and(|(a, b)| a.same(b));
    let name = points.iter().rev().find_map(|p| p.numbers.damage.as_ref()).map_or("Damage".into(), Damage::name);
    let mut all = vec![one(name, &|n| n.damage.as_ref().map(|d| d.value as f64), &same), one("Life".into(), &|n| Some(n.life as f64), &|_| true)];
    all[0].names = points.iter().map(|p| p.numbers.damage.as_ref().map(Damage::name)).collect();
    if points.iter().any(|p| p.numbers.shield > 0) {
        all.push(one("Energy shield".into(), &|n| Some(n.shield as f64), &|_| true));
    }
    // The same range for all of them, so that they can be compared.
    let every = || points.iter().flat_map(|p| p.numbers.resistances).flatten().map(f64::from);
    let range = ((every().fold(0.0, f64::min) / 25.0).floor() * 25.0, (every().fold(75.0, f64::max) / 25.0).ceil() * 25.0);
    for (i, r) in RESISTANCES.iter().enumerate().filter(|(i, _)| points.iter().any(|p| p.numbers.resistances[*i].is_some())) {
        all.push(Graph { percent: true, range, ..one(format!("{r} resistance"), &|n| n.resistances[i].map(f64::from), &|_| true) });
    }
    all.retain(|g| g.values.iter().any(Option::is_some));
    all
}

/// How a number moved from one save to the next, with whether that is better. Nothing when it stayed.
fn moved(before: f64, now: f64, percent: bool) -> Option<(String, bool)> {
    let d = now - before;
    (d.abs() >= 0.5).then(|| (format!("{}{}", if d > 0.0 { "+" } else { "" }, shown(d, percent)), d > 0.0))
}
fn moves(before: &Numbers, now: &Numbers) -> Vec<(String, Option<bool>)> {
    let mut out = vec![];
    match (&before.damage, &now.damage) {
        (Some(a), Some(b)) if a.same(b) => {
            let p = (b.value as f64 / a.value.max(1) as f64 - 1.0) * 100.0;
            if a.value != b.value {
                let by = if p.abs() < 1.0 { "less than 1%".into() } else { format!("{:.0}%", p.abs()) };
                out.push((format!("{} {} {by}", b.name(), if p > 0.0 { "up" } else { "down" }), Some(p > 0.0)));
            }
        }
        (Some(_), Some(b)) => out.push((format!("The damage is now {}: {}", b.name(), short(b.value as f64)), None)),
        (None, Some(b)) => out.push((format!("{}: {}", b.name(), short(b.value as f64)), None)),
        (Some(_), None) => out.push(("No damage in this save".into(), None)),
        (None, None) => {}
    }
    let mut add = |name: &str, a: f64, b: f64, percent| out.extend(moved(a, b, percent).map(|(t, good)| (format!("{name} {t}"), Some(good))));
    add("Life", before.life as f64, now.life as f64, false);
    add("Energy shield", before.shield as f64, now.shield as f64, false);
    for (i, r) in RESISTANCES.iter().enumerate() {
        if let (Some(a), Some(b)) = (before.resistances[i], now.resistances[i]) {
            add(r, a.into(), b.into(), true);
        }
    }
    out
}

impl OverTime {
    pub(super) fn of(who: Option<String>) -> Self {
        OverTime { who: Some(who), ..Default::default() }
    }
    pub(super) fn ui(&mut self, ui: &mut Ui, s: &mut State) {
        let t = &s.tracker;
        let who = self.who.clone().unwrap_or_else(|| t.me.as_ref().map(|m| m.name.clone()));
        let name = who.as_deref().filter(|n| *n != autobuild_core::tracker::IMPORTED).map(|n| format!("{}. ", t.shown(n))).unwrap_or_default();
        title(ui, "Your character over time", &format!("{name}The numbers are Path of Building's, from each time you saved there."));
        if self.removed.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.label(dim("The save is taken out of the graphs. Your file in Path of Building is still there."));
                if ui.button("Undo").clicked()
                    && let Some(p) = self.removed.take()
                {
                    s.tracker.put_point_back(p);
                }
            });
        }
        let points = s.tracker.points(who.as_deref());
        if points.is_empty() {
            ui.label("Nothing here yet. Save your character in Path of Building after you change something, and the app adds a point each time.");
            return;
        }
        if points.len() == 1 {
            ui.label("This is your first save. From the next one on, you see here what changed.");
        }
        let graphs = graphs(&points);
        let mut on = None;
        let wide = ui.available_width() >= 560.0;
        // The damage has a line of its own, and so does life without energy shield. The resistances go in pairs.
        let single = graphs.iter().take_while(|g| !g.percent).count() % 2;
        let (first, rest) = graphs.split_at(if wide { single } else { graphs.len() });
        for g in first {
            on = on.or(self.graph(ui, g, &points));
        }
        for pair in rest.chunks(2) {
            ui.columns(2, |ui| {
                for (ui, g) in ui.iter_mut().zip(pair) {
                    on = on.or(self.graph(ui, g, &points));
                }
            });
        }
        if on != self.on {
            self.on = on;
            ui.ctx().request_repaint(); // the graphs above the pointer are drawn already
        }
        if graphs[0].values.iter().skip(1).any(|v| v.is_some_and(|v| !v.1)) && points.iter().filter(|p| p.numbers.damage.is_some()).count() > 1 {
            ui.label(dim("The damage line stops where another skill was chosen in Path of Building, because the two can't be compared.").size(14.0));
        }
        ui.add_space(6.0);
        ui.label(head("What changed", 17.0));
        ui.label(dim("The newest first. Remove a save that you only made to try something out.").size(14.0));
        ui.spacing_mut().item_spacing.y = 6.0;
        let mut remove = None;
        for i in (0..points.len()).rev().take(if self.all { points.len() } else { FIRST }) {
            if save(ui, points[i], i.checked_sub(1).map(|b| points[b])) {
                remove = Some(points[i].clone());
            }
        }
        if points.len() > FIRST && !self.all && ui.button(format!("Show all {}", points.len())).clicked() {
            self.all = true;
        }
        if let Some(p) = remove {
            self.removed = s.tracker.remove_point(&p);
            self.on = None;
        }
    }

    /// Draws a graph, and says which save the pointer is on.
    fn graph(&self, ui: &mut Ui, g: &Graph, points: &[&Point]) -> Option<usize> {
        let mut on = None;
        card(ui, |ui| {
            let last = g.values.len() - 1;
            let at = self.on.filter(|i| *i <= last).unwrap_or(last);
            let value = g.values[at].map_or("None".into(), |v| shown(v.0, g.percent));
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(head(&value, 17.0));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(dim(g.name(at))).truncate()));
                });
            });
            let (r, all) = ui.allocate_exact_size(vec2(ui.available_width(), PLOT + 22.0), Sense::hover());
            all.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, format!("{}: {}", g.name, spoken(g, points))));
            let small = FontId::proportional(12.5);
            let p = ui.painter();
            let numbers = [g.range.1, g.range.0].map(|v| p.layout_no_wrap(shown(v, g.percent), small.clone(), look().faint));
            let left = r.left() + numbers[0].size().x.max(numbers[1].size().x) + 8.0;
            let plot = Rect::from_min_max(pos2(left + 5.0, r.top() + 8.0), pos2(r.right() - 6.0, r.top() + PLOT - 4.0));
            let y = |v: f64| plot.bottom() - ((v - g.range.0) / (g.range.1 - g.range.0)) as f32 * plot.height();
            let x = |i: usize| if last == 0 { plot.center().x } else { plot.left() + plot.width() * i as f32 / last as f32 };
            for (n, v) in numbers.into_iter().zip([g.range.1, g.range.0]) {
                p.hline(left..=r.right(), y(v), Stroke::new(1.0, look().line));
                p.galley(pos2(left - 8.0 - n.size().x, y(v) - n.size().y / 2.0), n, look().faint);
            }
            if g.range.0 < 0.0 {
                p.hline(left..=r.right(), y(0.0), Stroke::new(1.0, look().line));
            }
            let level = |i: usize| format!("Level {}", points[i].level);
            let below = r.bottom() - 16.0;
            p.text(pos2(if last == 0 { x(0) } else { left }, below), if last == 0 { Align2::CENTER_TOP } else { Align2::LEFT_TOP }, level(0), small.clone(), look().faint);
            if last > 0 {
                p.text(pos2(r.right(), below), Align2::RIGHT_TOP, level(last), small, look().faint);
            }
            on = all.hover_pos().map(|m| if last == 0 { 0 } else { ((m.x - plot.left()) / plot.width() * last as f32).round().clamp(0.0, last as f32) as usize });
            if let Some(i) = self.on.filter(|i| *i <= last) {
                p.vline(x(i), plot.y_range(), Stroke::new(1.0, look().faint));
            }
            let mut line = vec![];
            for (i, v) in g.values.iter().enumerate() {
                if !v.is_some_and(|v| v.1) {
                    p.add(Shape::line(std::mem::take(&mut line), Stroke::new(2.0, LINE)));
                }
                line.extend(v.map(|v| pos2(x(i), y(v.0))));
            }
            p.add(Shape::line(line, Stroke::new(2.0, LINE)));
            // Where there is no room for a dot on each save, those that nothing joins need one.
            let room = plot.width() / last.max(1) as f32 >= 14.0;
            for (i, v) in g.values.iter().enumerate() {
                let Some((v, joined)) = *v else { continue };
                let alone = !joined && !g.values.get(i + 1).is_some_and(|n| n.is_some_and(|n| n.1));
                if room || alone || i == at {
                    p.circle(pos2(x(i), y(v)), if i == at { 5.0 } else { 4.0 }, LINE, Stroke::new(2.0, look().panel));
                }
            }
            if let Some(i) = on {
                Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), all.id.with("tip"), egui::PopupAnchor::Pointer).gap(14.0).show(|ui| {
                    ui.label(head(format!("Level {}, {}", points[i].level, points[i].day()), 15.0));
                    ui.label(value_line(g, i));
                });
            }
        });
        on
    }
}
fn value_line(g: &Graph, i: usize) -> String {
    let now = g.values[i].map_or("none in this save".into(), |v| shown(v.0, g.percent));
    let before = i.checked_sub(1).and_then(|b| g.values[b]).zip(g.values[i]).filter(|(_, v)| v.1).and_then(|(b, v)| moved(b.0, v.0, g.percent));
    format!("{}: {now}{}", g.name(i), before.map_or(String::new(), |b| format!(" ({})", b.0)))
}
/// The same graph in words, for a screen reader.
fn spoken(g: &Graph, points: &[&Point]) -> String {
    let known: Vec<_> = g.values.iter().zip(points).filter_map(|(v, p)| Some((v.as_ref()?.0, p.level))).collect();
    match known[..] {
        [] => "none".into(),
        [(v, level)] => format!("{} at level {level}", shown(v, g.percent)),
        [a, .., b] => format!("from {} at level {} to {} at level {}", shown(a.0, g.percent), a.1, shown(b.0, g.percent), b.1),
    }
}

/// A save in the list, with what is different from the one before. Says whether to remove it.
fn save(ui: &mut Ui, p: &Point, before: Option<&Point>) -> bool {
    let mut remove = false;
    card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                remove = ui.small_button("Remove").clicked();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.label(head(format!("Level {}", p.level), 15.5));
                    ui.add(egui::Label::new(dim(p.day())).truncate());
                });
            });
        });
        let Some(before) = before else {
            ui.label(dim("The first save"));
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            for (text, good) in moves(&before.numbers, &p.numbers) {
                let short = text.len() < 40;
                let label = egui::Label::new(RichText::new(text).color(good.map_or(look().ink, |good| if good { theme::TEAL } else { BAD })));
                // A short one goes to the next line as a whole.
                ui.add(if short { label.extend() } else { label });
            }
        });
        let changes = p.changes_since(before);
        ui.label(dim(if changes.is_empty() { "Nothing else that the app keeps track of, so perhaps a setting in Path of Building".into() } else { changes.join(" · ") }).size(14.0));
    });
    remove
}
