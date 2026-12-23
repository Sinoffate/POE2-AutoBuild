//! The Patch notes page: what each version of the app changed, and Grinding Gear Games' posts about the game.
//! Both lists are kept in a file of their own, so the page also works offline.

use crate::net::{self, Failed};
use crate::state::{Msg, Post as Send, State};
use crate::theme::{BAD, INK, NEXT, PANEL, dim, head};
use crate::update::{self, Ask, EVERY};
use autobuild_core::notes::{self, FORUM, NEWS, Post, RELEASES, Release};
use autobuild_core::update::version;
use chrono::{DateTime, Local, Utc};
use eframe::egui::{self, Frame, Label, RichText, Sense, Ui, UiBuilder};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread;

/// Opening the app again within this many seconds shows the saved news without asking Steam again.
const RECENT: u64 = 10 * 60;
/// How many versions and posts show before asking for the rest.
const FIRST: [usize; 2] = [5, 12];

/// What came back, from one of the two places.
pub enum Got {
    App(Result<Vec<Release>, String>),
    News(Result<Vec<Post>, String>),
}

/// The app's versions, from GitHub.
pub fn releases(key: Option<&str>) -> Result<Vec<Release>, String> {
    let ask = |key| net::github(RELEASES, key, "application/vnd.github+json", 8 << 20);
    let json = ask(key).or_else(|e| match e {
        // GitHub refuses an expired key even when the releases are public and need none.
        Failed::Status(401) if key.is_some() => ask(None),
        e => Err(e),
    });
    let json = json.map_err(|e| match e {
        Failed::Status(401 | 404) => "The app's releases are private, so its newest notes need a working update key.".into(),
        e => e.say("GitHub"),
    })?;
    notes::releases(&String::from_utf8_lossy(&json))
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// The version whose notes the person has had a chance to read.
    seen: Option<String>,
    releases: Vec<Release>,
    news: Vec<Post>,
    /// When the news was loaded, in seconds since 1970.
    news_at: i64,
}

pub struct Notes {
    /// The app was updated since the page was last open.
    pub new: bool,
    kept: Kept,
    ask: Sender<()>,
    /// To the thread that writes the file, so that drawing never waits for the disk.
    keep: Sender<Vec<u8>>,
    /// Whether an answer is still to come, and what went wrong last time: for the app, then for the game.
    busy: [bool; 2],
    wrong: [Option<String>; 2],
    all: [bool; 2],
    only_patches: bool,
}
impl Notes {
    /// `used` is whether the app has been opened on this computer before.
    pub fn start(dir: &Path, used: bool, post: Send) -> Self {
        let file = dir.join("notes.json");
        let mut kept: Kept = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let new = match &kept.seen {
            Some(v) => v != update::version(),
            None => used,
        };
        if !new {
            kept.seen = Some(update::version().into());
        }
        let recent = !kept.news.is_empty() && Utc::now().timestamp().abs_diff(kept.news_at) < RECENT;
        let (ask, asked) = channel();
        thread::spawn(move || {
            let mut wait = recent;
            loop {
                if !std::mem::take(&mut wait) {
                    post.send(Msg::Notes(Got::News(net::get(NEWS, 4 << 20).and_then(|j| notes::news(&j)))));
                }
                if asked.recv_timeout(EVERY) == Err(RecvTimeoutError::Disconnected) {
                    return;
                }
            }
        });
        let (keep, kept_now) = channel::<Vec<u8>>();
        thread::spawn(move || {
            let tmp = file.with_extension("tmp");
            for b in kept_now {
                // Without a saved copy the lists only have to be loaded again, so a failure is not worth a message.
                let _ = fs::write(&tmp, b).and_then(|()| fs::rename(&tmp, &file));
            }
        });
        let notes = Notes { new, kept, ask, keep, busy: [true, !recent], wrong: [None, None], all: [false; 2], only_patches: false };
        if !new {
            notes.save();
        }
        notes
    }
    /// Takes in an answer. A failed one leaves the saved list as it is.
    pub fn got(&mut self, got: Got) {
        let (i, wrong) = match got {
            Got::App(r) => (0, r.map(|l| self.kept.releases = l).err()),
            Got::News(r) => {
                let wrong = r.map(|l| (self.kept.news, self.kept.news_at) = (l, Utc::now().timestamp())).err();
                (1, wrong)
            }
        };
        self.busy[i] = false;
        if wrong.is_none() {
            self.save();
        }
        self.wrong[i] = wrong;
    }
    fn save(&self) {
        if let Ok(b) = serde_json::to_vec(&self.kept) {
            let _ = self.keep.send(b);
        }
    }
    fn seen(&mut self) {
        if std::mem::take(&mut self.new) {
            self.kept.seen = Some(update::version().into());
            self.save();
        }
    }
}

/// Draws the page. Returns whether the person wants to go to the Updates page.
pub fn page(ui: &mut Ui, s: &mut State) -> bool {
    s.notes.seen();
    ui.label(head("Patch notes", 24.0));
    ui.horizontal_wrapped(|ui| {
        let n = &mut s.notes;
        let busy = n.busy.contains(&true);
        if ui.add_enabled(!busy, egui::Button::new("Check now")).clicked() {
            n.busy = [true; 2];
            let _ = n.ask.send(());
            s.updates.ask(Ask::Check);
        }
        ui.label(dim(if busy { "Checking…" } else { "The app checks when it opens and every four hours." }));
    });
    ui.add_space(6.0);
    let mut updates = false;
    if ui.available_width() > 700.0 {
        ui.columns(2, |c| {
            // On their own, columns stretch text and buttons to the full width.
            updates = c[0].vertical(|ui| app(ui, &mut s.notes)).inner;
            c[1].vertical(|ui| game(ui, &mut s.notes));
        });
    } else {
        updates = app(ui, &mut s.notes);
        ui.add_space(14.0);
        game(ui, &mut s.notes);
    }
    updates
}

fn day(t: DateTime<Utc>) -> String {
    t.with_timezone(&Local).format("%B %-d, %Y").to_string()
}
fn problem(ui: &mut Ui, wrong: &Option<String>, empty: bool) {
    if let Some(w) = wrong {
        ui.label(RichText::new(w).small().color(if empty { BAD } else { crate::theme::DIM }));
    }
}

fn app(ui: &mut Ui, n: &mut Notes) -> bool {
    ui.label(head("This app", 20.0));
    let list = &n.kept.releases;
    problem(ui, &n.wrong[0], list.is_empty());
    let updates = n.wrong[0].as_ref().is_some_and(|w| w.contains("update key")) && ui.button("Add an update key").clicked();
    let mine = version(update::version());
    let show = if n.all[0] { list.len() } else { FIRST[0] };
    for r in list.iter().take(show) {
        let v = version(&r.version);
        Frame::new().fill(PANEL).corner_radius(8).inner_margin(14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(head(format!("Version {}", r.version), 17.0));
                if v == mine {
                    ui.label(RichText::new("You have this one").small().color(NEXT));
                } else if v > mine {
                    ui.label(dim("Newer than yours").small());
                }
            });
            if let Ok(t) = DateTime::parse_from_rfc3339(&r.date) {
                ui.label(dim(day(t.to_utc())).small());
            }
            for c in &r.changes {
                ui.horizontal_top(|ui| {
                    ui.label(dim("•"));
                    ui.add(Label::new(c).wrap());
                });
            }
        });
    }
    if list.len() > show {
        n.all[0] = ui.button("Show older versions").clicked();
    }
    updates
}

fn game(ui: &mut Ui, n: &mut Notes) {
    ui.label(head("Path of Exile 2", 20.0));
    ui.label("Posts by Grinding Gear Games on Steam. Click one to read it in your browser. Not every patch is posted there, and hotfixes often are not.");
    if ui.button("Open the official patch notes").on_hover_text(FORUM).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(FORUM));
    }
    ui.checkbox(&mut n.only_patches, "Only patch notes");
    problem(ui, &n.wrong[1], n.kept.news.is_empty());
    let list: Vec<&Post> = n.kept.news.iter().filter(|p| p.patch || !n.only_patches).collect();
    let show = if n.all[1] { list.len() } else { FIRST[1] };
    for p in list.iter().take(show) {
        post(ui, p);
    }
    if list.is_empty() && !n.kept.news.is_empty() {
        ui.label("None of the saved posts are patch notes.");
    }
    if list.len() > show {
        n.all[1] = ui.button("Show older posts").clicked();
    }
    if let Some(t) = DateTime::from_timestamp(n.kept.news_at, 0).filter(|_| !n.kept.news.is_empty()) {
        let t = t.with_timezone(&Local).format("%b %-d, %-I:%M %p");
        ui.label(dim(format!("This is a copy of Steam's list, kept on your computer since {t}. Only titles, dates and links are kept.")).small());
    }
}
/// One post. All of it can be clicked.
fn post(ui: &mut Ui, p: &Post) {
    let r = ui.scope_builder(UiBuilder::new().id_salt((&p.title, p.at)).sense(Sense::click()), |ui| {
        let fill = if ui.response().hovered() { crate::theme::RAISED } else { PANEL };
        Frame::new().fill(fill).corner_radius(6).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add(Label::new(RichText::new(&p.title).color(INK)).wrap().selectable(false));
            ui.horizontal(|ui| {
                ui.add(Label::new(dim(DateTime::from_timestamp(p.at, 0).map(day).unwrap_or_default()).small()).selectable(false));
                if p.patch {
                    ui.add(Label::new(RichText::new("Patch notes").small().color(NEXT)).selectable(false));
                }
            });
        });
    });
    let r = r.response.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, &p.title));
    if r.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(&p.url));
    }
}
