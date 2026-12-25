//! The guide window: the side panel, the next step on top, and the Next steps page. The other pages have a file each.

mod ascendancy;
mod builds;
mod campaign;
mod characters;
mod controller;
pub mod copied;
mod feedback;
pub mod friends;
mod gems;
pub mod history;
mod improve;
mod jewels;
mod newer;
mod over_time;
mod own_copy;
mod own_notes;
mod party;
pub mod passive;
mod play;
mod ready;
mod report;
mod search;
mod settings;
pub mod setup;
mod shopping;
mod tree;
mod trials;
mod updates;

pub use own_copy::Wear;

use crate::gear::GearPage;
use crate::map::{self, MapView, tip};
use crate::notes;
use crate::pictures::{self, Pic};
use crate::platform;
use crate::state::State;
use crate::theme::{self, BAD, NEXT, card, dim, head, look, row, tick_row, title};
use crate::time;
use crate::update::{self, Ask, Status};
use autobuild_core::build::{Build, GemRow, Set};
use autobuild_core::data::{GemKind, NodeKind};
use autobuild_core::pob::read_weapon;
use autobuild_core::tracker::{Section, Step, Tracker, gem_key};
use eframe::egui::{self, Align, Color32, ComboBox, Event, FontId, Frame, Layout, RichText, ScrollArea, Sense, Slider, Stroke, TextEdit, Ui, Vec2, pos2, text::LayoutJob, vec2};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Next,
    Tree,
    Campaign,
    Ready,
    Play,
    Gems,
    Ascendancy,
    History,
    Own,
    Party,
    Gear,
    Shopping,
    Jewels,
    Improve,
    Fixes,
    Builds,
    Characters,
    OverTime,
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
            (Page::Party, "Party"),
        ],
    ),
    ("Build", &[(Page::Builds, "Builds"), (Page::Characters, "Characters"), (Page::Play, "How to play"), (Page::Fixes, "Fixes")]),
    ("App", &[(Page::Connect, "Settings"), (Page::Updates, "Updates"), (Page::Notes, "Patch notes"), (Page::Feedback, "Feedback")]),
];

/// The pages that are not in the side panel, their names, and the page that each opens from, which stays marked there.
const INNER: &[(Page, &str, Page)] = &[
    (Page::Ready, "Ready for maps", Page::Next),
    (Page::Improve, "What to improve next", Page::Next),
    (Page::Shopping, "Shopping list", Page::Gear),
    (Page::Jewels, "Jewel sockets", Page::Gear),
    (Page::OverTime, "Your character over time", Page::Characters),
];

/// Every page with its name.
fn pages() -> impl Iterator<Item = (Page, &'static str)> {
    PAGES.iter().flat_map(|g| g.1).copied().chain(INNER.iter().map(|i| (i.0, i.1)))
}
/// The page that this one opens from.
fn opens_from(p: Page) -> Option<Page> {
    INNER.iter().find(|i| i.0 == p).map(|i| i.2)
}

/// How wide the side panel is when the window is narrow. It only has pictures then.
const RAIL: f32 = 54.0;

/// Our symbol for a page.
fn symbol(p: Page) -> &'static str {
    match p {
        Page::Next => "next",
        Page::Tree => "tree",
        Page::Campaign => "campaign",
        Page::Ready => "shield",
        Page::Play => "play",
        Page::Gems => "gems",
        Page::Ascendancy => "ascendancy",
        Page::History | Page::OverTime => "history",
        Page::Gear => "gear",
        Page::Shopping => "shopping",
        Page::Jewels => "item-jewel",
        Page::Improve => "mark",
        Page::Fixes => "fixes",
        Page::Builds => "builds",
        Page::Connect => "settings",
        Page::Updates => "updates",
        Page::Notes => "notes",
        Page::Feedback => "feedback",
        Page::Own => "own",
        Page::Party => "party",
        Page::Characters => "characters",
    }
}
/// The picture of a step: the passive or gem it is about, or a symbol for what to do.
pub fn picture<'a>(t: &'a Tracker, s: &Step) -> Pic<'a> {
    if let Some(n) = s.ids.first().copied().or(s.node).and_then(|i| t.data.node(i)) {
        return Pic::node(n);
    }
    if let Some(about) = &s.about {
        return match about.strip_prefix("a:") {
            Some(id) => id.parse().map_or(Pic::Symbol("ascendancy"), |id| Pic::Node(id, NodeKind::Notable)),
            None => t.data.gem(about).map_or(Pic::Symbol("gems"), Pic::Gem),
        };
    }
    let reward = s.tick.as_ref().and_then(|k| t.data.rewards.iter().find(|r| r.id == *k));
    Pic::Symbol(match (s.go, reward) {
        (Some(Section::Builds), _) => "builds",
        (Some(Section::Campaign), _) if s.title.starts_with("Boss") => "skull",
        (Some(Section::Campaign), Some(_)) => "ascendancy",
        (Some(Section::Campaign), None) => "gift",
        (Some(Section::Connect), _) => "settings",
        (Some(Section::Gear), _) => "gear",
        (Some(Section::Ready), _) => "shield",
        (Some(Section::Jewels), _) => "item-jewel",
        (_, Some(r)) if t.here().is_some_and(|a| a.id == r.area) && r.task.starts_with("Kill") => "skull",
        (_, Some(r)) if t.here().is_some_and(|a| a.id == r.area) => "gift",
        (_, Some(_)) => "path",
        _ if s.route => "path",
        _ => "warn",
    })
}

/// Two pages are written for the sample build and its copies only, one is for the end of the campaign, the shopping list needs something to buy, and the
/// jewels need a socket.
fn page_fits(p: Page, s: &State) -> bool {
    match p {
        Page::Play | Page::Fixes => s.tracker.build().guide.is_some(),
        Page::Ready => ready::fits(&s.tracker),
        Page::Shopping => shopping::fits(&s.tracker),
        Page::Jewels => jewels::fits(&s.tracker),
        _ => true,
    }
}

/// What a click asks for. Carried out once the page is drawn.
enum Do {
    Done(String),
    Tick(String, bool),
    /// Pick a skill, or a support in it, to replace.
    Swap(String, Option<String>),
    Undo,
    Show(u32),
    Open(Page),
    /// The numbers of a character over time. None for one whose name is not known.
    OverTime(Option<String>),
    Report,
    /// Whose the Path of Building save of a class is.
    Save(String, String),
}

#[derive(Default)]
pub struct Guide {
    page: Page,
    /// The window has only room for the symbols of the side panel.
    narrow: bool,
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
    shopping: shopping::Shopping,
    feedback: feedback::Feedback,
    own: own_notes::Form,
    party: party::Form,
    characters: characters::Characters,
    over_time: over_time::OverTime,
    /// The search over everything, while it is open.
    search: Option<search::Search>,
    swap: own_copy::Swap,
}

impl Guide {
    /// Opens on the page and the part of the map that were open last time.
    pub fn new(s: &State) -> Self {
        let mut g = Guide::default();
        if let Some((p, _)) = pages().find(|(p, _)| s.settings.page.as_deref() == Some(&format!("{p:?}")) && page_fits(*p, s)) {
            g.page = p;
        }
        if let Some(place) = s.settings.map {
            g.map.put_back(place);
        }
        g
    }
    pub fn ui(&mut self, ui: &mut Ui, s: &mut State) {
        // The overlay has this shortcut too, for all programs, and takes it before it gets here.
        if !s.overlay_shows() && ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT | egui::Modifiers::SHIFT, egui::Key::S)) {
            s.hide_names(!s.settings.hide_names);
        }
        if let Some(step) = s.settings.setup {
            return self.setup(ui, s, step);
        }
        self.search(ui, s);
        if self.search.is_some() {
            // A tooltip that was open would stay over the search.
            ui.disable();
        }
        self.paste(ui, s);
        if !page_fits(self.page, s) {
            self.page = opens_from(self.page).unwrap_or_default();
        }
        let mut todo = vec![];
        let (width, edge) = match ui.available_width() {
            ..540.0 => (RAIL, 12),
            ..700.0 => (184.0, 24),
            _ => (212.0, 24),
        };
        egui::Panel::left("pages")
            .exact_size(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(look().side).inner_margin(if width == RAIL { 8 } else { 12 }))
            .show(ui, |ui| if width == RAIL { self.rail(ui, s) } else { self.side(ui, s) });
        self.narrow = width == RAIL;
        if self.narrow {
            wrong(ui, s, edge);
        }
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
                    let (r, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
                    pictures::of(ui.ctx()).draw(ui.painter(), picture(&s.tracker, f), r.center(), 30.0, false);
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
                if let Some((from, name)) = opens_from(self.page).and_then(|from| pages().find(|p| p.0 == from)) {
                    if ui.button(format!("Back to {name}")).clicked() {
                        todo.push(Do::Open(from));
                    }
                    ui.add_space(6.0);
                }
                match self.page {
                    Page::Next => self.next(ui, s, &mut todo),
                    Page::Campaign => campaign::campaign(ui, &s.tracker, &mut todo),
                    Page::Ready => ready::ready(ui, s, &mut todo),
                    Page::Play => play::play(ui, &s.tracker),
                    Page::Gems => gems::gems(ui, s, &mut self.swap, &mut todo),
                    Page::Ascendancy => ascendancy::ascendancy(ui, &s.tracker, &mut todo),
                    Page::Own => self.own.ui(ui, s),
                    Page::Party => self.party.ui(ui, s),
                    Page::History => history::history(ui, &s.tracker),
                    Page::Gear => {
                        if !self.gear.is_open() {
                            own_copy::list(ui, s, &mut todo);
                        }
                        self.gear.ui(ui, s, |ui, s| {
                            jewels::row(ui, &s.tracker, &mut todo);
                            self.shopping.row(ui, s, &mut todo);
                        });
                    }
                    Page::Shopping => {
                        s.prices.look_back(&s.updates);
                        self.shopping.ui(ui, s, &mut todo);
                    }
                    Page::Jewels => jewels::jewels(ui, s, &mut todo),
                    Page::Improve => improve::improve(ui, s, &mut todo),
                    Page::Fixes => play::fixes(ui, s.tracker.build()),
                    Page::Builds => self.builds(ui, s),
                    Page::Characters => self.characters.ui(ui, s, &mut todo),
                    Page::OverTime => self.over_time.ui(ui, s),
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
                Do::Swap(skill, support) => self.swap.pick(skill, support),
                Do::Open(p) => self.page = p,
                Do::OverTime(who) => {
                    self.over_time = over_time::OverTime::of(who);
                    self.page = Page::OverTime;
                }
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
        // On the page of the party it is a party code.
        if self.search.is_some() || self.page == Page::Party || ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let Some(text) = ui.input(|i| i.events.iter().find_map(|e| if let Event::Paste(t) = e { Some(t.clone()) } else { None })) else { return };
        // Some gems begin without the line about their class.
        if ["Item Class: ", "Rarity: Gem"].iter().any(|b| text.trim_start().starts_with(b)) {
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
            if s.waits_for_game() {
                ui.label(dim("Shows when the game starts").size(12.5));
            }
            let mut on = self.on_top;
            if ui.checkbox(&mut on, "Stay on top").changed() {
                self.stay_on_top(ui, on);
            }
            ui.label(RichText::new(format!("Version {}", update::version())).size(12.5).color(look().faint));
        });
        let open = opens_from(self.page).unwrap_or(self.page);
        let pictures = pictures::of(ui.ctx());
        let top = ui.available_rect_before_wrap().expand(12.0);
        ScrollArea::vertical().id_salt("side").auto_shrink(false).show(ui, |ui| {
            let at = egui::Rect::from_min_size(top.min + vec2(0.0, ui.min_rect().top() - top.top() - 12.0), vec2(top.width(), top.width() / pictures::CLASS_SHAPE));
            pictures.class(&ui.painter().with_clip_rect(top), at);
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_space(26.0);
            let (name, class) = match &s.tracker.me {
                Some(m) => (s.tracker.shown(&m.name), format!("Level {} {}", m.level, m.class)),
                None => ("No character yet".into(), "Showing the plan".into()),
            };
            ui.add(egui::Label::new(head(name, 18.0)).truncate());
            ui.add(egui::Label::new(dim(class).size(14.0)).truncate());
            let (say, bad) = &s.say;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                let (r, _) = ui.allocate_exact_size(vec2(7.0, 14.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, live(s));
                let text = ui.label(RichText::new(say).size(13.0).color(if *bad { BAD } else { look().dim }));
                if let Some(a) = s.tracker.log.area.as_ref().filter(|_| s.tracker.live) {
                    text.on_hover_text(format!("Area level {}", a.level));
                }
            });
            ui.add_space(8.0);
            if search::beside(ui, |ui| pick_build(ui, s)) {
                self.open_search(s);
            }
            if let Some(gone) = missing(s) {
                ui.label(RichText::new(gone).size(13.0).color(BAD));
            }
            if let Some(a) = s.tracker.build().author() {
                ui.add(egui::Label::new(dim(format!("by {a}")).size(13.0)).truncate());
            }
            ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                ui.spacing_mut().interact_size.y = 30.0;
                ui.spacing_mut().item_spacing.y = 1.0;
                for (group, pages) in PAGES {
                    ui.add_space(8.0);
                    ui.label(RichText::new(group).size(12.5).color(look().faint));
                    for (p, name) in pages.iter().filter(|(p, _)| page_fits(*p, s)) {
                        let on = open == *p;
                        let ink = if on { look().ink } else { look().dim };
                        // Room for the symbol, which is drawn over it.
                        let mut text = LayoutJob::default();
                        text.append(name, 26.0, egui::TextFormat::simple(FontId::proportional(15.0), ink));
                        let mut b = egui::Button::new(text).fill(if on { look().raised } else { Color32::TRANSPARENT }).stroke(Stroke::NONE);
                        let news = *p == Page::Notes && s.notes.new && !on;
                        // In a window that is not much wider than the narrow one, the word would push the name to a second line.
                        let word = ui.available_width() > 170.0;
                        if news && word {
                            b = b.right_text(RichText::new("New").small().color(NEXT));
                        }
                        let r = ui.add(b);
                        if news && !word {
                            ui.painter().circle_filled(r.rect.right_center() - vec2(12.0, 0.0), 3.5, NEXT);
                        }
                        pictures.symbol(ui.painter(), symbol(*p), r.rect.left_center() + vec2(19.0, 0.0), 18.0, ink);
                        if r.clicked() {
                            self.page = *p;
                        }
                    }
                }
            });
        });
    }

    /// The side panel of a narrow window. Pointing at a picture says what it is.
    fn rail(&mut self, ui: &mut Ui, s: &mut State) {
        let open = opens_from(self.page).unwrap_or(self.page);
        let pictures = pictures::of(ui.ctx());
        let size = Vec2::splat(ui.available_width());
        // A square with a symbol, the name for who cannot see it, and a dot when there is something to look at.
        let button = |ui: &mut Ui, name: &str, icon: &str, on: bool, news: bool| {
            let (r, b) = ui.allocate_exact_size(size.min(vec2(size.x, 34.0)), Sense::click());
            b.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
            if on || b.hovered() || b.has_focus() {
                ui.painter().rect(r, 8.0, if on { look().raised } else { look().panel }, Stroke::new(1.0, look().edge), egui::StrokeKind::Inside);
            }
            pictures.symbol(ui.painter(), icon, r.center(), 20.0, if on || b.hovered() { look().ink } else { look().dim });
            if news {
                ui.painter().circle_filled(r.right_top() + vec2(-6.0, 6.0), 3.5, NEXT);
            }
            b.on_hover_text(name).clicked()
        };
        egui::Panel::bottom("switches").show_separator_line(false).frame(Frame::new()).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(4.0);
            let on = s.settings.overlay;
            if button(ui, if s.waits_for_game() { "In-game overlay, shows when the game starts" } else { "In-game overlay" }, "overlay", on, false) {
                s.set_overlay(!on);
                self.on_top &= on;
            }
            if button(ui, "Stay on top", "pin", self.on_top, false) {
                self.stay_on_top(ui, !self.on_top);
            }
        });
        ScrollArea::vertical().id_salt("side").auto_shrink(false).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let (r, who) = ui.allocate_exact_size(size, Sense::hover());
            if pictures.has_class() {
                pictures.face(ui.painter(), r);
            }
            ui.painter().rect_stroke(r, 9.0, Stroke::new(1.0, look().edge), egui::StrokeKind::Inside);
            ui.painter().circle(r.right_bottom() - vec2(5.0, 5.0), 4.5, live(s), Stroke::new(2.0, look().side));
            let name = match &s.tracker.me {
                Some(m) => format!("{}, level {} {}", s.tracker.shown(&m.name), m.level, m.class),
                None => "No character yet".into(),
            };
            who.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{name}. {}", s.say.0)));
            who.on_hover_text(format!("{name}\n{}\n{}\nVersion {}", s.say.0, s.tracker.build().name, update::version()));
            if search::button(ui, vec2(size.x, 34.0), false) {
                self.open_search(s);
            }
            for (_, pages) in PAGES {
                ui.add_space(4.0);
                let y = ui.cursor().top();
                ui.painter().hline(r.x_range().shrink(8.0), y, Stroke::new(1.0, look().line));
                ui.add_space(4.0);
                for (p, name) in pages.iter().filter(|(p, _)| page_fits(*p, s)) {
                    let news = match p {
                        Page::Notes => s.notes.new,
                        Page::Updates => s.updates.way_back.news().is_some() || matches!(s.updates.status, Status::Ready(_) | Status::Failed(_)),
                        _ => false,
                    };
                    if button(ui, name, symbol(*p), open == *p, news && self.page != *p) {
                        self.page = *p;
                    }
                }
            }
        });
    }

    fn stay_on_top(&mut self, ui: &Ui, on: bool) {
        self.on_top = on;
        let level = if on { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
    }

    fn next(&mut self, ui: &mut Ui, s: &mut State, todo: &mut Vec<Do>) {
        s.check_improve();
        let t = &s.tracker;
        let Some(f) = t.steps.first() else { return };
        let edge = Stroke::new(1.0, NEXT.gamma_multiply(0.4));
        theme::panel(look().now).stroke(edge).corner_radius(13).inner_margin(18).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // A step for a jewel has a socket to show, but no passive to take.
            let socket: Vec<u32> = f.node.filter(|_| f.go == Some(Section::Jewels)).into_iter().collect();
            let close = if f.ids.is_empty() { &socket } else { &f.ids };
            let map = !close.is_empty() && ui.available_width() > 600.0;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - if map { 356.0 } else { 0.0 });
                    now(ui, t, f);
                    // With the close-up on screen, a click on that shows the map.
                    if !map || f.tick.is_some() {
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| step_buttons(ui, f, todo));
                    }
                });
                if map {
                    let r = MapView::close_up(ui, t, close, vec2(340.0, 230.0));
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Show on the passive tree"));
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Show on the passive tree").clicked() {
                        todo.extend(f.node.map(Do::Show));
                    }
                }
            });
        });
        then(ui, t, f);

        let notes = s.notes_here();
        if !notes.is_empty() {
            card(ui, |ui| crate::gear::own_notes(ui, &notes));
        }
        ui.add_space(6.0);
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
            later(ui, t, x, todo);
        }
        if let Some(me) = &t.me {
            for (save, names) in t.unclear().filter(|u| u.1.contains(&me.name)) {
                ui.add_space(6.0);
                todo.extend(characters::whose(ui, t, save, names).map(|who| Do::Save(save.class.clone(), who)));
            }
        }
        // The step to it is gone once it is done or a map was entered.
        if page_fits(Page::Ready, s) && !t.steps.iter().take(8).any(|x| x.go == Some(Section::Ready)) {
            let again = Step { title: "Ready for maps".into(), detail: "What your character still lacks before maps.".into(), go: Some(Section::Ready), ..Default::default() };
            later(ui, t, &again, todo);
        }
        ui.add_space(6.0);
        improve::row(ui, s, todo);
        // After the steps, so that no button there moves when these come and go.
        ui.add_space(6.0);
        if self.newer(ui, s) {
            todo.push(Do::Open(Page::Builds));
        }
        if let Some((line, until)) = &s.overlay.died {
            ui.add_space(6.0);
            ui.label(dim(line));
            ui.ctx().request_repaint_after(until.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
        }
    }
}

/// What is wrong, over the page. A narrow side panel has no room to say it.
fn wrong(ui: &mut Ui, s: &State, edge: i8) {
    let gone = missing(s);
    if !s.say.1 && gone.is_none() {
        return;
    }
    egui::Panel::top("wrong").show_separator_line(false).frame(Frame::new().fill(look().panel).inner_margin(egui::Margin::symmetric(edge, 9))).show(ui, |ui| {
        if s.say.1 {
            ui.label(RichText::new(&s.say.0).size(13.0).color(BAD));
        }
        if let Some(gone) = gone {
            ui.label(RichText::new(gone).size(13.0).color(BAD));
        }
    });
}
fn missing(s: &State) -> Option<String> {
    s.tracker.missing_build().map(|name| format!("This character's build, {name}, was deleted. Pick another one."))
}

/// The colour of the dot that says whether the app follows the game.
fn live(s: &State) -> Color32 {
    if s.say.1 {
        BAD
    } else if s.tracker.live {
        theme::LIVE
    } else {
        look().faint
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
}

/// The tooltip of what a step is about, for its picture and its name.
fn step_tip(r: egui::Response, t: &Tracker, s: &Step) {
    let node = s.ids.first().copied().or(s.node).and_then(|i| t.data.node(i));
    if let Some(n) = node {
        r.on_hover_ui(|ui| map::node_tip(ui, t, n));
    } else if let Some(a) = &s.about {
        match a.strip_prefix("a:").map(str::parse) {
            Some(Ok(id)) => _ = r.on_hover_ui(|ui| ascendancy::node_tip(ui, t, id)),
            Some(Err(_)) => {}
            None => _ = r.on_hover_ui(|ui| gems::gem_tip(ui, t, a)),
        }
    }
}

/// The step to take now: what it is, what it gives and where it is.
fn now(ui: &mut Ui, t: &Tracker, f: &Step) {
    ui.label(RichText::new(if f.when.is_empty() { "Do this now" } else { f.when }).size(14.0).color(NEXT));
    let size = if ui.available_width() < 360.0 { 56.0 } else { 70.0 };
    let title = RichText::new(&f.title).font(FontId::new(if size < 60.0 { 20.0 } else { 24.0 }, theme::bold()));
    let wide = ui.available_width() - size - 14.0;
    let title = egui::WidgetText::from(title).into_galley(ui, Some(egui::TextWrapMode::Wrap), wide, egui::TextStyle::Heading);
    let (r, all) = ui.allocate_exact_size(vec2(ui.available_width(), title.size().y.max(size)), Sense::hover());
    pictures::of(ui.ctx()).draw(ui.painter(), picture(t, f), r.left_center() + vec2(size / 2.0, 0.0), size, false);
    all.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &f.title));
    ui.painter().galley(r.left_center() + vec2(size + 14.0, -title.size().y / 2.0), title, look().ink);
    step_tip(all, t, f);
    if !f.stats.is_empty() {
        for l in &f.stats {
            ui.label(RichText::new(l).size(16.0).color(theme::STAT));
        }
        for l in [&f.place, &f.note].into_iter().filter(|l| !l.is_empty()) {
            ui.label(dim(l));
        }
        return;
    }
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
}

/// The nodes after the next one, numbered as on the map.
fn then(ui: &mut Ui, t: &Tracker, f: &Step) {
    let rest = &f.ids[1.min(f.ids.len())..];
    let Some(goal) = f.path.last().filter(|_| !rest.is_empty()) else { return };
    let narrow = ui.available_width() < 470.0;
    // As many as have room for a long word under their picture.
    let shown = rest.len().min(6).min((ui.available_width() / 88.0) as usize).max(1);
    let pictures = pictures::of(ui.ctx());
    let size = if narrow { 36.0 } else { 42.0 };
    theme::panel(look().panel).inner_margin(egui::Margin::symmetric(8, 12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let wide = ui.available_width() / shown as f32;
        let font = FontId::proportional(if narrow { 13.0 } else { 14.0 });
        let names: Vec<_> = (0..shown)
            .map(|i| {
                let mut job = LayoutJob { halign: Align::Center, ..Default::default() };
                job.wrap.max_width = wide - 6.0;
                job.append(&format!("{} ", i + 2), 0.0, egui::TextFormat::simple(FontId::new(font.size, theme::bold()), NEXT));
                job.append(f.path.get(i + 1).map_or("", String::as_str), 0.0, egui::TextFormat::simple(font.clone(), look().ink));
                ui.painter().layout_job(job)
            })
            .collect();
        let high = names.iter().map(|n| n.size().y).fold(0.0, f32::max);
        let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), size + 6.0 + high), Sense::hover());
        for (i, (id, name)) in rest.iter().zip(names).enumerate() {
            let at = egui::Rect::from_min_size(all.min + vec2(i as f32 * wide, 0.0), vec2(wide, all.height()));
            let c = at.center_top() + vec2(0.0, size / 2.0);
            if i > 0 {
                ui.painter().hline(c.x - wide + size / 2.0 + 3.0..=c.x - size / 2.0 - 3.0, c.y, Stroke::new(2.0, NEXT.gamma_multiply(0.4)));
            }
            let Some(n) = t.data.node(*id) else { continue };
            pictures.draw(ui.painter(), Pic::node(n), c, size, false);
            let r = ui.interact(at, ui.scope_id().with(id), Sense::hover());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, name.text()));
            ui.painter().galley(at.center_top() + vec2(0.0, size + 6.0), name, look().ink);
            r.on_hover_ui(|ui| map::node_tip(ui, t, n));
        }
        if shown < rest.len() {
            ui.label(dim(format!("and {} more, up to {goal}", rest.len() - shown)));
        }
    });
}

/// How much room the text of a [`pictured`] row takes, and what is on its right.
struct Room {
    lines: usize,
    right: f32,
}

/// A row with a picture, a name and a line under it, and controls on the right. Gives back the part without those, and
/// whether any of the text is cut off.
fn pictured(ui: &mut Ui, pic: Pic, (fill, faint): (Color32, bool), name: &str, below: &str, room: Room, add: impl FnOnce(&mut Ui)) -> (egui::Response, bool) {
    const PICTURE: f32 = 42.0;
    let shown = theme::panel(fill).inner_margin(egui::Margin::symmetric(12, 9)).show(ui, |ui| {
        let wide = ui.available_width();
        let right = if room.right > 0.0 { room.right + 8.0 } else { 0.0 };
        let text = |text: &str, font: FontId, colour, lines| {
            let mut job = LayoutJob::simple(text.to_owned(), font, colour, wide - PICTURE - 12.0 - right);
            job.wrap.max_rows = lines;
            ui.painter().layout_job(job)
        };
        let ink = if faint { look().dim } else { look().ink };
        let title = text(name, FontId::new(15.5, theme::bold()), ink, room.lines);
        let under = text(below, FontId::proportional(14.0), look().dim, room.lines);
        let gap = if below.is_empty() { 0.0 } else { 2.0 };
        let text_high = title.size().y + if below.is_empty() { 0.0 } else { gap + under.size().y };
        let high = text_high.max(PICTURE);
        ui.horizontal(|ui| {
            ui.set_width(wide);
            ui.set_min_height(high);
            ui.spacing_mut().item_spacing.x = 8.0;
            let (r, all) = ui.allocate_exact_size(vec2(wide - right, high), Sense::hover());
            pictures::of(ui.ctx()).draw(ui.painter(), pic, r.left_center() + vec2(PICTURE / 2.0, 0.0), PICTURE, faint);
            all.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{name}. {below}")));
            let at = pos2(r.left() + PICTURE + 12.0, r.center().y - text_high / 2.0);
            let cut = title.elided || under.elided;
            let next = at + vec2(0.0, title.size().y + gap);
            ui.painter().galley(at, title, ink);
            if !below.is_empty() {
                ui.painter().galley(next, under, look().dim);
            }
            if room.right > 0.0 {
                add(ui);
            }
            (all, cut)
        })
        .inner
    });
    shown.inner
}

/// A step for later: its picture, its name and a line under it, and its buttons on the right.
fn later(ui: &mut Ui, t: &Tracker, s: &Step, todo: &mut Vec<Do>) {
    // In a narrow window the text goes on over more lines, and the buttons are under each other.
    let narrow = ui.available_width() < 470.0;
    let below = if s.when.is_empty() { s.detail.clone() } else { format!("{}. {}", s.when, s.detail) };
    let room = if narrow { Room { lines: 5, right: 74.0 } } else { Room { lines: 2, right: if s.go == Some(Section::Jewels) { 200.0 } else { 150.0 } } };
    let (row, cut) = pictured(ui, picture(t, s), (look().panel, false), &s.title, &below, room, |ui| {
        if narrow {
            ui.vertical_centered_justified(|ui| step_buttons(ui, s, todo));
        } else {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| step_buttons(ui, s, todo));
        }
    });
    if !(s.ids.is_empty() && s.node.is_none() && s.about.is_none()) {
        step_tip(row, t, s);
    } else if cut {
        row.on_hover_text(format!("{}\n{below}", s.title));
    }
}

/// A box to tick at the right end of a [`pictured`] row.
fn tick(ui: &mut Ui, on: &mut bool, name: &str) -> bool {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let r = ui.checkbox(on, "");
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, name));
        r.changed()
    })
    .inner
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
        (Some(Section::Gear), _) => Page::Gear,
        (Some(Section::Ready), _) => Page::Ready,
        (Some(Section::Jewels), _) => Page::Jewels,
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
pub(crate) mod keeps;
#[cfg(test)]
#[path = "perf.rs"]
mod perf;
