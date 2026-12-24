//! The numbers of a character from one save in Path of Building to the next, and whose they are.

use autobuild_core::log::Event;
use autobuild_core::over_time::{Kind, MOST, OverTime, Point};
use autobuild_core::pob::{Import, Origin, read_import};
use autobuild_core::tracker::{Saved, Tracker};
use serde_json::Value;

fn at(hour: u32) -> String {
    format!("2026/{:02}/{:02} {:02}:00:00", 1 + hour / 24 / 28, 1 + hour / 24 % 28, hour % 24)
}
fn new() -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    t.keep_over_time(OverTime::default());
    t
}
fn plays(t: &mut Tracker, name: &str, level: u8, hour: u32) {
    t.feed(vec![Event::Level { at: at(hour), name: name.into(), class: "Shadow".into(), level }]);
}
/// A save as Path of Building writes it. The skill counts from 1.
fn xml(level: u8, life: u32, skill: usize, stats: &str, gloves: &str, more: &str) -> String {
    let t = Tracker::new(Saved::default());
    let start = t.data.class("Shadow").unwrap().start;
    let near = t.data.links(start)[0];
    format!(
        r#"<PathOfBuilding2><Build level="{level}" className="Shadow" ascendClassName="None" mainSocketGroup="{skill}"><PlayerStat stat="Life" value="{life}"/><PlayerStat stat="FireResist" value="-12"/>{stats}</Build>
<Tree activeSpec="1"><Spec nodes="{start},{near}{more}"/></Tree>
<Skills activeSkillSet="1"><SkillSet id="1"><Skill mainActiveSkill="1"><Gem nameSpec="Spark" level="5"/></Skill><Skill mainActiveSkill="2"><Gem nameSpec="Arc" level="3"/><Gem nameSpec="Fireball" level="3"/></Skill></SkillSet></Skills>
<Items activeItemSet="1"><Item id="1">Rarity: RARE
{gloves}
Suede Bracers
Implicits: 0
+30 to maximum Life</Item><ItemSet id="1"><Slot name="Gloves" itemId="1"/></ItemSet></Items></PathOfBuilding2>"#
    )
}
fn read(xml: &str, hour: u32, file: &str) -> Import {
    Import { origin: Some(Origin::File(file.into())), ..read_import(xml, at(hour), Some(file.into())).unwrap() }
}
fn save(level: u8, life: u32, hour: u32, file: &str) -> Import {
    read(&xml(level, life, 1, r#"<PlayerStat stat="TotalDPS" value="100"/>"#, "Old Grip", ""), hour, file)
}
fn life(t: &Tracker, who: Option<&str>) -> Vec<u64> {
    t.points(who).iter().map(|p| p.numbers.life).collect()
}
fn damage(skill: usize, stats: &str) -> Option<(Kind, String, u64)> {
    read(&xml(5, 100, skill, stats, "Old Grip", ""), 1, "a.xml").damage.map(|d| (d.kind, d.name(), d.value))
}

#[test]
fn each_changed_save_is_a_point() {
    let mut t = new();
    plays(&mut t, "Main", 20, 1);
    for (life, hour) in [(500, 2), (500, 3), (550, 4)] {
        assert!(t.import(save(20, life, hour, "a.xml")));
    }
    // The one in the middle changed no number.
    assert_eq!(life(&t, Some("Main")), [500, 550]);
    assert_eq!(t.points(Some("Main"))[0].numbers.resistances, [Some(-12), None, None, None]);
    assert!(t.over_time_changed);
}

#[test]
fn says_what_was_different() {
    let mut t = new();
    plays(&mut t, "Main", 20, 1);
    t.import(save(20, 500, 2, "a.xml"));
    t.import(read(&xml(22, 600, 1, "", "New Grip", ",900001,900002").replace("Arc", "Comet"), 3, "a.xml"));
    let p = t.points(Some("Main"));
    assert_eq!(p[1].changes_since(p[0]), ["Level 20 to 22", "2 passives taken", "Gloves: New Grip", "Gems added: Comet", "Gems removed: Arc"]);
    assert_eq!(p[0].changes_since(p[1])[1..3], ["2 passives refunded", "Gloves: Old Grip"]);
    assert!(p[0].changes_since(p[0]).is_empty());
    assert_eq!(p[0].day(), "January 1");
}

#[test]
fn damage_is_named_as_path_of_building_counted_it() {
    let stat = |k: &str, v: &str| format!(r#"<PlayerStat stat="{k}" value="{v}"/>"#);
    let second = |v| Some((Kind::Second, "DPS with Spark".to_owned(), v));
    assert_eq!(damage(1, &stat("TotalDPS", "100.4")), second(100));
    // A save without the whole has the parts.
    assert_eq!(damage(1, &(stat("TotalDPS", "100") + &stat("TotalDot", "50"))), second(150));
    assert_eq!(damage(1, &(stat("TotalDPS", "100") + &stat("CombinedDPS", "300"))), second(300));
    // The second skill of the second group.
    assert_eq!(damage(2, &stat("AverageDamage", "900")), Some((Kind::Use, "Damage per use with Fireball".into(), 900)));
    assert_eq!(damage(1, &(stat("TotalDPS", "100") + &stat("FullDPS", "700"))), Some((Kind::Full, "Full DPS".into(), 700)));
    assert_eq!(damage(1, &(stat("TotalDPS", "0") + r#"<MinionStat stat="TotalDPS" value="80"/>"#)), Some((Kind::Minions, "Minion DPS with Spark".into(), 80)));
    // As Path of Building saves Viper Strike, Incinerate and Arctic Armour, the first with impale, which it adds to one use.
    let all = |stats: &[(&str, &str)]| stats.iter().map(|(k, v)| stat(k, v)).collect::<String>();
    let viper = all(&[("AverageDamage", "6.4"), ("TotalDPS", "10.0"), ("TotalDot", "0"), ("PoisonDPS", "24.0"), ("TotalDotDPS", "24.0"), ("WithImpaleDPS", "90"), ("CombinedAvg", "102.5"), ("FullDPS", "0")]);
    assert_eq!(damage(1, &viper), second(34));
    assert_eq!(damage(1, &all(&[("AverageHit", "0"), ("TotalDPS", "0"), ("TotalDot", "49.6"), ("TotalDotDPS", "50.2"), ("CombinedAvg", "2.6")])), second(50));
    assert_eq!(damage(1, &all(&[("AverageHit", "53.6"), ("TotalDPS", "0"), ("TotalDotDPS", "0"), ("CombinedDPS", "0")])), None);
    let once = all(&[("AverageDamage", "900"), ("TotalDPS", "0"), ("TotalDotDPS", "0"), ("CombinedAvg", "950")]);
    assert_eq!(damage(1, &once), Some((Kind::Use, "Damage per use with Spark".into(), 950)));
    assert_eq!(damage(9, &stat("TotalDPS", "100")), Some((Kind::Second, "DPS".into(), 100)));
    for none in ["inf", "nan", "0", "x"] {
        assert_eq!(damage(1, &stat("TotalDPS", none)), None, "{none}");
    }
}

#[test]
fn each_character_has_its_own() {
    let mut t = new();
    plays(&mut t, "Main", 61, 1);
    plays(&mut t, "Second", 30, 5);
    t.import(save(61, 1000, 7, "Main.xml"));
    t.import(save(30, 400, 8, "Second.xml"));
    t.import(save(61, 1100, 9, "Main.xml"));
    assert_eq!((life(&t, Some("Main")), life(&t, Some("Second"))), (vec![1000, 1100], vec![400]));
    // The file goes to another character. What was in it before stays with the first.
    t.import(save(30, 450, 10, "Main.xml"));
    assert_eq!((life(&t, Some("Main")), life(&t, Some("Second"))), (vec![1000, 1100], vec![400, 450]));
}

#[test]
fn a_plan_is_not_the_character() {
    let mut t = new();
    plays(&mut t, "Main", 30, 1);
    t.import(save(30, 400, 2, "Main.xml"));
    t.import(save(92, 3000, 3, "Plan.xml"));
    // The log says so at the next level.
    plays(&mut t, "Main", 31, 5);
    t.import(save(31, 420, 6, "Main.xml"));
    assert_eq!(life(&t, Some("Main")), [400, 420]);
}

#[test]
fn points_follow_the_answer_about_whose_a_save_is() {
    let mut t = new();
    // Before the log names anyone, they show without a name.
    t.import(save(60, 1000, 1, "Main.xml"));
    t.import(save(61, 1100, 2, "Main.xml"));
    assert_eq!(life(&t, None), [1000, 1100]);
    plays(&mut t, "Main", 61, 3);
    assert_eq!((life(&t, None), life(&t, Some("Main"))), (vec![], vec![1000, 1100]));
    plays(&mut t, "Second", 60, 9);
    t.import(save(61, 1200, 10, "Main.xml"));
    assert_eq!(life(&t, Some("Main")), [1000, 1100, 1200]);
    // The player knows better.
    t.give_save("Shadow", "Second");
    assert_eq!(life(&t, Some("Second")), [1000, 1200]);
    // At that time the second one was not at level 61 yet.
    assert_eq!(life(&t, Some("Main")), [1100]);
}

#[test]
fn a_removed_point_stays_away_and_can_come_back() {
    let mut t = new();
    plays(&mut t, "Main", 20, 1);
    for h in 2..5 {
        t.import(save(20, 100 * h, h, "a.xml"));
    }
    let p: Point = t.points(Some("Main"))[1].clone();
    let gone = t.remove_point(&p).unwrap();
    assert_eq!(life(&t, Some("Main")), [200, 400]);
    // Starting again with what was kept does not read the newest save into it again.
    let last = t.points(Some("Main"))[1].clone();
    t.remove_point(&last);
    let kept: OverTime = serde_json::from_str(&serde_json::to_string(&t.over_time).unwrap()).unwrap();
    let mut t = Tracker::new(t.saved.clone());
    t.keep_over_time(kept);
    assert_eq!(life(&t, Some("Main")), [200]);
    t.put_point_back(gone);
    assert_eq!(life(&t, Some("Main")), [200, 300]);
}

#[test]
fn an_update_begins_with_the_save_that_is_there() {
    let mut t = new();
    plays(&mut t, "Main", 20, 1);
    let new = save(20, 500, 2, "a.xml");
    // An earlier version did not read the damage.
    t.saved.imports.insert("Shadow".into(), Import { damage: None, ..new.clone() });
    let mut t = Tracker::resume(t.saved, t.log);
    t.keep_over_time(OverTime::default());
    assert_eq!(life(&t, Some("Main")), [500]);
    assert!(t.import(new.clone()));
    assert!(!t.import(new));
    let p = t.points(Some("Main"));
    assert_eq!((p.len(), p[0].numbers.damage.as_ref().unwrap().value), (1, 100));
}

#[test]
fn there_is_a_limit_and_the_first_and_last_stay() {
    let mut t = new();
    plays(&mut t, "Main", 20, 0);
    for h in 1..=100 {
        t.import(save(20, 100 + h, h, "a.xml"));
    }
    let all = life(&t, Some("Main"));
    assert_eq!((all.len(), all[0], all[MOST - 1]), (MOST, 101, 200));
    assert!(all.is_sorted());
}

#[test]
fn a_file_from_anyone_is_checked() {
    let mut t = new();
    plays(&mut t, "Main", 20, 1);
    t.import(save(20, 500, 2, "a.xml"));
    let good = serde_json::to_value(&t.over_time).unwrap();
    assert!(!good.to_string().contains("a.xml"), "no path in it: {good}");
    let with = |change: &dyn Fn(&mut Value)| {
        let mut v = good.clone();
        change(&mut v["points"][0]);
        serde_json::from_value::<OverTime>(v).unwrap().checked()
    };
    assert_eq!(with(&|_| {}), t.over_time);
    for (key, bad) in [("at", Value::from("yesterday")), ("at", "2026/12/2ä 10:00:0".into()), ("level", 0.into()), ("level", 101.into()), ("class", "\n".into())] {
        assert!(with(&|p| p[key] = bad.clone()).is_empty(), "{key} {bad}");
    }
    let huge = with(&|p| {
        p["numbers"]["life"] = u64::MAX.into();
        p["numbers"]["resistances"][0] = i32::MIN.into();
        p["who"] = "Ma\u{202e}in".into();
    });
    let huge = serde_json::to_value(huge).unwrap()["points"][0].clone();
    assert_eq!((&huge["who"], &huge["numbers"]["resistances"][0]), (&"Main".into(), &(-1000).into()));
    assert!(huge["numbers"]["life"].as_u64().unwrap() < 1 << 51);
}

#[test]
fn a_file_with_far_too_many_points_loads_at_once() {
    let mut t = new();
    plays(&mut t, "Main", 20, 1);
    t.import(save(20, 500, 2, "a.xml"));
    let mut v = serde_json::to_value(&t.over_time).unwrap();
    let one = v["points"][0].clone();
    // About what fits in the largest backup.
    let many = (0..20_000).map(|i| {
        let mut p = one.clone();
        p["at"] = format!("2026/{:02}/{:02} {:02}:{:02}:00", 1 + i / 40_320, 1 + i / 1440 % 28, i / 60 % 24, i % 60).into();
        p
    });
    v["points"] = many.collect();
    let began = std::time::Instant::now();
    let kept = serde_json::from_value::<OverTime>(v).unwrap().checked();
    assert!(began.elapsed() < std::time::Duration::from_secs(60), "{:?}", began.elapsed());
    assert_eq!(kept.names().count(), MOST);
}
