//! The loot filter: only names the game knows, nothing hidden, and the player's own filters left as they are.

use autobuild_core::build::Build;
use autobuild_core::items::ItemData;
use autobuild_core::loot::{FILE, Kind, Theirs, found, rules, save, wants};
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

#[test]
fn every_rule_is_one_the_game_can_read() {
    let data = ItemData::get();
    let known = |n: &str| data.base(n).is_some_and(|b| b.name != b.kind) || data.runes.iter().any(|r| r.name == n) || ["Uncut Skill Gem", "Uncut Spirit Gem", "Uncut Support Gem"].contains(&n);
    for level in [1, 5, 20, 40, 65, 90, 100] {
        let text = rules(&wants(&at(level)));
        assert!(text.contains("Show\n"), "nothing at level {level}");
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
                "MinimapIcon" => assert!(words.len() == 4 && words[1].parse::<u8>().unwrap() < 3 && words[2] == "Cyan", "{line}"),
                _ => panic!("{line}"),
            }
        }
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
    assert_eq!(rules(&[]), "");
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
    save(&f.0, &w, "For a build\nHide", None).unwrap();
    assert!(!f.ours().contains("Import") && !f.ours().contains("\nHide"));
    // Our own is not in the list.
    assert_eq!(found(&f.0).iter().map(|t| (t.name.as_str(), t.is_copied())).collect::<Vec<_>>(), [("Followed one", true), ("Strict one", false)]);

    save(&f.0, &w, "", Some(&f.found("Strict one"))).unwrap();
    let text = f.ours();
    assert!(text.contains(&rules(&w)) && text.ends_with("# Your own filter\nImport \"Strict one.filter\"\n"));
    save(&f.0, &w, "", Some(&f.found("Followed one"))).unwrap();
    let text = f.ours();
    assert!(text.contains(&rules(&w)) && text.ends_with("#id:a1b2\nShow\n\tClass \"Rings\"\n") && !text.contains("Import"));
    assert_eq!(fs::read_to_string(f.0.join("Strict one.filter")).unwrap(), "Hide\n");
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 4, "nothing else is left behind");
}

#[test]
fn what_would_not_load_is_not_saved() {
    let f = Folder::new("refused");
    f.put("Mine.filter", "Show\n");
    f.put("Loop.filter", "Show\n  Import \"POE2 AutoBuild.filter\"\n");
    let (w, mine) = (wants(&at(20)), f.found("Mine"));
    let refused = |t: &Theirs| save(&f.0, &w, "", Some(t)).unwrap_err().to_string();
    assert_eq!(refused(&f.found("Loop")), "your own filter already brings in the one from this app");
    fs::remove_file(f.0.join("Mine.filter")).unwrap();
    assert_eq!(refused(&mine), "your own filter is no longer there");
    assert!(!f.0.join(FILE).exists());
    // A file with our name that someone else wrote.
    f.put(FILE, "Show\n");
    assert!(save(&f.0, &w, "", None).unwrap_err().to_string().contains("left alone"));
    assert_eq!(f.ours(), "Show\n");
    assert!(found(&f.0.join("gone")).is_empty());
}
