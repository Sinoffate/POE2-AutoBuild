//! What an update of the app must not lose: settings and builds from older versions, every page, the place of the
//! window, and the saved patch notes. This runs the real state and pages, without a window and without the internet.

use super::*;
use crate::damage::{Counted, Damage};
use crate::state::{Gateway, Going, Monitor, Msg, Now, Place, made_up, made_up_host, saved_window};
use autobuild_core::build::Credit;
use autobuild_core::check::{Check, Stage};
use autobuild_core::damage::{Effect, effects_of_round};
use autobuild_core::gear::Verdict;
use autobuild_core::improve::{Area, Found, Gap};
use autobuild_core::newer::Posted;
use autobuild_core::own_copy::What;
use autobuild_core::pob::{Import, Origin};
use eframe::egui::{Context, PointerButton, Pos2, RawInput, Rect, Shape, pos2};
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

/// Runs `body` in a process of its own, because the app finds its files through the environment.
/// Its folder is new and empty, and it can reach no site.
fn alone(test: &str, body: impl FnOnce(&Path)) {
    const INSIDE: &str = "AUTOBUILD_TEST_ALONE";
    const LONGEST: Duration = Duration::from_secs(180);
    if env::var_os(INSIDE).is_some() {
        return body(&env::var_os("AUTOBUILD_HOME").map(std::path::PathBuf::from).unwrap());
    }
    let home = env::temp_dir().join(format!("autobuild-{test}-{}", std::process::id()));
    fs::create_dir_all(home.join("poe2-autobuild")).unwrap();
    let mut run = Command::new(env::current_exe().unwrap());
    run.args([&format!("guide::keeps::{test}"), "--exact", "--nocapture"]).env(INSIDE, "1").env("AUTOBUILD_HOME", &home).env_remove("DISPLAY");
    for proxy in ["ALL_PROXY", "HTTPS_PROXY", "HTTP_PROXY", "all_proxy", "https_proxy", "http_proxy"] {
        run.env(proxy, "http://127.0.0.1:1");
    }
    // In files, because a pipe would only end together with every program that holds it.
    let said = home.join("said.txt");
    let to = fs::File::create(&said).unwrap();
    run.stdout(to.try_clone().unwrap()).stderr(to);
    let mut run = run.env_remove("NO_PROXY").env_remove("no_proxy").spawn().unwrap();
    let began = Instant::now();
    let end = loop {
        match run.try_wait().unwrap() {
            None if began.elapsed() > LONGEST => {
                let _ = run.kill();
                let _ = run.wait();
                break None;
            }
            None => thread::sleep(Duration::from_millis(10)),
            end => break end,
        }
    };
    let said = String::from_utf8_lossy(&fs::read(said).unwrap()).into_owned();
    // With "1 passed" in what it said, only its end was in the way.
    let end = end.unwrap_or_else(|| panic!("still running after {LONGEST:?}. It said: {said}"));
    assert!(end.success() && said.contains("1 passed"), "{said}");
    fs::remove_dir_all(home).unwrap();
}

fn write(home: &Path, file: &str, what: &Value) {
    fs::write(home.join("poe2-autobuild").join(file), what.to_string()).unwrap();
}
fn written(home: &Path, file: &str) -> Value {
    serde_json::from_slice(&fs::read(home.join("poe2-autobuild").join(file)).unwrap()).unwrap()
}
fn open() -> (Context, State) {
    let ctx = Context::default();
    theme::apply(&ctx);
    let s = State::new(&ctx);
    (ctx, s)
}
fn pump_until(s: &mut State, ready: impl Fn(&State) -> bool) {
    let began = Instant::now();
    while !ready(s) {
        assert!(began.elapsed() < Duration::from_secs(20), "it never happened. The app says: {}", s.say.0);
        thread::sleep(Duration::from_millis(2));
        s.pump();
    }
}
/// A log with one character, who has reached level 14.
fn write_log(home: &Path) -> std::path::PathBuf {
    let lines: String = (2..15).map(|l| format!("2026/12/20 10:{l:02}:00 1234 [INFO Client 1] : Tester (Witch) is now level {l}\n")).collect();
    let log = home.join("Client.txt");
    fs::write(&log, lines).unwrap();
    log
}

/// The files that 0.2.1, 0.5.0 and 0.6.0 write, made by hand from the fields each of them had.
fn old_files(log: &Path) -> [(&'static str, Value); 3] {
    let saved: Value = serde_json::from_str(include_str!("../../core/tests/saved-0.2.0.json")).unwrap();
    let first = json!({
        "log": log, "tree_key": 79, "monitor": "Left one", "overlay": true, "card_place": 2, "window": [1000.5, 700.0],
        "placement": { "scale": 0.125 }, "planner": log.with_file_name("BuildPlanner"), "planned": "own-1", "planned_in": log.with_file_name("BuildPlanner"),
    });
    let with = |old: &Value, new: Value| {
        let mut all = old.clone();
        all.as_object_mut().unwrap().extend(new.as_object().unwrap().clone());
        all
    };
    let second = with(&first, json!({ "page": "Gems", "map": [1.5, -2.5, 0.25], "league": "Standard" }));
    let third = with(&second, json!({ "place": [-1500, 300], "maximized": true }));
    [("0.2.1", first), ("0.5.0", second), ("0.6.0", third)].map(|(v, settings)| (v, json!({ "settings": settings, "saved": saved })))
}
/// Fails unless everything in `old` is in `new` too. The new one may have more.
pub(crate) fn still_there(old: &Value, new: &Value, at: &str) {
    match (old, new) {
        (Value::Object(o), Value::Object(n)) => o.iter().for_each(|(k, v)| still_there(v, n.get(k).unwrap_or_else(|| panic!("{at}/{k} is lost")), &format!("{at}/{k}"))),
        (Value::Array(o), Value::Array(n)) if o.len() == n.len() => o.iter().zip(n).enumerate().for_each(|(i, (o, n))| still_there(o, n, &format!("{at}/{i}"))),
        (Value::Number(o), Value::Number(n)) => assert_eq!(o.as_f64(), n.as_f64(), "{at}"),
        _ => assert_eq!(old, new, "{at}"),
    }
}

#[test]
fn settings_and_builds_from_older_versions_are_kept() {
    alone("settings_and_builds_from_older_versions_are_kept", |home| {
        for (version, old) in old_files(&write_log(home)) {
            write(home, "state.json", &old);
            let (_, mut s) = open();
            assert_eq!(s.tracker.build().name, "My Spark", "{version}");
            assert_eq!((s.tree_key(), s.settings.placement.scale), (b'O', Some(0.125)), "{version}");
            pump_until(&mut s, |s| s.tracker.live);
            assert_eq!(s.tracker.me.as_ref().map(|m| (m.name.as_str(), m.level)), Some(("Tester", 14)), "{version}");
            s.save_all();
            still_there(&old, &written(home, "state.json"), version);
        }
    });
}

/// Everything written on screen, and where.
fn draw(ctx: &Context, size: egui::Vec2, events: Vec<Event>, guide: &mut Guide, s: &mut State) -> Vec<(String, Rect)> {
    seen(ctx, size, events, |ui| guide.ui(ui, s))
}
fn seen(ctx: &Context, size: egui::Vec2, events: Vec<Event>, ui: impl FnMut(&mut Ui)) -> Vec<(String, Rect)> {
    fn texts(shape: &Shape, clip: Rect, all: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Vec(v) => v.iter().for_each(|s| texts(s, clip, all)),
            Shape::Text(t) => {
                let r = t.visual_bounding_rect().intersect(clip);
                if r.is_positive() {
                    all.push((t.galley.text().to_owned(), r));
                }
            }
            _ => {}
        }
    }
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), events, ..Default::default() };
    let mut out = ctx.run_ui(input, ui);
    out.textures_delta.clear();
    let mut all = vec![];
    out.shapes.iter().for_each(|c| texts(&c.shape, c.clip_rect, &mut all));
    all
}
fn click(ctx: &Context, size: egui::Vec2, at: Pos2, guide: &mut Guide, s: &mut State) {
    let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    for e in [Event::PointerMoved(at), button(true), button(false)] {
        draw(ctx, size, vec![e], guide, s);
    }
}

/// Opens every page, with a click if it is in the side panel, and draws it in a large window and in the smallest one.
fn open_every_page(ctx: &Context, s: &mut State) {
    let (large, small) = (vec2(1180.0, 1300.0), crate::SMALLEST);
    let mut guide = Guide::new(s);
    for (page, name) in pages() {
        draw(ctx, large, vec![], &mut guide, s);
        let seen = draw(ctx, large, vec![], &mut guide, s);
        let button = seen.iter().find(|(t, r)| t == name && r.right() < 212.0).map(|b| b.1.center());
        let from = opens_from(page);
        assert_eq!(button.is_some(), page_fits(page, s) && from.is_none(), "{name} in the side panel");
        match button {
            Some(at) => click(ctx, large, at, &mut guide, s),
            None if page_fits(page, s) => {
                guide.page = page;
                draw(ctx, large, vec![], &mut guide, s);
            }
            None => continue,
        }
        assert_eq!(guide.page, page, "a click on {name}");
        assert_eq!(s.settings.page, Some(format!("{page:?}")), "{name} is remembered");
        // A small window has only the symbols of the side panel.
        for (size, side) in [(large, 176.0), (small, RAIL)] {
            // The first frame in a new size only measures.
            draw(ctx, size, vec![Event::PointerMoved(pos2(300.0, 200.0))], &mut guide, s);
            let seen = draw(ctx, size, vec![], &mut guide, s);
            // The passive tree is drawn, not written.
            assert!(page == Page::Tree || seen.iter().any(|(_, r)| r.left() > side), "{name} is empty at {size}");
        }
        if let Some((from, back)) = from.and_then(|from| pages().find(|p| p.0 == from)) {
            press(ctx, &format!("Back to {back}"), &mut guide, s);
            assert_eq!(guide.page, from, "back from {name}");
        }
    }
}

#[test]
fn every_page_opens() {
    alone("every_page_opens", |home| {
        let (ctx, mut s) = open();
        assert!(s.tracker.me.is_none() && s.tracker.build().is_sample());
        s.settings.setup = None;
        open_every_page(&ctx, &mut s);
        drop(s);

        let [.., (_, old)] = old_files(&write_log(home));
        write(home, "state.json", &old);
        let (ctx, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        assert!(!s.tracker.build().is_sample());
        open_every_page(&ctx, &mut s);
        s.tracker.pick("sample");
        open_every_page(&ctx, &mut s);
    });
}

/// The smallest window has only symbols in its side panel. Everything else that the panel says is somewhere else then.
#[test]
fn a_small_window_leaves_nothing_out() {
    const GONE: &str = "The game's log was not found";
    alone("a_small_window_leaves_nothing_out", |home| {
        let [.., (_, old)] = old_files(&write_log(home));
        write(home, "state.json", &old);
        let (ctx, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        s.tracker.pick("sample");
        let small = crate::SMALLEST;
        let mut guide = Guide::new(&s);
        let look = |guide: &mut Guide, s: &mut State| {
            draw(&ctx, small, vec![], guide, s);
            draw(&ctx, small, vec![], guide, s)
        };
        // Every symbol opens its page. The ones further down show after scrolling, so this window is higher.
        let high = vec2(small.x, 1300.0);
        let mut opened = vec![];
        for y in (0..1300).step_by(12) {
            click(&ctx, high, pos2(RAIL / 2.0, y as f32), &mut guide, &mut s);
            // One of them opens the search, which is over the others then.
            guide.search = None;
            if !opened.contains(&guide.page) {
                opened.push(guide.page);
            }
        }
        assert!(PAGES.iter().flat_map(|g| g.1).all(|(p, _)| opened.contains(p)), "{opened:?}");

        for (page, name) in PAGES.iter().flat_map(|g| g.1) {
            guide.page = *page;
            for wrong in [false, true] {
                s.say = (GONE.into(), wrong);
                assert_eq!(look(&mut guide, &mut s).iter().any(|t| t.0 == GONE), wrong, "{name}");
            }
        }
        s.say = Default::default();
        // Another build can be picked, also one of the person's own.
        guide.page = Page::Builds;
        let seen = look(&mut guide, &mut s);
        let at = seen.iter().find(|t| t.0.ends_with("(sample)")).unwrap_or_else(|| panic!("{seen:?}")).1.center();
        click(&ctx, small, at, &mut guide, &mut s);
        let seen = look(&mut guide, &mut s);
        let at = seen.iter().find(|t| t.0 == "My Spark").unwrap_or_else(|| panic!("{seen:?}")).1.center();
        click(&ctx, small, at, &mut guide, &mut s);
        assert_eq!(s.tracker.build().name, "My Spark");
    });
}

/// These pages have texts that nothing else shows in full.
#[test]
fn long_texts_are_not_cut_off() {
    fn cut(shape: &Shape, all: &mut Vec<String>) {
        match shape {
            Shape::Vec(v) => v.iter().for_each(|s| cut(s, all)),
            Shape::Text(t) if t.galley.elided && t.galley.text().len() > 60 => all.push(t.galley.text().to_owned()),
            _ => {}
        }
    }
    alone("long_texts_are_not_cut_off", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let mut guide = Guide::new(&s);
        for page in [Page::Campaign, Page::Fixes, Page::Play, Page::Ascendancy] {
            guide.page = page;
            for wide in [crate::SMALLEST.x, 600.0, 760.0, 1180.0] {
                draw(&ctx, vec2(wide, 9000.0), vec![], &mut guide, &mut s);
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(wide, 9000.0))), ..Default::default() };
                let mut all = vec![];
                ctx.run_ui(input, |ui| guide.ui(ui, &mut s)).shapes.iter().for_each(|c| cut(&c.shape, &mut all));
                assert!(all.is_empty(), "{page:?} at {wide}: {all:#?}");
            }
        }
    });
}

#[test]
fn a_quick_change_of_build_ends_with_its_own_pictures() {
    alone("a_quick_change_of_build_ends_with_its_own_pictures", |home| {
        let [.., (_, old)] = old_files(&write_log(home));
        write(home, "state.json", &old);
        let (ctx, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        let own = s.tracker.build().id.clone();
        for _ in 0..20 {
            for b in ["sample", &own] {
                s.tracker.pick(b);
                s.pump();
            }
            // The larger ones of the sample build arrive last.
            for _ in 0..8 {
                thread::sleep(Duration::from_millis(5));
                s.pump();
            }
        }
        let nodes: Vec<u32> = s.tracker.build().route.keys().copied().collect();
        pump_until(&mut s, |_| crate::pictures::of(&ctx).has(&nodes));
        thread::sleep(Duration::from_millis(200));
        s.pump();
        assert!(crate::pictures::of(&ctx).has(&nodes));
    });
}

/// No page offers the market or names a price in solo self-found. Settings says what the switch hides, so it is left out.
#[test]
fn solo_self_found_shows_no_market() {
    const MARKET: [&str; 9] = ["market", "trade", "trading", "buy ", "to buy", "price", "for sale", "sell", "poe.ninja"];
    const RING: &str = "Item Class: Rings\nRarity: Rare\nStorm Whorl\nSapphire Ring\n--------\nItem Level: 40\n--------\n+90 to maximum Life\n+30% to Fire Resistance\n";
    alone("solo_self_found_shows_no_market", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        s.prices.list = autobuild_core::prices::read(br#"{"league":"Now","at":5,"divine":100,"uniques":[["Heart","Diamond",50,900]],"other":[]}"#).unwrap();
        s.compare(Some(RING.into()));
        pump_until(&mut s, |s| s.items.compared.is_some());
        let size = vec2(1180.0, 4000.0);
        for solo in [false, true] {
            s.set_modes(autobuild_core::tracker::Modes { solo, hardcore: false });
            let mut guide = Guide::new(&s);
            let mut offers = vec![];
            let mut look = |seen: &[(String, Rect)], at: &str| {
                offers.extend(seen.iter().filter(|t| MARKET.iter().any(|m| t.0.to_lowercase().contains(m))).map(|t| format!("{at}: {}", t.0)));
            };
            for page in [Page::Next, Page::Gems, Page::Gear, Page::Shopping, Page::Improve, Page::Campaign, Page::Ascendancy, Page::Builds] {
                guide.page = page;
                draw(&ctx, size, vec![], &mut guide, &mut s);
                let seen = draw(&ctx, size, vec![], &mut guide, &mut s);
                look(&seen, &format!("{page:?}"));
                if page != Page::Gear {
                    continue;
                }
                // The page of every item, which its button opens.
                let named: std::collections::BTreeSet<_> = s.tracker.build().items.iter().map(|i| if i.slot.is_empty() { i.name.clone() } else { i.slot.clone() }).collect();
                // The buttons to say what is worn have some of the same names, above them.
                let slots: Vec<_> = named.iter().filter_map(|n| seen.iter().rfind(|t| t.0.split("  ·  ").next() == Some(n))).collect();
                assert!(slots.len() > 8, "{seen:?}");
                for (name, at) in slots {
                    click(&ctx, size, at.center(), &mut guide, &mut s);
                    draw(&ctx, size, vec![], &mut guide, &mut s);
                    let seen = draw(&ctx, size, vec![], &mut guide, &mut s);
                    assert!(seen.iter().any(|t| t.0 == "Craft it yourself"), "{name} did not open");
                    look(&seen, name);
                    press(&ctx, "Back to all gear", &mut guide, &mut s);
                    draw(&ctx, size, vec![], &mut guide, &mut s);
                }
            }
            if solo {
                assert!(offers.is_empty(), "{offers:#?}");
            } else {
                assert!(offers.len() > 20, "the test looks in the right places: {offers:#?}");
            }
        }
    });
}

/// The older prices are asked for by the shopping list alone, and once a day at most when they came.
#[test]
fn the_shopping_list_says_what_got_cheaper_or_dearer() {
    use crate::prices::Got;
    use autobuild_core::{pob::Item, prices};
    alone("the_shopping_list_says_what_got_cheaper_or_dearer", |_| {
        let item = |slot: &str, name: &str, base: &str| Item { slot: slot.into(), name: name.into(), base: base.into(), unique: true, ..Default::default() };
        let items = vec![item("Belt", "Headhunter", "Heavy Belt"), item("Boots", "Wanderlust", "Wrapped Sandals"), item("Gloves", "Hand of Wisdom and Action", "Furtive Wraps")];
        let (ctx, mut s) = open();
        s.settings.setup = None;
        s.tracker.add(Build { id: "own-1".into(), items, guide: None, ..Build::sample() });
        let day = 24 * 3600;
        let today = time::now().div_euclid(day) * day;
        let list = |at: i64, league: &str, belt: u32, boots: u32, gloves: u32| {
            let uniques = json!([["Headhunter", "Heavy Belt", belt, 90], ["Wanderlust", "Wrapped Sandals", boots, 90], ["Hand of Wisdom and Action", "Furtive Wraps", gloves, 90]]);
            prices::read(json!({"league": league, "at": at, "divine": 100, "uniques": uniques, "other": []}).to_string().as_bytes()).unwrap()
        };
        let mut guide = Guide { page: Page::Gear, ..Default::default() };
        let look = |guide: &mut Guide, s: &mut State, wide: f32| {
            draw(&ctx, vec2(wide, 2200.0), vec![], guide, s);
            draw(&ctx, vec2(wide, 2200.0), vec![], guide, s).into_iter().map(|t| t.0).collect::<Vec<_>>()
        };
        let has = |seen: &[String], text: &str| seen.iter().any(|t| t.contains(text));

        // Without prices there is nothing to compare, and other pages do not ask.
        guide.page = Page::Shopping;
        look(&mut guide, &mut s, 1180.0);
        assert!(!s.prices.asked());
        s.prices.list = list(today, "Now", 7200, 60, 20);
        guide.page = Page::Gear;
        look(&mut guide, &mut s, 1180.0);
        assert!(!s.prices.asked());
        guide.page = Page::Shopping;
        let seen = look(&mut guide, &mut s, 1180.0);
        assert!(s.prices.asked() && !has(&seen, "cheaper") && !has(&seen, "dearer") && !has(&seen, "changed by"), "{seen:?}");

        s.prices.got(Got::Before(list(today - 7 * day, "Now", 9000, 50, 4)));
        for wide in [1180.0, 420.0] {
            let seen = look(&mut guide, &mut s, wide);
            for text in ["20% cheaper", "20% dearer", "400% dearer", "changes of 10% or more in the last 7 days"] {
                assert!(has(&seen, text), "{text} at {wide}: {seen:?}");
            }
            // Nothing is pushed out on the left, where the side panel is.
            let size = vec2(wide, 2200.0);
            let seen = draw(&ctx, size, vec![], &mut guide, &mut s);
            let left = |text: &str| seen.iter().find(|t| t.0.contains(text)).unwrap().1.left();
            let names = ["Headhunter", "Wanderlust", "Hand of Wisdom"].map(left);
            assert!(names.iter().all(|n| (n - names[0]).abs() < 3.0) && left("20% cheaper") > names[0] - 3.0, "at {wide}: {seen:?}");
        }
        // While there is less than a week, it says so.
        s.prices.got(Got::Before(list(today - day, "Now", 7200, 60, 20)));
        assert!(has(&look(&mut guide, &mut s, 1180.0), "No price here changed by 10% or more since yesterday"));
        s.prices.got(Got::Before(list(today - 7 * day, "Before", 9000, 50, 4)));
        let seen = look(&mut guide, &mut s, 1180.0);
        assert!(!has(&seen, "cheaper") && !has(&seen, "changed by"), "another league: {seen:?}");
    });
}

#[test]
fn the_way_to_the_first_atlas_points_can_be_ticked() {
    alone("the_way_to_the_first_atlas_points_can_be_ticked", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        // After the campaign, its part is at the top of the page.
        use autobuild_core::log::Event;
        s.tracker.live = true;
        let at = |s: u32| format!("2026/12/20 10:00:{s:02}");
        let level = Event::Level { at: at(1), name: "Tester".into(), class: "Infiltrator".into(), level: 65 };
        s.tracker.feed(vec![level, Event::Area { at: at(2), level: 65, id: "G_Endgame_Town".into() }]);
        let mut guide = Guide { page: Page::Campaign, ..Default::default() };
        let atlas = autobuild_core::atlas::Atlas::get();
        let done = |s: &State| (0..atlas.steps.len()).map(|i| atlas.has(i, &s.tracker)).collect::<Vec<_>>();
        let size = vec2(1180.0, 2200.0);
        draw(&ctx, size, vec![], &mut guide, &mut s);
        let seen = draw(&ctx, size, vec![], &mut guide, &mut s);
        let row = seen.iter().find(|t| t.0 == "Go to the Ancient Gateway").unwrap_or_else(|| panic!("{seen:?}")).1;
        // The tick is at the end of the row and has no text of its own.
        let on = |s: &State| s.tracker.ticked("atlas:gateway");
        let x = (row.right() as u32..size.x as u32).step_by(8).find(|x| {
            click(&ctx, size, pos2(*x as f32, row.center().y + 10.0), &mut guide, &mut s);
            draw(&ctx, size, vec![], &mut guide, &mut s);
            on(&s) == Some(true)
        });
        assert_eq!(done(&s), [true, true, true, false], "the steps before it are done too");
        click(&ctx, size, pos2(x.unwrap() as f32, row.center().y + 10.0), &mut guide, &mut s);
        draw(&ctx, size, vec![], &mut guide, &mut s);
        assert_eq!((on(&s), done(&s)), (Some(false), vec![false; 4]));
    });
}

#[test]
fn the_shopping_list_opens_a_search_and_what_is_there_is_ticked_off() {
    use autobuild_core::{pob::Item, prices};
    alone("the_shopping_list_opens_a_search_and_what_is_there_is_ticked_off", |home| {
        let item = |slot: &str, name: &str, base: &str, unique| Item { slot: slot.into(), name: name.into(), base: base.into(), unique, ..Default::default() };
        let items = vec![item("Belt", "Headhunter", "Heavy Belt", true), item("Boots", "Wanderlust", "Wrapped Sandals", true), item("Ring 1", "Some Loop", "Ruby Ring", false)];
        let (ctx, mut s) = open();
        s.settings.setup = None;
        s.tracker.add(Build { id: "own-1".into(), items, guide: None, ..Build::sample() });
        let now = time::now();
        let list = |at: i64| prices::read(json!({"league": "Now", "at": at, "divine": 100, "uniques": [["Headhunter", "Heavy Belt", 9000, 2]], "other": []}).to_string().as_bytes()).unwrap();
        s.prices.list = list(now - 3600);
        let mut guide = Guide { page: Page::Gear, ..Default::default() };
        let size = vec2(1180.0, 2200.0);
        let look = |guide: &mut Guide, s: &mut State| {
            draw(&ctx, size, vec![], guide, s);
            draw(&ctx, size, vec![], guide, s).into_iter().map(|t| t.0).collect::<Vec<_>>()
        };
        let has = |seen: &[String], text: &str| seen.iter().any(|t| t.contains(text));

        // The Gear page says what is left, and opens the list.
        let seen = look(&mut guide, &mut s);
        assert!(has(&seen, "3 things left, the cheapest is Headhunter"), "{seen:?}");
        // The bar on top, which asks for the character's folder, has such a button too.
        let button = draw(&ctx, size, vec![], &mut guide, &mut s).into_iter().rfind(|t| t.0 == "Open").unwrap().1.center();
        for e in [Event::PointerMoved(button), press_at(button, true), press_at(button, false)] {
            draw(&ctx, size, vec![e], &mut guide, &mut s);
        }
        assert_eq!(guide.page, Page::Shopping);

        let seen = look(&mut guide, &mut s);
        assert!(has(&seen, "90 divine") && has(&seen, "only 2 for sale") && has(&seen, "1 hour ago") && !has(&seen, "prices are old"), "{seen:?}");
        let place = |name: &str| seen.iter().position(|t| t == name).unwrap_or_else(|| panic!("no {name} in {seen:?}"));
        assert!(place("Headhunter") < place("Wanderlust") && place("Wanderlust") < place("Ruby Ring"));
        assert!(has(&seen, "No price") && has(&seen, "no character saved"), "{seen:?}");

        // Each line opens its own search.
        let search = draw(&ctx, size, vec![], &mut guide, &mut s).into_iter().find(|t| t.0 == "Search").unwrap().1.center();
        let mut opened = vec![];
        for e in [Event::PointerMoved(search), press_at(search, true), press_at(search, false)] {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), events: vec![e], ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| guide.ui(ui, &mut s));
            out.textures_delta.clear();
            opened.extend(out.platform_output.commands.into_iter().filter_map(|c| if let egui::OutputCommand::OpenUrl(u) = c { Some(u.url) } else { None }));
        }
        assert!(matches!(&opened[..], [u] if u.starts_with("https://www.pathofexile.com/trade2/search/poe2/")), "{opened:?}");

        // Ticked off by hand, kept, and put back.
        let seen = press(&ctx, "Have it", &mut guide, &mut s);
        assert!(!seen.iter().any(|t| t == "Headhunter") && has(&seen, "Ticked off (1)"), "{seen:?}");
        s.save_all();
        assert!(written(home, "state.json")["saved"]["ticks"].to_string().contains("Headhunter"));
        press(&ctx, "Ticked off (1)", &mut guide, &mut s);
        for _ in 0..30 {
            look(&mut guide, &mut s);
        }
        let seen = press(&ctx, "Put back", &mut guide, &mut s);
        assert!(has(&seen, "Headhunter") && !has(&seen, "Ticked off"), "{seen:?}");

        // Old prices say so, and those of another league do not show.
        s.prices.list = list(now - 3 * 24 * 3600);
        assert!(has(&look(&mut guide, &mut s), "These prices are old"));
        s.settings.league = "Standard".into();
        let seen = look(&mut guide, &mut s);
        assert!(has(&seen, "There are no prices for Standard") && !has(&seen, "divine"), "{seen:?}");
        s.prices.list = Default::default();
        assert!(has(&look(&mut guide, &mut s), "No prices are loaded"));

        // What was copied in the game and marked as worn counts, also without a save.
        assert!(has(&look(&mut guide, &mut s), "Wanderlust"));
        let boots = "Item Class: Boots\nRarity: Unique\nWanderlust\nWrapped Sandals\n--------\nItem Level: 10\n--------\n20% increased Movement Speed\n";
        s.compare(Some(boots.into()));
        pump_until(&mut s, |s| s.items.compared.is_some());
        s.wear("Boots");
        let seen = look(&mut guide, &mut s);
        assert!(!has(&seen, "Wanderlust") && has(&seen, "only what you copied while wearing it") && !has(&seen, "no character saved"), "{seen:?}");

        // An idea of the build is on the page, and does not count as missing.
        let mut b = s.tracker.build().clone();
        (b.id, b.items) = ("own-2".into(), vec![item("", "Headhunter", "Heavy Belt", true)]);
        s.tracker.add(b);
        let seen = look(&mut guide, &mut s);
        assert!(has(&seen, "Nothing is missing") && has(&seen, "Ideas for later") && has(&seen, "Headhunter"), "{seen:?}");
        guide.page = Page::Gear;
        assert!(has(&look(&mut guide, &mut s), "You have everything this build uses"));
        guide.page = Page::Shopping;

        // The page goes away with trading.
        s.set_modes(autobuild_core::tracker::Modes { solo: true, hardcore: false });
        look(&mut guide, &mut s);
        assert_eq!(guide.page, Page::Gear);
        assert!(!has(&look(&mut guide, &mut s), "Shopping list"));
    });
}
fn press_at(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() }
}

#[test]
fn copied_currency_shows_its_worth_in_the_game_and_on_the_gear_page() {
    alone("copied_currency_shows_its_worth_in_the_game_and_on_the_gear_page", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let prices = |at: i64| autobuild_core::prices::read(format!(r#"{{"league":"Now","at":{at},"divine":100,"uniques":[],"other":[["Chaos Orb","Currency",12]]}}"#).as_bytes()).unwrap();
        s.prices.list = prices(time::now());
        s.compare(Some("Item Class: Stackable Currency\nRarity: Currency\nChaos Orb\n--------\nStack Size: 3/20\n".into()));
        pump_until(&mut s, |s| s.items.copied.is_some());
        let mut guide = Guide::new(&s);
        guide.page = Page::Gear;
        let size = vec2(1180.0, 4000.0);
        let mut both = |s: &mut State| {
            let mut all = [vec![], vec![]];
            for _ in 0..2 {
                let text = |t: Vec<(String, Rect)>| t.into_iter().map(|t| t.0).collect::<Vec<_>>();
                all = [text(draw(&ctx, size, vec![], &mut guide, s)), text(seen(&ctx, vec2(1920.0, 1080.0), vec![], |ui| crate::overlay_ui::draw(ui, s)))];
            }
            all
        };
        for place in both(&mut s) {
            for line in ["3 × Chaos Orb", "About 36 exalted", "For all 3, at about 12 exalted each", "From poe.ninja, just now"] {
                assert!(place.iter().any(|t| t == line), "{line} in {place:?}");
            }
            assert!(!place.iter().any(|t| t == "This price is old."));
        }
        // Prices that come later count at once.
        s.prices.list = prices(5);
        for place in both(&mut s) {
            assert!(place.iter().any(|t| t == "This price is old."), "{place:?}");
        }
    });
}

#[test]
fn a_copied_tablet_shows_in_the_game_and_on_the_gear_page() {
    alone("a_copied_tablet_shows_in_the_game_and_on_the_gear_page", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let mods = "35% increased Quantity of Waystones found in Map\nMonsters have 12% increased Effectiveness\nMap is made of Cheese";
        s.compare(Some(format!(
            "Item Class: Tablet\nRarity: Rare\nPlanar Challenge\nIrradiated Tablet\n--------\nItem Level: 80\n--------\nAdds Irradiated to a Map (implicit)\n8 uses remaining (implicit)\n--------\n{mods}\n"
        )));
        pump_until(&mut s, |s| s.items.copied.is_some());
        let mut guide = Guide::new(&s);
        guide.page = Page::Gear;
        for i in 0..2 {
            let page = draw(&ctx, vec2(1180.0, 4000.0), vec![], &mut guide, &mut s);
            let card = seen(&ctx, vec2(1920.0, 1080.0), vec![], |ui| crate::overlay_ui::draw(ui, &s));
            for (place, all) in [("page", page), ("card", card)].into_iter().filter(|_| i == 1) {
                for line in [
                    "Irradiated Tablet",
                    "Adds Irradiated",
                    "Good for 8 more maps.",
                    "The tier of waystones stays the same.",
                    "Origin Cradles",
                    "Makes the map harder",
                    "Monsters have 12% increased Effectiveness",
                    "The app does not know",
                    "Map is made of Cheese",
                ] {
                    assert!(all.iter().any(|t| t.0.contains(line)), "{line} on the {place}: {all:?}");
                }
            }
        }
    });
}

#[test]
fn a_copied_waystone_shows_in_the_game_and_on_the_gear_page() {
    alone("a_copied_waystone_shows_in_the_game_and_on_the_gear_page", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let mods = "Monsters deal 17% of Damage as Extra Fire\nMap is made of Cheese";
        s.compare(Some(format!("Item Class: Waystones\nRarity: Magic\nBurning Waystone (Tier 5)\n--------\nItem Level: 70\n--------\n{mods}\n")));
        pump_until(&mut s, |s| s.items.copied.is_some());
        let mut guide = Guide::new(&s);
        guide.page = Page::Gear;
        for i in 0..2 {
            let page = draw(&ctx, vec2(1180.0, 4000.0), vec![], &mut guide, &mut s);
            let card = seen(&ctx, vec2(1920.0, 1080.0), vec![], |ui| crate::overlay_ui::draw(ui, &s));
            for (place, all) in [("page", page), ("card", card)].into_iter().filter(|_| i == 1) {
                for line in ["Burning Waystone (Tier 5)", "The app does not know", "Map is made of Cheese"] {
                    assert!(all.iter().any(|t| t.0.contains(line)), "{line} on the {place}: {all:?}");
                }
            }
        }
    });
}

#[test]
fn a_slot_shows_what_comes_after_crafting() {
    alone("a_slot_shows_what_comes_after_crafting", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let mut guide = Guide::new(&s);
        guide.page = Page::Gear;
        let size = vec2(1180.0, 2200.0);
        draw(&ctx, size, vec![], &mut guide, &mut s);
        let seen = draw(&ctx, size, vec![], &mut guide, &mut s);
        let gloves = seen.iter().find(|t| t.0.starts_with("Gloves")).unwrap_or_else(|| panic!("{seen:?}")).1.center();
        click(&ctx, size, gloves, &mut guide, &mut s);
        let has = |seen: &[String], text: &str| seen.iter().any(|t| t.starts_with(text));
        // It stays closed, so that the steps are easy to read.
        let seen = press(&ctx, "Going further", &mut guide, &mut s);
        assert!(has(&seen, "Craft it yourself"), "{seen:?}");
        for _ in 0..30 {
            draw(&ctx, size, vec![], &mut guide, &mut s);
        }
        let open: Vec<String> = draw(&ctx, size, vec![], &mut guide, &mut s).into_iter().map(|t| t.0).collect();
        assert!(has(&open, "Fill the sockets: Artificer's Orb"), "{open:?}");
    });
}

#[test]
fn a_click_on_the_name_of_a_setting_ticks_it() {
    alone("a_click_on_the_name_of_a_setting_ticks_it", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let mut guide = Guide::new(&s);
        guide.page = Page::Connect;
        for on in [true, false] {
            press(&ctx, "Stronger contrast", &mut guide, &mut s);
            assert_eq!(s.settings.contrast, on);
            press(&ctx, "Hardcore", &mut guide, &mut s);
            assert_eq!(s.settings.modes.hardcore, on);
            press(&ctx, "Race your last character", &mut guide, &mut s);
            assert_eq!(s.settings.race, on);
        }
    });
}

/// Clicks a button by its text, and says what is on screen after it.
fn press(ctx: &Context, name: &str, guide: &mut Guide, s: &mut State) -> Vec<String> {
    // High enough for the longest page, which is Settings.
    let size = vec2(1180.0, 2600.0);
    draw(ctx, size, vec![], guide, s);
    let seen = draw(ctx, size, vec![], guide, s);
    let at = seen.iter().find(|t| t.0 == name).unwrap_or_else(|| panic!("no {name} in {seen:?}")).1.center();
    click(ctx, size, at, guide, s);
    draw(ctx, size, vec![], guide, s);
    draw(ctx, size, vec![], guide, s).into_iter().map(|t| t.0).collect()
}

/// Presses a key, with Ctrl or Command when it is a shortcut.
fn key(ctx: &Context, key: egui::Key, shortcut: bool, guide: &mut Guide, s: &mut State) {
    let modifiers = if shortcut { egui::Modifiers { ctrl: true, command: true, ..Default::default() } } else { Default::default() };
    for pressed in [true, false] {
        let e = Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        draw(ctx, vec2(1180.0, 900.0), vec![e], guide, s);
    }
}
/// Opens the search, types a text, and says what is on screen then.
fn search_for(ctx: &Context, text: &str, guide: &mut Guide, s: &mut State) -> Vec<String> {
    let size = vec2(1180.0, 900.0);
    if guide.search.is_none() {
        key(ctx, egui::Key::F, true, guide, s);
    }
    assert!(guide.search.is_some());
    draw(ctx, size, vec![], guide, s);
    draw(ctx, size, vec![Event::Text(text.into())], guide, s);
    draw(ctx, size, vec![], guide, s).into_iter().map(|t| t.0).collect()
}

#[test]
fn the_search_leads_there_with_the_keyboard_alone() {
    use egui::Key;
    alone("the_search_leads_there_with_the_keyboard_alone", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let mut guide = Guide::new(&s);
        draw(&ctx, vec2(1180.0, 900.0), vec![], &mut guide, &mut s);
        // Nothing of it is there until it is opened, and nothing after it is closed.
        assert!(guide.search.is_none());
        let (g, s) = (&mut guide, &mut s);

        search_for(&ctx, "patch notes", g, s);
        key(&ctx, Key::Enter, false, g, s);
        assert!(g.page == Page::Notes && g.search.is_none());
        // Pages that open from another one, too. Ready for maps only comes at the end of the campaign.
        for (page, name, _) in INNER.iter().copied().filter(|i| i.0 != Page::Ready) {
            search_for(&ctx, name, g, s);
            key(&ctx, Key::Enter, false, g, s);
            assert!(g.page == page && g.search.is_none(), "{name}");
        }

        // A passive opens on the map with its tooltip.
        let t = &s.tracker;
        let notable = t.data.nodes.iter().find(|n| n.kind == NodeKind::Notable && t.build().route.contains_key(&n.id)).unwrap();
        search_for(&ctx, &notable.name, g, s);
        key(&ctx, Key::Enter, false, g, s);
        assert_eq!((g.page, g.map.centre), (Page::Tree, pos2(notable.x, notable.y)));

        // A gem and a unique of the build open their pages.
        let gem = s.tracker.build().gems[0].skill.clone();
        search_for(&ctx, &gem, g, s);
        key(&ctx, Key::Enter, false, g, s);
        assert_eq!(g.page, Page::Gems, "{gem}");
        let names: Vec<_> = autobuild_core::tips::uniques().map(|u| u.0).collect();
        let worn = s.tracker.build().items.iter().find(|i| i.unique && names.contains(&i.name)).unwrap().name.clone();
        search_for(&ctx, &worn, g, s);
        key(&ctx, Key::Enter, false, g, s);
        assert!(g.page == Page::Gear && g.gear.is_open(), "{worn}");

        // The arrows go through the list, and around its ends.
        search_for(&ctx, "gem", g, s);
        let at = |g: &Guide| g.search.as_ref().unwrap().at();
        key(&ctx, Key::ArrowDown, false, g, s);
        assert_eq!(at(g), 1);
        key(&ctx, Key::ArrowUp, false, g, s);
        key(&ctx, Key::ArrowUp, false, g, s);
        assert!(at(g) > 1);
        key(&ctx, Key::Escape, false, g, s);
        assert!(g.search.is_none() && g.page == Page::Gear);
    });
}

#[test]
fn the_search_shows_what_no_page_does() {
    use egui::Key;
    alone("the_search_shows_what_no_page_does", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let other = Build { id: "own-1".into(), name: "Other Build".into(), guide: None, ..Build::sample() };
        s.follow_build(other);
        let mut guide = Guide::new(&s);
        let (g, s) = (&mut guide, &mut s);
        draw(&ctx, vec2(1180.0, 900.0), vec![], g, s);
        let has = |seen: &[String], text: &str| seen.iter().any(|t| t.contains(text));
        let shown = |g: &mut Guide, s: &mut State| -> Vec<String> { draw(&ctx, vec2(1180.0, 900.0), vec![], g, s).into_iter().map(|t| t.0).collect() };

        let seen = search_for(&ctx, "qwrtzpsd", g, s);
        assert!(has(&seen, "Nothing has that name"), "{seen:?}");
        key(&ctx, Key::Enter, false, g, s);
        assert!(g.search.is_some());
        key(&ctx, Key::Escape, false, g, s);

        // With a typing mistake.
        assert!(!s.tracker.build().items.iter().any(|i| i.name == "Headhunter"));
        let seen = search_for(&ctx, "headhuntr", g, s);
        assert!(has(&seen, "Unique Heavy Belt"), "{seen:?}");
        key(&ctx, Key::Enter, false, g, s);
        let seen = shown(g, s);
        assert!(has(&seen, "+(40-60) to maximum Life") && has(&seen, "Back"), "{seen:?}");
        // Escape goes back to the results first, and closes the search then.
        key(&ctx, Key::Escape, false, g, s);
        assert!(has(&shown(g, s), "Unique Heavy Belt"));
        key(&ctx, Key::Escape, false, g, s);
        assert!(g.search.is_none());

        search_for(&ctx, "clearfell", g, s);
        key(&ctx, Key::Enter, false, g, s);
        let seen = shown(g, s);
        assert!(has(&seen, "Zone in Act 1, area level 2") && has(&seen, "+10% cold resistance"), "{seen:?}");
        // Enter on the button that Tab has reached presses that one, here Back.
        key(&ctx, Key::Tab, false, g, s);
        key(&ctx, Key::Tab, false, g, s);
        key(&ctx, Key::Enter, false, g, s);
        assert!(g.search.is_some() && has(&shown(g, s), "Zone in Act 1"));
        assert!(!has(&shown(g, s), "Open Campaign"));
        key(&ctx, Key::Enter, false, g, s);
        shown(g, s);
        key(&ctx, Key::Enter, false, g, s);
        assert!(g.page == Page::Campaign && g.search.is_none());

        // The sample build can be followed from here, and another one has its page.
        search_for(&ctx, "whirling blades", g, s);
        let at = g.search.as_ref().unwrap().hits().iter().position(|e| e.kind == "Build").unwrap();
        for _ in 0..at {
            key(&ctx, Key::ArrowDown, false, g, s);
        }
        key(&ctx, Key::Enter, false, g, s);
        assert!(has(&shown(g, s), "Follow this build"));
        key(&ctx, Key::Enter, false, g, s);
        assert!(s.tracker.build().is_sample() && g.search.is_none());
        search_for(&ctx, "other build", g, s);
        key(&ctx, Key::Enter, false, g, s);
        assert_eq!((g.page, g.opened.as_deref()), (Page::Builds, Some("own-1")));
    });
}

#[test]
fn an_open_search_draws_nothing_while_nobody_types() {
    alone("an_open_search_draws_nothing_while_nobody_types", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let mut guide = Guide::new(&s);
        guide.open_search(&s);
        let mut wait = Duration::ZERO;
        for i in 0..90 {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1180.0, 900.0))), time: Some(f64::from(i) / 10.0), focused: true, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| guide.ui(ui, &mut s));
            out.textures_delta.clear();
            wait = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        }
        assert!(ctx.memory(|m| m.focused().is_some()), "the box waits for text");
        assert!(wait > Duration::from_secs(20), "it draws again after {wait:?}");
    });
}

#[test]
fn no_tooltip_of_the_page_stays_over_the_search() {
    alone("no_tooltip_of_the_page_stays_over_the_search", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let mut guide = Guide::new(&s);
        guide.page = Page::Next;
        let size = crate::SMALLEST;
        let tip = |guide: &mut Guide, s: &mut State| (0..60).map(|_| draw(&ctx, size, vec![], guide, s)).last().unwrap().iter().any(|t| t.0.contains("\nVersion "));
        // The picture at the top of the narrow side panel has a tooltip.
        draw(&ctx, size, vec![], &mut guide, &mut s);
        draw(&ctx, size, vec![Event::PointerMoved(pos2(RAIL / 2.0, 30.0))], &mut guide, &mut s);
        assert!(tip(&mut guide, &mut s));
        guide.open_search(&s);
        assert!(!tip(&mut guide, &mut s));
        guide.search = None;
        assert!(tip(&mut guide, &mut s));
    });
}

#[test]
fn the_search_opens_with_a_click_in_every_window() {
    alone("the_search_opens_with_a_click_in_every_window", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        for size in [vec2(1180.0, 900.0), crate::SMALLEST] {
            let mut guide = Guide::new(&s);
            draw(&ctx, size, vec![], &mut guide, &mut s);
            draw(&ctx, size, vec![], &mut guide, &mut s);
            // The button has no text, so every place of the side panel's upper part is tried.
            let places = (40..460).step_by(12).flat_map(|y| [27.0, 185.0].map(|x| pos2(x, y as f32)));
            let hit = places.into_iter().find(|p| {
                draw(&ctx, size, vec![Event::PointerMoved(*p)], &mut guide, &mut s);
                click(&ctx, size, *p, &mut guide, &mut s);
                guide.search.is_some()
            });
            assert!(hit.is_some(), "{size}");
            // Its box stays inside the window.
            for _ in 0..4 {
                draw(&ctx, size, vec![], &mut guide, &mut s);
            }
            // One letter at a time, as a person types.
            for letter in "lightning".chars() {
                draw(&ctx, size, vec![Event::Text(letter.into())], &mut guide, &mut s);
            }
            draw(&ctx, size, vec![], &mut guide, &mut s);
            let seen = draw(&ctx, size, vec![], &mut guide, &mut s);
            let row = seen.iter().filter(|t| t.0.starts_with("Support gem")).map(|t| t.1.right()).fold(0.0, f32::max);
            assert!(row > 0.0 && row < size.x, "{size}: {row}");
            let hits: Vec<String> = guide.search.as_ref().unwrap().hits().iter().map(|e| e.name.clone()).collect();
            let sees = |seen: &[(String, Rect)], name: &str| seen.iter().any(|t| t.0 == name && t.1.height() > 8.0);
            assert!(hits.len() > 8);
            if size != crate::SMALLEST {
                assert!(hits.iter().all(|h| sees(&seen, h)), "{hits:?} {seen:?}");
                continue;
            }
            // A small window has no room for the whole list. It follows the arrow keys.
            assert!(!sees(&seen, hits.last().unwrap()));
            let up = Event::Key { key: egui::Key::ArrowUp, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
            draw(&ctx, size, vec![up], &mut guide, &mut s);
            let began = Instant::now();
            while !sees(&draw(&ctx, size, vec![], &mut guide, &mut s), hits.last().unwrap()) {
                assert!(began.elapsed() < Duration::from_secs(20), "it does not scroll");
            }
        }
    });
}

#[test]
fn the_setup_shows_on_the_first_start_only() {
    alone("the_setup_shows_on_the_first_start_only", |home| {
        let has = |seen: &[String], text: &str| seen.iter().any(|t| t == text);
        let (ctx, mut s) = open();
        let mut guide = Guide::new(&s);
        let seen = press(&ctx, "Look again", &mut guide, &mut s);
        assert!(has(&seen, "Step 1 of 3") && has(&seen, "Find your game's log") && !has(&seen, "Next steps"), "{seen:?}");
        // The person chose the file.
        s.post.send(Msg::LogFile(write_log(home)));
        pump_until(&mut s, |s| s.tracker.live);
        let seen = press(&ctx, "Next", &mut guide, &mut s);
        assert!(has(&seen, "Step 2 of 3") && has(&seen, "Popular builds"), "{seen:?}");
        // A popular build is listed there, and has its own page.
        pump_until(&mut s, |s| !s.builds.popular.busy);
        s.builds.popular.builds = vec![Build { id: "https://pobb.in/test".into(), name: "Some Popular Build".into(), guide: None, ..Build::sample() }];
        let seen = press(&ctx, "Details", &mut guide, &mut s);
        assert!(has(&seen, "Some Popular Build") && has(&seen, "Made for") && !has(&seen, "Step 2 of 3"), "{seen:?}");
        // The sites answer while it is open.
        s.builds.popular = crate::state::Popular { builds: s.builds.popular.builds.clone(), ..Default::default() };
        let seen = press(&ctx, "Back to all builds", &mut guide, &mut s);
        assert!(has(&seen, "Step 2 of 3") && has(&seen, "Some Popular Build"), "{seen:?}");
        s.save_all();
        drop(s);

        // Closed halfway, it goes on from there.
        let (ctx, mut s) = open();
        let mut guide = Guide::new(&s);
        assert!(!s.settings.overlay);
        let seen = press(&ctx, "Next", &mut guide, &mut s);
        assert!(has(&seen, "Step 3 of 3") && s.settings.overlay, "{seen:?}");
        let seen = press(&ctx, "Turn it off", &mut guide, &mut s);
        assert!(has(&seen, "Next steps") && !s.settings.overlay, "{seen:?}");
        s.save_all();
        drop(s);

        let (ctx, mut s) = open();
        assert_eq!(s.settings.setup, None);
        pump_until(&mut s, |s| s.tracker.live);
        // It can be opened again, and leaving it changes nothing.
        let mut guide = Guide { page: Page::Connect, ..Default::default() };
        let seen = press(&ctx, "Open again", &mut guide, &mut s);
        assert!(has(&seen, "Step 1 of 3") && has(&seen, "Tester, level 14 Witch."), "{seen:?}");
        press(&ctx, "Skip the setup", &mut guide, &mut s);
        assert!(s.settings.setup.is_none() && !s.settings.overlay && s.tracker.me.is_some());
        drop(s);

        // People who had the app before do not get it, even if their file is damaged.
        for text in ["{}", "{"] {
            for f in ["state.json", "state.backup.json"] {
                fs::write(home.join("poe2-autobuild").join(f), text).unwrap();
            }
            assert_eq!(open().1.settings.setup, None, "{text}");
        }
    });
}

#[test]
fn a_saved_build_is_compared_with_the_followed_one() {
    alone("a_saved_build_is_compared_with_the_followed_one", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let mut other = Build { id: "own-1".into(), name: "Other Build".into(), guide: None, ..Build::sample() };
        // One passive at an outer end of the tree.
        let end = *other.route.keys().find(|i| s.tracker.data.links(**i).iter().filter(|j| other.route.contains_key(j) || s.tracker.data.is_start(**j)).count() == 1).unwrap();
        other.route.remove(&end);
        s.follow_build(other);
        s.tracker.pick("sample");
        let mut guide = Guide { page: Page::Builds, opened: Some("own-1".into()), ..Default::default() };
        let (size, has) = (vec2(1180.0, 3000.0), |seen: &[(String, Rect)], text: &str| seen.iter().any(|t| t.0.starts_with(text)));
        assert!(has(&draw(&ctx, size, vec![], &mut guide, &mut s), "Comparing…"));
        let began = Instant::now();
        let seen = loop {
            s.pump();
            let seen = draw(&ctx, size, vec![], &mut guide, &mut s);
            if !has(&seen, "Comparing…") {
                break seen;
            }
            assert!(began.elapsed() < Duration::from_secs(20), "it is never done");
            thread::sleep(Duration::from_millis(2));
        };
        assert!(has(&seen, "Next to the build you follow") && has(&seen, "Switching takes 1 refund, "), "{seen:?}");
        press(&ctx, "Follow", &mut guide, &mut s);
        assert_eq!(s.tracker.build().id, "own-1");
    });
}

#[test]
fn a_copy_says_when_its_original_has_a_newer_version() {
    alone("a_copy_says_when_its_original_has_a_newer_version", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        pump_until(&mut s, |s| !s.builds.popular.busy);
        let made = |id: &str, name: &str, day: Option<u64>| Build {
            id: format!("https://pobb.in/{id}"),
            url: Some(format!("https://pobb.in/{id}")),
            name: name.into(),
            guide: None,
            credit: Some(Credit { author: "Some Author".into(), page: Some("https://www.poebuilds.cc/poe2/author/some".into()), guide: None }),
            found_on: "PoE Builds".into(),
            posted: day.map(|d| Posted { after: d, by: d + 1 }),
            ..Build::sample()
        };
        // Copied before the app knew how old the build is.
        s.follow_build(made("first1", "First", None));
        let node = *s.tracker.build().route.keys().find(|i| s.tracker.skip(**i).is_some_and(|k| k.cut.is_empty())).unwrap();
        s.change_build(What::Skip { node, around: true });
        assert!(s.tracker.own_copy().is_some());
        let listed = vec![made("first1", "First", Some(1)), made("later1", "Later", Some(5))];
        assert!(s.tracker.credit(&listed));
        s.builds.popular.builds = listed;
        s.save_all();
        assert_eq!(s.newer_version().map(|b| b.name.as_str()), Some("Later"));

        let mut guide = Guide { page: Page::Next, ..Default::default() };
        let seen = press(&ctx, "Compare", &mut guide, &mut s);
        assert!(guide.page == Page::Builds && seen.iter().any(|t| t == "Later"), "{seen:?}");
        let seen = press(&ctx, "Back to all builds", &mut guide, &mut s);
        assert!(seen.iter().any(|t| t.starts_with("has a newer version of the build you copied.")), "{seen:?}");
        // Another change works the copy out again, and it still knows.
        s.undo_change(Some(0));
        assert!(s.newer_version().is_some());
        press(&ctx, "Not this one", &mut guide, &mut s);
        assert!(s.newer_version().is_none());
    });
}

#[test]
fn a_newer_version_is_offered_until_it_is_declined() {
    alone("a_newer_version_is_offered_until_it_is_declined", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        pump_until(&mut s, |s| !s.builds.popular.busy);
        let made = |id: &str, name: &str, day: u64| Build {
            id: format!("https://pobb.in/{id}"),
            url: Some(format!("https://pobb.in/{id}")),
            name: name.into(),
            guide: None,
            credit: Some(Credit { author: "Some Author".into(), page: Some("https://www.poebuilds.cc/poe2/author/some".into()), guide: None }),
            found_on: "PoE Builds".into(),
            posted: Some(Posted { after: day, by: day + 1 }),
            ..Build::sample()
        };
        const LINE: &str = "has a newer version of your build.";
        let has = |seen: &[String], text: &str| seen.iter().any(|t| t == text);
        s.follow_build(made("first1", "First", 1));
        s.builds.popular.builds = vec![made("first1", "First", 1), made("later1", "Later", 5)];
        let mut guide = Guide { page: Page::Next, ..Default::default() };

        // Next steps leads to the comparison, and nothing is switched by itself.
        let seen = press(&ctx, "Compare", &mut guide, &mut s);
        assert!(guide.page == Page::Builds && has(&seen, "Later") && has(&seen, "Next to the build you follow"), "{seen:?}");
        assert_eq!(s.tracker.build().name, "First");
        let seen = press(&ctx, "Back to all builds", &mut guide, &mut s);
        assert!(has(&seen, LINE) && has(&seen, "Some Author"), "{seen:?}");

        let seen = press(&ctx, "Not this one", &mut guide, &mut s);
        assert!(!has(&seen, LINE), "{seen:?}");
        s.save_all();
        drop(s);
        let (_, mut s) = open();
        pump_until(&mut s, |s| !s.builds.popular.busy);
        s.builds.popular.builds = vec![made("later1", "Later", 5)];
        assert!(s.newer_version().is_none(), "also after a restart");
        // The one after that is another question, and following it ends the matter.
        s.builds.popular.builds.push(made("later2", "Latest", 9));
        let next = s.newer_version().unwrap().clone();
        assert_eq!(next.name, "Latest");
        s.follow_build(next);
        assert!(s.newer_version().is_none());
        // Going back to the first one does not bring up what the player has.
        s.tracker.pick("https://pobb.in/first1");
        assert!(s.newer_version().is_none());
    });
}

#[test]
fn the_damage_names_what_it_counts_and_can_be_changed() {
    const RING: &str = "Item Class: Rings\nRarity: Rare\nStorm Whorl\nSapphire Ring\n--------\nItem Level: 40\n--------\n+90 to maximum Life\n";
    alone("the_damage_names_what_it_counts_and_can_be_changed", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        s.compare(Some(RING.into()));
        pump_until(&mut s, |s| s.items.compared.is_some());
        let plan = s.plan();
        let skill = |dps: f64| [("TotalDPS", dps), ("Speed", 1.0), ("Rate", 1.0)].map(|(k, v)| (k.to_owned(), v)).into();
        // The last skill of the plan is not on the character.
        let (last, i) = (plan.skills.last().unwrap().0.clone(), plan.skills.len());
        let uses = |dps| (1..i).map(|n| (n, skill(dps))).collect();
        let round = autobuild_core::rotation::round(&plan, &uses(100.0), &uses(110.0));
        let counted = Counted { plan: plan.clone(), round: round.clone() };
        s.items.counted = Some(counted.clone());
        let known = Damage::Known(effects_of_round(&plan, &round, &Default::default(), &Default::default()), Box::new(counted));
        s.items.damage = Some(known);

        let mut guide = Guide { page: Page::Gear, ..Default::default() };
        let seen = press(&ctx, "What counts for damage", &mut guide, &mut s);
        let has = |seen: &[String], text: &str| seen.iter().any(|t| t == text);
        assert!(has(&seen, "+10% DPS with the boss rotation") && has(&seen, "The skills are the build's steps for bosses."), "{seen:?}");
        assert!(has(&seen, &last) && has(&seen, "not on your character"), "{seen:?}");
        // Another choice shows no old numbers.
        let seen = press(&ctx, "Maps", &mut guide, &mut s);
        assert!(!has(&seen, "not on your character"), "{seen:?}");
        assert!(s.settings.rotations["sample"].maps);
    });
}

/// Without a save, with one that is gone, while it runs, stopped, and after a newer save.
#[test]
fn what_to_improve_runs_only_when_asked_and_says_what_it_is_about() {
    alone("what_to_improve_runs_only_when_asked_and_says_what_it_is_about", |home| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        // It opens from the Next steps page, which works nothing out for it.
        let mut guide = Guide::default();
        let seen = draw(&ctx, vec2(1180.0, 2200.0), vec![], &mut guide, &mut s);
        let open = seen.iter().filter(|t| t.0 == "Open").map(|t| t.1.center()).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        click(&ctx, vec2(1180.0, 2200.0), open, &mut guide, &mut s);
        assert!(guide.page == Page::Improve && s.improve.going == Going::No);
        let seen = press(&ctx, "Back to Next steps", &mut guide, &mut s);
        assert!(guide.page == Page::Next && seen.iter().any(|t| t.starts_with("Tries changes to your gear")), "{seen:?}");
        guide.page = Page::Improve;
        let size = vec2(1180.0, 2200.0);
        let see = |guide: &mut Guide, s: &mut State| draw(&ctx, size, vec![], guide, s).into_iter().map(|t| t.0).collect::<Vec<_>>();
        let has = |seen: &[String], text: &str| seen.iter().any(|t| t.contains(text));
        let seen = see(&mut guide, &mut s);
        assert!(has(&seen, "This needs your character.") && !has(&seen, "Find what to improve"), "{seen:?}");

        let save = Import {
            at: crate::time::stamp(std::time::SystemTime::now() - Duration::from_secs(2 * 60 * 60)),
            origin: Some(Origin::File(home.join("gone.xml"))),
            level: 40,
            class: "Shadow".into(),
            have: s.tracker.build().route.keys().copied().take(2).collect(),
            ..Default::default()
        };
        assert!(s.tracker.import(save.clone()));
        let seen = see(&mut guide, &mut s);
        assert!(has(&seen, "at level 40, 2 hours ago.") && !has(&seen, "save it again") && s.improve.going == Going::No, "{seen:?}");
        press(&ctx, "Find what to improve", &mut guide, &mut s);
        pump_until(&mut s, |s| s.improve.going == Going::Done);
        let seen = see(&mut guide, &mut s);
        assert!(has(&seen, "Your Path of Building save could not be opened.") && has(&seen, "Try again") && !has(&seen, "None of the changes"), "{seen:?}");

        let found = |area, about: &str, title: &str, score| Found {
            area,
            about: about.into(),
            title: title.into(),
            act: "Do this.".into(),
            against: format!("Compared without {title}"),
            effects: vec![Effect { text: format!("+{score}% DPS"), good: Some(true), change: Some(score as f32) }],
            score,
        };
        (s.improve.going, s.improve.wrong, s.improve.all, s.improve.tried) = (Going::Yes, None, 9, 3);
        s.improve.gaps = vec![Gap { title: "Raise your resistances to 75%".into(), detail: "When you saved: fire 10%.".into() }];
        s.improve.found = vec![found(Area::Gear, "Weapon 1", "Main hand", 30.0), found(Area::Gems, "Whirling Blades", "Whirling Blades to level 9", 9.0), found(Area::Passives, "1", "Nowhere", 1.0)];
        let seen = see(&mut guide, &mut s);
        let at = |text: &str| seen.iter().position(|t| t.contains(text)).unwrap_or_else(|| panic!("no {text} in {seen:?}"));
        assert!(at("Tried 3 of 9") < at("Raise your resistances") && at("Raise your resistances") < at("1. Main hand") && at("Compared without Main hand") < at("2. Whirling Blades to level 9"));
        assert!(at("2. Whirling") < at("Little or no gain") && at("Little or no gain") < at("Passive: Nowhere"));

        guide.page = Page::Next;
        assert!(has(&see(&mut guide, &mut s), "Best so far: Main hand, +30% DPS"));
        guide.page = Page::Improve;

        let seen = press(&ctx, "Stop", &mut guide, &mut s);
        assert!(has(&seen, "Stopped after 3 of 9.") && has(&seen, "1. Main hand") && s.improve.going == Going::Stopped, "{seen:?}");
        // The answers were about the older save.
        assert!(s.tracker.import(Import { at: crate::time::stamp(std::time::SystemTime::now()), ..save }));
        s.tracker.me.as_mut().unwrap().level = 44;
        let seen = see(&mut guide, &mut s);
        assert!(!has(&seen, "Main hand") && has(&seen, "You are level 44 now, so save it again first.") && s.improve.going == Going::No, "{seen:?}");
    });
}

#[test]
fn a_set_can_be_chosen_and_is_remembered() {
    alone("a_set_can_be_chosen_and_is_remembered", |home| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let mut b = Build { id: "own-1".into(), name: "Staged Build".into(), guide: None, ..Build::sample() };
        let names = ["Act 1", "Endgame"].map(|n| Stage { name: n.into(), passives: None }).to_vec();
        b.check = Some(Check { gems: names.clone(), items: names, open_gems: 1, shown: 1, ..Default::default() });
        b.gem_sets = vec![b.gems[..1].to_vec(), b.gems.clone()];
        b.item_sets = vec![b.items[..1].to_vec(), b.items.clone()];
        let all = b.gems.len();
        s.follow_build(b);
        assert_eq!(s.tracker.build().gems.len(), 1);
        let mut guide = Guide { page: Page::Gems, ..Default::default() };
        let size = vec2(1180.0, 1800.0);
        let has = |seen: &[(String, Rect)], text: &str| seen.iter().any(|t| t.0.starts_with(text));
        assert!(has(&draw(&ctx, size, vec![], &mut guide, &mut s), "Set in use: Act 1, for your level."));
        guide.page = Page::Gear;
        assert!(has(&draw(&ctx, size, vec![], &mut guide, &mut s), "Set in use: Act 1, for your level."));
        guide.page = Page::Builds;
        press(&ctx, "By level: Act 1", &mut guide, &mut s);
        press(&ctx, "Endgame", &mut guide, &mut s);
        assert_eq!((s.tracker.build().gems.len(), s.tracker.using()), (all, [1, 0]));
        s.save_all();
        drop(s);
        assert_eq!(written(home, "state.json")["saved"]["sets"]["own-1"], json!({ "gems": [1, "Endgame"], "items": null }));
        let (_, s) = open();
        assert_eq!(s.tracker.using(), [1, 0]);
    });
}

#[test]
fn a_crash_is_offered_as_a_report_until_it_is_seen() {
    alone("a_crash_is_offered_as_a_report_until_it_is_seen", |home| {
        write(home, "state.json", &json!({ "settings": { "log": write_log(home), "planner": home.join("Tester") } }));
        write(home, "crash.json", &json!({ "version": "0.0.9", "at": 5, "place": "app/src/map.rs:1:2", "text": "Tester was here" }));
        let (ctx, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        s.say = (format!("{} is gone", home.join("a.txt").display()), true);
        s.pump();
        let mut guide = Guide::new(&s);
        press(&ctx, "See the report", &mut guide, &mut s);
        let text = s.report.text.clone().unwrap();
        for part in ["The app stopped by itself", "version 0.0.9", "Where: app/src/map.rs:1:2", "Why: (name) was here", "~/a.txt is gone", "Game log: ~/Client.txt", "Character: known"] {
            assert!(text.replace('\\', "/").contains(part), "{part}: {text}");
        }
        assert!(!text.contains("Tester") && !text.contains(home.to_str().unwrap()), "{text}");
        // Closing it is not an answer yet, but saving it is. What is saved is the text on screen.
        press(&ctx, "Close", &mut guide, &mut s);
        assert!(s.report.crash.is_some() && s.report.text.is_none());
        // A file that is only chosen now would be missing without a word.
        s.post.send(Msg::ReportFile(home.join("late.txt")));
        pump_until(&mut s, |s| s.say.0.starts_with("The report was not saved"));
        assert!(s.report.crash.is_some() && !home.join("late.txt").exists());
        press(&ctx, "See the report", &mut guide, &mut s);
        s.report.text = Some("Changed".into());
        s.post.send(Msg::ReportFile(home.join("no/folder.txt")));
        pump_until(&mut s, |s| s.report.said.1);
        assert!(s.report.crash.is_some());
        s.post.send(Msg::ReportFile(home.join("report.txt")));
        pump_until(&mut s, |s| s.report.crash.is_none());
        assert_eq!(fs::read_to_string(home.join("report.txt")).unwrap(), "Changed");
        press(&ctx, "Open Feedback", &mut guide, &mut s);
        assert!(guide.page == Page::Feedback && s.report.text.is_none());
        drop(s);
        assert!(open().1.report.crash.is_none());
    });
}

#[test]
fn a_backup_moves_to_another_computer_and_can_be_taken_back() {
    alone("a_backup_moves_to_another_computer_and_can_be_taken_back", |home| {
        let [.., (_, mut old)] = old_files(&write_log(home));
        old["settings"]["contrast"] = json!(true);
        old["settings"]["no_bars"] = json!(true);
        old["settings"]["race"] = json!(true);
        old["settings"]["zoom"] = json!(1.25);
        old["saved"]["ticks"] = json!({ "Tester": { "t:1": true } });
        write(home, "state.json", &old);
        let (_, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        let file = home.join("moved.json");
        s.post.send(Msg::SaveBackup(file.clone()));
        pump_until(&mut s, |s| !s.backup.said.0.is_empty());
        assert!(!s.backup.said.1, "{}", s.backup.said.0);
        let text = fs::read_to_string(&file).unwrap();
        let place = json!(home.to_str().unwrap()).to_string();
        for private in [place.trim_matches('"'), "Left one", "Client.txt", "Path of Building"] {
            assert!(!text.contains(private), "{private} is in the backup");
        }
        assert!(!home.join("moved.json.tmp").exists());
        // Or the last save comes after the files are gone.
        s.save_all();
        drop(s);

        // The other computer, with a tick of its own.
        for f in ["state.json", "state.backup.json", "log.json"] {
            let _ = fs::remove_file(home.join("poe2-autobuild").join(f));
        }
        write(home, "state.json", &json!({ "settings": { "monitor": "Mine", "card_place": 1 }, "saved": { "ticks": { "Other": { "t:2": true } } } }));
        let (ctx, mut s) = open();
        let mine = serde_json::to_value(&s.tracker.saved.ticks).unwrap();
        let mut guide = Guide { page: Page::Connect, ..Default::default() };
        // A file that is no good changes nothing, and does not ask.
        for (name, bytes) in [("bad.json", &b"{"[..]), ("cut.json", &text.as_bytes()[..text.len() / 2])] {
            fs::write(home.join(name), bytes).unwrap();
            s.post.send(Msg::LoadBackup(home.join(name)));
            pump_until(&mut s, |s| s.backup.said.1);
            s.backup.said = Default::default();
            assert!(s.backup.ask.is_none());
        }
        for not_a_file in [home.to_owned(), home.join("none.json")] {
            s.post.send(Msg::LoadBackup(not_a_file));
            pump_until(&mut s, |s| s.backup.said.1);
            s.backup.said = Default::default();
        }
        let ask = |s: &mut State| {
            s.post.send(Msg::LoadBackup(file.clone()));
            pump_until(s, |s| s.backup.ask.is_some());
        };
        ask(&mut s);
        let text = s.backup.ask.clone().unwrap();
        assert!(text.contains("has 1 added build, ticked steps of 1 character and 0 worn items") && text.contains("replaces your settings, 0 added builds, ticked steps of 1 character"), "{text}");
        press(&ctx, "Keep mine", &mut guide, &mut s);
        assert!(s.tracker.build().is_sample() && s.backup.ask.is_none() && s.backup.earlier.is_none());

        ask(&mut s);
        press(&ctx, "Replace mine", &mut guide, &mut s);
        let loaded = |s: &State| (s.tracker.build().name.clone(), s.settings.card_place, s.settings.contrast, s.settings.tree_key, s.settings.overlay);
        assert_eq!(loaded(&s), ("My Spark".into(), 2, true, Some(79), true));
        assert!(s.tracker.saved.ticks["Tester"]["t:1"] && s.settings.monitor.as_deref() == Some("Mine"));
        assert!(s.settings.no_bars && s.settings.race);
        assert_eq!(ctx.zoom_factor(), 1.25);
        s.save_all();
        drop(s);

        // It is still there after a restart, and so is the way back.
        let (ctx, mut s) = open();
        assert_eq!(loaded(&s).0, "My Spark");
        assert!(s.backup.earlier.is_some());
        press(&ctx, "Swap back", &mut guide, &mut s);
        assert_eq!(loaded(&s), (Build::sample().name, 1, false, None, false));
        assert_eq!(serde_json::to_value(&s.tracker.saved.ticks).unwrap(), mine);
        press(&ctx, "Swap back", &mut guide, &mut s);
        assert_eq!(loaded(&s).0, "My Spark");

        // An update took a node of the earlier build out of the passive tree. It stays, for a later tree.
        press(&ctx, "Swap back", &mut guide, &mut s);
        let kept = home.join("poe2-autobuild/before-backup.json");
        let mut old: Value = serde_json::from_slice(&fs::read(&kept).unwrap()).unwrap();
        old["builds"][0]["route"]["999999"] = json!(["s", 3]);
        fs::write(&kept, old.to_string()).unwrap();
        press(&ctx, "Swap back", &mut guide, &mut s);
        assert_eq!((loaded(&s).0.as_str(), s.tracker.build().gone, s.backup.said.0.as_str()), ("My Spark", 1, "Swapped."));
        assert!(s.tracker.saved.builds[0].route.contains_key(&999_999));
        // It is on the disk already, because the file it came from now has the other data.
        assert!(fs::read_to_string(home.join("poe2-autobuild/state.json")).unwrap().contains("999999"));

        // Another build with the same id does not keep what was said about this one.
        s.check_builds();
        let before = s.builds.report.range.clone();
        let mut other: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        other["builds"][0]["check"] = json!({ "level": 33, "trees": [], "gems": [], "items": [] });
        fs::write(&file, other.to_string()).unwrap();
        ask(&mut s);
        press(&ctx, "Replace mine", &mut guide, &mut s);
        s.check_builds();
        assert_eq!((before.starts_with("Level not known"), s.builds.report.range.as_str()), (true, "Level 33 only"));

        // Without room for the present data, nothing is replaced.
        fs::remove_file(&kept).unwrap();
        fs::create_dir(&kept).unwrap();
        ask(&mut s);
        press(&ctx, "Replace mine", &mut guide, &mut s);
        assert!(s.backup.said.1 && s.backup.said.0.starts_with("Nothing was changed"), "{}", s.backup.said.0);
        fs::remove_dir(&kept).unwrap();

        press(&ctx, "Save a backup", &mut guide, &mut s);
        ask(&mut s);
        press(&ctx, "Replace mine", &mut guide, &mut s);
        assert!(kept.exists());
        s.forget();
        assert!(!kept.exists() && s.backup.earlier.is_none());
    });
}

#[test]
fn the_party_page_asks_before_it_does_anything_large() {
    alone("the_party_page_asks_before_it_does_anything_large", |home| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let mut guide = Guide { page: Page::Party, ..Default::default() };
        let wide = vec2(1180.0, 2200.0);
        let has = |seen: &[String], text: &str| seen.iter().any(|t| t.contains(text));
        let seen = |g: &mut Guide, s: &mut State| {
            draw(&ctx, wide, vec![], g, s);
            draw(&ctx, wide, vec![], g, s).into_iter().map(|t| t.0).collect::<Vec<_>>()
        };
        // Without a party, a code that is pasted is not taken for a build, and never shows.
        let code = "A".repeat(400);
        draw(&ctx, wide, vec![Event::Paste(code.clone())], &mut guide, &mut s);
        let out = seen(&mut guide, &mut s);
        assert!(guide.page == Page::Party && s.party.said.1 && has(&out, "That is not a party code") && !has(&out, "AAAA"), "{out:?}");

        // The address shows before anything connects, and a name is needed.
        s.party.now = made_up("invited");
        s.party.said = Default::default();
        let out = press(&ctx, "Ask to join", &mut guide, &mut s);
        assert!(has(&out, "192.168.1.20:7777") && has(&out, "inside your own network") && has(&out, "Choose a name first."), "{out:?}");
        assert!(s.party.said.0.is_empty(), "the button is off");
        // It can be a friend's home, so on a stream it only shows when asked for.
        s.hide_names(true);
        let out = seen(&mut guide, &mut s);
        assert!(!has(&out, "192.168.1.20") && has(&out, "inside your own network"), "{out:?}");
        assert!(has(&press(&ctx, "Show the address", &mut guide, &mut s), "192.168.1.20:7777"));
        s.hide_names(false);
        seen(&mut guide, &mut s);
        s.hide_names(true);
        assert!(!has(&seen(&mut guide, &mut s), "192.168.1.20"), "hidden again the next time");
        s.hide_names(false);
        press(&ctx, "Cancel", &mut guide, &mut s);
        assert!(matches!(s.party.now, Now::None));

        s.party.now = made_up("asking");
        let out = seen(&mut guide, &mut s);
        assert!(has(&out, "4029  1773  5806"), "{out:?}");

        // On the way out there is only one thing left to click.
        s.party.now = made_up("owner");
        let Now::In(l) = &mut s.party.now else { panic!("not in a party") };
        l.leaving = true;
        let out = seen(&mut guide, &mut s);
        assert!(has(&out, "Leave without waiting"), "{out:?}");
        for gone in ["Copy party code", "Pause", "Make a new code", "Remove", "Mute", "Let in", "Brannoc"] {
            assert!(!has(&out, gone), "{gone}");
        }
        assert!(!out.iter().any(|t| t == "Leave"));

        s.party.now = made_up("owner");
        let out = seen(&mut guide, &mut s);
        for text in ["Marla asks to join", "1182  0466  7093", "Level 42, Ziggurat Encampment", "40 min ago: level 12", "1 day ago: level 67", "Muted", "No word yet"] {
            assert!(has(&out, text), "{text}: {out:?}");
        }
        let members = |s: &State| if let Now::In(l) = &s.party.now { (l.party.members().len(), l.requests.len(), l.party.members().iter().filter(|m| m.muted).count(), l.paused) } else { panic!("not in a party") };
        assert_eq!(members(&s), (5, 1, 1, false));
        press(&ctx, "Unmute", &mut guide, &mut s);
        assert_eq!(members(&s), (5, 1, 0, false));
        // The first click only asks.
        assert!(has(&press(&ctx, "Remove", &mut guide, &mut s), "Remove for good") && s.party.said.0.is_empty());
        assert!(!has(&press(&ctx, "Keep", &mut guide, &mut s), "Remove for good"));
        assert!(has(&press(&ctx, "Make a new code", &mut guide, &mut s), "The old one stops working") && s.party.said.0.is_empty());
        assert!(!has(&press(&ctx, "Keep the old one", &mut guide, &mut s), "The old one stops working"));
        // Everything one member needs is in two columns when there is room.
        let lines = |g: &mut Guide, s: &mut State| {
            let Now::In(l) = &s.party.now else { panic!("not in a party") };
            let needs = l.party.members().iter().filter_map(|m| m.said.as_ref()).map(|w| &w.needs).max_by_key(|n| n.len()).unwrap();
            let needs: Vec<String> = needs.iter().map(|w| w.text.clone()).collect();
            let all = draw(&ctx, wide, vec![], g, s);
            let at: Vec<Rect> = needs.iter().filter_map(|n| all.iter().find(|(t, _)| t == n).map(|(_, r)| *r)).collect();
            (needs.len(), at)
        };
        let button = seen(&mut guide, &mut s).into_iter().find(|t| t.starts_with("Show all")).unwrap();
        press(&ctx, &button, &mut guide, &mut s);
        let (n, at) = lines(&mut guide, &mut s);
        assert_eq!(at.len(), n);
        let second = n.div_ceil(2);
        // Letters of different heights are up to a point apart.
        assert!((at[0].top() - at[second].top()).abs() < 2.0 && at[second].left() > at[0].right() && at[1].top() > at[0].top(), "{at:?}");
        press(&ctx, "Show less", &mut guide, &mut s);
        let out = press(&ctx, "Leave", &mut guide, &mut s);
        assert!(has(&out, "Hand it to Brannoc") && has(&out, "End the party"), "{out:?}");
        // Nothing changes on this page before the connection says so, and here there is none.
        for button in ["End the party", "Pause", "No"] {
            assert!(has(&press(&ctx, button, &mut guide, &mut s), "not possible now"), "{button}");
        }
        assert_eq!(members(&s), (5, 1, 0, false));
        assert!(!home.join("poe2-autobuild").join("party.json").exists());

        // A host sees where friends connect, and what to do when something is wrong.
        let owner = std::mem::replace(&mut s.party.now, Now::None);
        let out = seen(&mut guide, &mut s);
        assert!(has(&out, "holds the address of your home") && !has(&out, "Port"), "{out:?}");
        for text in ["takes connections on port 7777", "only your home network can reach it", "turn it off here at any time"] {
            assert!(has(&out, text), "{text}: {out:?}");
        }
        s.party.ask_port = true;
        assert!(has(&seen(&mut guide, &mut s), "Port"));
        s.party.ask_port = false;
        (s.party.now, s.party.host) = (owner, made_up_host());
        let place = |out: &[String], text: &str| out.iter().position(|t| t.contains(text)).unwrap_or_else(|| panic!("{text}: {out:?}"));
        let out = seen(&mut guide, &mut s);
        assert!(has(&out, "Your friends connect to 192.168.1.20:7777.") && !has(&out, "Your address has changed"), "{out:?}");
        assert!(place(&out, "You host this party") > place(&out, "Brannoc"), "it is out of the way while all is well");
        s.party.host.as_mut().unwrap().set.resend = true;
        s.party.host.as_mut().unwrap().problem = Some(("Another program uses port 7777.".into(), true));
        let out = seen(&mut guide, &mut s);
        assert!(has(&out, "Your address has changed") && has(&out, "Try again") && place(&out, "You host this party") < place(&out, "Brannoc"), "{out:?}");
        // It opens over a few pictures.
        assert!((0..20).any(|_| seen(&mut guide, &mut s).iter().any(|t| t == "Use this port")));
        let out = press(&ctx, "Through your router", &mut guide, &mut s);
        assert!(has(&out, "Ask my router") && has(&out, "opens TCP port 7777 to the whole internet") && s.party.host.as_ref().unwrap().gateway == Gateway::Shut, "{out:?}");
        // No address is said to work while nobody gets in there, and pausing is not said to stop it.
        let host = s.party.host.as_mut().unwrap();
        (host.set.router, host.gateway, host.problem) = (true, Gateway::Shut, None);
        let out = seen(&mut guide, &mut s);
        assert!(has(&out, "Friends from outside your home cannot connect yet") && !has(&out, "Your friends connect to"), "{out:?}");
        // The switch is offered once a router that says who it is has opened the port.
        assert!(!has(&out, "each time I host"), "{out:?}");
        let host = s.party.host.as_mut().unwrap();
        (host.gateway, host.known) = (Gateway::Open, Some("home".into()));
        let out = seen(&mut guide, &mut s);
        assert!(has(&out, "Ask my router again each time I host") && has(&out, "opens the port to the internet by itself"), "{out:?}");
        let host = s.party.host.as_mut().unwrap();
        (host.gateway, host.set.again) = (Gateway::Waiting(party_router::Why::NoRouter), Some("home".into()));
        let out = seen(&mut guide, &mut s);
        assert!(has(&out, "looks for your router again") && out.iter().any(|t| t == "Ask my router") && has(&out, "cannot connect yet"), "{out:?}");
        s.party.host.as_mut().unwrap().gateway = Gateway::Shut;
        let out = seen(&mut guide, &mut s);
        assert!(has(&out, "asks your router again once") && has(&out, "each time I host") && !has(&out, "takes a click"), "{out:?}");
        (s.party.host.as_mut().unwrap().set.again, s.party.host.as_mut().unwrap().known) = (None, None);
        s.party.host.as_mut().unwrap().set.on = false;
        let out = seen(&mut guide, &mut s);
        assert!(has(&out, "Nobody can connect to this computer now") && has(&out, "when you host again"), "{out:?}");
        let host = s.party.host.as_mut().unwrap();
        (host.set.on, host.set.router) = (true, false);
        let pause = |s: &mut State, on| {
            if let Now::In(l) = &mut s.party.now {
                l.paused = on
            }
        };
        pause(&mut s, true);
        assert!(has(&seen(&mut guide, &mut s), "can still connect to this computer"));
        pause(&mut s, false);
        // The answer to a click is next to what was clicked.
        let out = press(&ctx, "Pause", &mut guide, &mut s);
        assert!(place(&out, "not possible now") < place(&out, "Brannoc"), "{out:?}");
        guide.party.type_port("80");
        let out = press(&ctx, "Use this port", &mut guide, &mut s);
        assert!(place(&out, "from 1024 to 65535") > place(&out, "You host this party"), "{out:?}");
        let out = press(&ctx, "At another address", &mut guide, &mut s);
        assert!(has(&out, "Your address") && has(&out, "Tailscale") && has(&out, "forward TCP port 7777 to this"), "{out:?}");
        s.hide_names(true);
        assert!(!has(&seen(&mut guide, &mut s), "192.168.1.20"));
        for size in [crate::SMALLEST, vec2(crate::SMALLEST.x, 3000.0)] {
            s.hide_names(false);
            draw(&ctx, size, vec![], &mut guide, &mut s);
            let all = draw(&ctx, size, vec![], &mut guide, &mut s);
            assert!(all.iter().all(|(_, r)| r.right() <= size.x), "{all:?}");
        }
        assert!(!has(&press(&ctx, "Leave", &mut guide, &mut s), "Hand it to"));
        s.party.host = None;

        // Someone who is told of a new address sees it before anything connects there.
        s.party.now = made_up("member");
        if let Now::In(l) = &mut s.party.now {
            l.moves = Some(Place { address: "203.0.113.7:7777".into(), near: false });
        }
        let out = seen(&mut guide, &mut s);
        assert!(has(&out, "at 203.0.113.7:7777 now") && has(&out, "Connect there"), "{out:?}");
        s.hide_names(true);
        assert!(!has(&seen(&mut guide, &mut s), "203.0.113.7"));
        s.hide_names(false);

        // Someone who did not start it has no code to copy, and nobody to remove.
        s.party.now = made_up("member");
        let out = seen(&mut guide, &mut s);
        assert!(!has(&out, "Copy party code") && !has(&out, "Remove"), "{out:?}");

        // The small window fits too, also with everything of one member open.
        let small = crate::SMALLEST;
        for size in [small, vec2(small.x, 3000.0)] {
            draw(&ctx, size, vec![], &mut guide, &mut s);
            let all = draw(&ctx, size, vec![], &mut guide, &mut s);
            assert!(all.iter().all(|(_, r)| r.right() <= size.x), "{all:?}");
        }

        // The file says that something was marked, but neither for whom nor what.
        assert!(s.party_marks_changed());
        let folder = home.join("My Games").join("Path of Exile 2");
        fs::create_dir_all(folder.join("BuildPlanner")).unwrap();
        s.settings.planner = Some(folder.join("BuildPlanner"));
        press(&ctx, "Save the filter", &mut guide, &mut s);
        assert!(!s.loot.said.1 && !s.party_marks_changed(), "{}", s.loot.said.0);
        let filter = fs::read_to_string(folder.join(autobuild_core::loot::FILE)).unwrap();
        assert!(filter.contains("Brannoc") && filter.contains("Tam"));
        // While names are hidden, the file has none either. That alone is no reason to ask for saving it again.
        s.hide_names(true);
        assert!(!s.party_marks_changed());
        s.save_filter();
        let hidden = fs::read_to_string(folder.join(autobuild_core::loot::FILE)).unwrap();
        assert!(hidden.contains("Member 1") && !hidden.contains("Brannoc") && !hidden.contains("Tam"));
        s.hide_names(false);
        s.save_all();
        let own = written(home, "state.json").to_string();
        assert!(!own.contains("Brannoc") && !own.contains("Kess"));
        // Muting takes their needs out, once it is saved again.
        press(&ctx, "Mute", &mut guide, &mut s);
        assert!(s.party_marks_changed());
    });
}

#[test]
fn a_backup_brings_what_counts_for_damage() {
    alone("a_backup_brings_what_counts_for_damage", |home| {
        let (_, mut s) = open();
        let set = |s: &mut State, maps, no_flasks| s.set_rotation(autobuild_core::rotation::Choice { maps, no_flasks, ..Default::default() });
        let now = |s: &State| s.settings.rotations.get("sample").map(|c| (c.maps, c.no_flasks));
        let load = |s: &mut State, name: &str| {
            s.post.send(Msg::LoadBackup(home.join(name)));
            pump_until(s, |s| s.backup.ask.is_some());
            s.load_backup();
            assert!(!s.backup.said.1, "{}", s.backup.said.0);
        };
        set(&mut s, true, false);
        s.post.send(Msg::SaveBackup(home.join("b.json")));
        pump_until(&mut s, |s| !s.backup.said.0.is_empty());
        set(&mut s, false, true);
        load(&mut s, "b.json");
        assert_eq!(now(&s), Some((true, false)));
        assert_eq!(written(home, "state.json")["settings"]["rotations"]["sample"]["maps"], json!(true));
        s.swap_back();
        assert_eq!(now(&s), Some((false, true)));

        // A file from before leaves it alone, and so does swapping back from it.
        let mut old: Value = serde_json::from_slice(&fs::read(home.join("b.json")).unwrap()).unwrap();
        old.as_object_mut().unwrap().remove("rotations").unwrap();
        fs::write(home.join("old.json"), old.to_string()).unwrap();
        load(&mut s, "old.json");
        assert_eq!(now(&s), Some((false, true)));
        set(&mut s, true, true);
        s.swap_back();
        assert_eq!(now(&s), Some((true, true)));
    });
}

#[test]
fn a_pasted_gem_shows_on_the_gear_page() {
    alone("a_pasted_gem_shows_on_the_gear_page", |_| {
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let (mut guide, size) = (Guide::default(), vec2(1180.0, 1300.0));
        let gem = "Rarity: Gem\nWhirling Blades\n--------\nAttack\nLevel: 3\n--------\nSockets: G G\n";
        draw(&ctx, size, vec![Event::Paste(gem.into())], &mut guide, &mut s);
        pump_until(&mut s, |s| s.items.copied.is_some());
        for size in [size, crate::SMALLEST] {
            draw(&ctx, size, vec![], &mut guide, &mut s);
            let seen = draw(&ctx, size, vec![], &mut guide, &mut s);
            let has = |text: &str| seen.iter().any(|t| t.0.contains(text));
            assert!(guide.page == Page::Gear && has("Whirling Blades") && has("Your build uses it") && has("It has 2 sockets. Supports in it are not counted."), "{seen:?}");
        }
    });
}

/// A backup from a stranger, with everything in it as odd as the check lets through.
#[test]
fn every_page_opens_with_an_odd_backup() {
    alone("every_page_opens_with_an_odd_backup", |home| {
        let [.., (_, old)] = old_files(&write_log(home));
        write(home, "state.json", &old);
        let (_, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        s.post.send(Msg::SaveBackup(home.join("b.json")));
        pump_until(&mut s, |s| !s.backup.said.0.is_empty());
        let mut b: Value = serde_json::from_slice(&fs::read(home.join("b.json")).unwrap()).unwrap();
        let long = "\u{202e}<x> [[%s]] é".repeat(300);
        b["settings"] = json!({ "tree_key": 1, "worth_key": 1, "overlay": false, "card_place": 255, "zoom": 1e30, "league": long });
        let build = &mut b["builds"][0];
        for (k, v) in [("ascendancy", json!(long)), ("notes", json!(long)), ("found_on", json!(long)), ("stages", json!(u64::MAX)), ("w2_from", json!(255)), ("attributes", json!({ "1": long }))] {
            build[k] = v;
        }
        build["gems"] = json!([{ "skill": long, "supports": ["", long, "Rage III"], "note": long }, { "skill": "", "supports": [] }]);
        let item = |slot: &str| json!({ "slot": slot, "name": long, "base": long, "mods": [long, "", "+999999999999999999999 to maximum Life"], "implicits": u64::MAX, "why": long });
        build["items"] = json!([item("Weapon 1"), item(""), item("No such slot")]);
        let (stage, unique) = (json!({ "name": long, "passives": u64::MAX }), json!({ "name": long, "base": "" }));
        build["check"] = json!({ "level": 255, "trees": vec![stage.clone(); 200], "gems": vec![stage.clone(); 200], "items": vec![stage; 3], "worn": vec![vec![json!({ "name": "x", "base": "" }); 200]; 200], "jewels": [[unique]], "tree": u64::MAX, "shown": u64::MAX, "open_gems": u64::MAX });
        build["gem_sets"] = json!(vec![vec![json!({ "skill": long, "supports": vec!["x"; 30] }); 3]; 50]);
        build["item_sets"] = json!([[item("Weapon 1")], [], [item("")]]);
        let id = b["build"].as_str().unwrap().to_owned();
        b["rotations"] = json!({ id: { "maps": true, "uses": [[], vec![json!([long, 255]); 100]], "off": [long, "conditionX"] } });
        fs::write(home.join("b.json"), b.to_string()).unwrap();
        s.post.send(Msg::LoadBackup(home.join("b.json")));
        pump_until(&mut s, |s| s.backup.ask.is_some());
        s.load_backup();
        assert!(!s.tracker.build().is_sample() && s.settings.tree_key.is_none() && s.settings.worth_key.is_none() && s.settings.card_place == 0 && s.settings.league.chars().count() <= 80);
        s.save_all();
        drop(s);
        let (ctx, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        assert_eq!(ctx.zoom_factor(), 1.0);
        open_every_page(&ctx, &mut s);
    });
}

/// An update can bring a passive tree, gems and items without some that a saved build names. No page may stop the app then.
#[test]
fn a_build_for_an_older_tree_opens_and_is_kept() {
    alone("a_build_for_an_older_tree_opens_and_is_kept", |home| {
        let mut b = serde_json::to_value(autobuild_core::build::Build::sample()).unwrap();
        b.as_object_mut().unwrap().remove("guide");
        (b["id"], b["name"], b["starts_at"]) = (json!("own-1"), json!("Old one"), json!(999_997));
        b["route"]["999999"] = json!(["s", 3]);
        b["attributes"]["999999"] = json!("Strength");
        b["ascendancy_nodes"].as_array_mut().unwrap().insert(0, json!(999_998));
        b["gems"][0] = json!({ "skill": "Gone Gem", "supports": ["Gone Support II"] });
        b["items"][0]["base"] = json!("Gone Base");
        let have = json!([999_999, 999_998, b["route"].as_object().unwrap().keys().next().unwrap().parse::<u32>().unwrap()]);
        let class = b["class"].as_str().unwrap().to_owned();
        let gear = json!({ "name": "Gone Ring", "base": "Gone Base", "kind": "Gone Kind" });
        let import = json!({ "at": "2026/12/20 09:00:00", "level": 30, "class": class, "ascendancy": "", "have": have, "gems": [["Gone Gem"]], "stats": {}, "gear": { "Ring 1": gear } });
        let old = json!({
            "saved": { "builds": [b], "build": "own-1", "imports": { class: import }, "ticks": { "Tester": { "t:999999": true, "a:999998": true, "g:Gone Gem": true } } },
            "worn": { "Tester": { "Ring 2": ["2026/12/20 09:30:00", gear] } },
        });
        write(home, "state.json", &old);
        let (ctx, mut s) = open();
        assert_eq!((s.tracker.build().id.as_str(), s.tracker.build().gone), ("own-1", 2));
        open_every_page(&ctx, &mut s);
        let mut guide = Guide { page: Page::Builds, ..Default::default() };
        let size = vec2(1180.0, 1300.0);
        draw(&ctx, size, vec![], &mut guide, &mut s);
        let seen = draw(&ctx, size, vec![], &mut guide, &mut s);
        assert!(seen.iter().any(|t| t.0.contains("made for another version of the passive tree. 2 of its nodes are")), "{seen:?}");
        s.save_all();
        still_there(&old, &written(home, "state.json"), "saved");
    });
}

#[test]
fn the_list_before_maps_opens_from_its_step() {
    alone("the_list_before_maps_opens_from_its_step", |home| {
        let lines: String = (2..66).map(|l| format!("2026/12/20 10:{:02}:{:02} 1234 [INFO Client 1] : Tester (Infiltrator) is now level {l}\n", l / 60, l % 60)).collect();
        let log = home.join("Client.txt");
        fs::write(&log, lines + "2026/12/20 11:00:00 1235 [DEBUG Client 1] Generating level 65 area \"G_Endgame_Town\" with seed 1\n").unwrap();
        write(home, "state.json", &json!({ "settings": { "log": log } }));
        let (ctx, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live && s.tracker.after_campaign());
        assert!(s.tracker.steps[0].title.starts_with("Get ready for maps"), "{:?}", s.tracker.steps[0]);
        let size = vec2(1180.0, 1300.0);
        let mut guide = Guide::new(&s);
        press(&ctx, "Open", &mut guide, &mut s);
        assert_eq!(guide.page, Page::Ready);
        draw(&ctx, size, vec![], &mut guide, &mut s);
        let seen = draw(&ctx, size, vec![], &mut guide, &mut s);
        for text in ["missing for maps", "Look at these yourself", "The app does not know your gear", "campaign rewards are not in your log"] {
            assert!(seen.iter().any(|t| t.0.contains(text)), "{text} is not in {seen:?}");
        }
        open_every_page(&ctx, &mut s);
        // Once the step is done, a row at the end still opens the page.
        s.tracker.tick(autobuild_core::ready::DONE, Some(true));
        guide.page = Page::Next;
        draw(&ctx, size, vec![], &mut guide, &mut s);
        let seen = draw(&ctx, size, vec![], &mut guide, &mut s);
        let row = seen.iter().find(|t| t.0 == "Ready for maps").unwrap_or_else(|| panic!("no row in {seen:?}")).1;
        let at = seen.iter().filter(|t| t.0 == "Open").map(|t| t.1).min_by_key(|r| (r.center().y - row.center().y).abs() as i32).unwrap().center();
        click(&ctx, size, at, &mut guide, &mut s);
        assert_eq!(guide.page, Page::Ready);
    });
}

#[test]
fn a_controller_gets_its_keys_only_when_it_is_used() {
    alone("a_controller_gets_its_keys_only_when_it_is_used", |_| {
        let has = |seen: &[String], text: &str| seen.iter().any(|t| t == text);
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let mut guide = Guide { page: Page::Connect, ..Default::default() };
        assert!(!has(&press(&ctx, "Settings", &mut guide, &mut s), "Alt+Shift+H"));
        s.settings.controller = true;
        let seen = press(&ctx, "Settings", &mut guide, &mut s);
        for keys in ["Alt+Shift+H", "Alt+Shift+D", "Alt+Shift+P", "Alt+Shift+W", "Ctrl+C"] {
            assert!(has(&seen, keys), "{keys} in {seen:?}");
        }
    });
}

/// These names are in people's files, so a page that is renamed must still be found by its old one.
#[test]
fn the_page_that_was_open_is_found_by_its_saved_name() {
    alone("the_page_that_was_open_is_found_by_its_saved_name", |home| {
        let names = [
            ("Next", Page::Next),
            ("Tree", Page::Tree),
            ("Campaign", Page::Campaign),
            ("Ready", Page::Next),
            ("Play", Page::Play),
            ("Gems", Page::Gems),
            ("Ascendancy", Page::Ascendancy),
            ("History", Page::History),
            ("Gear", Page::Gear),
            ("Shopping", Page::Shopping),
            ("Improve", Page::Improve),
            ("Fixes", Page::Fixes),
            ("Builds", Page::Builds),
            ("Connect", Page::Connect),
            ("Updates", Page::Updates),
            ("Notes", Page::Notes),
            ("Feedback", Page::Feedback),
            ("A page from a later version", Page::Next),
        ];
        write(home, "state.json", &json!({ "settings": { "map": [1.5, -2.5, 0.25] } }));
        let (_, mut s) = open();
        for (name, page) in names {
            s.settings.page = Some(name.into());
            assert_eq!(Guide::new(&s).page, page, "{name}");
        }
        // Two pages are only for the sample build.
        let [.., (_, old)] = old_files(&home.join("Client.txt"));
        write(home, "state.json", &old);
        let (_, mut s) = open();
        s.settings.page = Some("Fixes".into());
        assert_eq!(Guide::new(&s).page, Page::Next);
    });
}

#[test]
fn the_window_opens_where_it_was() {
    alone("the_window_opens_where_it_was", |home| {
        let screen = |x: f32| Some(Monitor { name: String::new(), origin: (x, 0.0), size: (1920.0, 1080.0), scale: 1.0 });
        // Closes the app after the window was here, and opens it again.
        let again = |at, size, full, screen| {
            let (_, mut s) = open();
            s.keep_window(at, size, full, screen);
            s.save_all();
            drop(s);
            let s = open().1.settings;
            (s.place, saved_window(), s.maximized)
        };
        let (left, size) = (Some((-1500, 200)), Some((900.0, 700.0)));
        assert_eq!(saved_window(), None);
        assert_eq!(again(left, (900.0, 700.0), false, screen(-1920.0)), (left, size, false));
        // Filling the screen keeps what the window goes back to.
        assert_eq!(again(Some((-1920, 0)), (1920.0, 1080.0), true, screen(-1920.0)), (left, size, true));
        // On another screen it goes back to a corner on that one.
        assert_eq!(again(Some((0, 0)), (1920.0, 1080.0), true, screen(0.0)), (Some((40, 40)), size, true));
        // Some systems do not say where a window is.
        assert_eq!(again(None, (950.0, 650.0), false, None), (None, Some((950.0, 650.0)), false));
        // A window too small to use is not brought back.
        assert_eq!(again(left, (10.0, 10.0), false, None).1, None);
        // 0.5.0 kept only the size.
        write(home, "state.json", &json!({ "settings": { "window": [1000.5, 700.0] } }));
        let s = open().1.settings;
        assert_eq!((s.place, saved_window(), s.maximized), (None, Some((1000.5, 700.0)), false));
    });
}

/// Steps that were ticked stay, as the page says, and they are kept under the character's name.
#[test]
fn forgetting_leaves_a_name_only_on_the_ticked_steps() {
    alone("forgetting_leaves_a_name_only_on_the_ticked_steps", |home| {
        let log = write_log(home);
        write(home, "state.json", &json!({ "settings": { "log": log } }));
        let (_, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        s.tracker.choose_character("Tester");
        s.tracker.tick("t:1", Some(true));
        let bow = "Item Class: Bows\nRarity: Rare\nDoom Song\nCrude Bow\n--------\nItem Level: 5\n--------\n+20 to maximum Life\n";
        s.compare(Some(bow.into()));
        pump_until(&mut s, |s| s.items.compared.is_some());
        s.wear("Weapon 1");
        s.save_all();
        s.save_all();
        let files = || {
            // Windows lets nobody read a lock while it is held, and there is nothing in one.
            let all = fs::read_dir(home.join("poe2-autobuild")).unwrap().flatten().map(|f| f.path()).filter(|p| p.is_file() && p.extension().is_none_or(|e| e != "lock"));
            all.map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), fs::read_to_string(p).unwrap())).collect::<Vec<_>>()
        };
        for file in ["state.json", "state.backup.json", "log.json"] {
            assert!(files().iter().any(|(f, text)| f == file && text.contains("Tester")), "{file} had the name");
        }
        assert!(written(home, "state.json")["worn"].to_string().contains("Doom Song"));

        fs::write(&log, "").unwrap(); // or the name is read again
        s.forget();
        assert!(s.items.compared.is_none() && s.wears().is_empty());
        pump_until(&mut s, |s| s.tracker.live);
        s.save_all();
        for (file, text) in files() {
            let mut all: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!(text));
            if let Some(ticks) = all.pointer_mut("/saved/ticks") {
                assert_eq!(ticks.take(), json!({ "Tester": { "t:1": true } }), "{file}");
            }
            assert!(!all.to_string().contains("Tester") && !text.contains("Doom Song"), "{file}: {all}");
        }
    });
}

/// A later version can write things that this one does not know. It then uses what it had before that update.
#[test]
fn going_back_from_a_later_version_keeps_the_builds_and_the_character() {
    alone("going_back_from_a_later_version_keeps_the_builds_and_the_character", |home| {
        let log = write_log(home);
        let [.., (_, state)] = old_files(&log);
        write(home, "state.json", &state);
        let (_, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        s.save_all();
        drop(s);
        let own = home.join("poe2-autobuild");
        fs::create_dir(own.join("before-update")).unwrap();
        for f in ["state.json", "log.json"] {
            fs::copy(own.join(f), own.join("before-update").join(f)).unwrap();
        }
        // More fields are no trouble. Another kind of entry in a list is, and it is in the last good copy too.
        let mut state = written(home, "state.json");
        state["later"] = json!({ "a": 1 });
        write(home, "state.json", &state);
        let mut said = written(home, "log.json");
        said["events"].as_array_mut().unwrap().push(json!({ "Later": { "at": "2027/01/01 10:00:00" } }));
        for f in ["log.json", "log.backup.json"] {
            write(home, f, &said);
        }
        fs::remove_file(&log).unwrap(); // so that it cannot be read again
        let (_, s) = open();
        assert_eq!((s.tracker.build().name.as_str(), s.tracker.log.events.is_empty()), ("My Spark", false));
        drop(s);

        // And when the settings cannot be read either.
        for f in ["state.json", "state.backup.json"] {
            write(home, f, &json!({ "settings": { "card_place": "somewhere new" } }));
        }
        let (_, mut s) = open();
        assert_eq!(s.tracker.build().name, "My Spark");
        assert!(own.join("state-unreadable.json").exists());

        s.forget();
        assert!(fs::read_dir(own.join("before-update")).unwrap().next().is_none());
    });
}

/// The Updates page asks once before it goes back, and says why a version was left.
#[test]
fn the_updates_page_offers_the_version_from_before() {
    alone("the_updates_page_offers_the_version_from_before", |home| {
        write(home, "update.json", &json!({ "kept": { "version": "0.0.1", "sha256": "" }, "left": { "version": "99.0.0", "failed": true } }));
        fs::create_dir(home.join("poe2-autobuild/before-update")).unwrap();
        fs::write(home.join("poe2-autobuild/before-update/0.0.1.kept"), "x").unwrap();
        write(home, "state.json", &json!({ "settings": {} }));
        let (ctx, mut s) = open();
        s.updates.status = Status::Left("99.0.0".into());
        let mut guide = Guide::new(&s);
        let size = egui::vec2(1180.0, 1800.0);
        let on = |guide: &mut Guide, s: &mut State| draw(&ctx, size, vec![], guide, s).into_iter().map(|t| t.0).collect::<Vec<_>>().join("\n");
        on(&mut guide, &mut s);
        press(&ctx, "Version 99.0.0 did not start", &mut guide, &mut s);
        let text = on(&mut guide, &mut s);
        assert!(guide.page == Page::Updates && text.contains("99.0.0 did not start twice in a row") && text.contains("Install 99.0.0 anyway"), "{text}");
        assert!(written(home, "update.json")["left"]["seen"] == true && written(home, "update.json")["kept"]["version"] == "0.0.1");
        press(&ctx, "Go back to 0.0.1", &mut guide, &mut s);
        assert!(on(&mut guide, &mut s).contains("opens again as version 0.0.1"));
        press(&ctx, "Cancel", &mut guide, &mut s);
        assert!(!on(&mut guide, &mut s).contains("opens again"));
    });
}

#[test]
fn a_passive_is_skipped_and_that_is_undone() {
    alone("a_passive_is_skipped_and_that_is_undone", |home| {
        write(home, "state.json", &json!({ "settings": {} }));
        let (ctx, mut s) = open();
        let mut guide = Guide { page: Page::Tree, ..Default::default() };
        let route = s.tracker.build().route.clone();
        // One that others hang on, and that there is a way around.
        let node = *route.keys().find(|i| s.tracker.skip(**i).unwrap().around.is_some()).unwrap();
        guide.map.picked = Some(node);
        let size = vec2(1180.0, 2200.0);
        draw(&ctx, size, vec![], &mut guide, &mut s);
        let seen: String = draw(&ctx, size, vec![], &mut guide, &mut s).into_iter().map(|t| t.0 + "\n").collect();
        assert!(seen.contains("Skipping it cuts off") && seen.contains("The original stays as it is."), "{seen}");
        let seen = press(&ctx, "Skip and go around", &mut guide, &mut s).join("\n");
        assert!(seen.contains("Your changes") && seen.contains("Taken instead"), "{seen}");
        assert!(s.tracker.build().name.ends_with("(your copy)") && !s.tracker.build().route.contains_key(&node));
        s.save_all();

        // The next start still knows the change, and can undo it.
        let (ctx, mut s) = open();
        assert!(!s.tracker.build().route.contains_key(&node));
        let mut guide = Guide { page: Page::Tree, ..Default::default() };
        let seen = press(&ctx, "Undo", &mut guide, &mut s).join("\n");
        assert!(!seen.contains("Your changes") && s.tracker.build().route == route, "{seen}");
        s.save_all();
        assert_eq!(written(home, "copies.json").as_object().unwrap().values().next().unwrap()["changes"], json!([]));
        // It is a build that can be removed, which the sample is not.
        guide.page = Page::Builds;
        press(&ctx, "Remove", &mut guide, &mut s);
        s.save_all();
        assert!(s.tracker.build().is_sample() && written(home, "copies.json") == json!({}));
    });
}

#[test]
fn a_gem_is_replaced_on_its_page() {
    alone("a_gem_is_replaced_on_its_page", |home| {
        write(home, "state.json", &json!({ "settings": {} }));
        let (ctx, mut s) = open();
        let mut guide = Guide { page: Page::Gems, ..Default::default() };
        let skill = s.tracker.gem_rows()[0].skill.clone();
        press(&ctx, "Change a gem", &mut guide, &mut s);
        let seen = press(&ctx, &skill, &mut guide, &mut s);
        assert!(seen.contains(&format!("Replace {skill}")), "{seen:?}");
        assert!(!s.tracker.has_gem(&skill, None), "the click does not tick it");
        let size = vec2(1180.0, 2200.0);
        // The search can be typed in at once.
        draw(&ctx, size, vec![Event::Text("spark".into())], &mut guide, &mut s);
        let seen = press(&ctx, "Use", &mut guide, &mut s);
        assert!(seen.contains(&format!("Spark for {skill}")) && s.tracker.gem_rows()[0].skill == "Spark", "{seen:?}");
        press(&ctx, "Undo", &mut guide, &mut s);
        assert_eq!(s.tracker.gem_rows()[0].skill, skill);
    });
}

#[test]
fn an_item_is_replaced_on_its_page() {
    alone("an_item_is_replaced_on_its_page", |home| {
        write(home, "state.json", &json!({ "settings": {} }));
        let (ctx, mut s) = open();
        let mut guide = Guide { page: Page::Gear, ..Default::default() };
        press(&ctx, "Belt", &mut guide, &mut s);
        press(&ctx, "Change this item", &mut guide, &mut s);
        let size = vec2(1180.0, 2200.0);
        // The search can be typed in at once.
        draw(&ctx, size, vec![Event::Text("headhunter".into())], &mut guide, &mut s);
        let seen = press(&ctx, "Use", &mut guide, &mut s);
        assert!(seen.contains(&"Belt: Headhunter".into()) && seen.contains(&"Headhunter".into()), "{seen:?}");
        press(&ctx, "Undo", &mut guide, &mut s);
        assert_eq!(s.tracker.build().items, Build::sample().items);
    });
}

#[test]
fn a_group_is_made_used_and_deleted() {
    alone("a_group_is_made_used_and_deleted", |home| {
        let [.., (_, old)] = old_files(&write_log(home));
        write(home, "state.json", &old);
        let (ctx, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        let mut guide = Guide { page: Page::Characters, ..Default::default() };
        let who = s.tracker.saved.roster.follows.keys().next().cloned().expect("the character is remembered");
        guide.characters.name = "Main".into();
        let seen = press(&ctx, "Save as a group", &mut guide, &mut s);
        assert!(seen.iter().any(|t| t == "In use") && seen.contains(&who), "{seen:?}");
        assert!(seen.iter().any(|t| t.contains("A new character shows at level 2")), "{seen:?}");

        // The build of the group is deleted, and says so.
        let id = s.tracker.saved.roster.groups[0].members[&who].build.clone();
        let name = s.tracker.saved.roster.groups[0].members[&who].name.clone();
        s.tracker.remove(&id);
        let seen = press(&ctx, "Change", &mut guide, &mut s);
        assert!(seen.iter().any(|t| t.starts_with(&format!("{name} is missing"))), "{seen:?}");
        press(&ctx, "Remove", &mut guide, &mut s);
        assert!(s.tracker.saved.roster.groups[0].members.is_empty());
        press(&ctx, &format!("Add {who}"), &mut guide, &mut s);
        // A name with two words, typed one letter at a time.
        let size = vec2(1180.0, 2200.0);
        let at = draw(&ctx, size, vec![], &mut guide, &mut s).iter().find(|t| t.0 == "Main").unwrap().1;
        click(&ctx, size, at.right_center(), &mut guide, &mut s);
        for letter in [" ", "t", "w", "o"] {
            draw(&ctx, size, vec![Event::Text(letter.into())], &mut guide, &mut s);
        }
        press(&ctx, "Done", &mut guide, &mut s);
        assert_eq!(s.tracker.saved.roster.groups[0].name, "Main two");

        press(&ctx, "Delete", &mut guide, &mut s);
        assert!(s.tracker.saved.roster.groups.is_empty());
        press(&ctx, "Undo", &mut guide, &mut s);
        assert_eq!(s.tracker.saved.roster.groups[0].members.len(), 1);
        s.save_all();
        assert_eq!(written(home, "characters.json")["groups"][0]["name"], "Main two");
    });
}

#[test]
fn a_note_is_written_changed_and_deleted() {
    alone("a_note_is_written_changed_and_deleted", |home| {
        write(home, "state.json", &json!({ "settings": { "log": write_log(home) } }));
        let (ctx, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        let mut guide = Guide { page: Page::Own, ..Default::default() };
        let type_in = |text: &str, guide: &mut Guide, s: &mut State| {
            let size = vec2(1180.0, 2200.0);
            let seen = draw(&ctx, size, vec![], guide, s);
            let label = seen.iter().find(|t| t.0 == "Your note").unwrap().1;
            click(&ctx, size, label.left_bottom() + vec2(30.0, 20.0), guide, s);
            draw(&ctx, size, vec![Event::Text(text.into())], guide, s);
        };
        press(&ctx, "Level", &mut guide, &mut s);
        type_in("Buy boots", &mut guide, &mut s);
        let seen = press(&ctx, "Save the note", &mut guide, &mut s);
        assert!(seen.iter().any(|t| t == "Buy boots"), "{seen:?}");
        let next = s.tracker.level() + 1;
        assert_eq!(s.own.notes.all()[0].when, autobuild_core::own_notes::When::Level(next));

        press(&ctx, "Change", &mut guide, &mut s);
        type_in(" now", &mut guide, &mut s);
        press(&ctx, "Save the note", &mut guide, &mut s);
        assert_eq!(s.own.notes.all().len(), 1);
        assert!(s.own.notes.all()[0].text.contains(" now"));
        s.save_all();
        assert!(written(home, "my-notes.json").to_string().contains(" now"));

        press(&ctx, "Delete", &mut guide, &mut s);
        assert!(s.own.notes.all().is_empty());
        press(&ctx, "Undo", &mut guide, &mut s);
        assert_eq!(s.own.notes.all().len(), 1);
        press(&ctx, "Delete", &mut guide, &mut s);
        s.save_all();
        assert_eq!(written(home, "my-notes.json"), json!([]));
    });
}

#[test]
fn a_half_written_note_never_lands_on_another() {
    use autobuild_core::own_notes::{Note, OwnNotes, When};
    alone("a_half_written_note_never_lands_on_another", |home| {
        write(home, "state.json", &json!({ "settings": { "log": write_log(home) } }));
        let (ctx, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        let level = s.tracker.level() + 1;
        let mut guide = Guide { page: Page::Own, ..Default::default() };
        let note = |l, text: &str| Note { when: When::Level(l), text: text.into() };
        s.own.notes.add(note(5, "Mine"));
        press(&ctx, "Change", &mut guide, &mut s);
        // A backup is loaded meanwhile.
        s.own.notes = OwnNotes::default();
        s.own.notes.add(note(7, "From the backup"));
        press(&ctx, "Save the note", &mut guide, &mut s);
        assert_eq!(s.own.notes.all(), [note(7, "From the backup"), note(5, "Mine")]);

        // The character levels up before the note is saved.
        press(&ctx, "Level", &mut guide, &mut s);
        let size = vec2(1180.0, 2200.0);
        let seen = draw(&ctx, size, vec![], &mut guide, &mut s);
        let label = seen.iter().find(|t| t.0 == "Your note").unwrap().1;
        click(&ctx, size, label.left_bottom() + vec2(30.0, 20.0), &mut guide, &mut s);
        draw(&ctx, size, vec![Event::Text("Half".into())], &mut guide, &mut s);
        s.tracker.me.as_mut().unwrap().level += 3;
        press(&ctx, "Save the note", &mut guide, &mut s);
        assert_eq!(s.own.notes.all()[2], note(level, "Half"));
    });
}

#[test]
fn the_run_history_shows_and_is_forgotten() {
    alone("the_run_history_shows_and_is_forgotten", |home| {
        let line = |m: u32, text: &str| format!("2026/12/20 {:02}:{:02}:00 1 a [INFO Client 1] {text}\n", 10 + m / 60, m % 60);
        let log = home.join("Client.txt");
        let lines = [
            line(0, "Generating level 1 area \"G1_1\" with seed 1"),
            line(20, ": Oldest (Witch) is now level 2"),
            line(80, "[SCENE] Set Source [(unknown)]"),
            line(200, "Generating level 1 area \"G1_1\" with seed 1"),
            line(210, ": Tester (Witch) is now level 2"),
            line(211, ": Tester has been slain."),
        ];
        fs::write(&log, lines.concat()).unwrap();
        write(home, "state.json", &json!({ "settings": { "log": log } }));
        let (ctx, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        let mut guide = Guide { page: Page::History, ..Default::default() };
        let size = vec2(1180.0, 900.0);
        let texts = |guide: &mut Guide, s: &mut State| draw(&ctx, size, vec![], guide, s).into_iter().map(|t| t.0).collect::<Vec<_>>().join("\n");
        let seen = texts(&mut guide, &mut s);
        for text in ["11m played, 1 death", "You got to level 2 after 10m. Oldest, your Witch before this one, took 20m.", "1h 20m, 0 deaths", "The Riverbank", "11m, 1 visit, 1 death"] {
            assert!(seen.contains(text), "{text} is not in {seen}");
        }
        // A death shows on the page with the next steps, for as long as it is news.
        let mut next = Guide { page: Page::Next, ..Default::default() };
        let line = "When you died: 5 levels below the zone";
        assert!(!texts(&mut next, &mut s).contains("When you died"));
        s.overlay.died = Some((line.into(), Instant::now() + Duration::from_secs(60)));
        assert!(texts(&mut next, &mut s).contains(line));

        fs::write(&log, "").unwrap();
        s.forget();
        pump_until(&mut s, |s| s.tracker.live);
        s.save_all();
        let seen = texts(&mut guide, &mut s);
        assert!(seen.contains("It fills in from the game's log") && !seen.contains("Oldest"), "{seen}");
        assert!(!written(home, "log.json").to_string().contains("Tester"));
    });
}

#[test]
fn the_maps_show_with_what_cost_the_most() {
    alone("the_maps_show_with_what_cost_the_most", |home| {
        let line = |m: u32, text: &str| format!("2026/12/20 {:02}:{:02}:00 1 a [INFO Client 1] {text}\n", 10 + m / 60, m % 60);
        let map = |m: u32, id: &str, seed: u32| line(m, &format!("Generating level 70 area \"{id}\" with seed {seed}"));
        let mut lines = vec![line(0, "Generating level 65 area \"G_Endgame_Town\" with seed 1"), line(1, ": Tester (Witch) is now level 70")];
        // One long map, one with a trip to town and a death, and then more than the page lists.
        lines.extend([map(10, "MapRiver", 5), line(40, "Generating level 70 area \"HideoutLimestone\" with seed 1"), map(41, "MapSunTemple", 6), line(43, "Generating level 70 area \"HideoutLimestone\" with seed 1")]);
        lines.extend([map(45, "MapSunTemple", 6), line(46, ": Tester has been slain."), line(47, "Generating level 70 area \"HideoutLimestone\" with seed 1")]);
        lines.extend((0..32).map(|i| map(50 + i, "MapMire", 100 + i)));
        lines.push(line(82, "Generating level 65 area \"G_Endgame_Town\" with seed 1"));
        let log = home.join("Client.txt");
        fs::write(&log, lines.concat()).unwrap();
        write(home, "state.json", &json!({ "settings": { "log": log } }));
        let (ctx, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        let mut guide = Guide { page: Page::History, ..Default::default() };
        for size in [vec2(1180.0, 3000.0), vec2(420.0, 3000.0)] {
            let seen = draw(&ctx, size, vec![], &mut guide, &mut s).into_iter().map(|t| t.0).collect::<Vec<_>>().join("\n");
            for text in ["34 maps, 1m for each, 1 death", "4m for each, 1 map, 1 death", "30m for each, 1 map", "1m for each, 32 maps"] {
                assert!(seen.contains(text), "{text} is not in {seen}");
            }
            let place = |t: &str| seen.find(t).unwrap();
            assert!(place("Sun Temple") < place("River") && place("River") < place("Mire"), "{seen}");
            // Among the other areas there are only the town and the hideout.
            assert_eq!((seen.matches("Sun Temple").count(), seen.contains("Limestone")), (1, true), "{seen}");
        }
        press(&ctx, "Last maps", &mut guide, &mut s);
        for _ in 0..20 {
            draw(&ctx, vec2(1180.0, 3000.0), vec![], &mut guide, &mut s); // it opens in a few frames
        }
        let seen = draw(&ctx, vec2(1180.0, 3000.0), vec![], &mut guide, &mut s).into_iter().map(|t| t.0).collect::<Vec<_>>().join("\n");
        assert_eq!(seen.matches("level 70, 1m").count(), 30);
        assert!(seen.contains("And 4 before these."), "{seen}");
    });
}

#[test]
fn saved_patch_notes_show_offline_and_new_ones_are_marked_once() {
    alone("saved_patch_notes_show_offline_and_new_ones_are_marked_once", |home| {
        let size = vec2(1180.0, 1300.0);
        let (_, mut first) = open();
        assert!(!first.notes.new, "nothing is new to someone who just installed the app");
        // The first start writes the file on another thread. It must not come after the one below.
        pump_until(&mut first, |_| home.join("poe2-autobuild/notes.json").exists());
        drop(first);
        let kept = json!({
            "seen": "0.0.1", "news_at": 5,
            "releases": [{ "version": "0.0.1", "date": "2026-12-23T07:39:45Z", "changes": ["The first version"] }],
            "news": [{ "title": "Patch 0.9.9 Notes", "url": "https://store.steampowered.com/x", "at": 5, "patch": true }],
        });
        write(home, "notes.json", &kept);
        let (ctx, mut s) = open();
        assert!(s.notes.new, "the app was updated");
        s.settings.setup = None;
        let mut guide = Guide { page: Page::Notes, ..Default::default() };
        // Steam cannot be reached, which must not empty the saved list.
        let began = Instant::now();
        let seen = loop {
            s.pump();
            let seen = draw(&ctx, size, vec![], &mut guide, &mut s);
            if seen.iter().any(|t| t.0.contains("could not be reached")) {
                break seen;
            }
            assert!(began.elapsed() < Duration::from_secs(20), "it never gave up: {seen:?}");
            thread::sleep(Duration::from_millis(5));
        };
        for text in ["Patch 0.9.9 Notes", "Version 0.0.1", "The first version"] {
            assert!(seen.iter().any(|t| t.0 == text), "{text} is not shown: {seen:?}");
        }
        assert!(!s.notes.new, "the page was opened");
        // The file is written on another thread.
        pump_until(&mut s, |_| written(home, "notes.json")["seen"] == update::version());
        drop(s);
        let now = written(home, "notes.json");
        assert_eq!((&now["news"], &now["releases"]), (&kept["news"], &kept["releases"]));
        assert!(!open().1.notes.new, "it was already read");
    });
}

#[test]
fn a_worn_item_is_known_after_a_restart() {
    alone("a_worn_item_is_known_after_a_restart", |home| {
        write(home, "state.json", &json!({ "settings": { "log": write_log(home) } }));
        let ring = |life: u8| format!("Item Class: Rings\nRarity: Rare\nDoom Loop\nSapphire Ring\n--------\nItem Level: 40\n--------\n+20% to Cold Resistance (implicit)\n--------\n+{life} to maximum Life\n");
        // Opens the app, copies a ring and says what the app thinks of it.
        let copy = |life| {
            let (_, mut s) = open();
            pump_until(&mut s, |s| s.tracker.live);
            s.compare(Some(ring(life)));
            pump_until(&mut s, |s| s.items.compared.is_some());
            let verdict = s.items.compared.as_ref().unwrap().verdict;
            (s, verdict)
        };
        let (mut s, verdict) = copy(50);
        assert_eq!(verdict, Verdict::Unknown);
        s.wear("Ring 1");
        s.save_all();
        drop(s);
        assert_eq!(copy(50).1, Verdict::Wearing);
        assert_eq!((copy(90).1, copy(10).1), (Verdict::Swap, Verdict::Keep));
    });
}

/// Draws every page and the overlay, and what shows when pointing at something or opening a list.
#[test]
fn hidden_names_show_nowhere() {
    alone("hidden_names_show_nowhere", |home| {
        // Two Witches and a Ranger of the player, and somebody else's level-up. The build of a fourth one is all that is left of it.
        let up = |day: u32, who: &str, class: &str, levels: std::ops::Range<u32>| -> String {
            let zone = format!(
                "2026/12/{day:02} 09:00:00 1 [DEBUG Client 1] Generating level 1 area \"G1_1\" with seed 1\n2026/12/{day:02} 09:00:01 1 [INFO Client 1] [SCENE] Set Source [(unknown)]\n2026/12/{day:02} 09:00:02 1 [DEBUG Client 1] Generating level 1 area \"G1_1\" with seed 1\n"
            );
            zone + &levels.map(|l| format!("2026/12/{day:02} 10:{l:02}:00 1234 [INFO Client 1] : {who} ({class}) is now level {l}\n")).collect::<String>()
        };
        let log = home.join("Client.txt");
        fs::write(&log, up(1, "Oldwitch", "Witch", 2..12) + &up(3, "Bowgirl", "Ranger", 2..9) + &up(5, "Tester", "Witch", 2..15)).unwrap();
        write(home, "state.json", &json!({ "settings": { "log": log } }));
        write(
            home,
            "characters.json",
            &json!({ "follows": { "Longgone": { "build": "sample", "name": "x" }, "Ungrouped": { "build": "sample", "name": "x" } }, "groups": [{ "name": "Main", "members": { "Longgone": { "build": "gone", "name": "x" }, "Tester": { "build": "sample", "name": "x" } } }] }),
        );
        let (ctx, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        let names = ["Oldwitch", "Bowgirl", "Tester", "Longgone", "Ungrouped"];
        assert_eq!(s.tracker.characters.all.len(), 3, "{:?}", s.tracker.names());

        s.party.now = made_up("owner");
        let party = ["Kess", "Brannoc", "Ilse", "Tam", "Odd", "Marla"];

        // Something copied that they need.
        s.compare(Some("Item Class: Amulets\nRarity: Unique\nHinekora's Sight\nStellar Amulet\n--------\nItem Level: 40\n--------\n+90 to maximum Life\n".into()));
        pump_until(&mut s, |s| s.items.compared.is_some());
        s.items.in_game = true;

        // Either Witch could be in this save.
        let save = autobuild_core::pob::Import {
            at: "2026/12/20 18:00:00".into(),
            level: 12,
            class: "Witch".into(),
            have: vec![1, 2],
            file: Some("Tester.xml".into()),
            stats: [("Life".to_owned(), 700.0)].into(),
            ..Default::default()
        };
        s.tracker.import(save);
        assert_eq!(s.tracker.unclear().count(), 1);

        let (large, small) = (vec2(1180.0, 4000.0), crate::SMALLEST);
        let look = |s: &mut State| {
            let mut seen: Vec<String> = vec![];
            let mut guide = Guide::new(s);
            for page in pages().map(|p| p.0) {
                guide.page = page;
                for size in [large, small] {
                    for _ in 0..2 {
                        seen.extend(draw(&ctx, size, vec![], &mut guide, s).into_iter().map(|t| t.0));
                    }
                }
            }
            // What the picture in the narrow side panel says.
            draw(&ctx, small, vec![Event::PointerMoved(pos2(27.0, 30.0))], &mut guide, s);
            for _ in 0..60 {
                seen.extend(draw(&ctx, small, vec![], &mut guide, s).into_iter().map(|t| t.0));
            }
            // The list of characters in Settings, and a group that is being changed.
            guide.page = Page::Connect;
            draw(&ctx, large, vec![], &mut guide, s);
            let list = draw(&ctx, large, vec![], &mut guide, s).into_iter().find(|t| t.1.left() > 300.0 && t.0.contains(", level 14 Witch")).unwrap();
            click(&ctx, large, list.1.center(), &mut guide, s);
            seen.extend(draw(&ctx, large, vec![], &mut guide, s).into_iter().map(|t| t.0));
            draw(&ctx, large, vec![Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }], &mut guide, s);
            guide.page = Page::Characters;
            seen.extend(press(&ctx, "Change", &mut guide, s));
            // Once the player has said whose the save is, the page says so.
            let before = s.tracker.saved.clone();
            s.tracker.give_save("Witch", "Tester");
            seen.extend(press(&ctx, "Characters", &mut guide, s));
            let over_time = press(&ctx, "Over time", &mut guide, s);
            assert!(over_time.iter().any(|t| t == "Life") && guide.page == Page::OverTime);
            seen.extend(over_time);
            s.tracker.saved = before;
            s.tracker.refresh();
            // The owner of a party who wants to leave it.
            guide.page = Page::Party;
            seen.extend(press(&ctx, "Leave", &mut guide, s));
            // The step of the setup that says who was found, and the overlay.
            for step in 0..3 {
                s.settings.setup = Some(step);
                seen.extend(draw(&ctx, large, vec![], &mut guide, s).into_iter().map(|t| t.0));
            }
            s.settings.setup = None;
            let input = || RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, large)), ..Default::default() };
            for _ in 0..2 {
                let mut out = ctx.run_ui(input(), |ui| crate::overlay_ui::draw(ui, s));
                out.textures_delta.clear();
                out.shapes.iter().for_each(|c| words(&c.shape, &mut seen));
            }
            seen
        };
        let seen = look(&mut s);
        for n in names.iter().chain(&party) {
            assert!(seen.iter().any(|t| t.contains(n)), "{n} shows somewhere, or this looks in the wrong places");
        }
        for text in ["Oldwitch", "Tester", "It is Oldwitch's"] {
            assert!(seen.iter().any(|t| t == text), "{text}");
        }
        assert!(seen.iter().any(|t| t.contains("Tester.xml")));
        s.shortcut(crate::state::Shortcut::Names);
        let seen = look(&mut s);
        let found: Vec<_> = seen.iter().filter(|t| names.iter().chain(&party).any(|n| t.contains(n))).collect();
        assert!(found.is_empty(), "{found:?}");
        assert!(seen.iter().filter(|t| t.starts_with("Member 1's build needs this")).count() > 1, "on the Gear page and next to the item");
        for n in ["It is Witch 1's", "Witch 2", "Ranger", "Character 1", "Character 2", "Member 1", "Hand it to Member 3", "Someone asks to join"] {
            assert!(seen.iter().any(|t| t.contains(n)), "{n}");
        }

        // It is remembered, the files keep the names, and the same keys turn it off without the overlay.
        s.save_all();
        assert!(written(home, "characters.json").to_string().contains("Longgone") && written(home, "log.json").to_string().contains("Tester"));
        drop(s);
        let (ctx, mut s) = open();
        assert!(s.settings.hide_names && s.tracker.hide_names);
        let mut guide = Guide::new(&s);
        let modifiers = egui::Modifiers::ALT | egui::Modifiers::SHIFT;
        let input = RawInput { events: vec![Event::Key { key: egui::Key::S, physical_key: None, pressed: true, repeat: false, modifiers }], ..Default::default() };
        ctx.run_ui(input, |ui| guide.ui(ui, &mut s)).textures_delta.clear();
        assert!(!s.settings.hide_names && !s.tracker.hide_names);
    });
}
/// The same for what only shows with a save that is known to be a character's, with a copied item, or under the pointer.
#[test]
fn no_name_shows_with_everything_on() {
    alone("no_name_shows_with_everything_on", |home| {
        let up = |day: u32, who: &str, to: u32| -> String {
            let zone = format!("2026/12/{day:02} 09:00:00 1 [DEBUG Client 1] Generating level 1 area \"G1_1\" with seed 1\n2026/12/{day:02} 09:00:01 1 [INFO Client 1] [SCENE] Set Source [(unknown)]\n");
            let level = |l| format!("2026/12/{day:02} 10:{l:02}:00 1234 [INFO Client 1] : {who} (Shadow) is now level {l}\n2026/12/{day:02} 10:{l:02}:30 1234 [INFO Client 1] : {who} has been slain.\n");
            zone + &(2..=to).map(level).collect::<String>()
        };
        let log = home.join("Client.txt");
        fs::write(&log, up(1, "Oldshadow", 50) + &up(3, "Quietus", 57)).unwrap();
        write(home, "state.json", &json!({ "settings": { "log": log, "controller": true, "modes": { "solo": true, "hardcore": true } } }));
        let (ctx, mut s) = open();
        pump_until(&mut s, |s| s.tracker.live);
        s.party.now = made_up("owner");
        let route = s.tracker.build().route.clone();
        let last = *route.iter().max_by_key(|(_, r)| r.1).unwrap().0;
        s.change_build(What::Skip { node: last, around: false });
        assert!(s.tracker.add_group("Mine"));
        let file = Some("Quietus.xml".to_owned());
        s.tracker.import(Import {
            at: "2026/12/04 18:00:00".into(),
            origin: Some(Origin::File(home.join("Quietus.xml"))),
            level: 57,
            class: "Shadow".into(),
            have: route.keys().copied().take(20).collect(),
            file,
            ..Default::default()
        });
        s.tracker.give_save("Shadow", "Quietus");
        // The file is not there, so both of these say why they know nothing.
        s.improve();
        pump_until(&mut s, |s| s.improve.going == Going::Done);
        s.compare(Some("Item Class: Rings\nRarity: Rare\nStorm Whorl\nSapphire Ring\n--------\nItem Level: 40\n--------\n+90 to maximum Life\n".into()));
        pump_until(&mut s, |s| s.items.compared.is_some() && s.items.damage.is_some());

        ctx.all_styles_mut(|s| (s.interaction.tooltip_delay, s.interaction.show_tooltips_only_when_still) = (0.0, false));
        let size = vec2(1180.0, 3000.0);
        let look = |s: &mut State| {
            let mut all = std::collections::BTreeSet::new();
            let mut guide = Guide::new(s);
            for page in pages().map(|p| p.0) {
                if !page_fits(page, s) {
                    continue;
                }
                guide.page = page;
                draw(&ctx, size, vec![], &mut guide, s);
                let seen = draw(&ctx, size, vec![], &mut guide, s);
                // Only these say something about a character, and the others have many texts.
                let points = matches!(page, Page::Next | Page::Gear | Page::Party | Page::History | Page::Characters | Page::Connect);
                for (_, at) in seen.iter().filter(|_| points) {
                    draw(&ctx, size, vec![Event::PointerMoved(at.center())], &mut guide, s);
                    all.extend(draw(&ctx, size, vec![], &mut guide, s).into_iter().map(|t| t.0));
                }
                all.extend(seen.into_iter().map(|t| t.0));
            }
            for name in ["Quietus", "Oldshadow", "Brannoc"] {
                // What is typed is there, and nothing that has it.
                all.extend(search_for(&ctx, name, &mut guide, s).into_iter().filter(|t| t != name));
                key(&ctx, egui::Key::Escape, false, &mut guide, s);
            }
            all
        };
        let names = ["Quietus", "Oldshadow", "Kess", "Brannoc", "Ilse", "Tam the", "Marla"];
        let open = look(&mut s);
        for text in ["Quietus", "Oldshadow", "Brannoc", "Path of Building file Quietus.xml", "Path of Building save Quietus.xml"] {
            assert!(open.iter().any(|t| t.contains(text)), "{text} shows somewhere, or this looks in the wrong places");
        }
        s.hide_names(true);
        let hidden = look(&mut s);
        let found: Vec<_> = hidden.iter().filter(|t| names.iter().any(|n| t.contains(n))).collect();
        assert!(found.is_empty(), "{found:?}");
        assert!(hidden.iter().any(|t| t.contains("Starting point: a Path of Building save, 2026/12/04 18:00:00.")));
    });
}
fn words(shape: &Shape, all: &mut Vec<String>) {
    match shape {
        Shape::Vec(v) => v.iter().for_each(|s| words(s, all)),
        Shape::Text(t) => all.push(t.galley.text().to_owned()),
        _ => {}
    }
}

#[test]
fn a_save_that_fits_two_characters_is_asked_about_on_the_page() {
    alone("a_save_that_fits_two_characters_is_asked_about_on_the_page", |home| {
        use autobuild_core::{log::Event::Level, pob::Import};
        let (ctx, mut s) = open();
        s.settings.setup = None;
        s.tracker.live = true;
        for (hour, name) in ["Main", "Second"].into_iter().enumerate() {
            s.tracker.feed(vec![Level { at: format!("2026/12/20 1{}:00:00", hour * 4), name: name.into(), class: "Shadow".into(), level: 60 }]);
        }
        let start = s.tracker.build().start(s.tracker.data);
        let have = vec![start, s.tracker.data.links(start)[0]];
        s.tracker.import(Import { at: "2026/12/20 18:00:00".into(), level: 60, class: "Shadow".into(), have, file: Some("Mine.xml".into()), ..Default::default() });
        let mut guide = Guide { page: Page::Next, ..Default::default() };
        const ASKS: &str = "Which Shadow did you save?";
        let seen = press(&ctx, "Next steps", &mut guide, &mut s);
        assert!(seen.iter().any(|t| t == ASKS), "{seen:?}");
        assert!(s.cannot_improve().is_some_and(|why| why.contains("which character your save is of")));
        let seen = press(&ctx, "Main", &mut guide, &mut s);
        assert!(!seen.iter().any(|t| t == ASKS));
        assert_eq!(s.tracker.saved_as("Main").unwrap().0.level, 60);
        // The Characters page says it, and can put it right.
        let seen = press(&ctx, "Characters", &mut guide, &mut s);
        assert!(seen.iter().any(|t| t.starts_with("Uses the Path of Building save Mine.xml, level 60, saved ")), "{seen:?}");
        press(&ctx, "It is Second's", &mut guide, &mut s);
        assert!(s.tracker.saved_as("Main").is_none() && s.tracker.saved_as("Second").is_some());
        s.save_all();
        assert_eq!(written(home, "state.json")["saved"]["owned"]["Second"]["save"]["level"], 60);
    });
}

#[test]
fn the_page_over_time_says_what_each_save_changed() {
    alone("the_page_over_time_says_what_each_save_changed", |_| {
        use autobuild_core::over_time::{Damage, Kind};
        let (ctx, mut s) = open();
        s.settings.setup = None;
        let size = vec2(1180.0, 3000.0);
        let mut guide = Guide::new(&s);
        guide.page = Page::OverTime;
        let texts = |guide: &mut Guide, s: &mut State| draw(&ctx, size, vec![], guide, s).into_iter().map(|t| t.0).collect::<Vec<_>>();
        assert!(texts(&mut guide, &mut s).iter().any(|t| t.starts_with("Nothing here yet")));
        let class = s.tracker.build().class.clone();
        for (day, skill, value, life) in [(20, "Whirling Blades", 1000, 500.0), (21, "Whirling Blades", 1100, 480.0), (22, "Spark", 3000, 480.0)] {
            let damage = Some(Damage { kind: Kind::Second, skill: skill.into(), value });
            let at = format!("2026/12/{day} 10:00:00");
            assert!(s.tracker.import(Import { at, level: 9, class: class.clone(), have: vec![1, 2], stats: [("Life".to_owned(), life)].into(), damage, ..Default::default() }));
        }
        let all = texts(&mut guide, &mut s);
        for text in ["DPS with Spark", "3,000", "DPS with Whirling Blades up 10%", "Life −20", "The damage is now DPS with Spark: 3,000", "The first save"] {
            assert!(all.iter().any(|t| t == text), "{text} is not in {all:?}");
        }
        // On an earlier save, the damage is called by the skill it was for.
        let first = draw(&ctx, size, vec![], &mut guide, &mut s).into_iter().find(|t| t.0 == "8,000" || t.0 == "3,000" && t.1.left() < 400.0).unwrap().1;
        draw(&ctx, size, vec![Event::PointerMoved(first.right_center() + vec2(14.0, 20.0))], &mut guide, &mut s);
        let all = texts(&mut guide, &mut s);
        assert!(all.iter().any(|t| t == "DPS with Whirling Blades") && !all.iter().any(|t| t == "DPS with Spark"), "{all:?}");
        // The newest is on top.
        press(&ctx, "Remove", &mut guide, &mut s);
        assert_eq!(s.tracker.points(None).len(), 2);
        press(&ctx, "Undo", &mut guide, &mut s);
        assert_eq!(s.tracker.points(None).len(), 3);
    });
}
