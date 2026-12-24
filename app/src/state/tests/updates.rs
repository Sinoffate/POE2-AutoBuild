//! An update from a version that players had for a while, and the way back. The files are what those versions really wrote:
//! `files-1.0.0.json` and `files-2.0.0.json` come from the code at their tags, with everything set that it knew.

use super::*;
use crate::guide::keeps::still_there;
use autobuild_core::own_copy::What;
use serde_json::Value;

const OLD: [(&str, &str); 2] = [("1.0.0", include_str!("files-1.0.0.json")), ("2.0.0", include_str!("files-2.0.0.json"))];
/// What each version kept, besides what the log said.
const KEPT: [&str; 3] = ["state.json", "characters.json", "my-notes.json"];

/// A computer on which this version ran, and what it wrote there.
fn ran(old: &str) -> (Home, Value) {
    let home = Home::new();
    // Paths are written as JSON has them, or a Windows one would not be readable.
    let place = serde_json::to_string(&home.0).unwrap();
    let old: Value = serde_json::from_str(&old.replace("HOME", place.trim_matches('"'))).unwrap();
    let game = home.game("Documents");
    fs::write(game.join("One.filter"), "Show\n").unwrap();
    for (name, what) in old.as_object().unwrap() {
        let to = match name.as_str() {
            "Client.txt" => home.0.join(name),
            "POE2 AutoBuild.filter" => game.join(name),
            _ => home.own(name),
        };
        fs::write(to, what.as_str().map_or_else(|| what.to_string(), str::to_owned)).unwrap();
    }
    (home, old)
}
fn now(home: &Home, file: &str) -> Value {
    serde_json::from_str(&home.kept(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}
fn build_id(s: &State, start: &str) -> String {
    s.tracker.builds().find(|b| b.id.starts_with(start)).unwrap().id.clone()
}
/// Leaves out a passive that nothing else hangs on, in a copy of the build that begins with this.
fn copy_of(s: &mut State, start: &str) -> String {
    let id = build_id(s, start);
    s.tracker.pick(&id);
    let node = *route(&s.tracker).last().unwrap();
    s.change_build(What::Skip { node, around: false });
    assert!(!s.tracker.build().route.contains_key(&node) && s.tracker.build().id != id);
    s.tracker.build().id.clone()
}

#[test]
fn an_update_keeps_what_each_version_wrote() {
    for (version, old) in OLD {
        let (home, old) = ran(old);
        let mut s = home.open();
        assert_eq!(s.tracker.build().name, "Mine", "{version}");
        until(&mut s, |s| s.tracker.live);
        assert_eq!((s.tracker.names(), s.wears().len()), (vec!["Tester", "Witchy"], 1), "{version}");
        assert_eq!((s.settings.zoom, s.settings.league.as_str(), s.settings.setup), (Some(1.25), "Standard", None), "{version}");
        s.save_all();
        for file in KEPT.into_iter().filter(|f| old.get(f).is_some()) {
            still_there(&old[file], &now(&home, file), &format!("{version}/{file}"));
        }
        still_there(&old["log.json"]["events"], &now(&home, "log.json")["events"], &format!("{version}/log.json"));
        // Nothing that came later turns itself on.
        let set = &s.settings;
        assert!(!set.hide_names && !set.controller && !set.no_party_marks && !set.loot.by_hand, "{version}");
        assert!(matches!(s.party.now, crate::state::Now::None) && !home.own("party.json").exists() && !home.own("copies.json").exists(), "{version}");
        // The build of the character is still the one after a restart.
        drop(s);
        let mut s = home.open();
        until(&mut s, |s| s.tracker.live);
        assert_eq!((s.tracker.build().name.as_str(), s.tracker.ticked("some step")), ("Mine", Some(true)), "{version}");
    }
}

#[test]
fn a_filter_of_an_earlier_version_keeps_up_after_the_update() {
    for (version, old) in OLD {
        let (home, _) = ran(old);
        let filter = home.0.join("Documents/My Games/Path of Exile 2/POE2 AutoBuild.filter");
        let mut s = home.open();
        until(&mut s, |s| s.tracker.live);
        s.tracker.pick("sample");
        s.happens("2026/12/24 23:58:00 1 a [INFO Client 1] : Tester (Shadow) is now level 45\r\n".into(), |s| s.loot.load_until.is_some());
        let text = fs::read_to_string(&filter).unwrap();
        assert!(text.contains("For Whirling Blades Infiltrator at level 45\n") && text.ends_with("Import \"One.filter\"\n"), "{version}: {text}");
    }
}

/// An earlier version drops from its own file what it does not know, and leaves the files alone that it does not know.
#[test]
fn going_back_and_updating_again_loses_no_build_or_note() {
    fn only(known: &Value, v: &mut Value) {
        if let (Value::Object(k), Value::Object(v)) = (known, v) {
            v.retain(|name, _| k.contains_key(name));
            v.iter_mut().for_each(|(name, v)| only(&k[name], v));
        }
    }
    for (version, old) in OLD {
        let (home, old) = ran(old);
        let mut s = home.open();
        until(&mut s, |s| s.tracker.live);
        let copies = ["sample", "own"].map(|b| copy_of(&mut s, b));
        assert!(s.tracker.add_group("Later"));
        assert!(s.own.notes.add(Note { when: When::Level(33), text: "written later".into() }));
        s.save_own();
        s.hide_names(true);
        s.settings.controller = true;
        s.save_all();
        let routes = |s: &State| copies.iter().map(|c| s.tracker.builds().find(|b| b.id == *c).unwrap().route.clone()).collect::<Vec<_>>();
        let (before, all) = (routes(&s), s.tracker.builds().count());
        drop(s);

        // What the older one writes: of the settings and the saved state only the parts that it had.
        let mut state = now(&home, "state.json");
        for part in ["settings", "saved"] {
            state[part].as_object_mut().unwrap().retain(|name, _| old["state.json"][part].get(name).is_some());
        }
        only(&old["state.json"]["settings"]["loot"], &mut state["settings"]["loot"]);
        assert!(state["settings"].get("hide_names").is_none());
        fs::write(home.own("state.json"), state.to_string()).unwrap();

        let mut s = home.open();
        until(&mut s, |s| s.tracker.live);
        assert!(!home.own("state-unreadable.json").exists() && !home.own("copies-unreadable.json").exists());
        assert_eq!((s.tracker.builds().count(), routes(&s)), (all, before), "{version}");
        assert!(s.tracker.saved.roster.groups.iter().any(|g| g.name == "Later"), "{version}");
        assert!(s.own.notes.all().iter().any(|n| n.text == "written later"), "{version}");
        // The copies still know what they were made from.
        for id in &copies {
            s.tracker.pick(id);
            s.undo_change(None);
            assert!(s.tracker.own_copy().is_some(), "{version}");
        }
        let route = |id: &str| s.tracker.builds().find(|b| b.id == id).unwrap().route.clone();
        assert_eq!([route(&copies[0]), route(&copies[1])], ["sample", "own"].map(|b| route(&build_id(&s, b))), "{version}");
    }
}
