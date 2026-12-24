//! The loot filter: only names the game knows, nothing hidden, and the player's own filters left as they are.

use autobuild_core::build::Build;
use autobuild_core::items::ItemData;
use autobuild_core::loot::{COLOURS, FILE, Kept, Kind, Member, Theirs, Want, found, keep, rules, save, wants};
use autobuild_core::pob::Item;
use autobuild_core::tracker::{Saved, Tracker, gem_key};
use std::fs;
use std::path::PathBuf;

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("autobuild-loot-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("OnlineFilters")).unwrap();
        Folder(d)
    }
    fn put(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }
    fn ours(&self) -> String {
        fs::read_to_string(self.0.join(FILE)).unwrap()
    }
    fn found(&self, name: &str) -> Theirs {
        found(&self.0).into_iter().find(|t| t.name == name).unwrap()
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn at(level: u8) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.browse = Some(level);
    t.refresh();
    t
}
/// Follows a build that wears these.
fn wearing(items: &[(&str, &str, &str, bool)], level: u8) -> Tracker {
    let items = items.iter().map(|(slot, name, base, unique)| Item { slot: (*slot).into(), name: (*name).into(), base: (*base).into(), unique: *unique, ..Default::default() });
    let mut t = Tracker::new(Saved::default());
    t.add(Build { id: "own-1".into(), items: items.collect(), gems: vec![], ..Build::sample() });
    t.browse = Some(level);
    t.refresh();
    t
}

/// Fails unless every line is one that the game can read, with names that it knows. Gives back how many blocks there are.
fn readable(text: &str) -> usize {
    let data = ItemData::get();
    let known = |n: &str| data.base(n).is_some_and(|b| b.name != b.kind) || data.runes.iter().any(|r| r.name == n) || ["Uncut Skill Gem", "Uncut Spirit Gem", "Uncut Support Gem"].contains(&n);
    for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let words: Vec<&str> = line.trim_start().split(' ').collect();
        match words[0] {
            "Show" => assert_eq!(line, "Show"),
            "BaseType" => {
                let names: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
                assert!(!names.is_empty() && names.iter().all(|n| known(n)), "{line}");
            }
            "Rarity" => assert!(["\tRarity Unique", "\tRarity Rare", "\tRarity <= Magic"].contains(&line), "{line}"),
            "GemLevel" => assert!(words[1] == ">=" && (1..=20).contains(&words[2].parse::<u8>().unwrap()), "{line}"),
            "SetFontSize" => assert!((1..=45).contains(&words[1].parse::<u8>().unwrap()), "{line}"),
            "SetTextColor" | "SetBorderColor" | "SetBackgroundColor" => assert!(words[1..].iter().all(|w| w.parse::<u8>().is_ok()) && (4..=5).contains(&words.len()), "{line}"),
            "MinimapIcon" => assert!(
                words.len() == 4 && words[1].parse::<u8>().unwrap() < 3 && (words[2] == "Cyan" || COLOURS.iter().any(|c| c.icon == words[2])) && ["Star", "Hexagon", "Circle", "Diamond"].contains(&words[3]),
                "{line}"
            ),
            _ => panic!("{line}"),
        }
    }
    text.lines().filter(|l| *l == "Show").count()
}

#[test]
fn every_rule_is_one_the_game_can_read() {
    for level in [1, 5, 20, 40, 65, 90, 100] {
        assert!(readable(&rules(&wants(&at(level)), &[])) > 0, "nothing at level {level}");
    }
}

#[test]
fn gear_fits_the_level() {
    let gear = [("Body Armour", "Big Coat", "Vaal Cuirass", false), ("Belt", "Headhunter", "Heavy Belt", true), ("Weapon 1", "Odd", "No Such Base", false)];
    let base = ItemData::get().base("Vaal Cuirass").unwrap();
    let texts = |level| wants(&wearing(&gear, level)).into_iter().map(|w| (w.kind, w.text)).collect::<Vec<_>>();
    assert_eq!(texts(100), [(Kind::Unique, "Unique Heavy Belt, which can be Headhunter".to_owned()), (Kind::Base, "Vaal Cuirass".to_owned())]);
    let early = texts(10);
    assert!(early[1].1.ends_with(&format!(", until you can use Vaal Cuirass at level {}", base.level)), "{early:?}");
    let now = ItemData::get().base(early[1].1.split(',').next().unwrap()).unwrap();
    assert!(now.level <= 10 && now.sub_kind == base.sub_kind && now.kind == base.kind);
    // Names that only Path of Building has never get in, because the game could refuse the whole filter over one.
    let odd = [("Boots", "Odd", "Runemastered Vaal Cuirass", false), ("Ring 1", "Some Ring", "Ring", false), ("Weapon 1", "Odd", "Energy Blade One Handed", false), ("", "Headhunter", "", true)];
    let made: Vec<_> = wants(&wearing(&odd, 100)).into_iter().map(|w| w.text).collect();
    assert_eq!(made, ["Unique Heavy Belt, which can be Headhunter", "Vaal Cuirass"]);
    assert!(wants(&wearing(&[], 50)).is_empty());
    assert_eq!(rules(&[], &[]), "");
}

#[test]
fn a_gem_that_is_there_is_not_wanted() {
    let mut t = at(5);
    let skill = |t: &Tracker| wants(t).into_iter().filter(|w| w.kind == Kind::Gem).map(|w| w.text).collect::<Vec<_>>();
    let before = skill(&t);
    assert!(before[0].starts_with("Uncut S"), "{before:?}");
    for g in t.build().gems.clone() {
        t.tick(&gem_key(&g.skill, None), Some(true));
        for s in &g.supports {
            t.tick(&gem_key(&g.skill, Some(s)), Some(true));
        }
    }
    assert!(skill(&t).is_empty());
}

#[test]
fn it_sits_on_top_of_the_players_own_filter() {
    let f = Folder::new("on-top");
    f.put("Strict one.filter", "Hide\n");
    f.put("OnlineFilters/a1b2", "#Online Item Filter\n#name:Followed one\n#id:a1b2\nShow\n\tClass \"Rings\"\n");
    f.put("OnlineFilters/broken", "no name");
    f.put("notes.txt", "");
    let w = wants(&at(20));
    save(&f.0, &w, &[], "For a build\nHide", None).unwrap();
    assert!(!f.ours().contains("Import") && !f.ours().contains("\nHide"));
    // Our own is not in the list.
    assert_eq!(found(&f.0).iter().map(|t| (t.name.as_str(), t.is_copied())).collect::<Vec<_>>(), [("Followed one", true), ("Strict one", false)]);

    save(&f.0, &w, &[], "", Some(&f.found("Strict one"))).unwrap();
    let text = f.ours();
    assert!(text.contains(&rules(&w, &[])) && text.ends_with("# Your own filter\nImport \"Strict one.filter\"\n"));
    save(&f.0, &w, &[], "", Some(&f.found("Followed one"))).unwrap();
    let text = f.ours();
    assert!(text.contains(&rules(&w, &[])) && text.ends_with("#id:a1b2\nShow\n\tClass \"Rings\"\n") && !text.contains("Import"));
    assert_eq!(fs::read_to_string(f.0.join("Strict one.filter")).unwrap(), "Hide\n");
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 4, "nothing else is left behind");
}

#[test]
fn what_would_not_load_is_not_saved() {
    let f = Folder::new("refused");
    f.put("Mine.filter", "Show\n");
    f.put("Loop.filter", "Show\n  Import \"POE2 AutoBuild.filter\"\n");
    let (w, mine) = (wants(&at(20)), f.found("Mine"));
    let refused = |t: &Theirs| save(&f.0, &w, &[], "", Some(t)).unwrap_err().to_string();
    assert_eq!(refused(&f.found("Loop")), "your own filter already brings in the one from this app");
    fs::remove_file(f.0.join("Mine.filter")).unwrap();
    assert_eq!(refused(&mine), "your own filter is no longer there");
    assert!(!f.0.join(FILE).exists());
    // A file with our name that someone else wrote.
    f.put(FILE, "Show\n");
    assert!(save(&f.0, &w, &[], "", None).unwrap_err().to_string().contains("left alone"));
    assert_eq!(f.ours(), "Show\n");
    assert!(found(&f.0.join("gone")).is_empty());
}

/// A party of this many others, at different levels, so that they need different things.
fn party(others: usize) -> Vec<Member> {
    (0..others).map(|i| Member { name: format!("Friend {i}"), colour: i, wants: wants(&at(15 * i as u8 + 10)) }).collect()
}
fn made(kind: Kind, name: &str, gem_level: Option<u8>) -> Want {
    Want::shared(kind, &[name.to_owned()], gem_level).unwrap()
}

#[test]
fn without_a_party_the_filter_is_as_it_was() {
    let own = [made(Kind::Unique, "Heavy Belt", None), made(Kind::Gem, "Uncut Skill Gem", Some(9)), made(Kind::Base, "Vaal Cuirass", None)];
    let look = "SetTextColor 226 232 240\n\tSetBackgroundColor 30 41 59 240\n\tSetBorderColor 125 190 215\n";
    let before = format!(
        "# Uniques. The game does not say which one it is before it is picked up.\nShow\n\tBaseType == \"Heavy Belt\"\n\tRarity Unique\n\tSetFontSize 45\n\t{look}\tMinimapIcon 1 Cyan Star\n\n\
         # Gear\nShow\n\tBaseType == \"Vaal Cuirass\"\n\tRarity Rare\n\tSetFontSize 42\n\t{look}\tMinimapIcon 2 Cyan Circle\n\n\
         # Gear to craft on\nShow\n\tBaseType == \"Vaal Cuirass\"\n\tRarity <= Magic\n\tSetFontSize 36\n\t{look}\n\
         # Gems\nShow\n\tBaseType \"Uncut Skill Gem\"\n\tGemLevel >= 9\n\tSetFontSize 42\n\t{look}\tMinimapIcon 1 Cyan Diamond\n\n"
    );
    assert_eq!(rules(&own, &[]), before);
    // Nor does someone who needs nothing change it.
    assert_eq!(rules(&own, &[Member { name: "Done".into(), colour: 0, wants: vec![] }]), before);
}

#[test]
fn members_come_after_the_player_in_their_order_and_colour() {
    let own = wants(&at(20));
    let alone = rules(&own, &[]);
    for others in [1, 5] {
        let members = party(others);
        let all = rules(&own, &members);
        readable(&all);
        // The game takes the first that fits, so what the player needs as well keeps their own colour.
        let mut rest = all.strip_prefix(&alone).unwrap();
        for m in &members {
            let theirs = rules(&[], std::slice::from_ref(m));
            let [r, g, b] = COLOURS[m.colour].rgb;
            assert!(theirs.starts_with(&format!("# For a party member: {}\n\n", m.name)) && theirs.contains(&format!("SetBorderColor {r} {g} {b}\n")) && !theirs.contains("Cyan"), "{theirs}");
            rest = rest.strip_prefix(&theirs).unwrap();
        }
        assert_eq!(rest, "");
    }
    // Two who need the same: the one who comes first is first in the file.
    let belt = |colour| Member { name: String::new(), colour, wants: vec![made(Kind::Unique, "Heavy Belt", None)] };
    let text = rules(&[], &[belt(3), belt(1)]);
    assert!(text.find(COLOURS[3].icon).unwrap() < text.find(COLOURS[1].icon).unwrap());
    // A colour that there is not is one of the others.
    readable(&rules(&[], &[belt(usize::MAX)]));
}

#[test]
fn a_members_name_cannot_add_a_rule() {
    let member = |name: &str| rules(&[], &[Member { name: name.into(), colour: 0, wants: vec![made(Kind::Unique, "Heavy Belt", None)] }]);
    let plain = member("");
    for name in ["\nHide\n", "a\r\nHide", "x\u{2028}Hide", "x\u{85}Hide", "\u{202e}x", "\"", "Import \"x.filter\"", "#", "\0", "\u{feff}", &"long ".repeat(5000)] {
        let text = member(name);
        assert_eq!(readable(&text), 1);
        // Only the comment is another one.
        let without = |t: &str| t.lines().skip(1).map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(without(&text), without(&plain), "{name:?}");
        let first = text.lines().next().unwrap();
        assert!(first.starts_with("# For a party member:") && first.len() < 100 && first.chars().all(|c| c.is_alphanumeric() || "#: -_'".contains(c)), "{first:?}");
    }
    assert!(member("Zoë 2-山").starts_with("# For a party member: Zoë 2-山\n"));
}

#[test]
fn only_what_the_game_knows_is_taken_from_someone_else() {
    // Everything that this app can need arrives as it was sent.
    for level in 1..=100 {
        for w in wants(&at(level)) {
            let names: Vec<String> = w.names().iter().map(|n| n.to_string()).collect();
            let sent = Want::shared(w.kind, &names, w.gem_level()).unwrap();
            assert_eq!((sent.kind, sent.names(), sent.gem_level()), (w.kind, w.names(), w.gem_level()));
            assert!(!sent.text.is_empty());
        }
    }
    let take = |kind, names: &[&str], level| Want::shared(kind, &names.iter().map(|n| n.to_string()).collect::<Vec<_>>(), level);
    let rune = ItemData::get().runes.iter().find(|r| r.name.starts_with("Lesser ")).unwrap().name.as_str();
    let other = ItemData::get().runes.iter().find(|r| r.name.starts_with("Lesser ") && r.name != rune).unwrap().name.as_str();
    assert!(take(Kind::Rune, &[rune, rune.trim_start_matches("Lesser ")], None).is_some());
    let text = |kind, names: &[&str], level| take(kind, names, level).unwrap().text;
    assert_eq!(text(Kind::Unique, &["Heavy Belt"], None), "Unique Heavy Belt");
    assert_eq!(text(Kind::Base, &["Heavy Belt"], None), "Heavy Belt");
    assert_eq!(text(Kind::Gem, &["Uncut Skill Gem"], Some(5)), "Uncut Skill Gem, level 5 or higher");
    assert_eq!(text(Kind::Gem, &["Uncut Support Gem"], None), "Uncut Support Gem of any level");
    for (kind, names, level) in [
        (Kind::Base, &[][..], None),
        (Kind::Rune, &[], None),
        (Kind::Base, &["No Such Base"], None),
        (Kind::Base, &["Heavy Belt\"\nHide"], None),
        (Kind::Base, &["heavy belt"], None),
        (Kind::Base, &["Runemastered Vaal Cuirass"], None),
        (Kind::Base, &["Ring"], None),
        (Kind::Base, &["Heavy Belt", "Vaal Cuirass"], None),
        (Kind::Base, &["Heavy Belt"], Some(3)),
        (Kind::Base, &[rune], None),
        (Kind::Base, &["Veridical Chain"], None),
        (Kind::Unique, &["Keyblade"], None),
        (Kind::Unique, &["Headhunter"], None),
        (Kind::Rune, &["Heavy Belt"], None),
        (Kind::Rune, &[rune, other], None),
        (Kind::Rune, &[rune, rune], None),
        (Kind::Gem, &["Uncut Gem"], Some(3)),
        (Kind::Gem, &["Uncut Skill Gem"], None),
        (Kind::Gem, &["Uncut Skill Gem"], Some(0)),
        (Kind::Gem, &["Uncut Skill Gem"], Some(21)),
        (Kind::Gem, &["Uncut Support Gem"], Some(3)),
    ] {
        assert_eq!(take(kind, names, level), None, "{names:?} {level:?}");
    }
}

/// Every pair of the colours, and each with the player's own, as people see them who lack one kind of cone, by Machado's model.
#[test]
fn the_colours_can_be_told_apart() {
    const SEEN: [[[f64; 3]; 3]; 4] = [
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]],
        [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.011820, 0.042940, 0.968881]],
        [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.303900]],
    ];
    // Oklab, in which the same distance looks about as different everywhere.
    const CONES: [[f64; 3]; 3] = [[0.4122214708, 0.5363325363, 0.0514459929], [0.2119034982, 0.6806995451, 0.1073969566], [0.0883024619, 0.2817188376, 0.6299787005]];
    const LAB: [[f64; 3]; 3] = [[0.2104542553, 0.7936177850, -0.0040720468], [1.9779984951, -2.4285922050, 0.4505937099], [0.0259040371, 0.0782717662, -0.8086757660]];
    let times = |m: &[[f64; 3]; 3], v: [f64; 3]| m.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2]);
    let linear = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let all: Vec<_> = COLOURS.iter().map(|c| c.rgb).chain([[125, 190, 215]]).collect();
    for (i, a) in all.iter().enumerate() {
        for b in &all[..i] {
            for m in &SEEN {
                let lab = |c: &[u8; 3]| times(&LAB, times(&CONES, times(m, c.map(linear)).map(|x| x.clamp(0.0, 1.0))).map(f64::cbrt));
                let (x, y) = (lab(a), lab(b));
                let apart = (0..3).map(|i| (x[i] - y[i]).powi(2)).sum::<f64>().sqrt();
                assert!(apart > 0.13, "{a:?} and {b:?}: {apart}");
            }
        }
    }
    let icons: std::collections::HashSet<_> = COLOURS.iter().map(|c| c.icon).collect();
    assert!(icons.len() == COLOURS.len() && !icons.contains("Cyan"));
}

#[test]
fn a_full_party_makes_a_small_filter() {
    let f = Folder::new("party");
    let own = wants(&at(20));
    save(&f.0, &own, &[], "", None).unwrap();
    let alone = f.ours().len();
    save(&f.0, &own, &party(5), "", None).unwrap();
    let text = f.ours();
    println!("{alone} bytes alone, {} bytes and {} blocks with five members", text.len(), readable(&text));
    assert!(text.len() < 64 << 10, "{} bytes", text.len());
    // As much as anyone could send: 60 things each, all of them the longest.
    let longest = ItemData::get().bases.iter().map(|b| b.name.as_str()).filter(|n| Want::shared(Kind::Base, &[n.to_string()], None).is_some()).max_by_key(|n| n.len()).unwrap();
    let gems = Member { name: "x".repeat(24), colour: 0, wants: vec![made(Kind::Gem, "Uncut Support Gem", None); 60] };
    let bases = Member { wants: vec![made(Kind::Base, longest, None); 60], ..gems.clone() };
    for m in [gems, bases] {
        let size = rules(&own, &vec![m; 5]).len();
        println!("{size} bytes at most");
        assert!(size < 128 << 10, "{size} bytes");
    }
}

#[test]
fn what_stands_in_for_gear_is_something_that_drops() {
    let data = ItemData::get();
    // One of each kind is enough: what stands in for it goes by the kind.
    let kinds: std::collections::BTreeMap<_, _> = data.bases.iter().filter(|b| !b.special && b.name != b.kind).map(|b| ((&b.kind, &b.sub_kind), b)).collect();
    let worn: Vec<_> = kinds.values().map(|b| ("Helmet", "X", b.name.as_str(), false)).collect();
    for level in 1..=100 {
        for w in wants(&wearing(&worn, level)) {
            let names: Vec<String> = w.names().iter().map(|n| n.to_string()).collect();
            assert!(!names[0].starts_with("Rune"), "{names:?} is made, and does not drop");
            assert!(Want::shared(w.kind, &names, w.gem_level()).is_some(), "{names:?} would not reach the party");
        }
    }
}

#[test]
fn a_filter_that_is_kept_up_to_date_is_only_written_when_its_rules_change() {
    let d = Folder::new("keep");
    d.put("One.filter", "Show\n");
    d.put("OnlineFilters/abc", "#name:Two\nShow\n");
    let (one, two, now) = (d.found("One"), d.found("Two"), wants(&at(20)));
    assert_eq!(keep(&d.0, &now, &[], "a", Some(&one)).unwrap(), Kept::Gone, "it was never saved");
    assert!(!d.0.join(FILE).exists());

    save(&d.0, &now, &[], "level 20", Some(&one)).unwrap();
    let before = d.ours();
    assert_eq!(keep(&d.0, &now, &[], "level 21", Some(&one)).unwrap(), Kept::Same);
    assert_eq!(d.ours(), before);
    assert_eq!(keep(&d.0, &wants(&at(60)), &[], "level 60", Some(&one)).unwrap(), Kept::Changed);
    assert!(d.ours().contains("# level 60\n"));

    // The author of a followed filter changes it.
    assert_eq!(keep(&d.0, &now, &[], "a", Some(&two)).unwrap(), Kept::Changed);
    assert_eq!(keep(&d.0, &now, &[], "a", Some(&two)).unwrap(), Kept::Same);
    d.put("OnlineFilters/abc", "#name:Two\nHide\n");
    assert_eq!(keep(&d.0, &now, &[], "a", Some(&two)).unwrap(), Kept::Changed);

    // Neither a file by someone else nor a problem costs the player anything.
    let ours = d.ours();
    fs::remove_file(d.0.join("OnlineFilters/abc")).unwrap();
    assert!(keep(&d.0, &now, &[], "a", Some(&two)).is_err());
    assert_eq!(d.ours(), ours);
    d.put(FILE, "Show\n");
    assert!(keep(&d.0, &now, &[], "a", None).is_err());
    assert_eq!(d.ours(), "Show\n");
    assert!(keep(&d.0.join("away"), &now, &[], "a", None).is_err());
}
