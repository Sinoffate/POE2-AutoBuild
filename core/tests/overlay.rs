//! Keeps the overlay's card out of the way of the game's menus.

use autobuild_core::overlay::{PLACES, Rests, Runs, Side, beside, card_at, in_the_way, menu_width, next_place, place, side};

const CARD: f32 = 326.0;
/// Screens in points: full HD, a common laptop, 1440p, ultrawide, super ultrawide, and 16:10.
const WIDE: [(f32, f32); 6] = [(1920.0, 1080.0), (1536.0, 864.0), (2560.0, 1440.0), (3440.0, 1440.0), (5120.0, 1440.0), (1920.0, 1200.0)];
/// 4:3, 5:4, and full HD with text at 200%.
const NARROW: [(f32, f32); 3] = [(1440.0, 1080.0), (1280.0, 1024.0), (960.0, 540.0)];

fn free(x: f32, s: (f32, f32), on: Side) -> bool {
    match on {
        Side::Left => x >= menu_width(s.1),
        Side::Right => x + CARD <= s.0 - menu_width(s.1),
    }
}

#[test]
fn the_usual_place_is_clear_of_both_menus() {
    for s in WIDE {
        assert!(!in_the_way(0, s, CARD), "{s:?}");
        for used in [None, Some(Side::Left), Some(Side::Right)] {
            let (x, _) = card_at(0, s, CARD, used);
            assert!(free(x, s, Side::Left) && free(x, s, Side::Right), "{s:?}");
            assert_eq!(x, (s.0 - CARD) / 2.0);
        }
    }
}

#[test]
fn from_every_place_the_card_leaves_the_side_in_use() {
    for s in WIDE.into_iter().chain(NARROW) {
        for (p, name) in PLACES {
            for used in [Side::Left, Side::Right] {
                let (x, _) = card_at(p, s, CARD, Some(used));
                assert!(x >= 0.0 && x + CARD <= s.0, "{name} {s:?}");
                // With no room beside a menu, at least the far edge of the screen.
                let far = if used == Side::Left { s.0 - 26.0 - CARD } else { 26.0 };
                assert!(free(x, s, used) || x == far, "{name} {s:?} {used:?}: {x}");
            }
        }
    }
    // A card on the right is in nobody's way when the left is used.
    assert_eq!(card_at(2, WIDE[0], CARD, Some(Side::Left)), card_at(2, WIDE[0], CARD, None));
}

#[test]
fn the_old_usual_place_becomes_the_new_one() {
    // 0 was the left side before, which nearly everyone had without choosing it, and 3 was the top.
    assert_eq!([0, 1, 2, 3, 4, 255].map(place), [0, 1, 2, 0, 4, 0]);
    let mut seen = vec![0];
    while seen.len() < 4 {
        seen.push(next_place(*seen.last().unwrap()));
    }
    assert_eq!((seen, next_place(2), next_place(3)), (vec![0, 4, 1, 2], 0, 4));
}

#[test]
fn a_side_is_where_a_menu_can_be() {
    let s = (1920.0, 1080.0);
    assert_eq!([-1.0, 0.0, 665.0, 666.0, 960.0, 1254.0, 1255.0, 1919.0, 1920.0].map(|x| side(x, s)), [None, Some(Side::Left), Some(Side::Left), None, None, None, Some(Side::Right), Some(Side::Right), None]);
    assert_eq!([639.0, 640.0].map(|x| side(x, (1280.0, 1080.0))), [Some(Side::Left), Some(Side::Right)]);
}

#[test]
fn crossing_a_side_for_a_moment_changes_nothing() {
    let (l, mut r) = (Some(Side::Left), Rests::default());
    assert!(!r.see(l, 0.0) && !r.see(l, 0.3) && !r.see(None, 0.4) && !r.see(l, 0.5) && !r.see(l, 0.8));
    assert!(r.see(l, 0.9) && r.on == l && !r.see(l, 5.0));
    assert!(!r.see(None, 5.1) && !r.see(l, 5.5) && !r.see(None, 6.0) && !r.see(None, 7.4) && r.on == l);
    assert!(r.see(None, 7.6) && r.on.is_none());
    r.see(l, 8.0);
    r.see(l, 8.4);
    assert!(!r.see(Some(Side::Right), 9.0) && r.see(Some(Side::Right), 9.4));
}

#[test]
fn a_card_about_an_item_never_covers_it() {
    let size = (300.0, 110.0);
    for screen in [(1920.0, 1080.0), (3440.0, 1440.0), (1280.0, 800.0)] {
        for (x, y) in [(0.02, 0.1), (0.3, 0.5), (0.98, 0.3), (0.98, 0.97), (0.02, 0.97), (0.5, 0.99)] {
            let p = (screen.0 * x, screen.1 * y);
            let at = beside(p, screen, size);
            assert!(at.0 >= 0.0 && at.1 >= 0.0 && at.0 + size.0 <= screen.0 && at.1 + size.1 <= screen.1, "{p:?} on {screen:?} gives {at:?}");
            let over = (at.0..=at.0 + size.0).contains(&p.0) && (at.1..=at.1 + size.1).contains(&p.1);
            assert!(!over, "{p:?} on {screen:?} gives {at:?}");
        }
    }
}

#[test]
fn a_closed_game_is_noticed_soon_and_costs_nothing_while_it_is_in_front() {
    // Looks at the programs every ten seconds when nothing happens. This is what each look finds, and how many there were.
    let (mut r, mut looks) = (Runs::new(10.0), 0);
    let mut see = |front, time, there| {
        let said = r.see(front, time, || {
            looks += 1;
            there
        });
        (said, looks)
    };
    assert_eq!(see(false, 0.0, false), (Some(false), 1), "not started yet");
    assert_eq!(see(false, 0.2, false), (None, 1));
    // Started, and in front for an hour. Nothing has to be looked up for that.
    assert_eq!(see(true, 60.0, false), (Some(true), 1));
    assert_eq!(see(true, 3600.0, false), (None, 1));
    // Another window comes forward. The game is still there, and stays there.
    assert_eq!(see(false, 3600.2, true), (None, 1), "a program needs a moment to end");
    assert_eq!(see(false, 3601.0, true), (None, 2));
    for t in 1..60 {
        assert_eq!(see(false, 3601.0 + t as f64, true).0, None);
    }
    let many = see(false, 3661.0, true).1;
    assert!((8..=13).contains(&many), "{many} looks in a minute");
    // Closed from there: noticed at the next look, and said once.
    let gone: Vec<f64> = (0..200).map(|t| 3662.0 + t as f64 * 0.2).filter(|t| see(false, *t, false).0 == Some(false)).collect();
    assert!(gone.len() == 1 && gone[0] < 3673.0, "{gone:?}");
    // Closed while it was in front.
    assert_eq!(see(true, 4000.0, true).0, Some(true));
    let gone = (0..100).map(|t| 4000.2 + t as f64 * 0.2).find(|t| see(false, *t, false).0 == Some(false));
    assert!(gone.is_some_and(|t| t < 4001.5), "{gone:?}");
}
