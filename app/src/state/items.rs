//! Items copied in game: how they compare with what is worn, and what they change about damage.

use super::{Msg, State};
use crate::damage::{Asker, Counted, Damage, Question, What, Who};
use crate::guide::copied::Copied;
use crate::platform;
use crate::time::{minutes_since, stamp};
use autobuild_core::damage::{Effect, percent};
use autobuild_core::gear::{self, Change, Gear, Report, Verdict, Worn};
use autobuild_core::gem_check::CopiedGem;
use autobuild_core::inventory;
use autobuild_core::overlay::Point;
use autobuild_core::rotation::{Choice, Plan};
use autobuild_core::stack::Stack;
use autobuild_core::tablet::Tablet;
use autobuild_core::tracker::IMPORTED;
use autobuild_core::waystone::{Defences, Waystone, Whose};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

/// The game needs a moment to fill the clipboard after the keys are pressed.
const COPYING: Duration = Duration::from_millis(120);
/// An answer that takes longer than this does not come any more.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);
/// How long the overlay shows a comparison.
const COMPARED_FOR: Duration = Duration::from_secs(20);
/// How long it stays once the pointer has left the item, and how long after an answer that came later than that.
const LEFT_FOR: Duration = Duration::from_millis(1500);
const LATE_FOR: Duration = Duration::from_secs(5);
/// Items copied in a row are remembered for this long after the last one, and this many.
const ROW_FOR: Duration = Duration::from_secs(300);
const MOST_IN_ROW: usize = 60;

/// An item copied not long ago, with what it does to the damage in percent.
struct Tried {
    slots: Vec<String>,
    name: String,
    text: String,
    dps: f32,
}

/// What the small card next to the item says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Short {
    pub title: String,
    /// The change of damage, and whether that is better.
    pub change: Option<(String, Option<bool>)>,
    pub lines: Vec<String>,
}

pub struct Items {
    /// The item that was copied last.
    pub compared: Option<Report>,
    /// Something that is not worn, when that was the last thing.
    pub copied: Option<Copied>,
    /// Until when the overlay shows one of the two.
    pub until: Option<Instant>,
    /// Whether it showed the last time anyone looked.
    pub(super) showed: bool,
    /// Whether it was copied in the game, and not pasted into the window.
    pub in_game: bool,
    /// Where the pointer was then, on the whole desktop.
    pub at: Option<Point>,
    /// The pointer is no longer there.
    gone: bool,
    /// Why there is nothing to show about what was copied.
    pub no_item: Option<&'static str>,
    /// The app knows where the game shows worn items on this screen.
    places: bool,
    /// The item was copied there, and whether that was news.
    over_worn: Option<bool>,
    row: Vec<Tried>,
    /// The character, build and save that the row is for.
    row_for: String,
    row_until: Option<Instant>,
    /// What it does to damage and defences. Nothing when that is not worked out for this item.
    pub damage: Option<Damage>,
    /// What the last answer counted. It stays while a new one is worked out.
    pub counted: Option<Counted>,
    pub(super) asker: Asker,
    /// The number of the last question to it.
    pub(super) asked: u64,
    /// Asked for at the start, because the answer changes once an update is in place.
    pub(super) exe: Option<PathBuf>,
    /// What the person said they wear.
    pub worn: Worn,
}
impl Items {
    pub(super) fn new(worn: Worn) -> Self {
        Items {
            compared: None,
            copied: None,
            until: None,
            showed: false,
            in_game: false,
            at: None,
            gone: false,
            no_item: None,
            places: false,
            over_worn: None,
            row: vec![],
            row_for: String::new(),
            row_until: None,
            damage: None,
            counted: None,
            asker: Asker::default(),
            asked: 0,
            exe: std::env::current_exe().ok(),
            worn,
        }
    }
    pub(super) fn forget(&mut self) {
        self.worn = Worn::default();
        self.counted = None;
        (self.compared, self.copied, self.until, self.damage) = (None, None, None, None);
        self.row.clear();
        self.asked += 1; // so that an answer on its way is not shown
    }
    /// Whether something about an item copied in the game shows over it.
    pub fn in_sight(&self) -> bool {
        self.in_game && self.until.is_some()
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
            if let (Damage::Known(all, c), Some(r)) = (&d, &mut self.compared) {
                r.choose(&c.slot);
                r.with_damage(all.first().and_then(|e| e.good));
            }
            if let Damage::Known(_, c) = &d {
                self.counted = Some((**c).clone());
            }
            self.damage = Some(d);
            self.remember();
            // It came later, so there should still be time to read it.
            let stays = if self.gone { LATE_FOR } else { COMPARED_FOR };
            self.until = self.until.map(|_| Instant::now() + stays);
        }
    }
    /// Keeps the item for the next ones in a row. Only their damage can be put in order.
    fn remember(&mut self) {
        let now = Instant::now();
        if self.row_until.replace(now + ROW_FOR).is_some_and(|t| t <= now) {
            self.row.clear();
        }
        let (Some(r), Some(Damage::Known(all, _))) = (&self.compared, &self.damage) else { return };
        let Some(dps) = all.first().and_then(|e| e.change).filter(|p| p.is_finite() && r.needs.is_empty()) else { return };
        self.row.retain(|t| t.text != r.gear.text);
        if self.row.len() >= MOST_IN_ROW {
            self.row.remove(0);
        }
        self.row.push(Tried { slots: r.slots.clone(), name: r.gear.name.clone(), text: r.gear.text.clone(), dps });
    }
    /// The best of the items for the same slots that were copied in a row, once there are more than one.
    fn best(&self) -> Option<String> {
        let r = self.compared.as_ref()?;
        let same: Vec<_> = self.row.iter().filter(|t| t.slots == r.slots).collect();
        let best = same.iter().max_by(|a, b| a.dps.total_cmp(&b.dps)).filter(|_| same.len() > 1)?;
        Some(if best.text == r.gear.text {
            format!("The most DPS of {} so far", same.len())
        } else {
            format!("Most DPS of {}: {}, {}", same.len(), best.name, if best.dps.abs() < 0.5 { "the same as yours".into() } else { percent(best.dps.into()) })
        })
    }
    /// The pointer has left the item, so the answer can go. One that is still being worked out stays until it was read.
    pub(super) fn left(&mut self) {
        self.gone = true;
        if !matches!(self.damage, Some(Damage::Working)) {
            self.until = self.until.map(|t| t.min(Instant::now() + LEFT_FOR));
        }
    }
    /// Says why nothing can be shown.
    pub(super) fn say(&mut self, why: &'static str) {
        (self.no_item, self.until) = (Some(why), Some(Instant::now() + LATE_FOR));
    }
    /// The answer in a few words. `overlay` is whether its shortcuts work.
    pub fn in_short(&self, overlay: bool) -> Option<Short> {
        if let Some(why) = self.no_item {
            return Some(Short { title: "Nothing to compare".into(), lines: vec![why.into()], ..Default::default() });
        }
        let r = self.compared.as_ref()?;
        // With two items it could replace, the title says which, once the damage of both is known.
        let which = r.slots.len() > 1 && r.worn.is_some() && !matches!(self.damage, Some(Damage::Working));
        let mut s = Short {
            title: match r.verdict {
                Verdict::Swap if r.needs.is_empty() && which => format!("Replace {}", gear::slot_in_text(&r.slot)),
                Verdict::Swap if r.needs.is_empty() => "Swap".into(),
                Verdict::Keep if matches!(&self.damage, Some(Damage::Known(_, c)) if c.other.is_some()) => "Keep both".into(),
                Verdict::Keep => "Keep yours".into(),
                Verdict::Either if which => format!("Gives and takes: {}", gear::slot_in_text(&r.slot)),
                Verdict::Either => "Gives and takes".into(),
                Verdict::Same => "About the same".into(),
                Verdict::Wearing if self.over_worn == Some(true) => "Remembered: you wear this".into(),
                Verdict::Wearing => "You wear this".into(),
                _ => r.title(),
            },
            ..Default::default()
        };
        if r.verdict == Verdict::Wearing && self.over_worn.is_some() {
            s.lines.push(format!("{}. Other items are compared with it.", gear::slot_name(&r.slot)));
        }
        if matches!(r.verdict, Verdict::Wearing | Verdict::WrongKind | Verdict::Unidentified | Verdict::NotCompared) {
            return Some(s);
        }
        if let Some(n) = r.needs.first() {
            s.lines.push(format!("Needs {n}"));
        }
        let modifiers = |least: bool| {
            let of = |l: &[Change]| l.iter().find(|c| c.wanted || least).map(|c| c.text.clone());
            [of(&r.gains), of(&r.losses)].into_iter().flatten().collect::<Vec<_>>().join(", ")
        };
        let more = match &self.damage {
            Some(Damage::Known(all, _)) => {
                s.change = all.first().filter(|e| e.good.is_some() || e.change.is_some() && r.verdict != Verdict::Same).map(|e| (short(e), e.good));
                // What the answer rests on comes first, when the numbers alone would speak against it.
                let says = |good| all.iter().any(|e| e.good == Some(good));
                let because = match r.verdict {
                    Verdict::Keep if !says(false) => r.losses.first(),
                    Verdict::Swap if !says(true) => r.gains.first(),
                    _ => None,
                };
                let rest = all.iter().skip(1).filter(|e| e.good.is_some()).map(|e| e.text.clone());
                let rest = because.map(|c| c.text.clone()).into_iter().chain(rest).take(2).collect::<Vec<_>>().join(", ");
                if rest.is_empty() { modifiers(false) } else { rest }
            }
            Some(Damage::Working) => "Working out damage".into(),
            _ => modifiers(true),
        };
        if !more.is_empty() {
            s.lines.push(more);
        }
        s.lines.extend(self.best());
        s.lines.push(match (&r.worn, overlay) {
            (Some(w), _) => format!("Next to {}: {w}", gear::slot_name(&r.slot)),
            (None, _) if self.places => "Copy the one you wear in your inventory first".into(),
            (None, true) => "Copy the one you wear, then press Alt+Shift+W".into(),
            (None, false) => "Copy the one you wear, then mark it in the app".into(),
        });
        // The first ones say the most, and the last one what it was compared with.
        while s.lines.len() > 3 {
            s.lines.remove(1);
        }
        if let Some(Damage::Known(_, c)) = &self.damage
            && let Some((slot, e)) = &c.other
        {
            s.lines.insert(0, format!("{}: {}", gear::slot_name(slot), short(e)));
        }
        Some(s)
    }
}

/// Such as `+8% DPS`, without what was counted.
fn short(e: &Effect) -> String {
    let text = e.text.split(" with ").next().unwrap_or(&e.text);
    text.strip_prefix("About the same ").map_or(text.to_owned(), |what| format!("Same {what}"))
}

impl State {
    /// Compares an item with what the character wears. Without a text it is the one the game is copying right now.
    /// All of it happens away from the windows, and text that is not an item is dropped at once.
    pub fn compare(&mut self, text: Option<String>) {
        // Percentages for another character or build cannot be put in one order.
        let saved = self.tracker.save().map(|i| i.at.as_str());
        let row_for = format!("{}\n{}\n{}", self.character(), self.tracker.build().id, saved.unwrap_or_default());
        let i = &mut self.items;
        if i.row_for != row_for {
            i.row.clear();
            i.row_for = row_for;
        }
        (i.in_game, i.at, i.gone, i.no_item, i.over_worn) = (text.is_none(), text.is_none().then(platform::pointer).flatten(), false, None, None);
        let mut over = None;
        if i.in_game {
            (i.until, i.showed) = (None, false); // it is about another item
            if let Some(p) = i.at {
                let on = self.game_is_at(p);
                (self.items.places, over) = self.worn_at(on);
            }
            let screen = self.monitor().map_or(1080.0, |m| if platform::POINTER_IN_POINTS { m.size.1 / m.scale } else { m.size.1 });
            // Far enough to move about on a large item. The pointer says nothing about it when a controller moves.
            self.watch_near(self.items.at.filter(|_| !self.settings.controller).map(|p| (p, screen * 0.12, Instant::now() + ANSWER_WITHIN)));
        }
        let asked_here = self.items.in_game;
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
                    post.send(Msg::Copied(Box::new(Copied::Waystone(w))));
                } else if asked_here {
                    post.send(Msg::NoItem("The app cannot read this waystone. It needs the game in English."));
                }
                return;
            }
            if let Some(g) = text.as_deref().and_then(CopiedGem::copied) {
                return post.send(Msg::Copied(Box::new(Copied::Gem(g))));
            }
            if let Some(t) = text.as_ref().filter(|t| Tablet::is(t)) {
                if let Some(t) = Tablet::check(t) {
                    post.send(Msg::Copied(Box::new(Copied::Tablet(t))));
                } else if asked_here {
                    post.send(Msg::NoItem("The app cannot read this tablet."));
                }
                return;
            }
            if let Some(k) = text.as_deref().and_then(Stack::copied) {
                return post.send(Msg::Copied(Box::new(Copied::Stack(k))));
            }
            let Some(g) = text.as_deref().and_then(Gear::copied) else {
                if asked_here {
                    post.send(Msg::NoItem(match text {
                        Some(t) if t.contains("--------") => "The app cannot read this. It needs an item, and the game in English.",
                        Some(_) => "No item was copied. Point at one, then press Ctrl+C.",
                        None => "The game copied nothing. Point at an item, then press Ctrl+C again.",
                    }));
                }
                return;
            };
            let worn = worn.iter().map(|(k, g)| (k.as_str(), g)).collect();
            let slot = over.filter(|_| !g.unidentified).and_then(|s| inventory::worn_in(s, &g, &worn, gear::kind_of_build(&items, s)));
            let r = gear::compare(g, &items, &worn, level).map(Box::new);
            post.send(match (r, slot) {
                (Some(r), Some(slot)) => Msg::Worn(r, slot),
                (r, _) => Msg::Compared(r),
            });
        });
    }
    /// Whether the app knows where the game shows worn items on this screen, and which slot the pointer is over.
    /// With a controller the pointer can rest anywhere, so it must not decide what is worn.
    pub(super) fn worn_at(&self, on: Option<(Point, Point)>) -> (bool, Option<&'static str>) {
        on.filter(|_| !self.settings.controller).map_or((false, None), |(at, size)| (inventory::known(size), inventory::slot_at(at, size)))
    }
    /// How well the character is protected, if it is saved in Path of Building at a level that is high enough for maps, or else the build.
    fn numbers(&self) -> Option<(Defences, Whose)> {
        let build = self.tracker.build();
        let saved = self.tracker.save();
        let own = saved.and_then(|i| Some((Defences::new(i.level, &i.stats).filter(Defences::for_maps)?, Whose::Own(gear::ago(minutes_since(&i.at)?)))));
        own.or_else(|| Some((build.defences.clone().filter(Defences::for_maps)?, Whose::Build)))
    }
    /// Shows something that is not worn and was just copied, in the place of the last item. Prices do not show in solo self-found.
    pub(super) fn show_copied(&mut self, c: Copied) {
        if self.settings.modes.solo && matches!(c, Copied::Stack(_)) {
            return;
        }
        self.make_room();
        self.items.copied = Some(c);
    }
    /// Takes the last answer away, for one that comes right after this.
    fn make_room(&mut self) {
        // The pointer may be gone already, and then nothing else would take it away early.
        self.items.until = Some(Instant::now() + if self.items.gone { LATE_FOR } else { COMPARED_FOR });
        self.items.no_item = None;
        self.overlay.note.clear();
        (self.items.compared, self.items.damage, self.items.copied) = (None, None, None);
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
        let Some(who) = self.saved_character() else {
            self.items.damage = Some(Damage::Unknown("To see what an item does to your damage, save your character in Path of Building.".into()));
            return;
        };
        let q = Question { id: self.items.asked, who, what: What::Item { slots: r.to_try(), item: r.gear.text.clone() }, plan: self.plan() };
        self.items.damage = Some(Damage::Working);
        self.items.asker.ask(q, self.items.exe.clone(), &self.post);
    }
    /// The character saved in Path of Building, with the newer items that it wears.
    pub(super) fn saved_character(&self) -> Option<Who> {
        let i = self.tracker.save()?;
        Some(Who { origin: i.origin.clone()?, at: i.at.clone(), worn: self.items.worn.newer(self.character(), Some((&i.at, &i.gear))) })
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
        self.count_again();
        self.touch();
    }
    /// Works out the damage of the item on screen again, because what counts for it changed. Percentages from before that cannot
    /// be put in one order with later ones.
    pub(super) fn count_again(&mut self) {
        self.items.row.clear();
        self.work_out_damage();
    }
    /// Everything known about what the character wears, by slot.
    pub fn wears(&self) -> BTreeMap<&str, &Gear> {
        let saved = self.tracker.save();
        self.items.worn.of(self.character(), saved.map(|i| (&i.at, &i.gear)))
    }
    /// Where the gear in a slot comes from and how old that is. Without a slot, the character saved in Path of Building.
    pub fn source(&self, slot: Option<&str>) -> Option<String> {
        let saved = self.tracker.save();
        let copied = slot.and_then(|slot| self.items.worn.copied_at(self.character(), slot, saved.map(|i| (&i.at, &i.gear))));
        let (from, at) = match (copied, saved) {
            (Some(at), _) => ("copied", at),
            (_, Some(i)) if slot.is_none_or(|slot| i.gear.contains_key(slot)) => ("from Path of Building,", &i.at),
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
        self.items.row.clear(); // the next ones are compared with this one
        r.notes.clear();
        self.overlay.note = format!("Remembered: you wear {} ({}).", g.name, gear::slot_name(slot));
        let character = self.character().to_owned();
        self.items.worn.wear(&character, slot, stamp(SystemTime::now()), g);
        self.touch();
    }
    /// Remembers an item that was copied where the game shows what is worn.
    pub(super) fn show_worn(&mut self, r: Report, slot: &str) {
        let known = !r.gear.text.is_empty() && self.wears().get(slot).is_some_and(|g| g.text == r.gear.text);
        self.items.no_item = None;
        self.items.until = Some(Instant::now() + if self.items.gone { LATE_FOR } else { COMPARED_FOR });
        (self.items.compared, self.items.copied, self.items.over_worn) = (Some(r), None, Some(!known));
        if !known {
            return self.wear(slot);
        }
        // Only looked at again, so the items that were compared with it still count.
        if let Some(r) = &mut self.items.compared {
            (r.verdict, r.slot) = (Verdict::Wearing, slot.to_owned());
            r.notes.clear();
        }
        self.items.damage = None;
        self.items.asked += 1;
    }
    /// Shows how the item that was just copied compares. Nothing when no build can wear it.
    pub(super) fn show_comparison(&mut self, r: Option<Box<Report>>) {
        self.items.no_item = None; // an earlier key press may have said so in the meantime
        self.items.until = r.is_some().then(|| Instant::now() + if self.items.gone { LATE_FOR } else { COMPARED_FOR });
        if r.is_none() && self.items.in_game {
            self.items.say("The app does not compare this kind of item.");
        }
        if r.is_some() {
            self.overlay.note.clear();
            (self.items.compared, self.items.copied) = (r.map(|r| *r), None);
            self.work_out_damage();
        }
    }
}
