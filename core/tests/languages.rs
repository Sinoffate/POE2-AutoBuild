//! The log of a game in each of its languages. The app's own text stays English.
//!
//! No line here is from a real Path of Exile 2 log. `KNOWN` has the sentences of Path of Exile 1 as poe-log-events 4.0.0
//! (MIT) reads them, with a made-up name and level. The Spanish and Portuguese ones are also quoted from real players' logs.
//! `MADE_UP` has sentences written for these tests. The reward sentences are all made up around the game's own words.

use autobuild_core::data::GameData;
use autobuild_core::language::languages;
use autobuild_core::log::{Event, parse};
use autobuild_core::tracker::{Saved, Section, Tracker};

const AT: &str = "2026/12/20 10:00:00";

const KNOWN: [(&str, &str, &str); 8] = [
    ("German", "Bob (Hexe) hat Stufe 12 erreicht.", "Witch"),
    ("German", "Bob (Titan) hat Stufe 12 erreicht.", "Titan"),
    ("French", "Bob (Mage de sang) a atteint le niveau 12", "Blood Mage"),
    ("Spanish", "Bob (Sombra) es ahora nivel 12", "Shadow"),
    ("Portuguese", "Bob (Mercenário) chegou no nível 12", "Mercenary"),
    ("Russian", "Bob (Ведьма) достигает 12 уровня", "Witch"),
    ("Thai", "ตอนนี้ Bob (Witch) เข้าสู่เลเวล 12 แล้ว", "Witch"),
    ("Korean", "Bob(위치) 님이 12레벨이 되었습니다.", "Witch"),
];
const MADE_UP: [(&str, &str, &str); 3] =
    [("Japanese", "Bob (ウィッチ) がレベル12になりました", "Witch"), ("Turkish", "Bob (Cadı) artık 12. seviye", "Witch"), ("Turkish", "Bob (Kitava'nın Demircisi) 12. Seviyeye ulaştı", "Smith of Kitava")];

fn line(text: &str) -> Option<Event> {
    parse(&format!("{AT} 123 abc [INFO Client 42] {text}\r\n"))
}
fn level(class: &str) -> Option<Event> {
    Some(Event::Level { at: AT.into(), name: "Bob".into(), class: class.into(), level: 12 })
}
fn gain(text: &str) -> Option<Event> {
    Some(Event::Gain { at: AT.into(), text: text.into() })
}

#[test]
fn a_level_up_is_read_in_every_language() {
    for (language, text, class) in KNOWN.iter().chain(&MADE_UP) {
        assert_eq!(line(&format!(": {text}")), level(class), "{language}: {text}");
        assert_eq!(line(&format!(": <<set:MS>><<set:M>>{text}")), level(class), "{language}: {text}");
    }
    for l in languages() {
        assert!(KNOWN.iter().chain(&MADE_UP).any(|s| s.0 == l.name), "{} has no sample", l.name);
    }
}

#[test]
fn every_class_has_its_name_in_every_language() {
    let data = GameData::get();
    let mut want: Vec<&str> = data.classes.iter().flat_map(|c| c.ascendancies.iter().chain([&c.name])).map(String::as_str).collect();
    want.sort_unstable();
    for l in languages() {
        let mut have: Vec<&str> = l.classes.values().map(String::as_str).collect();
        have.sort_unstable();
        assert_eq!(have, want, "{}", l.name);
    }
}

#[test]
fn a_reward_is_read_as_the_english_one() {
    for (text, english) in [
        ("Ihr habt +30 zu Wille erhalten.", "+30 to Spirit"),
        ("Vous avez reçu +10 % à la Résistance au froid.", "+10% to Cold Resistance"),
        ("Has recibido vida máxima aumentada un 5 %", "5% increased maximum Life"),
        ("Você recebeu +40 de Espírito", "+40 to Spirit"),
        ("Вы получили +20 к максимуму здоровья", "+20 to maximum Life"),
        ("คุณได้รับ ค่าต้านทาน ไฟ +10%", "+10% to Fire Resistance"),
        ("정신력 +30 획득", "+30 to Spirit"),
        ("雷耐性 +10% を獲得した", "+10% to Lightning Resistance"),
        ("Ruha +30 kazandın", "+30 to Spirit"),
        // Weapon set points, with a number or a word for it.
        ("Ihr habt zwei Waffenset-Fertigkeitspunkte erhalten.", "2 Weapon Set Passive Skill Points"),
        ("Ihr habt einen Waffenset-Fertigkeitspunkt erhalten.", "1 Weapon Set Passive Skill Point"),
        ("Vous avez reçu 2 Points de Talent d’Ensemble d’armes", "2 Weapon Set Passive Skill Points"),
        ("Has recibido dos puntos de habilidades pasivas de set de arma", "2 Weapon Set Passive Skill Points"),
        ("Você recebeu 2 pontos de habilidades passivas de conjunto de armas", "2 Weapon Set Passive Skill Points"),
        ("Вы получили два очка пассивных умений для набора оружия", "2 Weapon Set Passive Skill Points"),
        ("คุณได้รับ แต้มพาสซีฟชุดอาวุธ 2 แต้ม", "2 Weapon Set Passive Skill Points"),
        ("무기 세트 패시브 스킬 포인트 2포인트 획득", "2 Weapon Set Passive Skill Points"),
        ("2 武器セットパッシブスキルポイントを獲得した", "2 Weapon Set Passive Skill Points"),
        ("İki silah seti pasif yetenek puanı kazandın", "2 Weapon Set Passive Skill Points"),
    ] {
        assert_eq!(line(&format!(": {text}")), gain(english), "{text}");
    }
}

#[test]
fn other_lines_are_not_mistaken_for_one() {
    for text in [
        // Chat, however it is worded.
        "#Eve: Bob (Hexe) hat Stufe 12 erreicht.",
        "Eve: Bob(위치) 님이 12레벨이 되었습니다.",
        "@From Eve: : Ihr habt +30 zu Wille erhalten.",
        // A class nobody has, no level, no number, or more than one.
        ": Bob (Freund) hat Stufe 12 erreicht.",
        ": Bob (Hexe) ist 12 Minuten weg",
        ": Bob (Hexe) hat Stufe erreicht.",
        ": Bob (Hexe) hat Stufe 12 von 100",
        ": Bob (Hexe) hat Stufe 112 erreicht.",
        ": Bob (Witch) has 12 friends",
        // Not received, another amount, or the count of all points.
        ": +30 zu Wille",
        ": Ihr habt +130 zu Wille erhalten.",
        ": Вы получили 15% увеличение максимума здоровья",
        ": Ihr habt 24 Waffenset-Fertigkeitspunkte erhalten.",
        ": 무기 세트 패시브 스킬 포인트 획득",
        ": <<",
        ": (",
        ": )(",
    ] {
        assert_eq!(line(text), None, "{text}");
    }
}

fn started(events: Vec<Event>) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    t.feed(events);
    t
}

#[test]
fn a_german_player_is_followed_and_rewards_tick_themselves() {
    let area = r#"Generating level 11 area "G1_12" with seed 5"#;
    let t = started([": Bob (Schatten) hat Stufe 12 erreicht.", area, ": Ihr habt +30 zu Wille erhalten."].iter().filter_map(|l| line(l)).collect());
    let me = t.me.as_ref().unwrap();
    assert_eq!((me.class.as_str(), me.level), ("Shadow", 12));
    assert!(me.rewards.contains("r2"), "{:?}", me.rewards);
}

#[test]
fn a_language_the_app_cannot_read_is_said_plainly() {
    let point = "Successfully allocated passive skill id: evasion1, name: x";
    let t = started([": Bob (Strega) ha raggiunto il livello 12", point].iter().filter_map(|l| line(l)).collect());
    assert!(t.me.is_none());
    let s = &t.steps[0];
    assert_eq!(s.go, Some(Section::Connect));
    assert!(s.title.contains("no level-ups") && s.detail.contains("not supported"), "{s:?}");
    assert!(s.detail.contains("English, German") && languages().iter().all(|l| s.detail.contains(&l.name)), "{s:?}");
    // A game that has just begun is no reason to say it.
    assert_eq!(started(vec![]).steps[0].title, "Connect your character");
}
