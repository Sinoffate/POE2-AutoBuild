//! The one state that the guide window and the overlay share. Everything that arrives from another thread lands here.

mod backup;
mod builds;
mod files;
mod friends;
mod host;
mod improve;
mod items;
mod log;
mod loot;
mod overlay;
mod own_notes;
mod party;
mod passives;
mod report;
mod router;
mod share;
mod window;

pub use builds::Popular;
pub use files::{Settings, folders, saved_window};
#[cfg(test)]
pub use host::made_up_host;
pub use host::{Gateway, Hosted, PORT};
pub use improve::Going;
pub use loot::LOAD;
pub use overlay::Shortcut;
pub use party::{Act, Linked, Linkup, Now, Reach, hidden};
#[cfg(test)]
pub use party::{Place, made_up};
pub use report::{forget_crash, note_crash, note_crashes};
pub use router::says as router_says;
pub use window::{Monitor, reachable};

use crate::damage::{Damage, Told, improve::News};
use crate::dialog;
use crate::guide::copied::Copied;
use crate::notes::{Got, Notes};
use crate::pictures::{self, Ready, Wanted};
use crate::prices;
use crate::time::stamp;
use crate::update::{Status, Updates};
use crate::with_game::WithGame;
use autobuild_core::data::NodeKind;
use autobuild_core::follow::{Follower, LogUpdate, documents, follow_saves};
use autobuild_core::gear::Report;
use autobuild_core::graphics::Graphics;
use autobuild_core::loot::Theirs;
use autobuild_core::overlay::{Side, Signal};
use autobuild_core::pob::{self, Import, Weapon};
use autobuild_core::share::Shared;
use autobuild_core::switch::Compared;
use autobuild_core::tracker::{Modes, Tracker};
use backup::Backups;
use builds::Builds;
use eframe::egui;
use files::Files;
use improve::Improve;
use items::Items;
use log::GameLog;
use loot::Loot;
use overlay::Overlay;
use own_notes::Own;
use passives::Passives;
use report::Reports;
use share::Sharing;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

pub const GUIDE: egui::ViewportId = egui::ViewportId::ROOT;
pub fn overlay_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("overlay")
}

pub enum Msg {
    /// From the game's log, and which reader it is from. An older one may still have messages on the way.
    Log(u64, LogUpdate),
    Saves(Vec<Import>),
    Key(Option<Signal>),
    /// The game was started or closed.
    Game(bool),
    /// The side of the screen where the pointer rests now, among the game's menus.
    Rests(Option<Side>),
    /// The pointer went away from the item that was copied.
    LeftItem,
    /// What was copied in the game is not an item that the app can read, and why.
    NoItem(&'static str),
    Shortcut(Shortcut),
    /// An item was copied in game, and this is how it compares.
    Compared(Option<Box<Report>>),
    /// It was copied from the inventory's own slot for what is worn, which is this one.
    Worn(Box<Report>, String),
    /// Something else was copied that is not worn.
    Copied(Box<Copied>),
    /// What that item changes about damage, and which question this answers.
    Damage(u64, Damage),
    /// How far the search for what to improve next is, and which one it was.
    Improve(u64, News),
    /// What a passive changes, and which question this answers.
    Passive(u64, Told),
    /// The person chose a file: the log, or a saved build.
    LogFile(PathBuf),
    BuildFile(PathBuf),
    PlannerFolder(PathBuf),
    FilterFolder(PathBuf),
    /// The loot filters that the player has.
    Filters(Vec<Theirs>),
    /// How bringing the saved one up to date went.
    FilterKept(loot::Update),
    /// Where the backup should go, or the one to load.
    SaveBackup(PathBuf),
    LoadBackup(PathBuf),
    /// Where the person wants the report.
    ReportFile(PathBuf),
    /// This system has no file dialog to show.
    NoDialog,
    Popular(Popular),
    /// Two builds side by side, and which they are.
    BuildsCompared(builds::Pair, Compared),
    /// The app's own file that could not be saved, and why.
    Unsaved(String),
    /// How updating is going.
    Update(Status),
    Notes(Got),
    Prices(prices::Got),
    /// How the party is now, and which connection it is from.
    Party(u64, Box<party_link::View>),
    /// The server of a party that the player hosts was started, or why not.
    Hosted(u64, Box<Result<poe2_autobuild_party::host::Host, poe2_autobuild_party::host::Problem>>),
    /// What the router says to letting friends in.
    Router(u64, router::Heard),
    /// The pictures of a build, and which ones were asked for.
    Pictures(Wanted, Box<Ready>),
    /// Whether the app opens with the game, and what went wrong with that.
    WithGame(bool, String),
    /// The player's own copy of a build with this id, as a code.
    Shared(String, Shared),
    /// The code behind a link the person added, the name and author they gave it, and the link.
    Fetched(pob::Result<String>, [String; 2], String),
}

/// Sends a message from any thread and wakes both windows.
#[derive(Clone)]
pub struct Post {
    tx: Sender<Msg>,
    ctx: egui::Context,
}
impl Post {
    #[cfg(test)]
    pub fn to(tx: Sender<Msg>) -> Self {
        Post { tx, ctx: egui::Context::default() }
    }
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

pub struct State {
    pub tracker: Tracker,
    pub settings: Settings,
    pub post: Post,
    rx: Receiver<Msg>,
    files: Files,
    /// The person's own folder, where the game and its log are looked for.
    home: PathBuf,
    pub log: GameLog,
    pub builds: Builds,
    pub items: Items,
    pub improve: Improve,
    passives: Passives,
    pub loot: Loot,
    pub overlay: Overlay,
    pub updates: Updates,
    pub with_game: WithGame,
    pub notes: Notes,
    /// The notes the player writes.
    pub own: Own,
    pub prices: prices::Shown,
    pub party: party::Linkup,
    pub report: Reports,
    pub backup: Backups,
    pub sharing: Sharing,
    /// What draws the app, read once at the start.
    pub graphics: Graphics,
    pub monitors: Vec<Monitor>,
    /// The build whose pictures are shown, or being unpacked.
    pictures: Option<Wanted>,
    _saves: Follower,
    /// What to tell the person: text, and whether it is a problem.
    pub say: (String, bool),
    /// The step that was ticked off last.
    pub undo: Option<String>,
    pub weapon: Option<Weapon>,
    /// Close the app and open it again.
    pub restart: bool,
    /// The new copy has started, so this one no longer writes the saved state.
    pub replaced: bool,
    /// The guide should come to the front.
    pub raise: bool,
    /// The map should move to the newest nodes.
    pub recentre: bool,
    /// The map should show the character's progress once the log is read, because there is no earlier view to keep.
    frame_map: bool,
}

impl State {
    pub fn new(ctx: &egui::Context) -> Self {
        let (dir, home) = folders();
        let documents = documents(&home, dirs::document_dir().filter(|_| std::env::var_os("AUTOBUILD_HOME").is_none()));
        let mut s = Self::open(ctx, dir.clone(), home, documents);
        s.with_game = WithGame::start(dir, s.post.clone());
        s.report.go_with_crashes();
        s
    }
    fn open(ctx: &egui::Context, dir: PathBuf, home: PathBuf, documents: Vec<PathBuf>) -> Self {
        let (tx, rx) = channel();
        let post = Post { tx, ctx: ctx.clone() };
        let (files, disk, log) = Files::open(&dir, post.clone());
        let frame_map = disk.settings.map.is_none();
        let p = post.clone();
        let saves = follow_saves(documents.clone(), stamp, Duration::from_secs(3), move |i| p.send(Msg::Saves(i)));
        let notes = Notes::start(&dir, files.state.exists(), post.clone());
        let report = Reports::new(&dir);
        let backup = Backups::new(&dir);
        let own = Own::open(&dir);
        let sharing = Sharing::open(&dir);
        let party = party::Linkup::open(&dir, &post);
        let updates = Updates::start(dir, post.clone());
        let mut s = State {
            tracker: Tracker::resume(disk.saved, log),
            settings: disk.settings,
            post,
            rx,
            files,
            home,
            log: GameLog::default(),
            builds: Builds::new(documents),
            items: Items::new(disk.worn),
            improve: Improve::default(),
            passives: Passives::default(),
            loot: Loot::default(),
            overlay: Overlay::default(),
            updates,
            with_game: WithGame::default(),
            notes,
            own,
            prices: prices::Shown::start(),
            party,
            report,
            backup,
            sharing,
            graphics: Graphics::default(),
            monitors: vec![],
            pictures: None,
            _saves: saves,
            say: Default::default(),
            undo: None,
            weapon: None,
            restart: false,
            replaced: false,
            raise: false,
            recentre: frame_map,
            frame_map,
        };
        s.tracker.keep_over_time(disk.over_time);
        s.tracker.set_modes(s.settings.modes);
        s.tracker.hide_names = s.settings.hide_names;
        s.tidy_exports();
        s.read_jewels();
        s.start_log();
        s.find_builds(false);
        if s.settings.overlay {
            s.set_overlay(true);
        } else if !cfg!(test) {
            s.watch_keys();
        }
        s
    }
    /// Opens the system's file dialog without holding up either window.
    fn ask(&self, dialog: rfd::AsyncFileDialog, msg: fn(PathBuf) -> Msg) {
        self.answer(dialog.pick_file(), msg);
    }
    fn answer(&self, file: impl Future<Output = Option<rfd::FileHandle>> + Send + 'static, msg: fn(PathBuf) -> Msg) {
        // Nobody closes a dialog that a test opens, and on Windows it can keep the test's program from ending.
        if cfg!(test) {
            return;
        }
        let post = self.post.clone();
        dialog::answer(file, move |f| post.send(f.map_or(Msg::NoDialog, msg)));
    }
    /// Handles everything that has arrived. Both windows call this before they draw.
    pub fn pump(&mut self) {
        // A step that changes while the app catches up with the log is not news.
        let mut quiet = false;
        let mut news = false;
        // The log says when the character levels up, and everything else that matters to the filter is saved.
        let mut heard = false;
        while let Ok(m) = self.rx.try_recv() {
            news |= !matches!(m, Msg::Party(..) | Msg::Hosted(..) | Msg::Router(..));
            match m {
                Msg::Log(run, u) if run == self.log.run => {
                    heard = true;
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
                Msg::Key(s) => self.key(s),
                Msg::Game(on) => self.game_runs(on),
                Msg::Rests(side) => self.overlay.used = side,
                Msg::LeftItem => self.items.left(),
                Msg::NoItem(why) => self.items.say(why),
                Msg::Compared(r) => self.show_comparison(r),
                Msg::Worn(r, slot) => self.show_worn(*r, &slot),
                Msg::Copied(c) => self.show_copied(*c),
                Msg::Damage(id, d) => {
                    if let Damage::Unknown(why) = &d {
                        self.report.add(why);
                    }
                    self.items.show_damage(id, d);
                }
                Msg::Improve(id, n) => {
                    self.check_improve();
                    self.improve.hear(id, n);
                }
                Msg::Passive(id, t) => self.passives.answered(id, t),
                Msg::Shortcut(s) => self.shortcut(s),
                Msg::LogFile(p) => self.log_chosen(p),
                Msg::BuildFile(p) => {
                    let text = fs::read_to_string(&p).map_err(|e| e.to_string());
                    self.add_text(text, &Default::default(), None);
                }
                Msg::PlannerFolder(d) => self.planner_chosen(&d),
                Msg::FilterFolder(d) => self.filter_folder_chosen(&d),
                Msg::Filters(f) => self.loot.found = Some(f),
                Msg::FilterKept(u) => self.filter_kept(u),
                Msg::WithGame(on, wrong) => {
                    if !wrong.is_empty() {
                        self.report.add(&wrong);
                    }
                    (self.with_game.on, self.with_game.wrong) = (on, wrong);
                }
                Msg::SaveBackup(f) => self.backup_to(&f),
                Msg::LoadBackup(f) => self.look_at_backup(&f),
                Msg::ReportFile(f) => self.report_file(&f),
                Msg::NoDialog => self.say = (dialog::NONE.into(), true),
                Msg::Fetched(code, named, url) => self.add_text(code, &named, Some(url)),
                Msg::Shared(id, s) => self.shared(id, s),
                Msg::Popular(p) => {
                    if self.tracker.credit(&p.builds) | self.tracker.add_flasks(&p.builds) | self.tracker.add_sets(&p.builds) {
                        self.touch();
                    }
                    p.wrong.iter().for_each(|w| self.report.add(w));
                    self.builds.popular = p;
                }
                Msg::BuildsCompared(pair, c) => self.builds_compared(pair, c),
                Msg::Unsaved(e) => self.say = (e, true),
                Msg::Update(status) => {
                    if let Status::Later(e) | Status::Failed(e) = &status {
                        self.report.add(e);
                    }
                    self.restart |= matches!(status, Status::Back(_));
                    self.updates.status = status;
                }
                Msg::Notes(got) => {
                    if let Got::App(Err(e)) | Got::News(Err(e)) = &got {
                        self.report.add(e);
                    }
                    self.notes.got(got);
                }
                Msg::Prices(got) => {
                    if let prices::Got::Now(Err(e)) = &got {
                        self.report.add(e);
                    }
                    self.prices.got(got);
                }
                Msg::Party(run, view) => {
                    heard = true; // what the others need can be new
                    self.party.show(run, *view, &self.post);
                }
                Msg::Router(id, heard) => self.party.router(id, heard),
                Msg::Hosted(id, went) => self.party.hosted(id, *went, &self.post),
                // After a quick change of build, the ones of the build before can arrive last.
                Msg::Pictures(w, p) => {
                    if self.pictures.as_ref() == Some(&w) {
                        pictures::show(&self.post.ctx, *p);
                    }
                }
            }
        }
        self.unpack_pictures();
        self.overlay.close_in_time();
        self.items.close_in_time();
        self.watch_near_while_shown();
        let character = self.character().to_owned();
        self.items.worn.name(&character);
        let title = self.tracker.steps.first().filter(|_| self.tracker.me.is_some()).map(|s| s.title.clone()).unwrap_or_default();
        self.overlay.step_is(title, !quiet, self.tracker.live);
        self.hear();
        self.party.watch(&self.post);
        self.tell_party(news || self.files.unsaved);
        self.keep_filter(heard || self.files.unsaved);
        self.save();
    }
    /// Unpacks the pictures of the build that is shown now, unless they are there already.
    fn unpack_pictures(&mut self) {
        let b = self.tracker.build();
        let class = self.tracker.me.as_ref().filter(|m| self.tracker.data.class(&m.class).is_some()).map_or(b.title(), |m| &m.class);
        let nodes = || b.route.keys().chain(&b.ascendancy_nodes);
        if self.pictures.as_ref().is_some_and(|w| w.class == class && nodes().eq(&w.nodes)) {
            return;
        }
        let w = Wanted { nodes: nodes().copied().collect(), class: class.to_owned() };
        self.pictures = Some(w.clone());
        let post = self.post.clone();
        thread::spawn(move || {
            let ready = Box::new(pictures::unpack(&w));
            post.send(Msg::Pictures(w, ready));
        });
    }
    /// Solo self-found and hardcore, as chosen in Settings.
    pub fn set_modes(&mut self, modes: Modes) {
        self.settings.modes = modes;
        self.tracker.set_modes(modes);
        if modes.solo && matches!(self.items.copied, Some(Copied::Stack(_))) {
            (self.items.copied, self.items.until) = (None, None); // or an empty card would stay in the game
        }
        self.touch();
    }
    /// Calls characters by their class on screen, or by their names again.
    pub fn hide_names(&mut self, on: bool) {
        (self.settings.hide_names, self.tracker.hide_names) = (on, on);
        self.touch();
    }
    pub fn done(&mut self, key: &str) {
        self.tracker.tick(key, Some(true));
        self.undo = Some(key.to_owned());
        self.touch();
    }
    pub fn node_label(&self, id: u32) -> String {
        match self.tracker.data.node(id) {
            Some(n) if n.kind == NodeKind::Start => format!("the {} start", self.tracker.build().start_class(self.tracker.data)),
            Some(n) => n.name.clone(),
            None => String::new(),
        }
    }
}

#[cfg(test)]
mod shown;
#[cfg(test)]
mod tests;
