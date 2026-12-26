//! What stands on the overlay, and on the card next to a copied item, when several features meet there. The real drawing
//! runs without a window, and what is read back is the text and where it stands. The game, its log and the clipboard are made up.

use super::builds::seconds;
use super::*;
use crate::damage::Counted;
use autobuild_core::damage::Effect;
use autobuild_core::own_notes::{Note, When};
use autobuild_core::rotation;
use autobuild_core::tracker::gem_key;
use egui::{Context, Pos2, RawInput, Rect, Shape, pos2, vec2};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

mod all_on;

const SCREEN: egui::Vec2 = vec2(1920.0, 1079.0);

/// The app with a folder of its own, which is gone afterwards, and the overlay's window.
struct Game {
    s: State,
    ctx: Context,
    dir: PathBuf,
    minute: usize,
}
impl Game {
    /// The overlay is on, and the log has a Shadow in The Grelwood.
    fn new() -> Self {
        static USED: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("autobuild-shown-{}-{}", std::process::id(), USED.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("app")).unwrap();
        // The sites were asked just now, so they are not asked again.
        fs::write(dir.join("app/popular.json"), format!(r#"{{"at":{},"items":[]}}"#, seconds())).unwrap();
        fs::write(dir.join("Client.txt"), "").unwrap();
        let ctx = Context::default();
        crate::theme::apply(&ctx);
        let s = State::open(&ctx, dir.join("app"), dir.clone(), vec![dir.join("Documents")]);
        let mut g = Game { s, ctx, dir, minute: 0 };
        g.s.settings.overlay = true;
        g.s.post.send(Msg::LogFile(g.dir.join("Client.txt")));
        g.until(|s| s.tracker.live);
        g.plays("Sneaky", 60);
        g
    }
    fn until(&mut self, done: impl Fn(&State) -> bool) {
        let from = Instant::now();
        loop {
            self.s.pump();
            if done(&self.s) {
                return;
            }
            assert!(from.elapsed() < Duration::from_secs(20), "it never happened. The app says: {:?}", self.s.say);
            thread::sleep(Duration::from_millis(2));
        }
    }
    /// The game writes these, a minute after what it wrote before.
    fn writes(&mut self, lines: &[&str]) {
        use std::io::Write;
        self.minute += 1;
        let (day, m) = (1 + self.minute / 1440, self.minute % 1440);
        let all: String = lines.iter().map(|l| format!("2026/12/{day:02} {:02}:{:02}:00 1 a [INFO Client 1] {l}\r\n", m / 60, m % 60)).collect();
        fs::OpenOptions::new().append(true).open(self.dir.join("Client.txt")).unwrap().write_all(all.as_bytes()).unwrap();
    }
    /// Another evening, with this Shadow.
    fn plays(&mut self, name: &str, level: u8) {
        self.minute += 300;
        self.writes(&[&format!(": {name} (Shadow) is now level {level}"), "Generating level 60 area \"G1_4\" with seed 1"]);
        self.until(|s| s.tracker.me.as_ref().is_some_and(|m| m.name == name && m.level == level) && s.tracker.here().is_some());
    }
    fn tell(&mut self, m: Msg) {
        self.s.post.send(m);
        self.s.pump();
    }
    fn note(&mut self, when: When, text: &str) {
        assert!(self.s.own.notes.add(Note { when, text: text.into() }));
    }
    /// The player copies this in the game.
    fn copies(&mut self, kind: &str, name: &str, base: &str) {
        self.s.compare(Some(format!("Item Class: {kind}\nRarity: Rare\n{name}\n{base}\n--------\nItem Level: 40\n--------\n+90 to maximum Life\n")));
        self.until(|s| s.items.compared.as_ref().is_some_and(|r| r.gear.name == name));
        self.s.items.in_game = true;
    }
    fn ring(&mut self, name: &str) {
        self.copies("Rings", name, "Sapphire Ring");
    }
    /// And the damage of it is worked out.
    fn changes(&mut self, by: f32) {
        let plan = self.s.plan();
        let round = rotation::round(&plan, &Default::default(), &Default::default());
        let e = Effect { text: format!("+{by}% DPS with the boss rotation"), good: Some(true), change: Some(by) };
        self.tell(Msg::Damage(self.s.items.asked, Damage::Known(vec![e], Box::new(Counted { plan, round, slot: String::new(), other: None }))));
    }
    /// Every text on the overlay and where it stands.
    fn drawn(&self) -> Vec<(String, Rect)> {
        fn texts(shape: &Shape, all: &mut Vec<(String, Rect)>) {
            match shape {
                Shape::Vec(v) => v.iter().for_each(|s| texts(s, all)),
                Shape::Text(t) => all.push((t.galley.text().to_owned(), t.visual_bounding_rect())),
                _ => {}
            }
        }
        let mut all = vec![];
        // A new area is only measured the first time, and then moves to its place.
        for _ in 0..3 {
            all.clear();
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)), ..Default::default() };
            let mut out = self.ctx.run_ui(input, |ui| crate::overlay_ui::draw(ui, &self.s));
            out.textures_delta.clear();
            out.shapes.iter().for_each(|c| texts(&c.shape, &mut all));
        }
        all
    }
    fn says(&self) -> String {
        self.drawn().into_iter().map(|t| t.0).collect::<Vec<_>>().join("\n")
    }
}
impl Drop for Game {
    fn drop(&mut self) {
        self.s.files.writer.flush(); // nothing may be written after the folder is gone
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn the_item_shows_without_the_overlay_and_the_step_does_not() {
    let mut g = Game::new();
    let step = g.s.tracker.steps[0].title.clone();
    let shows = |g: &Game| [g.says().contains(&step), g.says().contains("Copy the one you wear")];
    assert_eq!(shows(&g), [true, false]);
    g.ring("Storm Whorl");
    assert_eq!(shows(&g), [true, true]);
    // Hidden with the shortcut, or turned off: only what the player asks for by copying still shows.
    g.tell(Msg::Shortcut(Shortcut::Hide));
    assert_eq!(shows(&g), [false, true]);
    g.tell(Msg::Shortcut(Shortcut::Hide));
    g.s.settings.overlay = false;
    assert_eq!(shows(&g), [false, true]);
    assert!(g.says().contains("mark it in the app") && !g.says().contains("Alt+Shift+W"), "its shortcuts do not work then");
    g.tell(Msg::Key(Some(Signal::Escape)));
    assert_eq!(g.says(), "");
}

#[test]
fn the_overlay_goes_and_comes_with_the_game() {
    let mut g = Game::new();
    let step = g.s.tracker.steps[0].title.clone();
    assert!(g.says().contains(&step) && g.s.overlay_shows(), "nobody knows yet whether the game runs");
    g.ring("Storm Whorl");
    g.tell(Msg::Key(Some(Signal::TreeKey)));
    g.tell(Msg::Game(false));
    assert_eq!(g.says(), "");
    assert!(!g.s.overlay_shows() && g.s.settings.overlay, "the switch is the player's");
    // The game starts again without the tree or the item from before.
    g.tell(Msg::Game(true));
    let says = g.says();
    assert!(says.contains(&step) && !says.contains("Copy the one") && !g.s.overlay.panel.open, "{says}");
    // Turned off, it stays off.
    g.s.settings.overlay = false;
    g.tell(Msg::Game(false));
    g.tell(Msg::Game(true));
    assert_eq!(g.says(), "");
}

#[test]
fn the_overlay_shows_without_the_game_while_it_is_set_up_or_the_game_cannot_be_noticed() {
    let mut g = Game::new();
    g.tell(Msg::Game(false));
    let step = g.s.tracker.steps[0].title.clone();
    g.s.settings.setup = Some(crate::guide::setup::OVERLAY);
    assert!(g.s.overlay_shows() && g.says().contains(&step), "there is something to place");
    g.s.settings.setup = None;
    assert!(!g.s.overlay_shows());
    g.tell(Msg::Key(None));
    assert!(g.s.overlay_shows(), "the watcher has ended, so nobody would say that the game is back");
}

#[test]
fn nothing_covers_the_tree_while_the_box_is_set_up() {
    let mut g = Game::new();
    g.note(When::Zone("The Grelwood".into()), "look for the tree");
    g.ring("Storm Whorl");
    g.s.overlay.died = Some(("When you died: something".into(), Instant::now() + Duration::from_secs(30)));
    let start = g.s.tracker.build().start(g.s.tracker.data);
    g.s.overlay.set_up = Some(overlay::SetUp { nodes: [start, start], first: None });
    let says = g.says();
    assert!(says.contains("Set up the box, 1 of 2"));
    assert!(!["Copy the one", "When you died", "Your note"].iter().any(|t| says.contains(t)), "{says}");
}

#[test]
fn a_death_a_note_and_the_step_share_the_card() {
    let mut g = Game::new();
    g.note(When::Zone("The Grelwood".into()), "look for the tree");
    g.note(When::Level(61), "not yet");
    let step = g.s.tracker.steps[0].title.clone();
    g.writes(&["Generating level 70 area \"G1_4\" with seed 1", ": Sneaky has been slain."]);
    g.until(|s| s.overlay.died.is_some());
    let says = g.says();
    let place = |t: &str| says.find(t).unwrap_or_else(|| panic!("{t} is not in: {says}"));
    assert!(place(&step) < place("When you died: 10 levels below the zone") && place("When you died") < place("Your note: look for the tree"));
    assert!(!says.contains("not yet"));
}

#[test]
fn a_death_names_the_gem_of_the_build_that_the_group_put_on() {
    let mut g = Game::new();
    g.s.tracker.tick(&gem_key("Spark", None), Some(true));
    for skill in ["Whirling Blades", "Despair"] {
        let mut b = autobuild_core::build::Build { id: skill.into(), name: skill.into(), guide: None, ..autobuild_core::build::Build::sample() };
        b.gems.retain(|r| r.skill == skill);
        g.s.follow_build(b);
        assert!(g.s.tracker.add_group(skill));
    }
    for (group, skill) in ["Whirling Blades", "Despair"].iter().enumerate() {
        g.s.tracker.use_group(group);
        g.s.overlay.died = None;
        g.writes(&[": Sneaky has been slain."]);
        g.until(|s| s.overlay.died.is_some());
        assert!(g.says().contains(&format!("you could already use {skill}")), "{}", g.says());
    }
}

#[test]
fn a_note_for_a_slot_shows_with_an_item_for_it() {
    let mut g = Game::new();
    g.note(When::Slot("Ring 2".into()), "cold resistance first");
    g.note(When::Slot("Boots".into()), "movement speed");
    g.ring("Storm Whorl");
    let says = g.says();
    assert!(says.contains("Your note: cold resistance first") && !says.contains("movement speed"), "{says}");
    g.copies("Boots", "Storm Trail", "Frayed Shoes");
    let says = g.says();
    assert!(says.contains("Your note: movement speed") && !says.contains("cold resistance first"), "{says}");
    // Another key press found no item. The note is not about that.
    g.tell(Msg::NoItem("Why."));
    let says = g.says();
    assert!(says.contains("Nothing to compare\nWhy.") && !says.contains("Your note"), "{says}");
}

#[test]
fn many_long_notes_leave_the_game_in_sight() {
    let mut g = Game::new();
    for i in 0..5 {
        g.note(When::Zone("The Grelwood".into()), &format!("{i}{}", "\nword".repeat(60)));
    }
    let all = g.drawn();
    assert_eq!(all.iter().filter(|t| t.0.starts_with("Your note: ")).count(), 2);
    assert!(all.iter().any(|t| t.0 == "and 3 more in the app"));
    let high = all.iter().map(|t| t.1.bottom()).fold(0.0, f32::max) - all.iter().map(|t| t.1.top()).fold(f32::MAX, f32::min);
    assert!(high < SCREEN.y / 3.0, "{high}");
}

const WAYSTONE: &str = "Item Class: Waystones\nRarity: Magic\nBurning Waystone (Tier 5)\n--------\nMonster Level: 69\n--------\nItem Level: 70\n--------\nMonsters deal 17% of Damage as Extra Fire\n";

#[test]
fn only_what_was_copied_last_is_on_the_card() {
    let mut g = Game::new();
    let shows = |g: &Game| {
        let says = g.says();
        ["Burning Waystone", "Copy the one you wear", "Nothing to compare\nWhy."].map(|t| says.contains(t))
    };
    g.s.compare(Some(WAYSTONE.into()));
    g.until(|s| matches!(s.items.copied, Some(Copied::Waystone(_))));
    assert_eq!(shows(&g), [true, false, false]);
    g.tell(Msg::NoItem("Why."));
    assert_eq!(shows(&g), [false, false, true]);
    g.ring("Storm Whorl");
    assert_eq!(shows(&g), [false, true, false]);
    g.s.compare(Some(WAYSTONE.into()));
    g.s.items.say("Why."); // the key press before says so only now
    g.until(|s| matches!(s.items.copied, Some(Copied::Waystone(_))));
    assert_eq!(shows(&g), [true, false, false]);
}

/// Where the item's card is, from all of its texts. Nothing else may show.
fn item_at(g: &Game) -> Rect {
    g.drawn().into_iter().map(|t| t.1).reduce(|a, b| a.union(b)).expect("an item")
}

#[test]
fn the_item_stands_next_to_the_pointer_on_its_own_screen() {
    let mut g = Game::new();
    g.s.settings.overlay = false; // only the item
    g.ring("Storm Whorl");
    // The second screen, with larger points. The window starts at its corner.
    let (corner, scale) = ((2560.0, 200.0), 1.25);
    g.s.overlay.at = Some((corner, scale));
    let k = if crate::platform::POINTER_IN_POINTS { scale } else { 1.0 };
    let screen = Rect::from_min_size(Pos2::ZERO, SCREEN);
    for p in [pos2(300.0, 300.0), pos2(960.0, 500.0), pos2(1910.0, 20.0), pos2(1500.0, 1070.0), pos2(5.0, 1070.0)] {
        g.s.items.at = Some(((p.x * scale + corner.0) / k, (p.y * scale + corner.1) / k));
        let r = item_at(&g);
        assert!(screen.contains_rect(r) && !r.contains(p), "{r:?} for {p:?}");
        assert!(r.distance_to_pos(p) < 160.0, "{r:?} is far from {p:?}");
    }
    // On the first screen the pointer is not on this window, so the card has a place of its own.
    g.s.items.at = Some((100.0, 100.0));
    let r = item_at(&g);
    assert!((r.center().x - SCREEN.x / 2.0).abs() < 80.0 && r.top() < 200.0, "{r:?}");
}

#[test]
fn the_best_of_a_row_is_not_from_another_build_or_character() {
    let mut g = Game::new();
    g.s.tracker.add_group("Sample");
    let other = autobuild_core::build::Build { id: "other".into(), name: "Other".into(), guide: None, ..autobuild_core::build::Build::sample() };
    g.s.follow_build(other);
    let two = |g: &mut Game, names: [&str; 2]| {
        g.ring(names[0]);
        g.changes(9.0);
        let first = g.says().contains("DPS of");
        g.ring(names[1]);
        g.changes(5.0);
        (first, g.says().contains(&format!("Most DPS of 2: {}, +9%", names[0])))
    };
    assert_eq!(two(&mut g, ["Storm Whorl", "Grim Turn"]), (false, true));
    g.s.tracker.use_group(0);
    assert_eq!(two(&mut g, ["Rune Coil", "Doom Loop"]), (false, true), "after a group brought another build");
    g.plays("Second", 60);
    assert_eq!(two(&mut g, ["Gale Knot", "Dire Band"]), (false, true), "after another character came");
}

#[test]
fn an_item_is_marked_as_worn_by_the_character_that_is_played() {
    let mut g = Game::new();
    let boots = |g: &mut Game, name| g.copies("Boots", name, "Frayed Shoes");
    boots(&mut g, "Storm Trail");
    g.tell(Msg::Shortcut(Shortcut::Wear));
    assert!(g.says().contains("Remembered: you wear Storm Trail (Boots)."));
    boots(&mut g, "Grim Road");
    assert!(g.says().contains("Next to Boots: Storm Trail"), "{}", g.says());
    // Another character does not wear them.
    g.plays("Second", 60);
    boots(&mut g, "Doom Hoof");
    assert!(g.says().contains("Copy the one you wear"), "{}", g.says());
    g.tell(Msg::Shortcut(Shortcut::Wear));
    g.plays("Sneaky", 61);
    boots(&mut g, "Grim Road");
    assert!(g.says().contains("Next to Boots: Storm Trail"), "{}", g.says());
}

#[test]
fn the_race_shows_only_when_it_is_turned_on() {
    let mut g = Game::new();
    // Two new characters, hours apart. The second is 7 minutes faster at the same area.
    for (name, wait) in [("Oldest", 10), ("Racer", 3)] {
        g.minute += 300;
        g.writes(&["[SCENE] Set Source [(unknown)]"]);
        g.writes(&["Generating level 1 area \"G1_1\" with seed 1", "[SCENE] Set Source [The Riverbank]"]);
        g.writes(&[&format!(": {name} (Shadow) is now level 2")]);
        g.minute += wait;
        g.writes(&["Generating level 2 area \"G1_2\" with seed 1", "[SCENE] Set Source [Clearfell]"]);
        g.until(|s| s.tracker.me.as_ref().is_some_and(|m| m.name == name) && s.tracker.here().is_some_and(|a| a.id == "G1_2"));
    }
    assert!(!g.says().contains("ahead of"));
    g.s.settings.race = true;
    assert!(g.says().contains("7m ahead of Oldest at Clearfell"), "{}", g.says());
    g.s.hide_names(true);
    let says = g.says();
    assert!(says.contains("7m ahead of Shadow") && !says.contains("Oldest"), "{says}");
    // The line only changes in a new area, so it asks for no more frames than the overlay does without it.
    g.s.overlay.glow_from = None;
    let next = [false, true].map(|on| {
        g.s.settings.race = on;
        for _ in 0..5 {
            g.drawn();
        }
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)), ..Default::default() };
        let mut out = g.ctx.run_ui(input, |ui| crate::overlay_ui::draw(ui, &g.s));
        out.textures_delta.clear();
        out.viewport_output.values().map(|v| v.repaint_delay).min()
    });
    assert_eq!(next, [Some(Duration::MAX); 2]);
}

#[test]
fn the_card_says_which_friend_needs_the_item() {
    let mut g = Game::new();
    g.s.party.now = made_up("member");
    let line = "Brannoc's build needs this";
    let amulet = |g: &mut Game, life: u8| {
        g.s.items.compared = None;
        g.s.compare(Some(format!("Item Class: Amulets\nRarity: Unique\nHinekora's Sight\nStellar Amulet\n--------\nItem Level: 40\n--------\n+{life} to maximum Life\n")));
        g.until(|s| s.items.compared.is_some());
        g.s.items.in_game = true;
    };
    amulet(&mut g, 50);
    let says = g.says();
    assert!(says.contains(line) && !says.contains("Odd's build"), "Odd is muted. {says}");
    g.s.hide_names(true);
    let says = g.says();
    assert!(says.contains("Member 1's build needs this") && !says.contains("Brannoc"), "{says}");
    g.s.hide_names(false);
    // Nobody can be given something in solo self-found.
    g.s.settings.modes.solo = true;
    assert!(!g.says().contains(line));
    g.s.settings.modes.solo = false;
    // Nor is what the player wears up for grabs, or something from before.
    let slot = g.s.items.compared.as_ref().unwrap().slots[0].clone();
    g.s.wear(&slot);
    assert!(!g.says().contains(line));
    amulet(&mut g, 90);
    assert!(g.says().contains(line), "{}", g.says());
    g.tell(Msg::NoItem("Why."));
    assert!(!g.says().contains(line));

    // What is not worn has another card.
    let copied = |g: &mut Game, name: &str| {
        g.tell(Msg::Copied(Box::new(Copied::Stack(autobuild_core::stack::Stack { name: name.into(), count: 1 }))));
        g.s.items.in_game = true;
        g.says()
    };
    assert!(!copied(&mut g, "Chaos Orb").contains("Brannoc"));
    assert!(copied(&mut g, "Uncut Skill Gem (Level 20)").contains("Brannoc's build needs this"));
}

#[test]
fn an_empty_jewel_socket_is_boxed_while_it_is_the_step() {
    let mut g = Game::new();
    let data = g.s.tracker.data;
    let socket = g.s.tracker.sockets()[0].node;
    // A socket that is taken, and nothing else to do before it.
    let have: Vec<u32> = g.s.tracker.build().route.keys().copied().chain([g.s.tracker.build().start(data)]).collect();
    let b = g.s.tracker.build().clone();
    let gems = b.gems.iter().flat_map(|r| r.supports.iter().map(|z| gem_key(&r.skill, Some(z))).chain([gem_key(&r.skill, None)]));
    gems.chain(b.ascendancy_nodes.iter().map(|i| format!("a:{i}"))).for_each(|k| g.s.tracker.tick(&k, Some(true)));
    g.s.tracker.import(autobuild_core::pob::Import { at: "2026/12/20 09:00:00".into(), level: 60, class: "Shadow".into(), have, jewels: Some(Default::default()), ..Default::default() });
    let rewards: Vec<String> = data.rewards.iter().map(|r| r.id.clone()).collect();
    rewards.iter().for_each(|k| g.s.tracker.tick(k, Some(true)));
    let first = |g: &Game| g.s.tracker.steps.iter().position(|s| s.go == Some(autobuild_core::tracker::Section::Jewels));
    // What else is there now, such as where the route goes, is not what this is about.
    let at = first(&g).unwrap_or_else(|| panic!("{:?}", g.s.tracker.steps));
    g.s.tracker.steps.drain(..at);
    // The tree is open, and where the socket's neighbour is on the screen is known.
    let near = data.links(socket)[0];
    g.s.settings.placement.scale = Some(0.1);
    g.s.settings.placement.took(data, near, (900.0, 500.0), 1.0);
    let boxed = |g: &Game| g.drawn().iter().any(|t| t.0 == "Jewel Socket");
    assert!(!boxed(&g), "the tree is not open");
    g.tell(Msg::Key(Some(Signal::TreeKey)));
    assert!(boxed(&g), "{}", g.says());
    let says = g.says();
    assert!(says.contains("Put an Emerald in your jewel socket") && says.contains("increased Impale Magnitude"), "{says}");
    // Once it is filled, it is not.
    let k = autobuild_core::jewels::key(socket);
    g.s.tracker.tick(&k, Some(true));
    let next = first(&g).and_then(|i| g.s.tracker.steps[i].node);
    assert_ne!(next, Some(socket));
}
