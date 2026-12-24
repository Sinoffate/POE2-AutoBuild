//! Characters are kept up to date with each new event. That must give the same as reading the whole log again, and stay quick when the log is long.

use autobuild_core::character::{Characters, derive};
use autobuild_core::data::GameData;
use autobuild_core::log::{Event, Log};
use autobuild_core::tracker::{Saved, Tracker};
use std::time::Instant;

/// Numbers that look random and are the same on every run.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides
    }
}
fn stamp(secs: usize) -> String {
    let days = secs / 86400;
    format!("{:04}/{:02}/{:02} {:02}:{:02}:{:02}", 2025 + days / 336, days / 28 % 12 + 1, days % 28 + 1, secs / 3600 % 24, secs / 60 % 60, secs % 60)
}

struct Player {
    name: String,
    class: &'static str,
    level: u8,
    tree: Vec<u32>,
}
impl Player {
    fn level_up(&mut self, at: String) -> Event {
        self.level = (self.level + 1).min(99);
        Event::Level { at, name: self.name.clone(), class: self.class.into(), level: self.level }
    }
    /// Takes a node next to the start or to one it has.
    fn take(&mut self, at: String, d: &GameData, dice: &mut Dice) -> Event {
        let start = d.class(self.class).map_or(d.nodes[0].id, |c| c.start);
        let from = if self.tree.is_empty() || dice.roll(6) == 0 { start } else { self.tree[dice.roll(self.tree.len())] };
        let near: Vec<u32> = d.links(from).iter().copied().filter(|i| d.node(*i).is_some()).collect();
        let id = near.get(dice.roll(near.len().max(1))).copied().unwrap_or(d.nodes[0].id);
        self.tree.push(id);
        Event::Take { at, key: d.node(id).unwrap().key.clone() }
    }
}

/// Up to six people who play in turns or together, start over under the same name, change class and take points back.
#[test]
fn each_new_event_gives_the_same_as_the_whole_log() {
    const CLASSES: [&str; 8] = ["Warrior", "Titan", "Ranger", "Witch", "Infernalist", "Monk", "Invoker", "Not a class"];
    let d = GameData::get();
    let (mut switched, mut left_out) = (0, 0);
    for seed in 1..=60 {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed));
        let mut all: Vec<Player> = (0..1 + dice.roll(6)).map(|i| Player { name: format!("P{i}"), class: CLASSES[dice.roll(8)], level: 1, tree: vec![] }).collect();
        let (mut now, mut who, mut wanted) = (0, 0, "Witch");
        let (mut log, mut kept) = (Log::default(), Characters::default());
        for step in 0..200 {
            now += [5, 60, 400, 2000, 9000][dice.roll(5)];
            let at = stamp(now);
            match dice.roll(20) {
                0..=5 => {
                    let x = if dice.roll(3) == 0 { dice.roll(all.len()) } else { who };
                    if dice.roll(25) == 0 {
                        (all[x].level, all[x].tree) = (1, vec![]);
                    }
                    if dice.roll(12) == 0 {
                        all[x].class = CLASSES[dice.roll(8)];
                    }
                    log.push(all[x].level_up(at));
                }
                6..=10 => log.push(all[who].take(at, d, &mut dice)),
                11 | 12 => {
                    let key = all[who].tree.pop().map_or("nothing", |i| &d.node(i).unwrap().key).to_owned();
                    log.push(Event::Drop { at, key });
                }
                13 | 14 => log.push(Event::Area { at, level: 1, id: d.rewards[dice.roll(d.rewards.len())].area.clone(), seed: None }),
                15 => {
                    let text = ["2 Weapon Set Passive Skill Points", "2 Passive Skill Points", "+30 to Spirit", "+10% to Cold Resistance"][dice.roll(4)];
                    log.push(Event::Gain { at, text: text.into() });
                }
                16 => log.push(Event::Away { at }),
                17 => log.push(Event::Place { name: "Somewhere".into() }),
                18 => who = dice.roll(all.len()),
                _ => wanted = ["Witch", "Warrior", "Monk"][dice.roll(3)],
            }
            // Sometimes several events come at once.
            if seed % 4 == 0 && dice.roll(3) > 0 {
                continue;
            }
            let fits = |c: &str| d.class(c).is_some_and(|c| c.name == wanted);
            kept.update(&log, d, fits);
            let whole = derive(&log, d, fits);
            assert_eq!((&kept.all, &kept.current), (&whole.all, &whole.current), "seed {seed}, step {step}");
            switched += usize::from(whole.all.iter().filter(|c| !c.points.is_empty()).count() > 1);
            left_out += usize::from(whole.all.len() < all.iter().filter(|p| p.level > 1).count());
        }
    }
    assert!(switched > 1000 && left_out > 1000, "{switched} {left_out}"); // the logs were not too plain
}

fn events(list: impl IntoIterator<Item = Event>) -> Log {
    let mut log = Log::default();
    list.into_iter().for_each(|e| log.push(e));
    log
}
fn level(minute: usize, name: &str, class: &str, level: u8) -> Event {
    Event::Level { at: stamp(minute * 60), name: name.into(), class: class.into(), level }
}

#[test]
fn what_came_before_the_first_level_up_goes_to_that_character() {
    let d = GameData::get();
    let key = d.node(d.links(d.class("Witch").unwrap().start)[0]).unwrap().key.clone();
    let mut log = events([Event::Area { at: stamp(0), level: 1, id: "G1_1".into(), seed: None }, Event::Take { at: stamp(60), key: key.clone() }, Event::Gain { at: stamp(120), text: "2 Passive Skill Points".into() }]);
    let mut kept = Characters::default();
    kept.update(&log, d, |_| true);
    assert!(kept.all.is_empty());
    log.push(level(3, "Hexer", "Witch", 5));
    kept.update(&log, d, |_| true);
    let c = kept.get("Hexer").unwrap();
    assert_eq!((c.zones.as_slice(), c.points.len(), c.have.contains(&key), c.quest_points), (["G1_1".to_owned()].as_slice(), 1, true, 2));
}

/// The points decide which of two party members you are. They are compared with the tree of the last class that had the name.
#[test]
fn a_new_class_under_an_old_name_counts_for_all_its_points() {
    let d = GameData::get();
    let key = d.node(d.links(d.class("Warrior").unwrap().start)[0]).unwrap().key.clone();
    let mut log = events([level(0, "Me", "Monk", 3), Event::Take { at: stamp(30), key }]);
    for i in 1..6 {
        log.push(level(i * 4, "Friend", "Ranger", 10 + i as u8));
        log.push(level(i * 4 + 1, "Friend", "Ranger", 20 + i as u8));
        log.push(level(i * 4 + 2, "Me", if i < 5 { "Monk" } else { "Warrior" }, 3 + i as u8));
    }
    let who = |log: &Log| derive(log, d, |_| true).all.into_iter().map(|c| c.name).collect::<Vec<_>>();
    assert_eq!(who(&log), ["Me"]);
    log.events.pop();
    assert_eq!(who(&log), ["Friend"]);
}

/// Characters with many maps, and party members who level up beside them on the way through the campaign.
fn long(characters: usize, maps: usize, friends: usize, d: &GameData) -> Log {
    const CLASSES: [&str; 6] = ["Warrior", "Ranger", "Witch", "Mercenary", "Sorceress", "Monk"];
    let (mut now, mut dice, mut log) = (0, Dice(7), Log::default());
    let mut at = |secs| {
        now += secs;
        stamp(now)
    };
    for c in 0..characters {
        let mut me = Player { name: format!("Hero{c}"), class: CLASSES[c % 6], level: 1, tree: vec![] };
        let mut party: Vec<Player> = vec![];
        for level in 2..=95 {
            if friends > 0 && level < 65 && level % (64 / friends).max(1) == 0 {
                party = vec![Player { name: format!("Friend{c}of{level}"), class: CLASSES[level % 6], level: level as u8, tree: vec![] }];
            }
            for i in 0..if level < 65 { 4 } else { maps / 31 } {
                let id = if level < 65 { format!("G{}_{}", level / 11 + 1, i + 1) } else { ["HideoutFelled", "MapMire", "HideoutFelled", "MapCrypt"][i % 4].into() };
                log.push(Event::Area { at: at(200), level: 60, id, seed: None });
            }
            log.push(me.level_up(at(30)));
            log.push(me.take(at(5), d, &mut dice));
            party.iter_mut().filter(|_| level < 65).for_each(|p| log.push(p.level_up(at(60))));
        }
        log.push(Event::Away { at: at(3600) });
    }
    log
}

#[test]
#[ignore = "only measures"]
fn speed() {
    let d = GameData::get();
    println!("\n| Events | Names | An area, ms | A point | A level-up | A new party member, slowest of 3 | At the start |\n| --- | --- | --- | --- | --- | --- | --- |");
    for (characters, maps, friends) in [(1, 1000, 0), (3, 1000, 20), (8, 1500, 20), (15, 3000, 0), (15, 3000, 20), (15, 3000, 50)] {
        let log = long(characters, maps, friends, d);
        let start = Instant::now();
        let events = log.events.len();
        let mut t = Tracker::resume(Saved::default(), log);
        let start = start.elapsed();
        let names = t.names().len();
        let (mut now, mut dice) = (400_000_000, Dice(9));
        let mut me = Player { name: format!("Hero{}", characters - 1), class: "Witch", level: 95, tree: vec![] };
        me.class = ["Warrior", "Ranger", "Witch", "Mercenary", "Sorceress", "Monk"][(characters - 1) % 6];
        let mut time = |n: usize, make: &mut dyn FnMut(String, &mut Dice) -> Event| {
            let mut all: Vec<f64> = (0..n)
                .map(|_| {
                    now += 700;
                    let e = make(stamp(now), &mut dice);
                    let start = Instant::now();
                    t.feed(vec![e]);
                    start.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            all.sort_by(f64::total_cmp);
            all
        };
        let area = time(15, &mut |at, _| Event::Area { at, level: 60, id: "MapMire".into(), seed: None })[7];
        let point = time(15, &mut |at, dice| me.take(at, d, dice))[7];
        let level = time(15, &mut |at, _| me.level_up(at))[7];
        let mut friend = Player { name: "New".into(), class: "Witch", level: 90, tree: vec![] };
        let party = time(3, &mut |at, _| friend.level_up(at))[2];
        println!("| {events} | {names} | {area:.2} | {point:.2} | {level:.2} | {party:.2} | {:.0} |", start.as_secs_f64() * 1000.0);
    }
}
