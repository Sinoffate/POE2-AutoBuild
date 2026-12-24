//! Measures how long the app takes to read a large log and to draw each page and the overlay, without a window.
//! It checks nothing, so it only runs when asked: see docs/SPEED.md.

use super::*;
use autobuild_core::data::GameData;
use autobuild_core::overlay::Signal;
use autobuild_core::pob::Import;
use eframe::egui::{Context, Pos2, RawInput, Rect};
use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

const LOG_MB: usize = 100;
const FRAMES: usize = 200;

/// A character at level 70 in a log full of other lines, and a build list that counts as just checked,
/// so that nothing goes online.
fn write_home(home: &Path) {
    let own = home.join("poe2-autobuild");
    let log = home.join("Client.txt");
    fs::create_dir_all(&own).unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    fs::write(own.join("popular.json"), format!(r#"{{"at":{now},"items":[]}}"#)).unwrap();
    fs::write(own.join("state.json"), serde_json::json!({ "settings": { "log": log } }).to_string()).unwrap();

    let data = GameData::get();
    let build = Build::sample();
    let mut route: Vec<_> = build.route.iter().filter(|r| r.1.0 == Set::Shared).map(|(id, r)| (r.1, *id)).collect();
    route.sort_unstable();
    let noise = "[DEBUG Client 1234] [ENGINE] A line about something else, about as long as the game's own lines are.\n";
    let per_level = LOG_MB * 1_000_000 / 70 / (noise.len() + 29);
    let mut text = String::with_capacity(LOG_MB * 1_100_000);
    for level in 2..=70u32 {
        let at = format!("2026/12/20 {:02}:{:02}:00", level / 6, level % 6 * 10);
        let class = if level > 21 { "Infiltrator" } else { "Shadow" };
        for _ in 0..per_level {
            let _ = write!(text, "{at} 12345678 {noise}");
        }
        let _ = writeln!(text, "{at} 12345678 [DEBUG Client 1234] Generating level {level} area \"G2_4_1\" with seed 1");
        let _ = writeln!(text, "{at} 12345678 [INFO Client 1234] : Tester ({class}) is now level {level}");
        let Some(n) = data.node(route[level as usize - 2].1) else { continue };
        let take = format!("{at} 12345678 [DEBUG Client 1234] Successfully allocated passive skill id: {}, name: {}\n", n.key, n.name);
        // tools/measure.sh adds the one after these to a running app, to change the step.
        match level {
            ..69 => text += &take,
            69 => fs::write(home.join("next-line.txt"), take).unwrap(),
            _ => {}
        }
    }
    fs::write(log, text).unwrap();
}

/// The middle and the slowest of the times it took to draw, and how many corners the graphics card gets.
fn draw(name: &str, ctx: &Context, size: egui::Vec2, mut ui: impl FnMut(&mut Ui)) {
    let (mut times, mut corners) = (vec![], 0);
    for i in 0..FRAMES + 20 {
        // The pointer moves, as it does whenever a page is drawn again.
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(i as f64 / 60.0), events: vec![Event::PointerMoved(size.to_pos2() * (0.4 + i as f32 / 2000.0))], ..Default::default() };
        let t = Instant::now();
        let out = ctx.run_ui(input, &mut ui);
        let shapes = ctx.tessellate(out.shapes, out.pixels_per_point);
        // The first frames set up fonts and sizes.
        if i >= 20 {
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        corners = shapes.iter().map(|s| if let egui::epaint::Primitive::Mesh(m) = &s.primitive { m.vertices.len() } else { 0 }).sum();
    }
    times.sort_by(f64::total_cmp);
    println!("| {name} | {:.2} | {:.2} | {corners} |", times[times.len() / 2], times[times.len() * 99 / 100]);
}

#[test]
#[ignore = "only measures, and takes a while"]
fn speed() {
    let home = env::var_os("AUTOBUILD_HOME").map(std::path::PathBuf::from).expect("set AUTOBUILD_HOME to an empty folder, so that your own files are not used");
    write_home(&home);
    let ctx = Context::default();
    theme::apply(&ctx);
    let t = Instant::now();
    let mut s = State::new(&ctx);
    while !s.tracker.live {
        thread::sleep(Duration::from_millis(1));
        s.pump();
    }
    println!("\nRead a {LOG_MB} MB log: {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
    let t = Instant::now();
    for _ in 0..20 {
        s.tracker.refresh();
    }
    println!("Work out the next steps after one log line: {:.2} ms", t.elapsed().as_secs_f64() * 1000.0 / 20.0);

    println!("\n| Drawn at 1180 by 860 | Middle, ms | Slowest 1%, ms | Corners |\n| --- | --- | --- | --- |");
    let mut guide = Guide::default();
    for (page, name) in pages() {
        guide.page = page;
        draw(name, &ctx, vec2(1180.0, 860.0), |ui| guide.ui(ui, &mut s));
    }
    guide.page = Page::Party;
    s.party.now = crate::state::made_up("owner");
    draw("Party of six", &ctx, vec2(1180.0, 860.0), |ui| guide.ui(ui, &mut s));
    guide.page = Page::OverTime;
    let class = s.tracker.build().class.clone();
    for i in 0..60u32 {
        let have = (0..60 + i).collect();
        let stats = [("Life", 500.0 + f64::from(i) * 20.0), ("EnergyShield", 90.0), ("FireResist", f64::from(i)), ("ColdResist", 60.0), ("LightningResist", 75.0), ("ChaosResist", -20.0)];
        let stats = stats.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect();
        let i = Import { at: format!("2027/01/01 10:{i:02}:00"), level: 60, class: class.clone(), have, stats, file: None, ..Default::default() };
        assert!(s.tracker.import(i));
    }
    draw("Over time, 60 saves", &ctx, vec2(1180.0, 860.0), |ui| guide.ui(ui, &mut s));
    println!("\n| Drawn at 2560 by 1440 | Middle, ms | Slowest 1%, ms | Corners |\n| --- | --- | --- | --- |");
    let ctx = Context::default();
    theme::apply(&ctx);
    (s.settings.overlay, s.overlay.hidden) = (true, false); // or nothing would be drawn
    s.overlay.glow_from = None;
    draw("Overlay, card only", &ctx, vec2(2560.0, 1440.0), |ui| crate::overlay_ui::draw(ui, &s));
    if let Some(id) = s.tracker.last_taken() {
        let start = s.tracker.build().start(s.tracker.data);
        let (a, b) = (s.tracker.data.node(id).unwrap(), s.tracker.data.node(start).unwrap());
        s.settings.placement.calibrate(s.tracker.data, (start, (1280.0, 720.0)), (id, (1280.0 + (a.x - b.x) * 0.1, 720.0 + (a.y - b.y) * 0.1)), 0.0);
        s.overlay.panel.signal(Signal::Spent);
    }
    draw("Overlay, card and boxes", &ctx, vec2(2560.0, 1440.0), |ui| crate::overlay_ui::draw(ui, &s));
    s.overlay.glow_from = Some(Instant::now());
    draw("Overlay, while the step changes", &ctx, vec2(2560.0, 1440.0), |ui| {
        s.overlay.glow_from = Some(Instant::now() - Duration::from_millis(600));
        crate::overlay_ui::draw(ui, &s);
    });
}
