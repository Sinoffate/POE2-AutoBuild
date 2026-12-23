//! The guide window: the next step on top, and one page per part of the build.

use crate::map::{self, MapView, tip};
use crate::platform;
use crate::state::State;
use crate::theme::{self, BAD, DIM, INK, NEXT, NOW, PANEL, dim, head};
use crate::update::{self, Ask, Status};
use autobuild_core::build::{Build, Set};
use autobuild_core::data::{GemKind, NodeKind};
use autobuild_core::pob::{Item, read_weapon};
use autobuild_core::tracker::{Section, Step, Tracker, gem_key};
use eframe::egui::{self, Align, Color32, ComboBox, Event, FontId, Frame, Layout, RichText, ScrollArea, Slider, Stroke, TextEdit, Ui, text::LayoutJob, vec2};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Next,
    Tree,
    Campaign,
    Play,
    Gems,
    Ascendancy,
    Gear,
    Fixes,
    Builds,
    Connect,
    Updates,
}
const PAGES: [(Page, &str); 11] = [
    (Page::Next, "Next steps"),
    (Page::Tree, "Passive tree"),
    (Page::Gems, "Gems"),
    (Page::Ascendancy, "Ascendancy"),
    (Page::Campaign, "Campaign"),
    (Page::Gear, "Gear"),
    (Page::Play, "How to play"),
    (Page::Fixes, "Fixes"),
    (Page::Builds, "Builds"),
    (Page::Connect, "Game and overlay"),
    (Page::Updates, "Updates"),
];

/// What a click asks for. Carried out once the page is drawn.
enum Do {
    Done(String),
    Tick(String, bool),
    Undo,
    Show(u32),
    Open(Page),
}

#[derive(Default)]
pub struct Guide {
    page: Page,
    map: MapView,
    new_name: String,
    new_code: String,
    /// Class to list popular builds for. None picks the character's own, and an empty one shows all.
    class: Option<String>,
    find: String,
    code: String,
    on_top: bool,
    key: String,
    /// Asking whether to forget what is remembered.
    forget: bool,
}

impl Guide {
    /// Opens on the page and the part of the map that were open last time.
    pub fn new(s: &State) -> Self {
        let mut g = Guide::default();
        if let Some((p, _)) = PAGES.iter().find(|(p, _)| s.settings.page.as_deref() == Some(&format!("{p:?}")) && page_fits(*p, s)) {
            g.page = *p;
        }
        if let Some(place) = s.settings.map {
            g.map.put_back(place);
        }
        g
    }
    pub fn ui(&mut self, ui: &mut Ui, s: &mut State) {
        self.paste(ui, s);
        let mut todo = vec![];
        egui::Panel::top("bar").frame(Frame::new().fill(PANEL).inner_margin(12)).show(ui, |ui| self.bar(ui, s));
        egui::Panel::left("pages").exact_size(184.0).resizable(false).frame(Frame::new().fill(PANEL).inner_margin(10)).show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                ui.spacing_mut().interact_size.y = 38.0;
                for (p, name) in PAGES {
                    if !page_fits(p, s) {
                        continue;
                    }
                    let on = self.page == p;
                    let b = egui::Button::new(RichText::new(name).color(if on { INK } else { DIM })).fill(if on { NOW } else { Color32::TRANSPARENT }).stroke(Stroke::NONE);
                    if ui.add(b).clicked() {
                        self.page = p;
                    }
                }
            })
        });
        // The next step stays in view on every page.
        if self.page != Page::Next
            && let Some(f) = s.tracker.steps.first()
        {
            egui::Panel::top("now").frame(Frame::new().fill(NOW).inner_margin(egui::Margin::symmetric(16, 10))).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Now").color(NEXT).font(FontId::new(16.0, theme::bold())));
                    ui.label(head(&f.title, 16.0)).on_hover_text(&f.detail);
                    step_buttons(ui, f, &mut todo);
                });
            });
        }
        egui::CentralPanel::default().frame(Frame::new().fill(theme::BG).inner_margin(egui::Margin::symmetric(20, 16))).show(ui, |ui| {
            if self.page == Page::Tree {
                return self.tree(ui, s, &mut todo);
            }
            ScrollArea::vertical().id_salt(self.page as u8).auto_shrink(false).content_margin(egui::Margin { right: 14, ..Default::default() }).show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(980.0));
                match self.page {
                    Page::Next => self.next(ui, s, &mut todo),
                    Page::Campaign => campaign(ui, &s.tracker, &mut todo),
                    Page::Play => play(ui, &s.tracker),
                    Page::Gems => gems(ui, s, &mut todo),
                    Page::Ascendancy => ascendancy(ui, &s.tracker, &mut todo),
                    Page::Gear => gear(ui, s),
                    Page::Fixes => fixes(ui, s.tracker.build()),
                    Page::Builds => self.builds(ui, s),
                    Page::Connect => self.connect(ui, s),
                    Page::Updates => self.updates(ui, s),
                    Page::Tree => {}
                }
                ui.add_space(24.0);
            });
        });
        for d in todo {
            match d {
                Do::Done(k) => s.done(&k),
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
        if let Some(w) = read_weapon(&text) {
            s.weapon = Some(w);
            self.page = Page::Gear;
        } else if text.trim().len() > 200 {
            s.import_character(&text);
        }
    }

    fn bar(&mut self, ui: &mut Ui, s: &mut State) {
        ui.horizontal_wrapped(|ui| {
            ui.label(head("POE2 AutoBuild", 18.0));
            ui.label(dim(format!("v{}", update::version())).small());
            ui.add_space(8.0);
            pick_build(ui, s);
            if let Status::Ready(v) = &s.updates.status {
                s.restart |= ui.button(format!("Restart for version {v}")).clicked();
            }
            let help = match s.updates.status {
                Status::NeedsKey => Some("Set up updates"),
                Status::Failed(_) => Some("Updates have stopped"),
                _ => None,
            };
            if let Some(help) = help.filter(|_| self.page != Page::Updates)
                && ui.button(help).clicked()
            {
                self.page = Page::Updates;
            }
            let mut on = s.settings.overlay;
            if ui.checkbox(&mut on, "In-game overlay").changed() {
                s.set_overlay(on);
                self.on_top &= !on;
            }
            if ui.checkbox(&mut self.on_top, "Keep this window on top").changed() {
                let level = if self.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
            }
        });
        let who = match &s.tracker.me {
            Some(m) => format!("{}, level {} {}.  ", m.name, m.level, m.class),
            None => String::new(),
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.label(RichText::new(who).small());
            ui.label(RichText::new(&s.say.0).small().color(if s.say.1 { BAD } else { DIM }));
        });
    }

    fn updates(&mut self, ui: &mut Ui, s: &mut State) {
        ui.label(head("Updates", 24.0));
        ui.label(format!("You have version {}.", update::version()));
        let u = &s.updates;
        let (text, bad) = match &u.status {
            Status::Off(why) => (why.to_string(), false),
            Status::Checking => ("Checking for updates…".into(), false),
            Status::Current => ("This is the newest version.".into(), false),
            Status::NeedsKey => ("The releases are private, so updates need a key. Add one below.".into(), false),
            Status::Downloading(v) => (format!("Downloading version {v}…"), false),
            Status::Ready(v) => (format!("Version {v} is installed. It starts the next time you open the app."), false),
            Status::Later(e) | Status::Failed(e) => (e.clone(), true),
        };
        ui.label(RichText::new(text).color(if bad { BAD } else { INK }));
        if matches!(u.status, Status::Off(_)) {
            return;
        }
        ui.horizontal(|ui| {
            if let Status::Ready(_) = u.status {
                s.restart |= ui.button("Restart now").clicked();
                return;
            }
            let busy = matches!(u.status, Status::Checking | Status::Downloading(_));
            if ui.add_enabled(!busy, egui::Button::new("Check for updates")).clicked() {
                u.ask(Ask::Check);
            }
        });
        ui.label(dim("The app checks when it opens and every four hours. Updates install by themselves, and your builds and settings stay."));
        ui.add_space(12.0);
        ui.label(head("Update key", 20.0));
        ui.label("Needed only while the project is private on GitHub. It lets the app read the releases and nothing else.");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label("1.");
            ui.hyperlink_to("Open this page on GitHub", "https://github.com/settings/personal-access-tokens/new?name=POE2-AutoBuild+updates&expires_in=366&contents=read");
        });
        ui.label("2. Under Repository access, choose Only select repositories, then POE2-AutoBuild.");
        ui.label("3. Check that the only permission is Contents, Read-only. The page fills that in. Then generate the key.");
        ui.label("4. Paste the key here.");
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut self.key).password(true).hint_text("github_pat_…").desired_width(340.0));
            if ui.add_enabled(!self.key.trim().is_empty(), egui::Button::new("Save key")).clicked() {
                u.ask(Ask::Key(std::mem::take(&mut self.key)));
            }
            if u.has_key && ui.button("Remove saved key").clicked() {
                u.ask(Ask::Key(String::new()));
            }
        });
        ui.label(dim(if u.has_key { "A key is saved in this system's password store. It is only sent to GitHub." } else { "It is kept in this system's password store and only sent to GitHub." }));
    }

    fn next(&mut self, ui: &mut Ui, s: &mut State, todo: &mut Vec<Do>) {
        let t = &s.tracker;
        if let Some(f) = t.steps.first() {
            Frame::new().fill(NOW).corner_radius(10).inner_margin(20).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let map = !f.ids.is_empty() && ui.available_width() > 640.0;
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(if map { ui.available_width() - 340.0 } else { ui.available_width() });
                        ui.label(RichText::new("Do this now").color(NEXT));
                        ui.label(head(&f.title, 28.0));
                        path(ui, f);
                        ui.label(RichText::new(&f.detail).size(17.0));
                        ui.horizontal_wrapped(|ui| step_buttons(ui, f, todo));
                    });
                    if map {
                        MapView::close_up(ui, t, &f.ids, vec2(320.0, 260.0));
                    }
                });
            });
            if t.steps.len() > 1 {
                ui.add_space(10.0);
                ui.label(head("After that", 20.0));
            }
            for x in t.steps.iter().skip(1).take(7) {
                Frame::new().fill(PANEL).corner_radius(8).inner_margin(14).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(head(&x.title, 17.0));
                    if x.path.len() > 1 {
                        path(ui, x)
                    } else {
                        _ = ui.label(dim(&x.detail))
                    }
                    ui.horizontal_wrapped(|ui| step_buttons(ui, x, todo));
                });
            }
        }
        if s.undo.is_some() && ui.button("Undo last Done").clicked() {
            todo.push(Do::Undo);
        }
        let d = t.diagnosis();
        if !d.is_empty() {
            ui.add_space(8.0);
            ui.label(dim(d).small());
        }
    }

    fn tree(&mut self, ui: &mut Ui, s: &mut State, todo: &mut Vec<Do>) {
        let mut level = s.tracker.level();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Next node").clicked()
                && let Some(id) = s.tracker.next_path.first()
            {
                self.map.go_to(&s.tracker, *id);
            }
            if ui.button("My progress").clicked() {
                s.recentre = true;
            }
            if ui.button("Whole route").clicked() {
                self.map.frame_route(&s.tracker, ui.ctx().content_rect().size() - vec2(500.0, 250.0));
            }
            ui.add(TextEdit::singleline(&mut self.map.search).hint_text("Find a node or effect").desired_width(180.0));
            ui.spacing_mut().slider_width = 180.0;
            if ui.add(Slider::new(&mut level, 1..=100).prefix("Level ")).changed() {
                s.tracker.browse = Some(level);
                s.tracker.refresh();
            }
            if s.tracker.browse.is_some() && s.tracker.me.is_some() && ui.button("Follow my character").clicked() {
                s.tracker.browse = None;
                s.tracker.refresh();
                s.recentre = true;
            }
        });
        let side = if ui.available_width() > 760.0 { 250.0 } else { 0.0 };
        let size = ui.available_size() - vec2(if side > 0.0 { side + 12.0 } else { 0.0 }, 0.0);
        ui.horizontal_top(|ui| {
            self.map.ui(ui, &s.tracker, &mut s.recentre, size);
            if side > 0.0 {
                ScrollArea::vertical().id_salt("route").auto_shrink(false).show(ui, |ui| ui.vertical(|ui| route(ui, &s.tracker, todo)));
            }
        });
    }

    fn builds(&mut self, ui: &mut Ui, s: &mut State) {
        let b = s.tracker.build().clone();
        ui.label(head(&b.name, 24.0));
        ui.label(match &b.guide {
            Some(g) => g.summary.clone(),
            None => format!("{} build, from a shared Path of Building export. Every page follows your character along it.", b.title()),
        });
        if !b.is_sample() {
            let shared = b.route.values().filter(|r| r.0 == Set::Shared).count();
            let how = match b.stages {
                0 => "ordered by taking the closest named node each time, because the author included only one tree".to_owned(),
                1 => "following the earlier tree its author included".to_owned(),
                n => format!("following the {n} earlier trees its author included"),
            };
            let off = if b.unconnected > 0 { format!(" {} nodes that do not connect to the rest were left out.", b.unconnected) } else { String::new() };
            ui.label(dim(format!("{shared} shared passive points, {how}.{off}")));
            if let Some(c) = b.starts_at.and_then(|i| s.tracker.data.classes.iter().find(|c| c.start == i)) {
                ui.label(format!("This tree begins at the {} start, not at the {} one. Check the guide it came from for what that needs before you follow it.", c.name, b.class));
            }
            ui.horizontal_wrapped(|ui| {
                if let Some(u) = &b.url {
                    ui.hyperlink_to("See it on its site", u);
                }
                if ui.button("Remove this build").clicked() {
                    s.tracker.remove(&b.id);
                    s.recentre = true;
                    s.touch();
                }
            });
        }
        ui.add_space(12.0);
        in_game(ui, s, &b);
        ui.add_space(12.0);
        self.popular(ui, s);
        ui.add_space(12.0);
        ui.label(head("Add a build yourself", 20.0));
        ui.label("Paste a pobb.in, pob.codes or poe2db link, or a Path of Building export code from any guide, for any class.");
        if std::mem::take(&mut s.added) {
            self.new_code.clear();
            self.new_name.clear();
        }
        ui.add(TextEdit::singleline(&mut self.new_name).hint_text("Name (optional), such as Lightning Arrow Deadeye").char_limit(60).desired_width(420.0));
        ScrollArea::vertical().id_salt("code").max_height(110.0).show(ui, |ui| ui.add(TextEdit::multiline(&mut self.new_code).hint_text("Link or export code").desired_rows(3).desired_width(f32::INFINITY)));
        ui.horizontal(|ui| {
            if ui.add_enabled(!self.new_code.trim().is_empty(), egui::Button::new("Add this build")).clicked() {
                s.add_build(&self.new_code, &self.new_name);
            }
            if ui.button("Open a saved build file").clicked() {
                s.choose_build_file();
            }
        });
        if !s.adding.0.is_empty() {
            ui.label(RichText::new(&s.adding.0).color(if s.adding.1 { BAD } else { DIM }));
        }
        ui.add_space(12.0);
        ui.label(head(if b.is_sample() { "Where this comes from" } else { "Notes from its author" }, 20.0));
        match &b.guide {
            Some(g) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Skills, gear and ascendancy follow these guides:");
                    for (n, u) in &g.sources {
                        ui.hyperlink_to(n, u);
                    }
                });
                ui.label(&g.caveat);
            }
            None => _ = ui.label(if b.notes.is_empty() { "The author left no notes." } else { &b.notes }),
        }
        ui.horizontal_wrapped(|ui| {
            let from = &s.tracker.data.source;
            ui.label(dim(format!("Game data for patch {}, from", from.patch)));
            ui.hyperlink_to("Path of Building", "https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2");
            let date = from.date.parse::<chrono::NaiveDate>().map_or_else(|_| from.date.clone(), |d| d.format("%B %-d, %Y").to_string());
            ui.label(dim(format!("of {date}. Fan-made, and not affiliated with Grinding Gear Games.")));
        });
    }

    /// Builds from the build sites.
    fn popular(&mut self, ui: &mut Ui, s: &mut State) {
        let p = &s.popular;
        ui.label(head("Popular builds", 20.0));
        let mut classes: Vec<&str> = p.builds.iter().map(|b| b.class.as_str()).collect();
        classes.sort_unstable();
        classes.dedup();
        let mine = s.tracker.me.as_ref().and_then(|m| s.tracker.data.class(&m.class)).map(|c| c.name.as_str()).filter(|c| classes.contains(c));
        let class = self.class.as_deref().unwrap_or(mine.unwrap_or("")).to_owned();
        let (mut check, mut pick) = (false, None);
        ui.horizontal_wrapped(|ui| {
            check = ui.add_enabled(!p.busy, egui::Button::new("Check for new builds")).clicked();
            let name = |c: &str| if c.is_empty() { "All classes".to_owned() } else { c.to_owned() };
            ComboBox::from_id_salt("class").width(150.0).selected_text(name(&class)).show_ui(ui, |ui| {
                for c in std::iter::once("").chain(classes.iter().copied()) {
                    if ui.selectable_label(c == class, name(c)).clicked() {
                        self.class = Some(c.to_owned());
                    }
                }
            });
            ui.add(TextEdit::singleline(&mut self.find).hint_text("Find a skill or ascendancy").desired_width(220.0));
        });
        let when = chrono::DateTime::from_timestamp(p.at as i64, 0).filter(|_| p.at > 0).map(|t| t.with_timezone(&chrono::Local).format("%b %-d, %-I:%M %p").to_string());
        let mut say = match (p.busy, when) {
            (true, _) => "Checking the build sites…".to_owned(),
            (_, Some(t)) => format!("{} builds, checked {t}.", p.builds.len()),
            _ => String::new(),
        };
        if p.skipped > 0 && !p.busy {
            say += &format!(" {} left out because they are for an older patch or could not be read.", p.skipped);
        }
        ui.label(dim(say).small());
        for w in &p.wrong {
            ui.label(RichText::new(w).small().color(if p.builds.is_empty() { BAD } else { DIM }));
        }
        let find = self.find.trim().to_lowercase();
        let hit = |b: &&Build| (class.is_empty() || b.class == class) && (find.is_empty() || b.name.to_lowercase().contains(&find) || b.gems.iter().any(|g| g.skill.to_lowercase().contains(&find)));
        let list: Vec<&Build> = p.builds.iter().filter(hit).collect();
        if list.is_empty() && !p.builds.is_empty() {
            ui.label("No builds match. Try another class or skill.");
        }
        ScrollArea::vertical().id_salt("popular").max_height(380.0).auto_shrink([false, true]).content_margin(egui::Margin { right: 14, ..Default::default() }).show(ui, |ui| {
            for b in list {
                let on = s.tracker.build().id == b.id;
                Frame::new().fill(if on { NOW } else { PANEL }).corner_radius(6).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if on {
                                ui.label(RichText::new("Following").color(NEXT));
                            } else if ui.button("Follow").clicked() {
                                pick = Some(b.clone());
                            }
                            let url = b.url.as_deref().unwrap_or("");
                            ui.hyperlink_to("View", url);
                            ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.add(egui::Label::new(head(&b.name, 16.0)).truncate());
                                let site = url.trim_start_matches("https://").split('/').next().unwrap_or("");
                                let skills = b.gems.iter().skip(1).take(3).map(|g| g.skill.as_str()).collect::<Vec<_>>().join(", ");
                                ui.add(egui::Label::new(dim(format!("{}, {} passives, from {site}. {skills}", b.class, b.route.len())).small()).truncate());
                            });
                        });
                    });
                });
            }
        });
        if check {
            s.find_builds(true);
        }
        if let Some(b) = pick {
            s.follow_build(b);
        }
    }

    fn connect(&mut self, ui: &mut Ui, s: &mut State) {
        ui.label(head("Your character", 22.0));
        ui.label("The app follows the log file the game already writes, and nothing else from the game. Chat lines are thrown away.");
        ui.label(dim(format!("Log file: {}", s.log_path.as_ref().map_or("not found yet".into(), |p| p.display().to_string()))));
        ui.horizontal_wrapped(|ui| {
            if ui.button(if s.log_path.is_some() { "Use another log file" } else { "Choose your log file" }).clicked() {
                s.choose_log();
            }
            let names: Vec<_> = s.tracker.characters.all.iter().map(|c| (c.name.clone(), format!("{}, level {} {}", c.name, c.level, c.class))).collect();
            if names.len() > 1 {
                let now = s.tracker.me.as_ref().map(|m| m.name.clone()).unwrap_or_default();
                ComboBox::from_id_salt("character").width(260.0).selected_text(names.iter().find(|n| n.0 == now).map_or("Character", |n| &n.1)).show_ui(ui, |ui| {
                    for (n, label) in &names {
                        if ui.selectable_label(*n == now, label).clicked() {
                            s.tracker.choose_character(n);
                            s.recentre = true;
                            s.touch();
                        }
                    }
                });
            }
        });
        ui.label(dim("The app remembers what the log said, so your character stays even if the log is deleted. This includes the names of your characters and of party members who levelled up."));
        ui.horizontal_wrapped(|ui| {
            if !self.forget {
                self.forget = ui.button("Forget what was remembered").clicked();
                return;
            }
            ui.label("Forget your characters, the one you chose, and the page and map you were on? The app then reads the current log again. What was only in an older log is lost. Builds, settings, imports and steps you ticked stay.");
            if ui.button("Forget it").clicked() {
                (self.forget, self.map) = (false, MapView::default());
                s.forget();
            }
            if ui.button("Keep it").clicked() {
                self.forget = false;
            }
        });
        ui.label("For gear, gems and the full tree, save your character in Path of Building for PoE2. The app loads it by itself within a few seconds. You can also paste its export code here.");
        ScrollArea::vertical().id_salt("own-code").max_height(80.0).show(ui, |ui| ui.add(TextEdit::multiline(&mut self.code).hint_text("Your character's export code").desired_rows(2).desired_width(f32::INFINITY)));
        if ui.add_enabled(!self.code.trim().is_empty(), egui::Button::new("Import")).clicked() {
            s.import_character(&self.code);
            if !s.say.1 {
                self.code.clear();
            }
        }

        ui.add_space(14.0);
        ui.label(head("In-game overlay", 22.0));
        ui.label("Run the game in Windowed Fullscreen, then turn on the overlay. It is see-through, clicks pass through to the game, and it shows the same step as this window.");
        ui.horizontal_wrapped(|ui| {
            ui.label("Monitor the game is on");
            let label = |m: &crate::state::Monitor| format!("{}, {} by {}", m.name, m.size.0, m.size.1);
            let now = s.monitor().cloned();
            ComboBox::from_id_salt("monitor").width(260.0).selected_text(now.as_ref().map(label).unwrap_or_default()).show_ui(ui, |ui| {
                for m in s.monitors.clone() {
                    if ui.selectable_label(now.as_ref() == Some(&m), label(&m)).clicked() {
                        s.settings.monitor = Some(m.name);
                        s.touch();
                    }
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Key that opens your passive tree in game");
            let now = s.tree_key();
            ComboBox::from_id_salt("key").width(80.0).selected_text(platform::key_name(now)).show_ui(ui, |ui| {
                for (k, n) in platform::TREE_KEYS {
                    if ui.selectable_label(*k == now, *n).clicked() {
                        s.choose_tree_key(*k);
                    }
                }
            });
        });
        ui.label(dim("If the box does not appear when you open the tree, choose the key you use here. The app does not read it from the game. The box shows only while the tree is open. For that, the overlay checks this key, Esc and Enter while the game is in front. It checks no other keys and keeps nothing."));
        egui::Grid::new("shortcuts").num_columns(2).spacing([18.0, 6.0]).show(ui, |ui| {
            for (k, what) in [
                ("O", "Bring up this guide"),
                ("H", "Hide or show the overlay"),
                ("N", "Copy the next node's name, to paste in the game's tree search"),
                ("K", "Set up the box, or redo it after zooming the tree"),
                ("A", "The pointer is on your last node: draw the box from there"),
                ("T", "Show or hide the box, if it gets out of step"),
                ("D", "Mark the step done"),
                ("P", "Move the card"),
            ] {
                ui.label(head(format!("Alt+Shift+{k}"), 15.0));
                ui.label(what);
                ui.end_row();
            }
        });
    }
}

/// Two pages are written for the sample build only.
fn page_fits(p: Page, s: &State) -> bool {
    !matches!(p, Page::Play | Page::Fixes) || s.tracker.build().is_sample()
}

/// Puts the followed build in the game's own Build Planner.
fn in_game(ui: &mut Ui, s: &mut State, b: &Build) {
    ui.label(head("On the game's own tree", 20.0));
    ui.label("The game's Build Planner can mark this build on your passive tree, and show its gems and gear where you cut and wear them. It works without the overlay.");
    let now = s.settings.planned.clone();
    let mine = now.as_deref() == Some(&b.id);
    ui.horizontal_wrapped(|ui| {
        if ui.button(if mine { "Put it in the game again" } else { "Put this build in the game" }).clicked() {
            s.show_in_game();
        }
        if now.is_some() && ui.button("Take it out").clicked() {
            s.take_out_of_game();
        }
    });
    if !s.planning.0.is_empty() && (mine || now.is_none() || s.planning.1) {
        ui.label(RichText::new(&s.planning.0).color(if s.planning.1 { BAD } else { INK }));
    }
    if now.is_some() && !mine {
        ui.label("The game still has the build you put there before.");
    }
    let out = autobuild_core::planner::left_out(b, s.tracker.data);
    if !out.is_empty() {
        ui.label(dim(format!("The game's planner cannot show gems that hold other skills, so {} will be missing there.", out.join(", "))));
    }
}

fn pick_build(ui: &mut Ui, s: &mut State) {
    let list: Vec<_> = s.tracker.builds().map(|b| (b.id.clone(), if b.is_sample() { format!("Sample: {}", b.name) } else { b.name.clone() })).collect();
    let now = s.tracker.build().id.clone();
    ComboBox::from_id_salt("build").width(300.0).truncate().selected_text(list.iter().find(|b| b.0 == now).map_or("", |b| &b.1)).show_ui(ui, |ui| {
        for (id, name) in &list {
            if ui.selectable_label(*id == now, name).clicked() {
                s.tracker.pick(id);
                s.recentre = true;
                s.touch();
            }
        }
    });
}

/// The nodes to take, numbered the way the map numbers them.
fn path(ui: &mut Ui, s: &Step) {
    if s.path.len() < 2 {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for (i, n) in s.path.iter().enumerate() {
            let text = RichText::new(format!("{}  {n}", i + 1)).size(15.0).color(if i == 0 { Color32::from_rgb(0x0b, 0x1a, 0x26) } else { INK });
            let fill = if i == 0 { NEXT } else { theme::MAP };
            ui.add(egui::Button::new(text).fill(fill).stroke(Stroke::new(1.0, NEXT)).corner_radius(12).sense(egui::Sense::hover()).wrap_mode(egui::TextWrapMode::Extend));
        }
    });
}

fn step_buttons(ui: &mut Ui, s: &Step, todo: &mut Vec<Do>) {
    if let Some(k) = &s.tick
        && ui.button(if s.maybe_owned { "I have this" } else { "Done" }).clicked()
    {
        todo.push(Do::Done(k.clone()));
    }
    if let Some(n) = s.node
        && ui.button("Show on map").clicked()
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

/// The route as a list, for the side of the map.
fn route(ui: &mut Ui, t: &Tracker, todo: &mut Vec<Do>) {
    let b = t.build();
    let count = |s: Set| b.route.iter().filter(|(i, r)| r.0 == s && t.got(**i)).count();
    if let Some(p) = b.guide.as_ref().and_then(|g| g.phases.iter().rfind(|p| p.level <= t.level())) {
        ui.label(head(format!("At level {}", t.level()), 18.0));
        ui.label(&p.text);
        ui.add_space(8.0);
    }
    for (s, about) in [(Set::Shared, "Always active"), (Set::One, "Active with your first weapon set"), (Set::Two, "Active with your second weapon set")] {
        let mut list: Vec<_> = b.route.iter().filter(|(_, r)| r.0 == s).filter_map(|(i, r)| Some((r.1, t.data.node(*i)?))).filter(|(_, n)| n.kind != NodeKind::Small).collect();
        if list.is_empty() {
            continue;
        }
        list.sort_by_key(|x| x.0);
        ui.label(head(theme::set_name(s), 18.0).color(theme::set_colour(s)));
        ui.label(dim(format!("{about}. {} points spent.", count(s))).small());
        for (l, n) in list {
            let got = t.got(n.id);
            let mut job = LayoutJob::default();
            job.append(&format!("{l:>3}  "), 0.0, egui::TextFormat::simple(FontId::new(15.0, theme::bold()), theme::set_colour(s)));
            job.append(
                &n.name,
                0.0,
                egui::TextFormat::simple(
                    FontId::proportional(15.0),
                    if got {
                        theme::set_colour(s)
                    } else if t.next_ids.contains(&n.id) {
                        NEXT
                    } else {
                        INK
                    },
                ),
            );
            let r = ui.add(egui::Button::new(job).frame(false).truncate());
            if r.clicked() {
                todo.push(Do::Show(n.id));
            }
            r.on_hover_ui(|ui| map::node_tip(ui, t, n));
        }
        ui.add_space(8.0);
    }
}

fn campaign(ui: &mut Ui, t: &Tracker, todo: &mut Vec<Do>) {
    let left = t.data.rewards.iter().filter(|r| !t.has_reward(r)).count();
    ui.label(head(
        if t.me.is_none() {
            "Campaign rewards you keep forever".into()
        } else if left > 0 {
            format!("{left} permanent campaign rewards left")
        } else {
            "Every permanent reward collected".to_owned()
        },
        24.0,
    ));
    ui.label(dim("These get ticked as the game log reports them. Tick any it misses."));
    let (act, here) = (t.act(), t.here().map(|a| a.id.clone()));
    let mut acts: Vec<u8> = t.data.rewards.iter().map(|r| r.act()).collect();
    acts.sort_unstable();
    acts.dedup();
    acts.sort_by_key(|a| Some(*a) != act);
    for a in acts {
        ui.add_space(8.0);
        ui.label(head(if act == Some(a) { format!("Act {a}, where you are now") } else { format!("Act {a}") }, 18.0));
        for r in t.data.rewards.iter().filter(|r| r.act() == a) {
            let mut on = t.has_reward(r);
            let now = here.as_ref() == Some(&r.area);
            Frame::new().fill(if now { NOW } else { PANEL }).corner_radius(6).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let text = RichText::new(format!("{}: {}", r.zone, r.reward)).color(if on { DIM } else { INK });
                if ui.checkbox(&mut on, text).changed() {
                    todo.push(Do::Tick(r.id.clone(), on));
                }
                ui.label(dim(format!("Level {}. {}", r.level, r.task)).small());
            });
        }
    }
}

fn play(ui: &mut Ui, t: &Tracker) {
    let Some(g) = &t.build().guide else { return };
    ui.label(head("Fight at knife range, and cut before you throw", 24.0));
    ui.label("Whirling Blades is strongest when you stand next to the target, because more knives land. Retreat III only boosts it for 4 seconds after a melee hit, so keep weaving in Blade of Night.");
    for (name, list) in [("Maps and zones", &g.rotation.maps), ("Bosses", &g.rotation.bosses)] {
        let Some(r) = list.iter().rfind(|r| r.level <= t.level()) else { continue };
        ui.add_space(8.0);
        ui.label(head(format!("{name}, at level {}", t.level()), 20.0));
        for (i, (gem, what)) in r.steps.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(head(format!("{}", i + 1), 17.0).color(NEXT));
                ui.label(head(gem, 17.0)).on_hover_ui(|ui| gem_tip(ui, t, gem));
                ui.label(dim(what));
            });
        }
    }
}

fn gems(ui: &mut Ui, s: &mut State, todo: &mut Vec<Do>) {
    ui.label(head("Gems and supports", 24.0));
    ui.label(dim("Each gem shows the best version you can cut at your level and the uncut gem it needs. Hover for every version. Click a gem to mark that you have it."));
    if s.tracker.gem_rows().iter().any(|r| r.boss_supports.is_some()) {
        ui.horizontal(|ui| {
            let was = s.tracker.boss;
            ui.selectable_value(&mut s.tracker.boss, false, "Mapping");
            ui.selectable_value(&mut s.tracker.boss, true, "Bossing");
            if was != s.tracker.boss {
                s.tracker.refresh();
            }
        });
    }
    let t = &s.tracker;
    for row in t.gem_rows() {
        let need = t.data.skill_level(&row.skill);
        let late = need > t.level();
        Frame::new().fill(PANEL).corner_radius(8).inner_margin(14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            gem(ui, t, &row.skill, None, 18.0, todo);
            ui.horizontal_wrapped(|ui| {
                for z in row.supports(t.boss) {
                    gem(ui, t, &row.skill, Some(z), 15.0, todo);
                }
            });
            let note = row.note(t.boss);
            if late || !note.is_empty() {
                ui.label(dim(format!("{}{note}", if late { format!("Unlocks at level {need}. ") } else { String::new() })).small());
            }
        });
    }
}
fn gem(ui: &mut Ui, t: &Tracker, skill: &str, support: Option<&str>, size: f32, todo: &mut Vec<Do>) {
    let name = support.unwrap_or(skill);
    let info = t.data.gem(name);
    let has = t.has_gem(skill, support);
    let (title, below, soon) = if support.is_some() {
        match t.data.version_at(name, t.level()) {
            Some(v) if v.tier > 0 => (v.name, format!("Uncut level {}", v.tier), false),
            Some(v) => (v.name, "Lineage".into(), false),
            None => {
                let v = t.data.versions(name).swap_remove(0);
                (v.name, format!("Uncut level {}, from area {}", v.tier, v.area), true)
            }
        }
    } else {
        let tier = info.map_or(0, |g| g.tier);
        (name.to_owned(), if tier > 0 { format!("Uncut level {tier}") } else { String::new() }, t.data.skill_level(skill) > t.level())
    };
    let next = t.next_gem.as_ref().is_some_and(|(a, b)| a == skill && b.as_deref() == support);
    let ink = if soon { DIM } else { INK };
    let mut job = LayoutJob::default();
    let font = |s| FontId::proportional(s);
    job.append(if has { "✔ " } else { "● " }, 0.0, egui::TextFormat::simple(font(size), theme::gem_colour(info.map_or("", |g| &g.colour))));
    job.append(&title, 0.0, egui::TextFormat::simple(FontId::new(size, theme::bold()), ink));
    if !below.is_empty() {
        job.append(&format!("\n{below}"), 0.0, egui::TextFormat::simple(font(13.0), DIM));
    }
    let b = egui::Button::new(job)
        .fill(if next {
            NOW
        } else if soon {
            Color32::TRANSPARENT
        } else {
            theme::RAISED
        })
        .stroke(Stroke::new(if next { 2.0 } else { 1.0 }, if next { NEXT } else { theme::LINE }))
        .wrap_mode(egui::TextWrapMode::Extend);
    let r = ui.add(b);
    if r.clicked() {
        todo.push(Do::Tick(gem_key(skill, support), !has));
    }
    r.on_hover_ui(|ui| gem_tip(ui, t, name));
}
fn gem_tip(ui: &mut Ui, t: &Tracker, name: &str) {
    let note = t.build().gem_note(name);
    let why = note.map_or("", |n| &n.why);
    let Some(g) = t.data.gem(name) else { return tip(ui, name, "Not in the gem list", note.map_or(&[], |n| &n.lines), why) };
    let mut kind = if g.kind == GemKind::Support {
        "Support".to_owned()
    } else if g.family.is_empty() {
        "Skill".into()
    } else {
        g.family.clone()
    };
    if !g.weapon.is_empty() {
        kind += &format!(", needs {}", g.weapon);
    }
    if g.spirit > 0 {
        kind += &format!(", {} Spirit", g.spirit);
    }
    let mut lines = vec![];
    if let Some(c) = t.data.cut_from(name) {
        lines.push(format!("Cut from an {c}. Needs character level {}", t.data.skill_level(name)));
    } else if g.kind == GemKind::Support {
        let now = t.data.version_at(name, t.level());
        for v in t.data.versions(name) {
            lines.push(if v.tier == 0 {
                format!("{}: a lineage support, found as a drop or by trading", v.name)
            } else {
                format!("{}: Uncut Support Gem (Level {}), drops from area level {}{}", v.name, v.tier, v.area, if now.as_ref() == Some(&v) { ". Use this now" } else { "" })
            });
        }
    }
    match note {
        Some(n) if !n.lines.is_empty() => lines.extend(n.lines.iter().cloned()),
        _ if !g.text.is_empty() => lines.push(g.text.clone()),
        _ => {}
    }
    tip(ui, name, &kind, &lines, why);
}

fn ascendancy(ui: &mut Ui, t: &Tracker, todo: &mut Vec<Do>) {
    let b = t.build();
    if b.ascendancy.is_empty() || b.ascendancy_nodes.is_empty() {
        ui.label(head("Ascendancy", 24.0));
        ui.label("This build does not list any ascendancy nodes.");
        return;
    }
    ui.label(head(format!("{}, in this order", b.ascendancy), 24.0));
    ui.label(dim("Each step costs two ascendancy points."));
    let next = b.ascendancy_nodes.iter().position(|i| !t.has_ascendancy(*i));
    for (i, id) in b.ascendancy_nodes.iter().enumerate() {
        let mut on = t.has_ascendancy(*id);
        let node = t.data.ascendancy_node(*id);
        let note = b.guide.as_ref().and_then(|g| g.ascendancy_notes.get(id));
        let lines: &[String] = note.map(|n| &n.lines[..]).or(node.map(|n| &n.stats[..])).unwrap_or(&[]);
        Frame::new().fill(if next == Some(i) { NOW } else { PANEL }).corner_radius(8).inner_margin(14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let when = if on {
                "Taken".into()
            } else if next == Some(i) {
                "Take this next".into()
            } else {
                format!("Points {} and {}", i * 2 + 1, i * 2 + 2)
            };
            ui.label(RichText::new(when).small().color(if next == Some(i) { NEXT } else { DIM }));
            if ui.checkbox(&mut on, head(t.ascendancy_name(*id), 19.0)).changed() {
                todo.push(Do::Tick(format!("a:{id}"), on));
            }
            for l in lines {
                ui.label(l);
            }
            if let Some(n) = note {
                ui.label(dim(&n.why));
            }
        });
    }
}

fn gear(ui: &mut Ui, s: &mut State) {
    let t = &s.tracker;
    let b = t.build();
    ui.label(head(if b.is_sample() { "Two strong daggers come first" } else { "Gear this build uses" }, 24.0));
    ui.label(dim(if b.is_sample() {
        "Whirling Blades splits its knives between both hands, so one good dagger and one bad one wastes damage. Hover a slot for what to look for."
    } else {
        "Hover a slot to see the example item from the build. Match its main stats, not every line."
    }));
    if let Some(st) = t.me.as_ref().map(|m| &m.stats).filter(|m| !m.is_empty()) {
        ui.horizontal_wrapped(|ui| {
            for (name, key, goal) in [
                ("Fire", "FireResist", 75.0),
                ("Cold", "ColdResist", 75.0),
                ("Lightning", "LightningResist", 75.0),
                ("Chaos", "ChaosResist", 0.0),
                ("Life", "Life", 0.0),
                ("Energy shield", "EnergyShield", 0.0),
                ("Evasion", "Evasion", 0.0),
                ("Armour", "Armour", 0.0),
                ("Spirit", "Spirit", 0.0),
            ] {
                if let Some(v) = st.get(key).filter(|v| **v != 0.0 || goal > 0.0) {
                    Frame::new().fill(PANEL).corner_radius(6).inner_margin(10).show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.label(head(format!("{v:.0}{}", if key.ends_with("Resist") { "%" } else { "" }), 18.0).color(if *v < goal { BAD } else { INK }));
                            ui.label(dim(name).small());
                        });
                    });
                }
            }
        });
    }
    let grid = |ui: &mut Ui, list: Vec<&Item>| {
        let across = (ui.available_width() / 230.0).floor().max(1.0) as usize;
        let w = (ui.available_width() - 8.0 * (across - 1) as f32) / across as f32;
        for row in list.chunks(across) {
            ui.horizontal(|ui| {
                for x in row {
                    let mut job = LayoutJob::default();
                    let small = if x.slot.is_empty() { &x.base } else { &x.slot };
                    let what = if x.slot.is_empty() || x.unique || x.base.is_empty() { &x.name } else { &x.base };
                    job.append(&format!("{small}\n"), 0.0, egui::TextFormat::simple(FontId::proportional(13.0), DIM));
                    job.append(what, 0.0, egui::TextFormat::simple(FontId::new(15.0, theme::bold()), if x.unique { theme::GOLD } else { INK }));
                    let kind = [x.slot.as_str(), if x.base == *what { "" } else { &x.base }].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
                    ui.add_sized([w, 56.0], egui::Button::new(job).wrap().sense(egui::Sense::hover())).on_hover_ui(|ui| tip(ui, &x.name, &kind, &x.mods, &x.why));
                }
            });
        }
    };
    grid(ui, b.items.iter().filter(|x| !x.slot.is_empty()).collect());
    let extra: Vec<_> = b.items.iter().filter(|x| x.slot.is_empty()).collect();
    if !extra.is_empty() {
        ui.add_space(8.0);
        ui.label(head("No unique is required", 20.0));
        ui.label(dim("These are upgrades for later. Spend on daggers and the amulet before any of them."));
        grid(ui, extra);
    }
    if let Some(g) = &b.guide {
        for (name, list) in [("Damage, most important first", &g.damage), ("Defence, most important first", &g.defence)] {
            ui.add_space(8.0);
            ui.label(head(name, 18.0));
            for (i, x) in list.iter().enumerate() {
                ui.label(format!("{}.  {x}", i + 1));
            }
        }
    }
    ui.add_space(8.0);
    ui.label(head("Check a weapon", 20.0));
    ui.label(dim("Hover a weapon in game and press Ctrl+C, then press Ctrl+V anywhere in this window."));
    let mut keep = None;
    if let Some(w) = &s.weapon {
        ui.label(format!("{} ({}): {} physical DPS.", w.name, w.class, w.physical_dps));
        ui.horizontal(|ui| {
            for (i, l) in ["I use this in my main hand", "Off hand"].into_iter().enumerate() {
                if ui.button(l).clicked() {
                    keep = Some(i);
                }
            }
        });
    }
    if let Some(i) = keep {
        s.tracker.saved.weapons[i] = s.weapon.take();
        s.tracker.refresh();
        s.touch();
    }
    for (w, l) in s.tracker.saved.weapons.iter().zip(["Main hand", "Off hand"]) {
        if let Some(w) = w {
            ui.label(format!("{l}: {}, {} physical DPS", w.name, w.physical_dps));
        }
    }
}

fn fixes(ui: &mut Ui, b: &Build) {
    ui.label(head("If something feels wrong", 24.0));
    for (h, p) in b.guide.iter().flat_map(|g| &g.fixes) {
        ui.add_space(6.0);
        ui.label(head(h, 18.0));
        ui.label(p);
    }
}
