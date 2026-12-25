//! The list at the end of the campaign: a ready character, one with gaps, no save, an old one, hardcore and solo self-found.

use autobuild_core::build::Build;
use autobuild_core::data::{ENDGAME, GameData, GemKind};
use autobuild_core::log::Event;
use autobuild_core::pob::{Import, read_import};
use autobuild_core::ready::{DONE, Goals, Line, Mark};
use autobuild_core::tracker::{Modes, Saved, Section, Tracker};

const REFUGE: &str = "G_Endgame_Town";
const FULL: [(&str, f64); 6] = [("FireResist", 75.0), ("ColdResist", 75.0), ("LightningResist", 76.0), ("LightningResistOverCap", 12.0), ("ChaosResist", 5.0), ("SpiritUnreserved", 400.0)];
const KIT: [(&str, &str); 4] = [
    ("Boots", "Rarity: RARE\nFast Feet\nRough Greaves\nImplicits: 0\n30% increased Movement Speed"),
    ("Belt", "Rarity: RARE\nTight Fit\nHeavy Belt\nCharm Slots: 1\nImplicits: 0\n+90 to maximum Life"),
    ("Flask 1", "Rarity: MAGIC\nBubbling Ultimate Life Flask of the Foliage\nImplicits: 0\n50% increased Amount Recovered"),
    ("Charm 1", "Rarity: MAGIC\nRuby Charm of the Doctor\nImplicits: 0"),
];
fn at(minute: u32) -> String {
    format!("2026/12/20 {:02}:{:02}:00", minute / 60, minute % 60)
}
fn area(m: u32, id: &str) -> Event {
    Event::Area { at: at(m), level: 65, id: id.into(), seed: None }
}
/// An Infiltrator of level 65 who was seen from the start and is in the town after the campaign.
fn playing() -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    let level = |m, level| Event::Level { at: at(m), name: "Tester".into(), class: "Infiltrator".into(), level };
    t.feed(vec![level(1, 2), level(10, 65), area(11, REFUGE)]);
    t
}
fn collect(t: &mut Tracker) {
    for r in t.data.rewards.iter().filter(|r| r.act() != ENDGAME) {
        t.tick(&r.id, Some(true));
    }
}
/// A save as Path of Building writes it.
fn save(level: u8, stats: &[(&str, f64)], worn: &[(&str, &str)], config: &str) -> Import {
    let t = Tracker::new(Saved::default());
    let start = t.build().start(t.data);
    let nodes = format!("{start},{}", t.data.links(start)[0]);
    let stats: String = stats.iter().map(|(k, v)| format!(r#"<PlayerStat stat="{k}" value="{v}"/>"#)).collect();
    let items: String = worn.iter().enumerate().map(|(i, (_, text))| format!(r#"<Item id="{i}">{text}</Item>"#)).collect();
    let slots: String = worn.iter().enumerate().map(|(i, (slot, _))| format!(r#"<Slot name="{slot}" itemId="{i}"/>"#)).collect();
    let xml = format!(
        r#"<PathOfBuilding2><Build level="{level}" className="Shadow" ascendClassName="Infiltrator">{stats}</Build><Tree activeSpec="1"><Spec nodes="{nodes}"/></Tree><Items activeItemSet="1">{items}<ItemSet id="1">{slots}</ItemSet></Items><Config activeConfigSet="2"><ConfigSet id="1"><Input name="resistancePenalty" number="-10"/></ConfigSet><ConfigSet id="2">{config}</ConfigSet></Config></PathOfBuilding2>"#
    );
    read_import(&xml, at(12), None).unwrap()
}
fn with(level: u8, stats: &[(&str, f64)], worn: &[(&str, &str)]) -> Tracker {
    let mut t = playing();
    collect(&mut t);
    assert!(t.import(save(level, stats, worn, "")));
    t
}
fn missing(t: &Tracker) -> Vec<Line> {
    t.ready().into_iter().filter(|l| l.mark == Mark::Missing).collect()
}
#[track_caller]
fn line(t: &Tracker, title: &str) -> Line {
    t.ready().into_iter().find(|l| l.title.contains(title)).unwrap_or_else(|| panic!("no {title} in {:#?}", t.ready()))
}
fn first(t: &Tracker) -> (&str, &str) {
    (&t.steps[0].title, &t.steps[0].detail)
}
/// The usual save, with some numbers changed.
fn numbers(change: &[(&'static str, f64)]) -> Vec<(&'static str, f64)> {
    FULL.iter().filter(|f| change.iter().all(|c| c.0 != f.0)).chain(change).copied().collect()
}
fn wearing(slot: &'static str, item: Option<&'static str>) -> Vec<(&'static str, &'static str)> {
    KIT.into_iter().filter(|k| k.0 != slot).chain(item.map(|i| (slot, i))).collect()
}

/// The sample build has two charms and a slot from the campaign, so the kit above needs a second one.
fn ready() -> Tracker {
    with(65, &FULL, &[&KIT[..], &[("Charm 2", "Rarity: MAGIC\nStone Charm\nImplicits: 0"), ("Flask 2", "Rarity: MAGIC\nUltimate Mana Flask\nImplicits: 0")]].concat())
}

#[test]
fn a_ready_character_is_told_so() {
    let t = ready();
    assert!(t.ready().iter().all(|l| l.mark == Mark::Fine), "{:#?}", t.ready());
    assert_eq!(t.ready().len(), 7, "{:#?}", t.ready());
    assert_eq!(first(&t).0, "You are ready for maps");
}

#[test]
fn gaps_come_first_and_each_says_what_to_do() {
    let boots = "Rarity: RARE\nSlow Feet\nRough Greaves\nImplicits: 0\n10% increased Movement Speed";
    let t = with(65, &numbers(&[("FireResist", 41.0), ("ChaosResist", -7.0)]), &wearing("Boots", Some(boots)));
    let marks: Vec<Mark> = t.ready().iter().map(|l| l.mark).collect();
    assert!(marks.is_sorted() && marks.contains(&Mark::Fine), "{marks:?}");
    assert!(missing(&t).iter().all(|l| !l.todo.is_empty()));
    assert!(line(&t, "Fire resistance is 41% in maps, not 75%").todo.starts_with("Find 34% more"));
    assert_eq!(line(&t, "Chaos resistance is -7%").mark, Mark::Missing);
    assert_eq!(line(&t, "only 10% movement speed").go, Some(Section::Gear));
    assert_eq!(line(&t, "A charm slot is empty").mark, Mark::Missing);
    assert!(!t.ready().iter().any(|l| l.title.starts_with("Cold") || l.title.starts_with("Lightning")));
    assert!(first(&t).1.starts_with("Fire resistance"), "{:?}", t.steps[0]);
}

#[test]
fn a_save_from_the_campaign_is_counted_with_the_full_penalty() {
    let goals = Goals::get();
    assert_eq!((goals.penalty, goals.resistance), (60.0, 75.0));
    let mut t = playing();
    t.import(save(65, &FULL, &KIT, r#"<Input name="resistancePenalty" number="-50"/>"#));
    // Lightning had 12% to spare, so losing 10% leaves it full.
    let low: Vec<String> = missing(&t).into_iter().filter(|l| l.title.contains("resistance is")).map(|l| l.title).collect();
    assert_eq!(low, ["Fire resistance is 65% in maps, not 75%", "Cold resistance is 65% in maps, not 75%"]);
    assert!(line(&t, "Fire resistance").todo.contains("Your save says 75%, but maps take 10% more"));
    // The set in use decides, and without a word of it the save has the full penalty.
    assert_eq!(save(65, &FULL, &KIT, "").for_maps.unwrap().penalty, -60.0);
    assert_eq!(save(65, &FULL, &KIT, r#"<Input name="resistancePenalty" number="999"/>"#).for_maps.unwrap().penalty, -60.0);
}

#[test]
fn a_lowered_maximum_is_not_a_gap() {
    let t = with(65, &numbers(&[("FireResist", 70.0), ("FireResistOverCap", 20.0)]), &KIT);
    line(&t, "Fire, cold and lightning resistance are full");
}

#[test]
fn a_save_without_numbers_is_not_called_low() {
    let t = with(65, &[], &KIT);
    assert_eq!(line(&t, "does not say your resistances").mark, Mark::Check);
    assert!(!t.ready().iter().any(|l| l.title.contains("Spirit") || l.title.contains("Chaos")));
}

#[test]
fn a_build_of_another_class_is_named_as_the_reason() {
    let mut t = with(65, &FULL, &KIT);
    t.add(Build { id: "own-1".into(), class: "Witch".into(), ascendancy: String::new(), ..Build::sample() });
    assert_eq!(line(&t, "for another class").go, Some(Section::Builds));
    assert!(!t.ready().iter().any(|l| l.title.contains("does not know your gear")));
}

#[test]
fn without_a_save_the_rewards_still_count() {
    let mut t = playing();
    assert_eq!(line(&t, "does not know your gear").mark, Mark::Check);
    let many = line(&t, "campaign rewards are not in your log");
    assert_eq!((many.mark, many.go), (Mark::Missing, Some(Section::Campaign)));
    collect(&mut t);
    line(&t, "every reward from the campaign");
    assert_eq!(first(&t).0, "Get ready for maps: 1 thing to check");
    // One reward is a line that can be ticked.
    let r = t.data.rewards.iter().find(|r| r.kind == "spirit").unwrap();
    t.tick(&r.id, Some(false));
    let l = line(&t, "Not collected: +30 Spirit");
    assert_eq!((l.mark, l.tick.as_ref()), (Mark::Missing, Some(&r.id)));
    // The log never says that some were taken, so those are never missing.
    let unsaid = t.data.rewards.iter().find(|r| r.kind.is_empty()).unwrap();
    t.tick(&unsaid.id, Some(false));
    assert_eq!(line(&t, "The log never says whether you have one reward").mark, Mark::Check);
}

#[test]
fn a_log_that_began_later_does_not_say_what_is_missing() {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    t.feed(vec![Event::Level { at: at(10), name: "Tester".into(), class: "Infiltrator".into(), level: 65 }, area(11, REFUGE)]);
    assert_eq!(line(&t, "campaign rewards are not in your log").mark, Mark::Check);
}

#[test]
fn an_old_save_says_so_first() {
    // It was saved before the last level-up.
    let saved_at = |level| {
        let mut t = playing();
        assert!(t.import(Import { at: at(5), ..save(level, &FULL, &KIT, "") }));
        t
    };
    assert_eq!(missing(&saved_at(52))[0].title, "Your saved character is level 52, and you are 65");
    assert!(!saved_at(63).ready().iter().any(|l| l.title.contains("saved character")));
}

#[test]
fn a_save_that_an_earlier_version_read_is_read_again() {
    let new = save(65, &FULL, &KIT, "");
    let mut t = playing();
    assert!(t.import(Import { for_maps: None, ..new.clone() }));
    assert!(!t.ready().iter().any(|l| l.title.contains("flask") || l.title.contains("harm slot")), "{:#?}", t.ready());
    assert!(t.import(new.clone()));
    line(&t, "charm slot");
    assert!(!t.import(new), "it is only read again once");
    assert!(t.save().unwrap().for_maps.is_some());
}

#[test]
fn hardcore_asks_for_more_chaos_resistance() {
    let mut t = ready();
    assert!(missing(&t).is_empty());
    t.set_modes(Modes { hardcore: true, solo: false });
    assert_eq!(missing(&t).len(), 1);
    assert!(line(&t, "Chaos resistance is 5%").todo.contains("30%"));
    // Chaos Inoculation makes it not matter.
    let mut t = with(65, &numbers(&[("Life", 1.0), ("ChaosResist", 0.0)]), &KIT);
    t.set_modes(Modes { hardcore: true, solo: false });
    assert!(!t.ready().iter().any(|l| l.title.contains("Chaos")));
}

#[test]
fn solo_self_found_is_never_sent_to_the_market() {
    let mut t = playing();
    t.set_modes(Modes { solo: true, hardcore: true });
    t.import(save(52, &numbers(&[("FireResist", 0.0), ("SpiritUnreserved", -10.0)]), &[("Boots", "Rarity: NORMAL\nRough Greaves\nImplicits: 0"), KIT[1]], ""));
    assert!(missing(&t).len() > 5);
    for l in t.ready() {
        let text = format!("{} {}", l.title, l.todo).to_lowercase();
        assert!(!["market", "trade", "buy", "price"].iter().any(|w| text.contains(w)), "{text}");
    }
}

#[test]
fn spirit_is_held_against_the_buffs_the_build_wants() {
    let mut t = with(65, &numbers(&[("SpiritUnreserved", 0.0)]), &KIT);
    let buffs: Vec<_> = t.build().gems.iter().filter_map(|r| GameData::get().gem(&r.skill)).filter(|g| g.kind == GemKind::Spirit && g.spirit > 0 && t.data.skill_level(&g.name) <= 65).collect();
    assert!(!buffs.is_empty());
    let need: u32 = buffs.iter().map(|g| g.spirit).sum();
    let l = line(&t, &format!("You are {need} Spirit short for "));
    assert_eq!((l.mark, l.go), (Mark::Missing, Some(Section::Gear)));
    assert!(buffs.iter().all(|g| l.title.contains(&g.name)));
    // A reward that gives Spirit is the first place to go.
    let r = t.data.rewards.iter().find(|r| r.kind == "spirit").unwrap();
    t.tick(&r.id, Some(false));
    assert!(line(&t, "Spirit short").todo.contains(&r.zone));
    t.tick(&r.id, Some(true));
    // What the character already has is in Path of Building's number.
    for g in &buffs {
        t.tick(&format!("g:{}", g.name), Some(true));
    }
    line(&t, "Your Spirit is enough");
    line(&with(65, &numbers(&[("SpiritUnreserved", -15.0)]), &KIT), "Your buffs need 15 more Spirit");
    // Something that changes reservation makes the sum unsure.
    let boots = "Rarity: RARE\nFast Feet\nRough Greaves\nImplicits: 0\n30% increased Movement Speed\n10% increased Spirit Reservation Efficiency of Skills";
    let t = with(65, &numbers(&[("SpiritUnreserved", 0.0)]), &wearing("Boots", Some(boots)));
    assert_eq!(line(&t, "may need more Spirit").mark, Mark::Check);
}

#[test]
fn flasks_and_charms_are_looked_at() {
    let t = with(65, &FULL, &wearing("Flask 1", None));
    assert!(line(&t, "You have no life flask").todo.contains("an Ultimate Life Flask"));
    let t = with(65, &FULL, &wearing("Flask 1", Some("Rarity: MAGIC\nBubbling Giant Life Flask\nImplicits: 0")));
    assert!(line(&t, "Your Giant Life Flask is too small").todo.contains("Ultimate Life Flask"));
    // One size below the best is fine.
    let t = with(65, &FULL, &wearing("Flask 1", Some("Rarity: NORMAL\nTranscendent Life Flask\nImplicits: 0")));
    assert!(!t.ready().iter().any(|l| l.title.contains("Life Flask")));
    let t = with(65, &FULL, &wearing("Belt", Some("Rarity: NORMAL\nHeavy Belt\nCharm Slots: 3\nImplicits: 0")));
    line(&t, "3 charm slots are empty");
    // Some passives count empty slots.
    let t = with(65, &FULL, &wearing("Belt", Some("Rarity: UNIQUE\nOdd Belt\nHeavy Belt\nCharm Slots: 3\nImplicits: 0\n15 Spirit per Empty Charm Slot")));
    assert!(!t.ready().iter().any(|l| l.title.contains("charm slot")));
}

#[test]
fn the_step_comes_once_at_the_end_of_the_campaign() {
    let step = |t: &Tracker| t.steps.iter().position(|s| s.go == Some(Section::Ready));
    let low = |t: &Tracker| t.steps.iter().any(|s| s.title.starts_with("Raise your resistances") || s.title.contains("from earlier acts"));
    let mut t = playing();
    t.import(save(65, &numbers(&[("FireResist", 30.0)]), &KIT, ""));
    assert_eq!(step(&t), Some(0));
    assert!(!low(&t), "the list names those");
    // A hideout that was claimed on the way is not the first map.
    t.feed(vec![area(18, "MapHideoutShoreline_Claimable"), area(19, REFUGE)]);
    assert_eq!(step(&t), Some(0));
    // It goes when it is done, and the usual steps come back.
    t.tick(DONE, Some(true));
    assert!(step(&t).is_none() && low(&t));
    t.tick(DONE, None);
    assert_eq!(step(&t), Some(0));
    // The first map ends it too, also back in town. The list can still be opened.
    t.feed(vec![area(20, "MapBloomingField")]);
    assert!(step(&t).is_none() && low(&t));
    t.feed(vec![area(21, REFUGE)]);
    assert!(step(&t).is_none() && !t.ready().is_empty());

    let mut t = Tracker::new(Saved::default());
    t.live = true;
    t.feed(vec![Event::Level { at: at(10), name: "Tester".into(), class: "Infiltrator".into(), level: 64 }, area(11, "G6_6_2")]);
    assert!(step(&t).is_none(), "the campaign is not over");
}

#[test]
fn a_save_for_another_class_is_not_used() {
    let mut t = playing();
    t.import(save(65, &numbers(&[("FireResist", 0.0)]), &KIT, ""));
    t.feed((2..66).map(|l| Event::Level { at: at(30), name: "Other".into(), class: "Witch".into(), level: l }).collect());
    t.choose_character("Other");
    assert_eq!(t.me.as_ref().unwrap().class, "Witch");
    assert!(!t.ready().is_empty() && !t.ready().iter().any(|l| l.title.contains("Fire resistance")), "{:#?}", t.ready());
}

#[test]
fn a_save_that_fits_two_characters_is_asked_about() {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    // Far enough apart that nobody looks like a party.
    let level = |m, name: &str, level| Event::Level { at: at(m), name: name.into(), class: "Infiltrator".into(), level };
    t.feed(vec![level(60, "Other", 65), level(600, "Tester", 65), area(601, REFUGE)]);
    t.import(Import { at: at(700), ..save(65, &FULL, &KIT, "") });
    assert_eq!(line(&t, "whose save it has").mark, Mark::Check);
    let class = t.build().class.clone();
    let me = t.me.as_ref().unwrap().name.clone();
    t.give_save(&class, &me);
    line(&t, "resistance are full");
}
