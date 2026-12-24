//! Everything that came with 2.1 to 2.8, switched on at once: solo self-found, hardcore, hidden names, a controller, a party,
//! the player's own copy of a build and the filter that keeps up. The party is made up, as are the game and its log.

use super::*;
use autobuild_core::own_copy::What;
use autobuild_core::party::Shared;
use autobuild_core::tracker::Modes;
use party::{Now, made_up};

/// The characters of the player, and everyone in the party.
const NAMES: [&str; 7] = ["Sneaky", "Quietus", "Kess", "Brannoc", "Ilse", "Tam", "Marla"];
const EVERY: Modes = Modes { solo: true, hardcore: true };

impl Game {
    /// Everything is on, the player follows their own copy, and they saved the filter once.
    fn all_on() -> Self {
        let mut g = Game::new();
        g.plays("Quietus", 20); // so low that each new level brings something
        fs::create_dir_all(g.folder()).unwrap();
        fs::write(g.folder().join("One.filter"), "Show\n").unwrap();
        g.s.set_modes(EVERY);
        g.s.settings.controller = true;
        g.s.party.now = made_up("owner");
        assert!(g.s.tracker.add_group("Sample"));
        let last = *g.s.tracker.build().route.iter().max_by_key(|(_, r)| r.1).unwrap().0;
        g.s.change_build(What::Skip { node: last, around: false });
        g.s.change_build(What::Gem { skill: "Despair".into(), support: None, new: "Spark".into() });
        g.s.change_build(What::Item { slot: "Belt".into(), name: "Headhunter".into(), base: "Heavy Belt".into() });
        assert!(g.s.tracker.own_copy().is_some_and(|c| c.changes.len() == 3) && g.s.tracker.add_group("Copy"));
        g.tell(Msg::Shortcut(Shortcut::Names));
        g.s.save_filter();
        assert!(!g.s.loot.said.1, "{:?}", g.s.loot.said);
        g.settles();
        g
    }
    fn folder(&self) -> PathBuf {
        self.dir.join("Documents/My Games/Path of Exile 2")
    }
    fn filter(&self) -> String {
        fs::read_to_string(self.folder().join("POE2 AutoBuild.filter")).unwrap()
    }
    /// Until the filter is up to date.
    fn settles(&mut self) {
        self.s.touch();
        self.s.pump();
        self.until(|s| !s.loot.keeping_now());
        assert!(!self.s.loot.said.1, "{:?}", self.s.loot.said);
    }
    fn levels(&mut self, name: &str, level: u8) {
        self.writes(&[&format!(": {name} (Shadow) is now level {level}")]);
        self.until(|s| s.tracker.level() == level);
        self.settles();
    }
    /// Where the card with the step and the one about an item are.
    fn cards(&self) -> [Rect; 2] {
        self.drawn();
        ["card", "item"].map(|id| self.ctx.memory(|m| m.area_rect(egui::Id::unique(id))).unwrap())
    }
    fn no_names(&self, says: &str) {
        for n in NAMES {
            assert!(!says.contains(n), "{n} is in: {says}");
        }
    }
    fn open_again(&mut self) {
        self.s.save_all();
        self.s = State::open(&self.ctx, self.dir.join("app"), self.dir.clone(), vec![self.dir.join("Documents")]);
        self.until(|s| s.tracker.live);
    }
}

#[test]
fn one_evening_with_everything_on() {
    let mut g = Game::all_on();
    // The filter goes by the copy, and names nobody.
    let filter = g.filter();
    assert!(filter.contains("(your copy) at level 20") && filter.contains("# For a party member: Member 1\n") && filter.ends_with("Import \"One.filter\"\n"), "{filter}");
    g.no_names(&filter);

    // An item is answered low in the middle, whatever the pointer does, and nothing offers to buy anything.
    g.ring("Storm Whorl");
    (g.s.overlay.at, g.s.items.at) = (Some(((0.0, 0.0), 1.0)), Some((5.0, 5.0)));
    let says = g.says();
    assert!(says.contains("Copy the one you wear"), "{says}");
    g.no_names(&says);
    let [_, item] = g.cards();
    assert!((item.center().x - SCREEN.x / 2.0).abs() < 2.0 && item.top() > SCREEN.y / 2.0, "{item:?}");
    // Currency would only have a price.
    g.tell(Msg::NoItem("Why."));
    g.s.compare(Some("Item Class: Stackable Currency\nRarity: Currency\nChaos Orb\n--------\nStack Size: 3/20\n".into()));
    g.s.compare(Some(WAYSTONE.into()));
    g.until(|s| s.items.waystone.is_some());
    assert!(g.s.items.copied.is_none());

    // A new level brings a new filter, and the overlay says so without a name.
    g.writes(&[": Quietus (Shadow) is now level 45"]);
    g.until(|s| s.loot.load_until.is_some());
    let filter = g.filter();
    assert!(filter.contains("(your copy) at level 45") && filter.contains("Member 1"), "{filter}");
    g.no_names(&filter);

    // The cards leave each other alone in every place, also when the first one has all it can say.
    g.note(When::Zone("The Grelwood".into()), "look for the tree");
    g.writes(&["Generating level 80 area \"G1_4\" with seed 1", ": Quietus has been slain."]);
    g.until(|s| s.overlay.died.is_some());
    g.ring("Grim Turn");
    for _ in autobuild_core::overlay::PLACES {
        let says = g.says();
        for text in ["When you died", "Your loot filter was updated", "Your note: look for the tree", "Copy the one you wear"] {
            assert!(says.contains(text), "{text}: {says}");
        }
        g.no_names(&says);
        let [step, item] = g.cards();
        assert!(!step.intersects(item), "{step:?} and {item:?} at place {}", g.s.settings.card_place);
        g.tell(Msg::Shortcut(Shortcut::MoveCard));
    }
}

#[test]
fn a_group_brings_the_copy_and_the_filter_and_the_party_follow_it() {
    let mut g = Game::all_on();
    let tells = |g: &Game| {
        let said = Shared::of(&g.s.tracker, "Kess", 0).unwrap();
        let what = format!("{said:?}");
        assert!(!what.contains("Quietus") && !what.contains("(your copy)"), "{what}");
        said.needs
    };
    let of_copy = (g.filter(), tells(&g));
    g.s.tracker.use_group(0);
    g.settles();
    let of_sample = (g.filter(), tells(&g));
    assert!(g.s.tracker.build().is_sample() && !of_sample.0.contains("(your copy)"));
    assert!(of_copy.0.contains("Heavy Belt") && !of_sample.0.contains("Heavy Belt") && of_copy.1 != of_sample.1, "only the copy needs the belt");
    g.s.tracker.use_group(1);
    g.settles();
    assert!(g.s.tracker.own_copy().is_some() && (g.filter(), tells(&g)) == of_copy);
    // Without the change it is the build it was made from.
    g.s.undo_change(None);
    g.settles();
    let undone = g.filter();
    assert!(undone.lines().skip(2).eq(of_sample.0.lines().skip(2)), "{undone}");
}

#[test]
fn everything_is_still_on_after_a_restart() {
    let mut g = Game::all_on();
    let (build, copies) = (g.s.tracker.build().clone(), g.s.tracker.own_copy().unwrap().changes.clone());
    g.open_again();
    let s = &g.s;
    assert!(s.settings.hide_names && s.tracker.hide_names && s.settings.controller);
    assert_eq!((s.settings.modes, s.tracker.modes), (EVERY, EVERY));
    assert!(s.tracker.build().id == build.id && s.tracker.build().route == build.route && s.tracker.own_copy().unwrap().changes == copies);
    assert_eq!(s.tracker.saved.roster.groups.len(), 2);
    // The filter goes on by itself, and what the party needs is gone with the party.
    g.levels("Quietus", 45);
    let filter = g.filter();
    assert!(filter.contains("(your copy) at level 45") && !filter.contains("party member"), "{filter}");
}

#[test]
fn a_backup_from_elsewhere_does_not_show_the_names() {
    let mut there = Game::all_on();
    let file = there.dir.join("b.json");
    there.s.backup_to(&file);
    assert!(!there.s.backup.said.1, "{:?}", there.s.backup.said);
    let text = fs::read_to_string(&file).unwrap();
    for n in &NAMES[2..] {
        assert!(!text.contains(n), "{n} is in the backup");
    }

    let mut g = Game::new();
    g.s.hide_names(true);
    g.s.party.now = made_up("member");
    g.tell(Msg::LoadBackup(file));
    g.s.load_backup();
    assert!(!g.s.backup.said.1, "{:?}", g.s.backup.said);
    assert!(g.s.settings.hide_names && g.s.tracker.hide_names, "the switch is not in a backup, so it stays as it is here");
    assert_eq!((g.s.tracker.modes, g.s.settings.controller), (EVERY, true));
    assert_eq!(g.s.tracker.own_copy().map(|c| c.changes.len()), Some(3));
    assert!(matches!(g.s.party.now, Now::In(_)), "the party is not touched");
    assert!(g.s.settings.loot.wants.is_empty(), "nor is a filter made on this computer");
    g.no_names(&g.says());
    g.s.swap_back();
    assert_eq!((g.s.tracker.modes, g.s.settings.controller, g.s.settings.hide_names), (Modes::default(), false, true));
    assert!(g.s.tracker.build().is_sample());
}
