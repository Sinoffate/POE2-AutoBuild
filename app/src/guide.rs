//! The guide window: the side panel, the next step on top, and the Next steps page. The other pages have a file each.

mod ascendancy;
mod builds;
mod campaign;
mod characters;
mod feedback;
mod gems;
mod history;
mod own_notes;
mod play;
mod report;
mod settings;
pub mod setup;
mod tree;
mod updates;

use crate::gear::GearPage;
use crate::map::{self, MapView, tip};
use crate::notes;
use crate::platform;
use crate::state::State;
use crate::theme::{self, BAD, NEXT, card, dim, head, look, row, title};
use crate::time;
use crate::update::{self, Ask, Status};
use autobuild_core::build::{Build, GemRow, Set};
use autobuild_core::data::{GemKind, NodeKind};
use autobuild_core::pob::read_weapon;
use autobuild_core::tracker::{Section, Step, Tracker, gem_key};
use eframe::egui::{self, Align, Color32, ComboBox, Event, FontId, Frame, Layout, RichText, ScrollArea, Sense, Slider, Stroke, TextEdit, Ui, text::LayoutJob, vec2};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Next,
    Tree,
    Campaign,
    Play,
    Gems,
    Ascendancy,
    History,
    Own,
    Gear,
    Fixes,
    Builds,
    Characters,
    Connect,
    Updates,
    Notes,
    Feedback,
}
/// The pages, in the groups they are listed in.
const PAGES: [(&str, &[(Page, &str)]); 3] = [
    (
        "Now",
        &[
            (Page::Next, "Next steps"),
            (Page::Tree, "Passive tree"),
            (Page::Gems, "Gems"),
            (Page::Gear, "Gear"),
            (Page::Campaign, "Campaign"),
            (Page::Ascendancy, "Ascendancy"),
            (Page::Own, "Your notes"),
            (Page::History, "Run history"),
        ],
    ),
    ("Build", &[(Page::Builds, "Builds"), (Page::Characters, "Characters"), (Page::Play, "How to play"), (Page::Fixes, "Fixes")]),
    ("App", &[(Page::Connect, "Settings"), (Page::Updates, "Updates"), (Page::Notes, "Patch notes"), (Page::Feedback, "Feedback")]),
];

/// Two pages are written for the sample build only.
fn page_fits(p: Page, s: &State) -> bool {
    !matches!(p, Page::Play | Page::Fixes) || s.tracker.build().is_sample()
}

/// What a click asks for. Carried out once the page is drawn.
enum Do {
    Done(String),
    Tick(String, bool),
    Undo,
    Show(u32),
    Open(Page),
    Report,
    /// Whose the Path of Building save of a class is.
    Save(String, String),
}

#[derive(Default)]
pub struct Guide {
    page: Page,
    map: MapView,
    new_name: String,
    new_author: String,
    new_code: String,
    /// Class to list popular builds for. None picks the character's own, and an empty one shows all.
    class: Option<String>,
    find: String,
    /// The popular build whose page is open.
    opened: Option<String>,
    code: String,
    on_top: bool,
    /// Whether the Updates page asks if it should really go back.
    going_back: bool,
    /// Asking whether to forget what is remembered.
    forget: bool,
    gear: GearPage,
    feedback: feedback::Feedback,
    own: own_notes::Form,
    characters: characters::Characters,
}

impl Guide {
    /// Opens on the page and the part of the map that were open last time.
    pub fn new(s: &State) -> Self {
        let mut g = Guide::default();
        if let Some((p, _)) = PAGES.iter().flat_map(|g| g.1).find(|(p, _)| s.settings.page.as_deref() == Some(&format!("{p:?}")) && page_fits(*p, s)) {
            g.page = *p;
        }
        if let Some(place) = s.settings.map {
            g.map.put_back(place);
        }
        g
    }
    pub fn ui(&mut self, ui: &mut Ui, s: &mut State) {
        if let Some(step) = s.settings.setup {
            return self.setup(ui, s, step);
        }
        self.paste(ui, s);
        let mut todo = vec![];
        let (width, edge) = match ui.available_width() {
            ..540.0 => (176.0, 12),
            ..700.0 => (176.0, 24),
            _ => (212.0, 24),
        };
        egui::Panel::left("pages").exact_size(width).resizable(false).show_separator_line(false).frame(Frame::new().fill(look().panel).inner_margin(12)).show(ui, |ui| self.side(ui, s));
        if s.report.crash.is_some() && s.report.text.is_none() {
            egui::Panel::top("crash").show_separator_line(false).frame(Frame::new().fill(look().panel).inner_margin(egui::Margin::symmetric(edge, 9))).show(ui, |ui| {
                if report::offer(ui, s) {
                    todo.push(Do::Report);
                }
            });
        }
        // The next step stays in view on every page.
        if self.page != Page::Next
            && let Some(f) = s.tracker.steps.first()
        {
            egui::Panel::top("now").show_separator_line(false).frame(Frame::new().fill(look().now).inner_margin(egui::Margin::symmetric(edge, 9))).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if f.when.is_empty() { "Now" } else { "Next" }).color(NEXT).font(FontId::new(15.0, theme::bold())));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        step_buttons(ui, f, &mut todo);
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(head(&f.title, 15.0)).truncate()).on_hover_text(&f.detail));
                    });
                });
            });
        }
        egui::CentralPanel::default().frame(Frame::new().fill(look().bg).inner_margin(egui::Margin::symmetric(edge, 20))).show(ui, |ui| {
            if self.page == Page::Tree {
                return self.tree(ui, s, &mut todo);
            }
            ScrollArea::vertical().id_salt((self.page as u8, self.gear.is_open())).auto_shrink(false).content_margin(egui::Margin { right: 14, ..Default::default() }).show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(980.0));
                match self.page {
                    Page::Next => self.next(ui, s, &mut todo),
                    Page::Campaign => campaign::campaign(ui, &s.tracker, &mut todo),
                    Page::Play => play::play(ui, &s.tracker),
                    Page::Gems => gems::gems(ui, s, &mut todo),
                    Page::Ascendancy => ascendancy::ascendancy(ui, &s.tracker, &mut todo),
                    Page::Own => self.own.ui(ui, s),
                    Page::History => history::history(ui, &s.tracker),
                    Page::Gear => self.gear.ui(ui, s),
                    Page::Fixes => play::fixes(ui, s.tracker.build()),
                    Page::Builds => self.builds(ui, s),
                    Page::Characters => self.characters.ui(ui, s),
                    Page::Connect if s.report.text.is_some() => {
                        if report::page(ui, s) {
                            todo.push(Do::Open(Page::Feedback));
                        }
                    }
                    Page::Connect => self.connect(ui, s),
                    Page::Updates => self.updates(ui, s),
                    Page::Notes => notes::page(ui, s),
                    Page::Feedback => {
                        if self.feedback.ui(ui, &s.graphics) {
                            todo.push(Do::Report);
                        }
                    }
                    Page::Tree => {}
                }
                ui.add_space(24.0);
            });
        });
        for d in todo {
            match d {
                Do::Done(k) => s.done(&k),
                Do::Save(class, who) => {
                    s.tracker.give_save(&class, &who);
                    s.touch();
                }
                Do::Tick(k, on) => {
                    s.tracker.tick(&k, Some(on));
                    s.touch();
                }
                Do::Undo => {
                    if let Some(k) = s.undo.take() {
                        s.tracker.tick(&k, None);
                        s.touch();
                    }
                }
                Do::Show(id) => {
                    self.map.go_to(&s.tracker, id);
                    self.page = Page::Tree;
                    s.recentre = false;
                }
                Do::Open(p) => self.page = p,
                Do::Report => {
                    s.open_report();
                    self.page = Page::Connect;
                }
            }
        }
        s.keep_view(format!("{:?}", self.page), self.map.place());
    }

    /// An item or a build code pasted anywhere outside a text box.
    fn paste(&mut self, ui: &Ui, s: &mut State) {
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let Some(text) = ui.input(|i| i.events.iter().find_map(|e| if let Event::Paste(t) = e { Some(t.clone()) } else { None })) else { return };
        if text.trim_start().starts_with("Item Class: ") {
            s.weapon = read_weapon(&text);
            s.compare(Some(text));
            self.page = Page::Gear;
            self.gear.close();
        } else if text.trim().len() > 200 {
            s.import_character(&text);
        }
    }

    /// Who is being followed, the pages, and the switches that are used while playing.
    fn side(&mut self, ui: &mut Ui, s: &mut State) {
        egui::Panel::bottom("switches").show_separator_line(false).frame(Frame::new()).show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 26.0;
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_space(6.0);
            let help = match &s.updates.status {
                _ if s.updates.way_back.news().is_some() => s.updates.way_back.news().map(|v| format!("Version {v} did not start")),
                Status::Ready(v) => Some(format!("Restart for {v}")),
                Status::Failed(_) => Some("Updates have stopped".into()),
                _ => None,
            };
            if let Some(help) = help.filter(|_| self.page != Page::Updates)
                && ui.button(help).clicked()
            {
                match s.updates.status {
                    Status::Ready(_) if s.updates.way_back.news().is_none() => s.restart = true,
                    _ => self.page = Page::Updates,
                }
            }
            let mut on = s.settings.overlay;
            if ui.checkbox(&mut on, "In-game overlay").changed() {
                s.set_overlay(on);
                self.on_top &= !on;
            }
            if ui.checkbox(&mut self.on_top, "Stay on top").changed() {
                let level = if self.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
            }
            ui.label(RichText::new(format!("Version {}", update::version())).size(12.5).color(look().faint));
        });
        ScrollArea::vertical().id_salt("side").auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let (name, class) = match &s.tracker.me {
                Some(m) => (m.name.as_str(), format!("Level {} {}", m.level, m.class)),
                None => ("No character yet", "Showing the plan".into()),
            };
            ui.add(egui::Label::new(head(name, 18.0)).truncate());
            ui.add(egui::Label::new(dim(class).size(14.0)).truncate());
            let (say, bad) = &s.say;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                let (r, _) = ui.allocate_exact_size(vec2(7.0, 14.0), Sense::hover());
                let colour = if *bad {
                    BAD
                } else if s.tracker.live {
                    theme::LIVE
                } else {
                    look().faint
                };
                ui.painter().circle_filled(r.center(), 3.5, colour);
                let text = ui.label(RichText::new(say).size(13.0).color(if *bad { BAD } else { look().dim }));
                if let Some(a) = s.tracker.log.area.as_ref().filter(|_| s.tracker.live) {
                    text.on_hover_text(format!("Area level {}", a.level));
                }
            });
            ui.add_space(8.0);
            pick_build(ui, s);
            ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                ui.spacing_mut().interact_size.y = 32.0;
                ui.spacing_mut().item_spacing.y = 2.0;
                for (group, pages) in PAGES {
                    ui.add_space(10.0);
                    ui.label(RichText::new(group).size(12.5).color(look().faint));
                    for (p, name) in pages.iter().filter(|(p, _)| page_fits(*p, s)) {
                        let on = self.page == *p;
                        let mut b = egui::Button::new(RichText::new(*name).color(if on { look().ink } else { look().dim })).fill(if on { look().raised } else { Color32::TRANSPARENT }).stroke(Stroke::NONE);
                        if *p == Page::Notes && s.notes.new && !on {
                            b = b.right_text(RichText::new("New").small().color(NEXT));
                        }
                        if ui.add(b).clicked() {
                            self.page = *p;
                        }
                    }
                }
            });
        });
    }

    fn next(&mut self, ui: &mut Ui, s: &mut State, todo: &mut Vec<Do>) {
        let t = &s.tracker;
        let Some(f) = t.steps.first() else { return };
        let shown = theme::panel(look().now).corner_radius(14).inner_margin(24).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let map = !f.ids.is_empty() && ui.available_width() > 600.0;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - if map { 344.0 } else { 0.0 });
                    now(ui, t, f);
                    // With the close-up on screen, a click on that shows the map.
                    if !map || f.tick.is_some() {
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| step_buttons(ui, f, todo));
                    }
                });
                if map {
                    let r = MapView::close_up(ui, t, &f.ids, vec2(328.0, 270.0));
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Show on the passive tree"));
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Show on the passive tree").clicked() {
                        todo.extend(f.node.map(Do::Show));
                    }
                }
            });
        });
        let r = shown.response.rect;
        let bar = egui::Rect::from_x_y_ranges(r.left()..=r.left() + 3.0, r.top() + 22.0..=r.bottom() - 22.0);
        ui.painter().rect_filled(bar, 2.0, NEXT);

        let notes = s.notes_here();
        if !notes.is_empty() {
            card(ui, |ui| crate::gear::own_notes(ui, &notes));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if t.steps.len() > 1 {
                ui.label(head("After that", 17.0));
            }
            if s.undo.is_some() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Undo").on_hover_text("Undo the last Done").clicked() {
                        todo.push(Do::Undo);
                    }
                });
            }
        });
        ui.spacing_mut().item_spacing.y = 6.0;
        for x in t.steps.iter().skip(1).take(7) {
            let below = if x.when.is_empty() { x.detail.clone() } else { format!("{}. {}", x.when, x.detail) };
            theme::entry(ui, look().panel, &x.title, &below, |ui| step_buttons(ui, x, todo));
        }
        if let Some(me) = &t.me {
            for (save, names) in t.unclear().filter(|u| u.1.contains(&me.name)) {
                ui.add_space(6.0);
                todo.extend(characters::whose(ui, save, names).map(|who| Do::Save(save.class.clone(), who)));
            }
        }
        // Last, so that no button moves when it comes and goes.
        if let Some((line, until)) = &s.overlay.died {
            ui.add_space(6.0);
            ui.label(dim(line));
            ui.ctx().request_repaint_after(until.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
        }
    }
}

fn pick_build(ui: &mut Ui, s: &mut State) {
    let list: Vec<_> = s.tracker.builds().map(|b| (b.id.clone(), if b.is_sample() { format!("{} (sample)", b.name) } else { b.name.clone() })).collect();
    let now = s.tracker.build().id.clone();
    ComboBox::from_id_salt("build").width(ui.available_width()).truncate().selected_text(list.iter().find(|b| b.0 == now).map_or("", |b| &b.1)).show_ui(ui, |ui| {
        for (id, name) in &list {
            if ui.selectable_label(*id == now, name).clicked() {
                s.tracker.pick(id);
                s.recentre = true;
                s.touch();
            }
        }
    });
    if let Some(name) = s.tracker.missing_build() {
        ui.label(RichText::new(format!("This character's build, {name}, was deleted. Pick another one.")).size(13.0).color(BAD));
    }
    if let Some(a) = s.tracker.build().author() {
        ui.add(egui::Label::new(dim(format!("by {a}")).size(13.0)).truncate());
    }
}

/// The step to take now: what it is, what it gives and where it is, then the nodes after it as the map numbers them.
fn now(ui: &mut Ui, t: &Tracker, f: &Step) {
    const LISTED: usize = 6;
    ui.label(RichText::new(if f.when.is_empty() { "Do this now" } else { f.when }).size(14.0).color(NEXT));
    ui.label(head(&f.title, 27.0));
    let Some(n) = f.ids.first().and_then(|i| t.data.node(*i)) else {
        ui.label(RichText::new(&f.detail).size(16.0));
        return;
    };
    for l in &n.stats {
        ui.label(RichText::new(l).size(16.0).color(theme::STAT));
    }
    if !f.place.is_empty() {
        ui.label(dim(&f.place));
    }
    if f.maybe_owned {
        ui.label(dim("Your log is missing some points. Press Have it if you already took this."));
    }
    let rest = &f.path[1.min(f.path.len())..];
    let Some(goal) = rest.last() else { return };
    ui.add_space(6.0);
    ui.label(RichText::new("Then").size(14.0).color(look().faint));
    ui.spacing_mut().interact_size.y = 22.0;
    ui.spacing_mut().item_spacing.y = 6.0;
    let shown = if rest.len() > LISTED { LISTED - 1 } else { rest.len() };
    for (i, n) in rest.iter().enumerate().take(shown) {
        ui.horizontal_top(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
            ui.painter().circle(r.center(), 10.0, theme::MAP, Stroke::new(1.5, NEXT));
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, i + 2, FontId::new(12.5, theme::bold()), NEXT);
            ui.add(egui::Label::new(n).wrap());
        });
    }
    if shown < rest.len() {
        ui.label(dim(format!("and {} more, up to {goal}", rest.len() - shown)));
    }
}

fn step_buttons(ui: &mut Ui, s: &Step, todo: &mut Vec<Do>) {
    if let Some(k) = &s.tick
        && ui.button(if s.maybe_owned { "Have it" } else { "Done" }).clicked()
    {
        todo.push(Do::Done(k.clone()));
    }
    if let Some(n) = s.node
        && ui.button("Show").clicked()
    {
        todo.push(Do::Show(n));
    }
    let open = match (s.go, &s.about) {
        (Some(Section::Builds), _) => Page::Builds,
        (Some(Section::Campaign), _) => Page::Campaign,
        (Some(Section::Connect), _) => Page::Connect,
        (_, Some(a)) if a.starts_with("a:") => Page::Ascendancy,
        (_, Some(_)) => Page::Gems,
        _ => return,
    };
    if ui.button("Open").clicked() {
        todo.push(Do::Open(open));
    }
}

#[cfg(test)]
#[path = "keeps.rs"]
mod keeps;
#[cfg(test)]
#[path = "perf.rs"]
mod perf;
