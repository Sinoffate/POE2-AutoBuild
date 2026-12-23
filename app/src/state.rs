//! The one state that the guide window and the overlay share. Everything that arrives from another thread lands here.

use crate::damage::{Asker, Damage, Question, Who};
use crate::notes::{Got, Notes};
use crate::update::{Status, Updates};
use crate::{dialog, net, platform};
use autobuild_core::build::{Build, Credit};
use autobuild_core::data::NodeKind;
use autobuild_core::follow::{Follower, LogUpdate, documents, find_log, follow_log, follow_saves};
use autobuild_core::gear::{self, Gear, Report, Verdict, Worn};
use autobuild_core::graphics::Graphics;
use autobuild_core::log::Log;
use autobuild_core::overlay::{Panel, Placement, Point, Signal};
use autobuild_core::planner;
use autobuild_core::pob::{self, Import, Origin, Weapon};
use autobuild_core::sources::{self, Found, Sources};
use autobuild_core::store;
use autobuild_core::tracker::{IMPORTED, Saved, Tracker};
use chrono::{DateTime, Local, NaiveDateTime};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

pub const GUIDE: egui::ViewportId = egui::ViewportId::ROOT;
pub fn overlay_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("overlay")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Guide,
    Hide,
    CopyName,
    LineUp,
    ToggleBox,
    SetUp,
    Done,
    MoveCard,
    Wear,
}

pub enum Msg {
    /// From the game's log, and which reader it is from. An older one may still have messages on the way.
    Log(u64, LogUpdate),
    Saves(Vec<Import>),
    Key(Option<Signal>),
    Shortcut(Shortcut),
    /// An item was copied in game, and this is how it compares.
    Compared(Option<Box<Report>>),
    /// What that item changes about damage, and which question this answers.
    Damage(u64, Damage),
    /// The person chose a file: the log, or a saved build.
    LogFile(PathBuf),
    BuildFile(PathBuf),
    PlannerFolder(PathBuf),
    /// This system has no file dialog to show.
    NoDialog,
    Popular(Popular),
    /// The app's own file that could not be saved, and why.
    Unsaved(String),
    /// How updating is going, and whether a key is saved.
    Update(Status, bool),
    Notes(Got),
    /// The code behind a link the person added, the name and author they gave it, and the link.
    Fetched(pob::Result<String>, [String; 2], String),
}

/// Builds from the build sites.
#[derive(Default)]
pub struct Popular {
    pub builds: Vec<Build>,
    /// Left out because they are for another patch.
    pub skipped: usize,
    /// When the sites were last reached, in seconds since 1970. 0 for never.
    pub at: u64,
    pub busy: bool,
    pub wrong: Vec<String>,
}
fn seconds() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs()
}
/// Opening the app again within this time shows the saved list without asking the sites again.
const RECENT: u64 = 10 * 60;

/// Sends a message from any thread and wakes both windows.
#[derive(Clone)]
pub struct Post {
    tx: Sender<Msg>,
    ctx: egui::Context,
}
impl Post {
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        self.ctx.request_repaint_of(GUIDE);
        self.ctx.request_repaint_of(overlay_id());
    }
    /// Opens a page in the browser.
    pub fn open(&self, url: String) {
        self.ctx.open_url(egui::OpenUrl::new_tab(url));
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub log: Option<PathBuf>,
    /// The key the person chose. The game's own setting is not read, because apps are only allowed to read its log.
    pub tree_key: Option<u8>,
    pub monitor: Option<String>,
    pub overlay: bool,
    pub card_place: u8,
    /// Size of the guide window, in points at the normal text size.
    pub window: Option<Point>,
    /// Its top left corner on the whole desktop, in pixels, and whether it filled the screen.
    /// Both this and the size are the ones it goes back to when it no longer does.
    pub place: Option<(i32, i32)>,
    pub maximized: bool,
    pub placement: Placement,
    /// Where the game's Build Planner looks for builds, when the person had to choose it.
    pub planner: Option<PathBuf>,
    /// The build that was last put there.
    pub planned: Option<String>,
    /// The folder it went in, so that it can be taken out of there even if another one is used now.
    pub planned_in: Option<PathBuf>,
    /// How much larger everything is drawn, for easier reading. None is the normal size.
    pub zoom: Option<f32>,
    pub contrast: bool,
    /// Colours and shapes that colour-blind players can tell apart.
    pub clear: bool,
    /// The page that was open, and the middle and zoom of the map.
    pub page: Option<String>,
    pub map: Option<(f32, f32, f32)>,
    /// The league to search the market in. Empty for the current one, so that an update of the app moves on to the next.
    pub league: String,
    /// Leave the clipboard alone when an item is copied in game.
    pub no_compare: bool,
    /// The key that shows what a copied item sells for, when the person chose another one.
    pub worth_key: Option<u8>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Disk {
    settings: Settings,
    saved: Saved,
    worn: Worn,
}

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

pub struct SetUp {
    pub nodes: [u32; 2],
    pub first: Option<Point>,
}

pub struct State {
    pub tracker: Tracker,
    pub settings: Settings,
    pub post: Post,
    rx: Receiver<Msg>,
    writer: store::Writer,
    file: PathBuf,
    /// What the log said, in a file of its own.
    log_file: PathBuf,
    home: PathBuf,
    documents: Vec<PathBuf>,
    follow: Option<Follower>,
    log_run: u64,
    _saves: Follower,
    pub log_path: Option<PathBuf>,
    /// What to tell the person: text, and whether it is a problem.
    pub say: (String, bool),
    pub monitors: Vec<Monitor>,
    // overlay
    pub panel: Panel,
    pub set_up: Option<SetUp>,
    pub hidden: bool,
    /// The overlay's top left corner in pixels, and its pixels per point.
    pub overlay_at: Option<(Point, f32)>,
    pub note: String,
    pub keys_watched: bool,
    /// Points are being spent without the tree key being noticed, so it may be another key.
    ask_key: bool,
    pub box_until: Option<Instant>,
    pub glow_from: Option<Instant>,
    keys_run: Arc<AtomicU64>,
    last_title: String,
    pub weapon: Option<Weapon>,
    /// The item that was copied last.
    pub compared: Option<Report>,
    /// Until when the overlay shows it.
    pub compared_until: Option<Instant>,
    /// What it does to damage and defences. Nothing when that is not worked out for this item.
    pub damage: Option<Damage>,
    asker: Asker,
    /// The number of the last question to it.
    asked: u64,
    /// Asked for at the start, because the answer changes once an update is in place.
    exe: Option<PathBuf>,
    /// What the person said they wear.
    pub worn: Worn,
    /// What draws the app, read once at the start.
    pub graphics: Graphics,
    pub undo: Option<String>,
    pub popular: Popular,
    pub updates: Updates,
    pub notes: Notes,
    /// Close the app and open it again.
    pub restart: bool,
    /// The new copy has started, so this one no longer writes the saved state.
    pub replaced: bool,
    /// How adding a build is going: text, and whether it is a problem.
    pub adding: (String, bool),
    /// How putting the build in the game went: text, and whether it is a problem.
    pub planning: (String, bool),
    /// A build was just added, so the form can be emptied.
    pub added: bool,
    /// The guide should come to the front.
    pub raise: bool,
    /// The map should move to the newest nodes.
    pub recentre: bool,
    /// The map should show the character's progress once the log is read, because there is no earlier view to keep.
    frame_map: bool,
    started: Instant,
    unsaved: bool,
    /// Since when these have changes that are not saved yet. They change often, so they wait a little.
    view_unsaved: Option<Instant>,
    log_unsaved: Option<Instant>,
}
const VIEW_WAITS: Duration = Duration::from_secs(5);
const LOG_WAITS: Duration = Duration::from_secs(30);

/// Where this app keeps its own files, and the person's home folder.
/// AUTOBUILD_HOME can point both at another folder, for testing.
fn folders() -> (PathBuf, PathBuf) {
    let own = std::env::var_os("AUTOBUILD_HOME").map(PathBuf::from);
    let home = own.clone().or_else(dirs::home_dir).unwrap_or_default();
    (own.or_else(dirs::config_dir).unwrap_or_else(|| home.clone()).join("poe2-autobuild"), home)
}
/// The size the guide window had last time.
pub fn saved_window() -> Option<Point> {
    store::load::<Disk>(&folders().0.join("state.json")).0?.settings.window.filter(|w| w.0 > 300.0 && w.1 > 300.0)
}

/// The game needs a moment to fill the clipboard after the keys are pressed.
const COPYING: Duration = Duration::from_millis(120);
/// How long the overlay shows a comparison.
const COMPARED_FOR: Duration = Duration::from_secs(20);

fn minutes_since(at: &str) -> Option<i64> {
    let at = NaiveDateTime::parse_from_str(at, "%Y/%m/%d %H:%M:%S").ok()?;
    Some((Local::now().naive_local() - at).num_minutes())
}

fn stamp(t: SystemTime) -> String {
    DateTime::<Local>::from(t).format("%Y/%m/%d %H:%M:%S").to_string()
}

impl State {
    pub fn new(ctx: &egui::Context) -> Self {
        let (dir, home) = folders();
        let _ = fs::create_dir_all(&dir);
        let file = dir.join("state.json");
        let (disk, damaged) = store::load::<Disk>(&file);
        if damaged {
            let _ = fs::rename(&file, dir.join("state-unreadable.json")); // keep it rather than write over it
        }
        let disk = disk.unwrap_or_default();
        let log_file = dir.join("log.json");
        let (log, damaged) = store::load::<Log>(&log_file);
        if damaged {
            let _ = fs::remove_file(&log_file); // the game's log still has most of it
        }
        let frame_map = disk.settings.map.is_none();
        let (tx, rx) = channel();
        let post = Post { tx, ctx: ctx.clone() };
        let documents = documents(&home, dirs::document_dir().filter(|_| std::env::var_os("AUTOBUILD_HOME").is_none()));
        let p = post.clone();
        let saves = follow_saves(documents.clone(), stamp, Duration::from_secs(3), move |i| p.send(Msg::Saves(i)));
        let notes = Notes::start(&dir, file.exists(), post.clone());
        let updates = Updates::start(dir, post.clone());
        let p = post.clone();
        let writer = store::Writer::new(move |f, e| p.send(Msg::Unsaved(format!("{} could not be saved: {e}", f.display()))));
        let mut s = State {
            tracker: Tracker::resume(disk.saved, log.unwrap_or_default()),
            settings: disk.settings,
            post,
            rx,
            writer,
            file,
            log_file,
            home,
            documents,
            follow: None,
            log_run: 0,
            _saves: saves,
            log_path: None,
            say: Default::default(),
            monitors: vec![],
            panel: Panel::default(),
            set_up: None,
            hidden: false,
            overlay_at: None,
            note: String::new(),
            keys_watched: false,
            ask_key: false,
            box_until: None,
            glow_from: None,
            keys_run: Arc::default(),
            last_title: String::new(),
            weapon: None,
            compared: None,
            compared_until: None,
            damage: None,
            asker: Asker::default(),
            asked: 0,
            exe: std::env::current_exe().ok(),
            worn: disk.worn,
            graphics: Graphics::default(),
            undo: None,
            popular: Popular::default(),
            updates,
            notes,
            restart: false,
            replaced: false,
            adding: Default::default(),
            planning: Default::default(),
            added: false,
            raise: false,
            recentre: frame_map,
            frame_map,
            started: Instant::now(),
            unsaved: false,
            view_unsaved: None,
            log_unsaved: None,
        };
        s.start_log();
        s.find_builds(false);
        if s.settings.overlay {
            s.set_overlay(true);
        }
        s
    }

    // ---- saving ----
    /// Something worth keeping has changed.
    pub fn touch(&mut self) {
        self.unsaved = true;
    }
    /// Saves what has changed. The view and the log change often, so they are saved together after a moment.
    pub fn save(&mut self) {
        self.save_after(VIEW_WAITS, LOG_WAITS);
    }
    /// Saves everything now, because the app is about to close.
    pub fn save_all(&mut self) {
        self.touch();
        self.save_after(Duration::ZERO, Duration::ZERO);
        self.writer.flush();
    }
    fn save_after(&mut self, view: Duration, log: Duration) {
        if self.replaced {
            return;
        }
        if self.due(self.log_unsaved, log) {
            self.save_log();
        }
        self.unsaved |= self.due(self.view_unsaved, view);
        if !std::mem::take(&mut self.unsaved) {
            return;
        }
        self.view_unsaved = None;
        let disk = Disk { settings: self.settings.clone(), saved: self.tracker.saved.clone(), worn: self.worn.clone() };
        self.writer.save(&self.file, &disk);
    }
    fn save_log(&mut self) {
        self.log_unsaved = None;
        self.writer.save(&self.log_file, &self.tracker.log);
    }
    /// Whether a change has waited long enough. If not, this makes sure that someone looks again.
    fn due(&self, since: Option<Instant>, wait: Duration) -> bool {
        let Some(left) = since.map(|t| wait.saturating_sub(t.elapsed())) else { return false };
        if !left.is_zero() {
            self.post.ctx.request_repaint_after_for(left, GUIDE);
        }
        left.is_zero()
    }
    /// Remembers the page and the map's position.
    pub fn keep_view(&mut self, page: String, map: Option<(f32, f32, f32)>) {
        let page = Some(page);
        if self.settings.page != page || self.settings.map != map {
            (self.settings.page, self.settings.map) = (page, map);
            self.view_unsaved.get_or_insert_with(Instant::now);
        }
    }
    /// Remembers where the window is. `at` is empty where the system does not say.
    /// While it fills `screen`, the last size and corner stay, unless that corner is on another one.
    pub fn keep_window(&mut self, at: Option<(i32, i32)>, size: Point, maximized: bool, screen: Option<Monitor>) {
        let s = &mut self.settings;
        let (place, window) = match (maximized, screen) {
            (false, _) => (at, Some(size)),
            (true, Some(m)) if !s.place.is_some_and(|p| reachable(p, size.0 * m.scale, std::slice::from_ref(&m))) => {
                let inside = 40.0 * m.scale;
                (Some(((m.origin.0 + inside) as i32, (m.origin.1 + inside) as i32)), s.window)
            }
            _ => (s.place, s.window),
        };
        if (s.place, s.window, s.maximized) != (place, window, maximized) {
            (s.place, s.window, s.maximized) = (place, window, maximized);
            self.view_unsaved.get_or_insert_with(Instant::now);
        }
    }
    /// Clears what was remembered from the log and which page and map were open, then reads the current log again.
    pub fn forget(&mut self) {
        self.follow = None;
        self.tracker.forget();
        (self.settings.page, self.settings.map, self.log_unsaved) = (None, None, None);
        (self.recentre, self.frame_map) = (true, true);
        // Twice, so that the last good copy does not have it either.
        for _ in 0..2 {
            self.touch();
            self.save();
        }
        self.writer.flush(); // or a save that is still waiting would bring the file back
        let gone = store::remove(&self.log_file);
        self.start_log();
        if let Err(e) = gone {
            self.say = (format!("What the log said could not be deleted: {e}"), true);
        }
    }

    // ---- the game's log ----
    pub fn start_log(&mut self) {
        self.follow = None;
        self.log_run += 1;
        self.tracker.live = false;
        self.log_path = self.settings.log.clone().filter(|p| p.is_file()).or_else(|| find_log(&self.home));
        let Some(path) = self.log_path.clone() else {
            let known = if self.tracker.me.is_some() { " This is your character as the app last saw it." } else { "" };
            self.say = (format!("The game's log was not found.{known} Choose Client.txt in the logs folder of Path of Exile 2."), true);
            return;
        };
        self.say = ("Reading your game log…".into(), false);
        let (p, run) = (self.post.clone(), self.log_run);
        self.follow = Some(follow_log(path, self.tracker.log.mark.clone(), Duration::from_millis(150), move |u| p.send(Msg::Log(run, u))));
    }
    pub fn choose_log(&mut self) {
        let start = self.log_path.as_deref().and_then(Path::parent).unwrap_or(&self.home).to_owned();
        self.ask(rfd::AsyncFileDialog::new().set_title("Choose Client.txt").add_filter("Game log", &["txt"]).set_directory(start), Msg::LogFile);
    }
    pub fn choose_build_file(&mut self) {
        self.ask(rfd::AsyncFileDialog::new().set_title("Open a saved build").add_filter("Path of Building", &["xml", "txt"]), Msg::BuildFile);
    }
    /// Opens the system's file dialog without holding up either window.
    fn ask(&self, dialog: rfd::AsyncFileDialog, msg: fn(PathBuf) -> Msg) {
        self.answer(dialog.pick_file(), msg);
    }
    fn answer(&self, file: impl Future<Output = Option<rfd::FileHandle>> + Send + 'static, msg: fn(PathBuf) -> Msg) {
        let post = self.post.clone();
        dialog::answer(file, move |f| post.send(f.map_or(Msg::NoDialog, msg)));
    }

    /// Handles everything that has arrived. Both windows call this before they draw.
    pub fn pump(&mut self) {
        // A step that changes while the app catches up with the log is not news.
        let mut quiet = false;
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Log(run, u) if run == self.log_run => {
                    quiet |= !self.tracker.live;
                    self.log_update(u);
                    quiet |= !self.tracker.live;
                }
                Msg::Log(..) => {}
                Msg::Saves(list) => {
                    // Newest first, and the tracker keeps only the newest of each class.
                    for i in list.into_iter().rev() {
                        if self.tracker.import(i) {
                            self.touch();
                        }
                    }
                }
                Msg::Key(Some(s)) => {
                    self.keys_watched = true;
                    self.ask_key &= s != Signal::TreeKey;
                    self.panel.signal(s);
                    match s {
                        Signal::Copy if !self.settings.no_compare => self.compare(None),
                        Signal::Escape => self.compared_until = None,
                        // Only while the overlay shows the item, so that a stray press later on opens nothing.
                        Signal::Similar if self.compared_until.is_some() && !self.hidden => self.see_similar(),
                        _ => {}
                    }
                }
                Msg::Compared(r) => {
                    self.compared_until = r.is_some().then(|| Instant::now() + COMPARED_FOR);
                    if r.is_some() {
                        self.note.clear();
                        self.compared = r.map(|r| *r);
                        self.work_out_damage();
                    }
                }
                Msg::Damage(id, d) => {
                    if id == self.asked {
                        // The first line is always about damage.
                        if let (Damage::Known(all), Some(r)) = (&d, &mut self.compared) {
                            r.with_damage(all.first().and_then(|e| e.good));
                        }
                        self.damage = Some(d);
                        // It came later, so there should still be time to read it.
                        self.compared_until = self.compared_until.map(|_| Instant::now() + COMPARED_FOR);
                    }
                }
                Msg::Key(None) => {
                    self.keys_watched = false;
                    self.note = "The tree key cannot be watched here, so the box shows for 10 seconds after each point. Alt+Shift+T shows it again.".into();
                }
                Msg::Shortcut(s) => self.shortcut(s),
                Msg::LogFile(p) => {
                    // Another log can be from another computer or account, so nothing is carried over to it.
                    if self.tracker.log.mark.as_ref().is_some_and(|m| !m.is_for(&p)) {
                        self.tracker.forget();
                        self.frame_map = true;
                    }
                    self.settings.log = Some(p);
                    self.touch();
                    self.start_log();
                }
                Msg::BuildFile(p) => {
                    let text = fs::read_to_string(&p).map_err(|e| e.to_string());
                    self.add_text(text, &Default::default(), None);
                }
                Msg::PlannerFolder(d) => {
                    if let Some(d) = planner::chosen(&d) {
                        self.settings.planner = Some(d.clone());
                        self.write_plan(&d);
                    } else {
                        self.planning = ("That is not the game's folder. Choose Path of Exile 2 in My Games, inside your Documents.".into(), true);
                    }
                }
                Msg::NoDialog => self.say = (dialog::NONE.into(), true),
                Msg::Fetched(code, named, url) => self.add_text(code, &named, Some(url)),
                Msg::Popular(p) => {
                    if self.tracker.credit(&p.builds) {
                        self.touch();
                    }
                    self.popular = p;
                }
                Msg::Unsaved(e) => self.say = (e, true),
                Msg::Update(status, key) => (self.updates.status, self.updates.has_key) = (status, key),
                Msg::Notes(got) => self.notes.got(got),
            }
        }
        if self.box_until.is_some_and(|t| t <= Instant::now()) {
            self.box_until = None;
            self.panel.open = false;
        }
        let character = self.character().to_owned();
        self.worn.name(&character);
        if self.compared_until.is_some_and(|t| t <= Instant::now()) {
            self.compared_until = None;
        }
        let title = self.tracker.steps.first().filter(|_| self.tracker.me.is_some()).map(|s| s.title.clone()).unwrap_or_default();
        if title != self.last_title {
            if !quiet && (!self.last_title.is_empty() || self.tracker.live) {
                self.glow_from = Some(Instant::now());
            }
            self.last_title = title;
        }
        self.save();
    }
    fn log_update(&mut self, u: LogUpdate) {
        match u {
            LogUpdate::Read(r) => {
                let news = self.tracker.read(r);
                self.log_unsaved.get_or_insert_with(Instant::now);
                if news.zone {
                    self.panel.signal(Signal::Zone);
                }
                if let Some(id) = news.took {
                    self.took(id);
                    self.recentre = true;
                }
                self.touch();
                self.say_where();
            }
            LogUpdate::Live => {
                let build = self.tracker.build().id.clone();
                self.tracker.live = true;
                self.tracker.refresh();
                let switched = self.tracker.build().id != build;
                self.unsaved |= switched;
                self.recentre |= std::mem::take(&mut self.frame_map) || switched;
                self.say_where();
                // What was caught up on is saved at once.
                if self.log_unsaved.is_some() {
                    self.save_log();
                }
            }
            LogUpdate::Lost(e) => self.say = (format!("The game's log could not be read: {e}"), true),
        }
    }
    fn say_where(&mut self) {
        if self.tracker.live {
            self.say = (
                match &self.tracker.log.area {
                    Some(a) => format!("Live in {}", a.name.as_ref().unwrap_or(&a.id)),
                    None => "Live, waiting for the game".into(),
                },
                false,
            );
        }
    }

    // ---- builds and characters ----
    /// Adds a build from a link, an export code or the text of a saved build file.
    /// `named` is what the person typed for its name and its author, both of which may be empty.
    pub fn add_build(&mut self, text: &str, named: [String; 2]) {
        let text = text.trim().to_owned();
        if !text.starts_with("http") {
            return self.add_text(Ok(text), &named, None);
        }
        self.adding = ("Getting the build…".into(), false);
        let post = self.post.clone();
        thread::spawn(move || post.send(Msg::Fetched(sources::code(&text, &net::get), named, text)));
    }
    fn add_text(&mut self, text: pob::Result<String>, [name, author]: &[String; 2], url: Option<String>) {
        let made = text.and_then(|t| pob::to_xml(&t)).and_then(|x| pob::read_export(&x)).and_then(|e| Build::from_export(e, self.tracker.data));
        match made {
            Ok(mut b) => {
                if !name.trim().is_empty() {
                    b.name = name.trim().chars().take(60).collect();
                }
                b.url = url;
                b.credit = Credit::typed(author);
                b.id = format!("own-{}", SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis());
                self.adding = (format!("Added {}. You are following it now.", b.name), false);
                self.added = true;
                self.follow_build(b);
            }
            Err(e) => self.adding = (e, true),
        }
    }
    /// Keeps a build and follows it.
    pub fn follow_build(&mut self, b: Build) {
        self.say = (format!("Now following {}.", b.name), false);
        self.tracker.add(b);
        self.recentre = true;
        self.touch();
    }
    /// Puts the followed build in the folder of the game's own Build Planner, or asks for that folder.
    pub fn show_in_game(&mut self) {
        match self.planner_folder() {
            Some(d) => self.write_plan(&d),
            None => {
                self.planning = ("The game's folder was not found. Choose Path of Exile 2 in My Games, inside your Documents.".into(), true);
                self.answer(rfd::AsyncFileDialog::new().set_title("Choose Documents, My Games, Path of Exile 2").set_directory(&self.home).pick_folder(), Msg::PlannerFolder);
            }
        }
    }
    fn planner_folder(&self) -> Option<PathBuf> {
        self.settings.planner.clone().filter(|d| d.parent().is_some_and(Path::is_dir)).or_else(|| planner::folder(&self.documents, self.log_path.as_deref()))
    }
    fn write_plan(&mut self, folder: &Path) {
        let b = self.tracker.build();
        self.planning = match planner::write(folder, &planner::plan(b, self.tracker.data)) {
            Ok(()) => {
                let text = format!("Done. In the game, open your passive tree, click the Build Planner icon in the top left corner and choose \"{}\".", b.name);
                self.settings.planned = Some(b.id.clone());
                // Leave no older build behind in another copy of the game.
                if let Some(old) = self.settings.planned_in.replace(folder.to_owned()).filter(|old| old != folder) {
                    let _ = planner::remove(&old);
                }
                self.touch();
                (text, false)
            }
            Err(e) => (format!("The build could not be put in the game: {e}."), true),
        };
    }
    pub fn take_out_of_game(&mut self) {
        self.planning = match self.settings.planned_in.as_deref().map_or(Ok(()), planner::remove) {
            Ok(()) => {
                (self.settings.planned, self.settings.planned_in) = (None, None);
                self.touch();
                ("Taken out of the game.".into(), false)
            }
            Err(e) => (format!("The build could not be taken out: {e}."), true),
        };
    }
    /// Shows the saved list from the build sites, then checks the sites for new builds.
    /// `now` checks even when that was done a moment ago.
    pub fn find_builds(&mut self, now: bool) {
        if self.popular.busy {
            return;
        }
        self.popular.busy = true;
        let (file, post, data) = (self.file.with_file_name("popular.json"), self.post.clone(), self.tracker.data);
        thread::spawn(move || {
            let mut found: Found = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let from = Sources::default();
            // Before the first look at it, because the sites may not be reached.
            from.leave_out(&mut found);
            let show = |found: &Found, busy, wrong| {
                let (builds, skipped) = sources::builds(found, data);
                post.send(Msg::Popular(Popular { builds, skipped, at: found.at, busy, wrong }));
            };
            let check = now || seconds().saturating_sub(found.at) > RECENT;
            show(&found, check, vec![]);
            if check {
                let (new, wrong) = sources::refresh(&from, &found, seconds(), &net::get);
                if let Some(new) = new {
                    found = new;
                    // Without a saved copy the next start only has to load them again.
                    let _ = serde_json::to_vec(&found).map(|b| fs::write(&file, b));
                }
                show(&found, false, wrong);
            }
        });
    }
    /// Uses a pasted code as the person's own character.
    pub fn import_character(&mut self, text: &str) {
        self.say = match pob::to_xml(text).and_then(|x| pob::read_import(&x, stamp(SystemTime::now()), None)) {
            Ok(mut i) => {
                i.origin = Some(Origin::Code(text.trim().to_owned()));
                let t = format!("Imported your level {} {} with {} passives.", i.level, i.class, i.have.len());
                self.tracker.import(i);
                self.recentre = true;
                self.touch();
                (t, false)
            }
            Err(e) => (e, true),
        };
    }
    pub fn done(&mut self, key: &str) {
        self.tracker.tick(key, Some(true));
        self.undo = Some(key.to_owned());
        self.touch();
    }

    // ---- items ----
    /// Compares an item with what the character wears. Without a text it is the one the game is copying right now.
    /// All of it happens away from the windows, and text that is not an item is dropped at once.
    pub fn compare(&self, text: Option<String>) {
        let (post, items) = (self.post.clone(), self.tracker.build().items.clone());
        let worn: BTreeMap<String, Gear> = self.wears().into_iter().map(|(k, g)| (k.to_owned(), g.clone())).collect();
        let level = self.tracker.me.as_ref().map(|m| m.level);
        thread::spawn(move || {
            let text = text.or_else(|| {
                thread::sleep(COPYING);
                platform::clipboard()
            });
            let Some(g) = text.and_then(|t| Gear::copied(&t)) else { return };
            post.send(Msg::Compared(gear::compare(g, &items, &worn.iter().map(|(k, g)| (k.as_str(), g)).collect(), level).map(Box::new)));
        });
    }
    /// Has the damage of the compared item worked out, in another process.
    fn work_out_damage(&mut self) {
        self.asked += 1;
        self.damage = None;
        let Some(r) = &self.compared else { return };
        if !matches!(r.verdict, Verdict::Swap | Verdict::Keep | Verdict::Same | Verdict::Unknown) {
            return;
        }
        let saved = self.tracker.saved.imports.get(&self.tracker.build().class);
        let Some((i, origin)) = saved.and_then(|i| Some((i, i.origin.clone()?))) else {
            self.damage = Some(Damage::Unknown("To see what an item does to your damage, save your character in Path of Building.".into()));
            return;
        };
        let who = Who { origin, at: i.at.clone(), worn: self.worn.newer(self.character(), Some((&i.at, &i.gear))) };
        let q = Question { id: self.asked, who, slot: r.slot.clone(), item: r.gear.text.clone() };
        self.damage = Some(Damage::Working);
        self.asker.ask(q, self.exe.clone(), &self.post);
    }
    /// Everything known about what the character wears, by slot.
    pub fn wears(&self) -> BTreeMap<&str, &Gear> {
        let saved = self.tracker.saved.imports.get(&self.tracker.build().class);
        self.worn.of(self.character(), saved.map(|i| (&i.at, &i.gear)))
    }
    /// Where the gear in a slot comes from and how old that is. Without a slot, the character saved in Path of Building.
    pub fn source(&self, slot: Option<&str>) -> Option<String> {
        let saved = self.tracker.saved.imports.get(&self.tracker.build().class);
        let copied = slot.and_then(|slot| self.worn.copied_at(self.character(), slot, saved.map(|i| (&i.at, &i.gear))));
        let (from, at) = match (copied, saved) {
            (Some(at), _) => ("Copied", at),
            (_, Some(i)) if slot.is_none_or(|slot| i.gear.contains_key(slot)) => ("From Path of Building,", &i.at),
            _ => return None,
        };
        Some(format!("{from} {}", gear::ago(minutes_since(at)?)))
    }
    /// The character's name, or nothing while the log has not given one.
    fn character(&self) -> &str {
        self.tracker.me.as_ref().map(|m| m.name.as_str()).filter(|n| *n != IMPORTED).unwrap_or("")
    }
    /// Remembers that the copied item is worn in this slot.
    pub fn wear(&mut self, slot: &str) {
        let Some(r) = &mut self.compared else { return };
        let g = r.gear.clone();
        (r.verdict, r.slot) = (Verdict::Wearing, slot.to_owned());
        self.damage = None;
        self.asked += 1;
        r.notes.clear();
        self.note = format!("Remembered: you wear {} ({}).", g.name, gear::slot_name(slot));
        let character = self.character().to_owned();
        self.worn.wear(&character, slot, stamp(SystemTime::now()), g);
        self.touch();
    }

    // ---- overlay ----
    pub fn set_overlay(&mut self, on: bool) {
        self.settings.overlay = on;
        self.keys_run.fetch_add(1, Ordering::Relaxed); // stops the watcher that is running
        if on {
            self.watch_keys();
            self.note = if self.settings.placement.scale.is_some() { String::new() } else { "Press Alt+Shift+K with the passive tree open to set up the box.".into() };
        }
        self.touch();
    }
    pub fn tree_key(&self) -> u8 {
        self.settings.tree_key.unwrap_or(b'P')
    }
    pub fn choose_tree_key(&mut self, key: u8) {
        self.settings.tree_key = Some(key);
        if std::mem::take(&mut self.ask_key) {
            self.note.clear();
        }
        if self.settings.overlay {
            self.watch_keys();
        }
        self.touch();
    }
    pub fn watch_keys(&mut self) {
        let mine = self.keys_run.fetch_add(1, Ordering::Relaxed) + 1;
        let (run, post) = (self.keys_run.clone(), self.post.clone());
        platform::watch_keys(self.tree_key(), self.worth_key(), move |s| {
            let current = run.load(Ordering::Relaxed) == mine;
            if current {
                post.send(Msg::Key(s));
            }
            current
        });
    }
    pub fn monitor(&self) -> Option<&Monitor> {
        self.settings.monitor.as_ref().and_then(|n| self.monitors.iter().find(|m| m.name == *n)).or(self.monitors.first())
    }
    /// Where the pointer is on the overlay, in points.
    fn pointer(&self) -> Option<Point> {
        let (p, (at, scale)) = (platform::pointer()?, self.overlay_at?);
        // The system's points do not grow with the text size.
        let k = if platform::POINTER_IN_POINTS { scale / self.settings.zoom.unwrap_or(1.0) } else { 1.0 };
        Some(((p.0 * k - at.0) / scale, (p.1 * k - at.1) / scale))
    }
    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }
    fn took(&mut self, id: u32) {
        // A point can only be spent with the tree open, so its key was missed.
        self.ask_key |= self.keys_watched && !self.panel.open && self.settings.tree_key.is_none();
        self.panel.signal(Signal::Spent);
        let (now, data) = (self.now(), self.tracker.data);
        if let Some(p) = self.pointer() {
            self.settings.placement.took(data, id, p, now);
        }
        if !self.keys_watched {
            self.box_until = Some(Instant::now() + Duration::from_secs(10));
        }
        if self.settings.placement.scale.is_some() {
            self.note.clear();
            if self.ask_key {
                self.note = format!("Does {} open your passive tree? If not, choose your key in the guide, under Settings. Then the box shows by itself.", platform::key_name(self.tree_key()));
            }
        }
    }
    pub fn node_label(&self, id: u32) -> String {
        match self.tracker.data.node(id) {
            Some(n) if n.kind == NodeKind::Start => format!("the {} start", self.tracker.build().start_class(self.tracker.data)),
            Some(n) => n.name.clone(),
            None => String::new(),
        }
    }

    pub fn shortcut(&mut self, s: Shortcut) {
        match s {
            Shortcut::Guide => self.raise = true,
            Shortcut::Hide => self.hidden = !self.hidden,
            Shortcut::MoveCard => {
                self.settings.card_place = (self.settings.card_place + 1) % 4;
                self.touch();
            }
            Shortcut::Done => match self.tracker.steps.first().and_then(|s| s.tick.clone()) {
                Some(k) => self.done(&k),
                None => self.note = "This step finishes by itself when the game log shows it.".into(),
            },
            Shortcut::CopyName => {
                if let Some(id) = self.tracker.next_path.first() {
                    let name = self.node_label(*id);
                    self.post.ctx.copy_text(name.clone());
                    self.note = format!("Copied \"{name}\". Paste it into the tree search in game.");
                }
            }
            Shortcut::ToggleBox => {
                self.panel.signal(Signal::Toggle);
                if self.panel.open && !self.settings.placement.known() {
                    self.note = "Point at your last node and press Alt+Shift+A.".into();
                }
            }
            Shortcut::Wear => match self.compared.as_ref().and_then(|r| r.wear_in().map(str::to_owned)) {
                Some(slot) => {
                    self.wear(&slot);
                    self.compared_until = None;
                }
                None => self.note = "Point at an item and press Ctrl+C first.".into(),
            },
            Shortcut::LineUp => self.line_up(),
            Shortcut::SetUp => self.set_up_step(),
        }
    }
    fn line_up(&mut self) {
        if self.settings.placement.scale.is_none() {
            return self.set_up_step();
        }
        let (Some(id), Some(p)) = (self.tracker.last_taken(), self.pointer()) else {
            self.note = "No allocated node is known yet.".into();
            return;
        };
        self.settings.placement.line_up(id, p, self.now());
        self.panel.open = true;
        self.note = format!("Lined up on {}.", self.node_label(id));
    }
    /// Asks for two nodes the character owns, far enough apart to measure the tree's size.
    fn set_up_step(&mut self) {
        let Some(p) = self.pointer() else {
            self.note = "The pointer's position cannot be read on this desktop, so the box is not available.".into();
            return;
        };
        self.note.clear();
        match self.set_up.take() {
            None => {
                let t = &self.tracker;
                let dist = |a: u32, b: u32| {
                    let (a, b) = (t.data.node(a).unwrap(), t.data.node(b).unwrap());
                    (a.x - b.x).hypot(a.y - b.y)
                };
                let named: Vec<u32> = t.me.iter().flat_map(|m| m.have.iter().copied()).chain([t.build().start(t.data)]).filter(|i| t.data.node(*i).is_some_and(|n| n.kind != NodeKind::Small)).collect();
                let last = t.last_taken();
                let first = named.iter().copied().min_by(|a, b| last.map_or(0.0, |l| dist(*a, l)).total_cmp(&last.map_or(0.0, |l| dist(*b, l))));
                let second = first.and_then(|a| named.iter().copied().filter(|b| dist(a, *b) > 500.0).min_by(|x, y| dist(a, *x).total_cmp(&dist(a, *y))));
                match (first, second) {
                    (Some(a), Some(b)) => self.set_up = Some(SetUp { nodes: [a, b], first: None }),
                    _ => self.note = "You need two named nodes first.".into(),
                }
            }
            Some(SetUp { nodes, first: None }) => self.set_up = Some(SetUp { nodes, first: Some(p) }),
            Some(SetUp { nodes, first: Some(a) }) => {
                let (now, data) = (self.now(), self.tracker.data);
                if self.settings.placement.calibrate(data, (nodes[0], a), (nodes[1], p), now) {
                    self.panel.open = true;
                    self.note = "The box is set up. It shows while the passive tree is open.".into();
                    self.touch();
                } else {
                    self.note = "Those two points did not match the tree. Press Alt+Shift+K to try again.".into();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(x: f32, y: f32, scale: f32) -> Monitor {
        Monitor { name: String::new(), origin: (x, y), size: (1920.0, 1080.0), scale }
    }

    #[test]
    fn a_window_comes_back_only_where_it_can_be_reached() {
        let two = [screen(0.0, 0.0, 1.0), screen(-1920.0, 200.0, 1.0)];
        let ok = |x, y, m: &[Monitor]| reachable((x, y), 800.0, m);
        assert!(ok(100, 100, &two) && ok(-1500, 300, &two));
        assert!(ok(-8, -8, &two[..1]), "against the corner on Windows");
        assert!(ok(-600, 300, &two[..1]), "partly outside");
        assert!(!ok(-1500, 300, &two[..1]), "that screen is gone");
        assert!(!ok(-750, 300, &two[..1]) && !ok(1880, 300, &two[..1]), "too little to grab");
        assert!(!ok(100, 1070, &two[..1]) && !ok(100, -200, &two[..1]), "the title bar is outside");
        assert!(!ok(0, 0, &[]));
    }
}
