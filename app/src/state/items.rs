//! Items copied in game: how they compare with what is worn, and what they change about damage.

use super::{Msg, State};
use crate::damage::{Asker, Counted, Damage, Question, Who};
use crate::platform;
use crate::time::{minutes_since, stamp};
use autobuild_core::gear::{self, Gear, Report, Verdict, Worn};
use autobuild_core::rotation::{Choice, Plan};
use autobuild_core::tracker::IMPORTED;
use autobuild_core::waystone::{Defences, Waystone, Whose};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

/// The game needs a moment to fill the clipboard after the keys are pressed.
const COPYING: Duration = Duration::from_millis(120);
/// How long the overlay shows a comparison.
const COMPARED_FOR: Duration = Duration::from_secs(20);

pub struct Items {
    /// The item that was copied last.
    pub compared: Option<Report>,
    /// The waystone that was copied, when that was the last thing.
    pub waystone: Option<Waystone>,
    /// Until when the overlay shows one of the two.
    pub until: Option<Instant>,
    /// What it does to damage and defences. Nothing when that is not worked out for this item.
    pub damage: Option<Damage>,
    /// What the last answer counted. It stays while a new one is worked out.
    pub counted: Option<Counted>,
    asker: Asker,
    /// The number of the last question to it.
    pub(super) asked: u64,
    /// Asked for at the start, because the answer changes once an update is in place.
    exe: Option<PathBuf>,
    /// What the person said they wear.
    pub worn: Worn,
}
impl Items {
    pub(super) fn new(worn: Worn) -> Self {
        Items { compared: None, waystone: None, until: None, damage: None, counted: None, asker: Asker::default(), asked: 0, exe: std::env::current_exe().ok(), worn }
    }
    pub(super) fn forget(&mut self) {
        self.worn = Worn::default();
        self.counted = None;
        (self.compared, self.waystone, self.until, self.damage) = (None, None, None, None);
        self.asked += 1; // so that an answer on its way is not shown
    }
    /// Takes the comparison off the overlay when its time is over.
    pub(super) fn close_in_time(&mut self) {
        if self.until.is_some_and(|t| t <= Instant::now()) {
            self.until = None;
        }
    }
    /// Shows what the item changes about damage, unless this answers an older question.
    pub(super) fn show_damage(&mut self, id: u64, d: Damage) {
        if id == self.asked {
            // The first line is always about damage.
            if let (Damage::Known(all, _), Some(r)) = (&d, &mut self.compared) {
                r.with_damage(all.first().and_then(|e| e.good));
            }
            if let Damage::Known(_, c) = &d {
                self.counted = Some((**c).clone());
            }
            self.damage = Some(d);
            // It came later, so there should still be time to read it.
            self.until = self.until.map(|_| Instant::now() + COMPARED_FOR);
        }
    }
}

impl State {
    /// Compares an item with what the character wears. Without a text it is the one the game is copying right now.
    /// All of it happens away from the windows, and text that is not an item is dropped at once.
    pub fn compare(&self, text: Option<String>) {
        let (post, items) = (self.post.clone(), self.tracker.build().items.clone());
        let worn: BTreeMap<String, Gear> = self.wears().into_iter().map(|(k, g)| (k.to_owned(), g.clone())).collect();
        let level = self.tracker.me.as_ref().map(|m| m.level);
        let numbers = self.numbers();
        thread::spawn(move || {
            let text = text.or_else(|| {
                thread::sleep(COPYING);
                platform::clipboard()
            });
            if let Some(w) = text.as_ref().filter(|t| Waystone::is(t)) {
                if let Some(w) = Waystone::check(w, numbers.as_ref().map(|(d, whose)| (d, whose.clone()))) {
                    post.send(Msg::Waystone(Box::new(w)));
                }
                return;
            }
            let Some(g) = text.and_then(|t| Gear::copied(&t)) else { return };
            post.send(Msg::Compared(gear::compare(g, &items, &worn.iter().map(|(k, g)| (k.as_str(), g)).collect(), level).map(Box::new)));
        });
    }
    /// How well the character is protected, if it is saved in Path of Building at a level that is high enough for maps, or else the build.
    fn numbers(&self) -> Option<(Defences, Whose)> {
        let build = self.tracker.build();
        let saved = self.tracker.saved.imports.get(&build.class);
        let own = saved.and_then(|i| Some((Defences::new(i.level, &i.stats).filter(Defences::for_maps)?, Whose::Own(gear::ago(minutes_since(&i.at)?)))));
        own.or_else(|| Some((build.defences.clone().filter(Defences::for_maps)?, Whose::Build)))
    }
    /// Shows what is dangerous about the waystone that was just copied, in the place of the last item.
    pub(super) fn show_waystone(&mut self, w: Waystone) {
        self.items.until = Some(Instant::now() + COMPARED_FOR);
        self.overlay.note.clear();
        (self.items.compared, self.items.damage, self.items.waystone) = (None, None, Some(w));
        self.items.asked += 1; // so that damage on its way is not shown
    }
    /// Has the damage of the compared item worked out, in another process.
    fn work_out_damage(&mut self) {
        self.items.asked += 1;
        self.items.damage = None;
        let Some(r) = &self.items.compared else { return };
        if !matches!(r.verdict, Verdict::Swap | Verdict::Keep | Verdict::Same | Verdict::Unknown) {
            return;
        }
        let saved = self.tracker.saved.imports.get(&self.tracker.build().class);
        let Some((i, origin)) = saved.and_then(|i| Some((i, i.origin.clone()?))) else {
            self.items.damage = Some(Damage::Unknown("To see what an item does to your damage, save your character in Path of Building.".into()));
            return;
        };
        let who = Who { origin, at: i.at.clone(), worn: self.items.worn.newer(self.character(), Some((&i.at, &i.gear))) };
        let q = Question { id: self.items.asked, who, slot: r.slot.clone(), item: r.gear.text.clone(), plan: self.plan() };
        self.items.damage = Some(Damage::Working);
        self.items.asker.ask(q, self.items.exe.clone(), &self.post);
    }
    /// How the followed build is played, as the damage counts it.
    pub fn plan(&self) -> Plan {
        let b = self.tracker.build();
        let none = Choice::default();
        Plan::new(b, self.tracker.level(), self.settings.rotations.get(&b.id).unwrap_or(&none))
    }
    /// Keeps what the player set about that, and works out the damage of the item on screen again.
    pub fn set_rotation(&mut self, c: Choice) {
        let id = self.tracker.build().id.clone();
        if c.is_empty() {
            self.settings.rotations.remove(&id);
        } else {
            self.settings.rotations.insert(id, c);
        }
        self.work_out_damage();
        self.touch();
    }
    /// Everything known about what the character wears, by slot.
    pub fn wears(&self) -> BTreeMap<&str, &Gear> {
        let saved = self.tracker.saved.imports.get(&self.tracker.build().class);
        self.items.worn.of(self.character(), saved.map(|i| (&i.at, &i.gear)))
    }
    /// Where the gear in a slot comes from and how old that is. Without a slot, the character saved in Path of Building.
    pub fn source(&self, slot: Option<&str>) -> Option<String> {
        let saved = self.tracker.saved.imports.get(&self.tracker.build().class);
        let copied = slot.and_then(|slot| self.items.worn.copied_at(self.character(), slot, saved.map(|i| (&i.at, &i.gear))));
        let (from, at) = match (copied, saved) {
            (Some(at), _) => ("Copied", at),
            (_, Some(i)) if slot.is_none_or(|slot| i.gear.contains_key(slot)) => ("From Path of Building,", &i.at),
            _ => return None,
        };
        Some(format!("{from} {}", gear::ago(minutes_since(at)?)))
    }
    /// The character's name, or nothing while the log has not given one.
    pub(super) fn character(&self) -> &str {
        self.tracker.me.as_ref().map(|m| m.name.as_str()).filter(|n| *n != IMPORTED).unwrap_or("")
    }
    /// Remembers that the copied item is worn in this slot.
    pub fn wear(&mut self, slot: &str) {
        let Some(r) = &mut self.items.compared else { return };
        let g = r.gear.clone();
        (r.verdict, r.slot) = (Verdict::Wearing, slot.to_owned());
        self.items.damage = None;
        self.items.asked += 1;
        r.notes.clear();
        self.overlay.note = format!("Remembered: you wear {} ({}).", g.name, gear::slot_name(slot));
        let character = self.character().to_owned();
        self.items.worn.wear(&character, slot, stamp(SystemTime::now()), g);
        self.touch();
    }
    /// Shows how the item that was just copied compares. Nothing when no build can wear it.
    pub(super) fn show_comparison(&mut self, r: Option<Box<Report>>) {
        self.items.until = r.is_some().then(|| Instant::now() + COMPARED_FOR);
        if r.is_some() {
            self.overlay.note.clear();
            (self.items.compared, self.items.waystone) = (r.map(|r| *r), None);
            self.work_out_damage();
        }
    }
}
