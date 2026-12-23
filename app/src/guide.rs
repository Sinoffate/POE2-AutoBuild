//! The guide window: the next step on top, and one page per part of the build.

use crate::gear::GearPage;
use crate::map::{self, MapView, tip};
use crate::notes;
use crate::platform;
use crate::state::State;
use crate::theme::{self, BAD, DIM, FAINT, INK, NEXT, NOW, PANEL, RAISED, card, dim, head, row, title};
use crate::update::{self, Ask, Status};
use autobuild_core::build::{Build, GemRow, Set};
use autobuild_core::data::{GemKind, NodeKind};
use autobuild_core::pob::read_weapon;
use autobuild_core::tracker::{Section, Step, Tracker, gem_key};
use eframe::egui::{self, Align, Color32, ComboBox, Event, FontId, Frame, Layout, RichText, ScrollArea, Sense, Slider, Stroke, TextEdit, Ui, text::LayoutJob, vec2};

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
    Notes,
}
/// The pages, in the groups they are listed in.
const PAGES: [(&str, &[(Page, &str)]); 3] = [
    ("Now", &[(Page::Next, "Next steps"), (Page::Tree, "Passive tree"), (Page::Gems, "Gems"), (Page::Gear, "Gear"), (Page::Campaign, "Campaign"), (Page::Ascendancy, "Ascendancy")]),
    ("Build", &[(Page::Builds, "Builds"), (Page::Play, "How to play"), (Page::Fixes, "Fixes")]),
    ("App", &[(Page::Connect, "Settings"), (Page::Updates, "Updates"), (Page::Notes, "Patch notes")]),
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
    gear: GearPage,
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
        self.paste(ui, s);
        let mut todo = vec![];
        let width = if ui.available_width() < 700.0 { 176.0 } else { 212.0 };
        egui::Panel::left("pages").exact_size(width).resizable(false).show_separator_line(false).frame(Frame::new().fill(PANEL).inner_margin(12)).show(ui, |ui| self.side(ui, s));
        // The next step stays in view on every page.
        if self.page != Page::Next
            && let Some(f) = s.tracker.steps.first()
        {
            egui::Panel::top("now").show_separator_line(false).frame(Frame::new().fill(NOW).inner_margin(egui::Margin::symmetric(24, 9))).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if f.when.is_empty() { "Now" } else { "Next" }).color(NEXT).font(FontId::new(15.0, theme::bold())));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        step_buttons(ui, f, &mut todo);
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(head(&f.title, 15.0)).truncate()).on_hover_text(&f.detail));
                    });
                });
            });
        }
        egui::CentralPanel::default().frame(Frame::new().fill(theme::BG).inner_margin(egui::Margin::symmetric(24, 20))).show(ui, |ui| {
            if self.page == Page::Tree {
                return self.tree(ui, s, &mut todo);
            }
            ScrollArea::vertical().id_salt((self.page as u8, self.gear.is_open())).auto_shrink(false).content_margin(egui::Margin { right: 14, ..Default::default() }).show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(980.0));
                match self.page {
                    Page::Next => self.next(ui, s, &mut todo),
                    Page::Campaign => campaign(ui, &s.tracker, &mut todo),
                    Page::Play => play(ui, &s.tracker),
                    Page::Gems => gems(ui, s, &mut todo),
                    Page::Ascendancy => ascendancy(ui, &s.tracker, &mut todo),
                    Page::Gear => self.gear.ui(ui, s),
                    Page::Fixes => fixes(ui, s.tracker.build()),
                    Page::Builds => self.builds(ui, s),
                    Page::Connect => self.connect(ui, s),
                    Page::Updates => self.updates(ui, s),
                    Page::Notes => {
                        if notes::page(ui, s) {
                            todo.push(Do::Open(Page::Updates));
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
                Status::Ready(v) => Some(format!("Restart for {v}")),
                Status::NeedsKey => Some("Set up updates".into()),
                Status::Failed(_) => Some("Updates have stopped".into()),
                _ => None,
            };
            if let Some(help) = help.filter(|_| self.page != Page::Updates)
                && ui.button(help).clicked()
            {
                match s.updates.status {
                    Status::Ready(_) => s.restart = true,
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
            ui.label(RichText::new(format!("Version {}", update::version())).size(12.5).color(FAINT));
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
                    FAINT
                };
                ui.painter().circle_filled(r.center(), 3.5, colour);
                let text = ui.label(RichText::new(say).size(13.0).color(if *bad { BAD } else { DIM }));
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
                    ui.label(RichText::new(group).size(12.5).color(FAINT));
                    for (p, name) in pages.iter().filter(|(p, _)| page_fits(*p, s)) {
                        let on = self.page == *p;
                        let mut b = egui::Button::new(RichText::new(*name).color(if on { INK } else { DIM })).fill(if on { RAISED } else { Color32::TRANSPARENT }).stroke(Stroke::NONE);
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

    fn updates(&mut self, ui: &mut Ui, s: &mut State) {
        let u = &s.updates;
        let (text, bad) = match &u.status {
            Status::Off(why) => (why.to_string(), false),
            Status::Checking => ("Checking for updates…".into(), false),
            Status::Current => ("This is the newest version.".into(), false),
            Status::NeedsKey => ("The releases are private, so updates need a key. Add one below.".into(), false),
            Status::Downloading(v) => (format!("Downloading version {v}…"), false),
            Status::Ready(v) => (format!("Version {v} is installed and starts the next time you open the app."), false),
            Status::Later(e) | Status::Failed(e) => (e.clone(), true),
        };
        title(ui, "Updates", "");
        card(ui, |ui| {
            ui.label(head(format!("Version {}", update::version()), 17.0));
            ui.label(RichText::new(text).color(if bad { BAD } else { INK }));
            if matches!(u.status, Status::Off(_)) {
                return;
            }
            let busy = matches!(u.status, Status::Checking | Status::Downloading(_));
            if let Status::Ready(_) = u.status {
                s.restart |= ui.button("Restart now").clicked();
            } else if ui.add_enabled(!busy, egui::Button::new("Check now")).clicked() {
                u.ask(Ask::Check);
            }
            ui.label(dim("Checks when the app opens and every four hours. Updates install by themselves and keep your builds and settings.").size(14.0));
        });
        if matches!(u.status, Status::Off(_)) {
            return;
        }
        card(ui, |ui| {
            ui.label(head("Update key", 17.0));
            ui.label(dim("Needed while the project is private on GitHub. It lets the app read the releases and nothing else.").size(14.0));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label("1.");
                ui.hyperlink_to("Open this page on GitHub", "https://github.com/settings/personal-access-tokens/new?name=POE2-AutoBuild+updates&expires_in=366&contents=read");
            });
            ui.label("2. Under Repository access, choose Only select repositories, then POE2-AutoBuild.");
            ui.label("3. Check that the only permission is Contents, Read-only. Then generate the key.");
            ui.label("4. Paste the key here.");
            ui.horizontal_wrapped(|ui| {
                ui.add(TextEdit::singleline(&mut self.key).password(true).hint_text("github_pat_…").desired_width(340.0));
                if ui.add_enabled(!self.key.trim().is_empty(), egui::Button::new("Save")).clicked() {
                    u.ask(Ask::Key(std::mem::take(&mut self.key)));
                }
                if u.has_key && ui.button("Remove saved key").clicked() {
                    u.ask(Ask::Key(String::new()));
                }
            });
            ui.label(dim(format!("{} in this system's password store and only sent to GitHub.", if u.has_key { "Your key is saved" } else { "It is kept" })).size(14.0));
        });
    }

    fn next(&mut self, ui: &mut Ui, s: &mut State, todo: &mut Vec<Do>) {
        let t = &s.tracker;
        let Some(f) = t.steps.first() else { return };
        let shown = theme::panel(NOW).corner_radius(14).inner_margin(24).show(ui, |ui| {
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
            theme::entry(ui, PANEL, &x.title, &below, |ui| step_buttons(ui, x, todo));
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
        title(ui, "Builds", "");
        card(ui, |ui| followed(ui, s, &b));
        card(ui, |ui| in_game(ui, s, &b));
        ui.add_space(8.0);
        self.popular(ui, s);
        ui.add_space(8.0);
        card(ui, |ui| self.add(ui, s));
        card(ui, |ui| about(ui, s, &b));
    }

    /// The form for adding a build by hand.
    fn add(&mut self, ui: &mut Ui, s: &mut State) {
        ui.label(head("Add a build", 17.0));
        ui.label(dim("A pobb.in, pob.codes or poe2db link, or a Path of Building export code. Any class.").size(14.0));
        if std::mem::take(&mut s.added) {
            self.new_code.clear();
            self.new_name.clear();
        }
        ScrollArea::vertical().id_salt("code").max_height(110.0).show(ui, |ui| ui.add(TextEdit::multiline(&mut self.new_code).hint_text("Link or export code").desired_rows(2).desired_width(f32::INFINITY)));
        ui.horizontal_wrapped(|ui| {
            ui.add(TextEdit::singleline(&mut self.new_name).hint_text("Name (optional)").char_limit(60).desired_width(260.0));
            if ui.add_enabled(!self.new_code.trim().is_empty(), egui::Button::new("Add")).clicked() {
                s.add_build(&self.new_code, &self.new_name);
            }
            if ui.button("Open a saved file").clicked() {
                s.choose_build_file();
            }
        });
        if !s.adding.0.is_empty() {
            ui.label(RichText::new(&s.adding.0).color(if s.adding.1 { BAD } else { DIM }));
        }
    }

    /// Builds from the build sites.
    fn popular(&mut self, ui: &mut Ui, s: &mut State) {
        let p = &s.popular;
        ui.label(head("Popular builds", 17.0));
        let mut classes: Vec<&str> = p.builds.iter().map(|b| b.class.as_str()).collect();
        classes.sort_unstable();
        classes.dedup();
        let mine = s.tracker.me.as_ref().and_then(|m| s.tracker.data.class(&m.class)).map(|c| c.name.as_str()).filter(|c| classes.contains(c));
        let class = self.class.as_deref().unwrap_or(mine.unwrap_or("")).to_owned();
        let (mut check, mut pick) = (false, None);
        ui.horizontal_wrapped(|ui| {
            check = ui.add_enabled(!p.busy, egui::Button::new("Check now")).clicked();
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
            say += &format!(" {} left out: made for an older patch, or not readable.", p.skipped);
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
        ui.spacing_mut().item_spacing.y = 6.0;
        ScrollArea::vertical().id_salt("popular").max_height(380.0).auto_shrink([false, true]).content_margin(egui::Margin { right: 14, ..Default::default() }).show_rows(ui, theme::ENTRY, list.len(), |ui, seen| {
            for b in &list[seen] {
                let on = s.tracker.build().id == b.id;
                let url = b.url.as_deref().unwrap_or("");
                let site = url.trim_start_matches("https://").split('/').next().unwrap_or("");
                let skills = b.gems.iter().skip(1).take(3).map(|g| g.skill.as_str()).collect::<Vec<_>>().join(", ");
                theme::entry(ui, if on { NOW } else { PANEL }, &b.name, &format!("{}, {} passives, from {site}. {skills}", b.class, b.route.len()), |ui| {
                    if on {
                        ui.label(RichText::new("Following").color(NEXT));
                    } else if ui.button("Follow").clicked() {
                        pick = Some((*b).clone());
                    }
                    ui.hyperlink_to("View", url);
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
        title(ui, "Settings", "");
        card(ui, |ui| self.character(ui, s));
        card(ui, |ui| overlay(ui, s));
        card(ui, shortcuts);
        card(ui, |ui| {
            ui.label(head("What the app reads", 17.0));
            for line in [
                "From the game: only its log file. Chat lines are thrown away.",
                "While the overlay is on: which window is in front, and where the pointer is when you spend a point or use a shortcut. While the game is in front, also whether your passive tree key, Esc or Enter is down, and no other keys.",
                "All of it stays on this computer.",
            ] {
                ui.label(dim(line).size(14.0));
            }
        });
    }

    fn character(&mut self, ui: &mut Ui, s: &mut State) {
        ui.label(head("Character", 17.0));
        let names: Vec<_> = s.tracker.characters.all.iter().map(|c| (c.name.clone(), format!("{}, level {} {}", c.name, c.level, c.class))).collect();
        if names.len() > 1 {
            row(ui, "Following", |ui| {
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
            });
        }
        row(ui, "Game log", |ui| {
            if ui.button(if s.log_path.is_some() { "Change" } else { "Choose" }).clicked() {
                s.choose_log();
            }
            let path = s.log_path.as_ref().map_or("Not found yet".into(), |p| p.display().to_string());
            ui.add(egui::Label::new(dim(&path).size(14.0)).truncate()).on_hover_text(path);
        });
        row(ui, "Path of Building", |ui| {
            if ui.add_enabled(!self.code.trim().is_empty(), egui::Button::new("Import")).clicked() {
                s.import_character(&self.code);
                if !s.say.1 {
                    self.code.clear();
                }
            }
            ui.add(TextEdit::singleline(&mut self.code).hint_text("Paste an export code").desired_width(ui.available_width().min(260.0)));
        });
        ui.label(dim("Characters you save in Path of Building load by themselves, with their gear, gems and full tree.").size(14.0));
        let d = s.tracker.diagnosis();
        if !d.is_empty() {
            ui.label(dim(d).size(14.0));
        }
        row(ui, "Remembered from the log", |ui| {
            if !self.forget && ui.button("Forget").clicked() {
                self.forget = true;
            }
        });
        ui.label(dim("Your character stays even if the log is deleted. This includes the names of your characters and of party members who levelled up.").size(14.0));
        if self.forget {
            ui.label("Forget your characters, the one you chose, and the page and map you were on? The app then reads the current log again. What was only in an older log is lost. Builds, settings, imports and steps you ticked stay.");
            ui.horizontal(|ui| {
                if ui.button("Forget it").clicked() {
                    (self.forget, self.map) = (false, MapView::default());
                    s.forget();
                }
                if ui.button("Keep it").clicked() {
                    self.forget = false;
                }
            });
        }
    }
}

fn overlay(ui: &mut Ui, s: &mut State) {
    ui.label(head("Overlay", 17.0));
    ui.label(dim("Run the game in Windowed Fullscreen. Clicks pass through the overlay to the game.").size(14.0));
    row(ui, "Monitor", |ui| {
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
    row(ui, "Your passive tree key", |ui| {
        let now = s.tree_key();
        ComboBox::from_id_salt("key").width(80.0).selected_text(platform::key_name(now)).show_ui(ui, |ui| {
            for (k, n) in platform::TREE_KEYS {
                if ui.selectable_label(*k == now, *n).clicked() {
                    s.choose_tree_key(*k);
                }
            }
        });
    });
    ui.label(dim("The box around the next node shows only while the tree is open. If it does not appear, choose the key you use in the game.").size(14.0));
}

fn shortcuts(ui: &mut Ui) {
    ui.label(head("Shortcuts, with Alt+Shift", 17.0));
    ui.label(dim("They work while the overlay is on.").size(14.0));
    let list = [
        ("D", "Mark the step done"),
        ("N", "Copy the next node's name, for the game's tree search"),
        ("O", "Bring up this window"),
        ("H", "Hide or show the overlay"),
        ("P", "Move the card"),
        ("K", "Set up the box, or redo it after zooming the tree"),
        ("A", "Point at your last node to draw the box from there"),
        ("T", "Show or hide the box, if it gets out of step"),
    ];
    for (k, what) in list {
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 26.0;
            Frame::new().fill(RAISED).corner_radius(6).show(ui, |ui| ui.add_sized([28.0, 24.0], egui::Label::new(head(k, 13.5)).selectable(false)));
            ui.label(RichText::new(what).size(14.5));
        });
    }
}

/// The build that every page follows.
fn followed(ui: &mut Ui, s: &mut State, b: &Build) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !b.is_sample() && ui.button("Remove").clicked() {
                s.tracker.remove(&b.id);
                s.recentre = true;
                s.touch();
            }
            if let Some(u) = &b.url {
                ui.hyperlink_to("View", u);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(head(&b.name, 17.0)).truncate()));
        });
    });
    ui.label(match &b.guide {
        Some(g) => g.summary.clone(),
        None => format!("{} build, from a shared Path of Building export.", b.title()),
    });
    if b.is_sample() {
        return;
    }
    let shared = b.route.values().filter(|r| r.0 == Set::Shared).count();
    let how = match b.stages {
        0 => "The author included only one tree, so the order is the closest named node each time.".to_owned(),
        1 => "The order follows the earlier tree its author included.".to_owned(),
        n => format!("The order follows the {n} earlier trees its author included."),
    };
    let off = if b.unconnected > 0 { format!(" {} nodes that do not connect to the rest were left out.", b.unconnected) } else { String::new() };
    ui.label(dim(format!("{shared} shared passive points. {how}{off}")).size(14.0));
    if let Some(c) = b.starts_at.and_then(|i| s.tracker.data.classes.iter().find(|c| c.start == i)) {
        ui.label(format!("This tree begins at the {} start, not at the {} one. Check the guide it came from for what that needs before you follow it.", c.name, b.class));
    }
}

/// Where the build and the game data come from.
fn about(ui: &mut Ui, s: &State, b: &Build) {
    ui.label(head(if b.is_sample() { "Where this comes from" } else { "Notes from its author" }, 17.0));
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

/// Puts the followed build in the game's own Build Planner.
fn in_game(ui: &mut Ui, s: &mut State, b: &Build) {
    ui.label(head("On the game's own tree", 17.0));
    ui.label(dim("The game's Build Planner can mark this build on your passive tree, with its gems and gear. It works without the overlay.").size(14.0));
    let now = s.settings.planned.clone();
    let mine = now.as_deref() == Some(&b.id);
    ui.horizontal_wrapped(|ui| {
        if ui.button(if mine { "Put it in the game again" } else { "Put it in the game" }).clicked() {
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
        ui.label(dim("Your log is missing some early points. Press Have it if you already took this."));
    }
    let rest = &f.path[1.min(f.path.len())..];
    let Some(goal) = rest.last() else { return };
    ui.add_space(6.0);
    ui.label(RichText::new("Then").size(14.0).color(FAINT));
    ui.spacing_mut().interact_size.y = 22.0;
    ui.spacing_mut().item_spacing.y = 6.0;
    let shown = if rest.len() > LISTED { LISTED - 1 } else { rest.len() };
    for (i, n) in rest.iter().enumerate().take(shown) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
            ui.painter().circle(r.center(), 10.0, theme::MAP, Stroke::new(1.5, NEXT));
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, i + 2, FontId::new(12.5, theme::bold()), NEXT);
            ui.label(n);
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
    ui.label(dim("Ticked from your game log. Tick any it misses."));
    let (act, here) = (t.act(), t.here().map(|a| a.id.clone()));
    let mut acts: Vec<u8> = t.data.rewards.iter().map(|r| r.act()).collect();
    acts.sort_unstable();
    acts.dedup();
    acts.sort_by_key(|a| Some(*a) != act);
    for a in acts {
        ui.add_space(8.0);
        ui.label(head(if act == Some(a) { format!("Act {a}, you are here") } else { format!("Act {a}") }, 18.0));
        for r in t.data.rewards.iter().filter(|r| r.act() == a) {
            let mut on = t.has_reward(r);
            let now = here.as_ref() == Some(&r.area);
            theme::panel(if now { NOW } else { PANEL }).inner_margin(egui::Margin::symmetric(14, 9)).show(ui, |ui| {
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
        card(ui, |ui| {
            ui.label(head(format!("{name}, at level {}", t.level()), 17.0));
            for (i, (gem, what)) in r.steps.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(head(format!("{}", i + 1), 15.5).color(NEXT));
                    ui.label(head(gem, 15.5)).on_hover_ui(|ui| gem_tip(ui, t, gem));
                    ui.label(dim(what));
                });
            }
        });
    }
}

fn gems(ui: &mut Ui, s: &mut State, todo: &mut Vec<Do>) {
    ui.horizontal(|ui| {
        ui.label(head("Gems", 24.0));
        if s.tracker.gem_rows().iter().any(|r| r.boss_supports.is_some()) {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let was = s.tracker.boss;
                ui.selectable_value(&mut s.tracker.boss, true, "Bossing");
                ui.selectable_value(&mut s.tracker.boss, false, "Mapping");
                if was != s.tracker.boss {
                    s.tracker.refresh();
                }
            });
        }
    });
    ui.label(dim(format!("The best you can cut at level {}. Click a gem once you have it.", s.tracker.level())));
    ui.add_space(4.0);
    let t = &s.tracker;
    ui.spacing_mut().item_spacing.y = 6.0;
    // Next to its supports, or above them when the window is narrow.
    let side = ui.available_width() > 560.0;
    for r in t.gem_rows() {
        theme::panel(PANEL).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if side {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(210.0);
                        skill(ui, t, r, todo);
                    });
                    ui.vertical(|ui| supports(ui, t, r, todo));
                });
            } else {
                skill(ui, t, r, todo);
                supports(ui, t, r, todo);
            }
        });
    }
}
fn skill(ui: &mut Ui, t: &Tracker, r: &GemRow, todo: &mut Vec<Do>) {
    gem(ui, t, &r.skill, None, 16.0, todo);
    let need = t.data.skill_level(&r.skill);
    if need > t.level() {
        ui.label(dim(format!("From level {need}")).small());
    }
}
fn supports(ui: &mut Ui, t: &Tracker, r: &GemRow, todo: &mut Vec<Do>) {
    ui.horizontal_wrapped(|ui| {
        for z in r.supports(t.boss) {
            gem(ui, t, &r.skill, Some(z), 14.5, todo);
        }
    });
    let note = r.note(t.boss);
    if !note.is_empty() {
        ui.label(dim(note).small());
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
                (v.name, format!("Uncut level {}, area {}+", v.tier, v.area), true)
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
        .stroke(if next { Stroke::new(1.5, NEXT) } else { Stroke::NONE })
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
    ui.label(dim("Two points each."));
    let next = b.ascendancy_nodes.iter().position(|i| !t.has_ascendancy(*i));
    for (i, id) in b.ascendancy_nodes.iter().enumerate() {
        let mut on = t.has_ascendancy(*id);
        let node = t.data.ascendancy_node(*id);
        let note = b.guide.as_ref().and_then(|g| g.ascendancy_notes.get(id));
        let lines: &[String] = note.map(|n| &n.lines[..]).or(node.map(|n| &n.stats[..])).unwrap_or(&[]);
        theme::panel(if next == Some(i) { NOW } else { PANEL }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let when = if on {
                "Taken".into()
            } else if next == Some(i) {
                "Take this next".into()
            } else {
                format!("Points {} and {}", i * 2 + 1, i * 2 + 2)
            };
            ui.label(RichText::new(when).small().color(if next == Some(i) { NEXT } else { DIM }));
            if ui.checkbox(&mut on, head(t.ascendancy_name(*id), 17.0)).changed() {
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

fn fixes(ui: &mut Ui, b: &Build) {
    ui.label(head("If something feels wrong", 24.0));
    for (h, p) in b.guide.iter().flat_map(|g| &g.fixes) {
        card(ui, |ui| {
            ui.label(head(h, 17.0));
            ui.label(p);
        });
    }
}

#[cfg(test)]
#[path = "perf.rs"]
mod perf;
