//! For players with a controller, whose buttons Steam turns into the app's shortcuts and Ctrl+C. The app reads no controller.

use crate::overlay::Point;

/// The top left corner of a card about a copied item, when the mouse pointer says nothing about where the item is.
/// It goes low in the middle, above the skills. The step's card is never there. `size` is the size of the card.
pub fn answer_at(screen: Point, size: Point) -> Point {
    const EDGE: f32 = 26.0;
    let skills = screen.1 * 0.18;
    (((screen.0 - size.0) / 2.0).max(EDGE), (screen.1 - skills - size.1).max(EDGE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::{PLACES, Up, card_at};

    #[test]
    fn the_answer_stays_on_the_screen_and_above_the_skills() {
        for screen in [(1280.0, 720.0), (1280.0, 800.0), (1920.0, 1080.0), (3440.0, 1440.0)] {
            let size = (326.0, 150.0);
            let (x, y) = answer_at(screen, size);
            assert!((x + size.0 / 2.0 - screen.0 / 2.0).abs() < 1.0, "in the middle of {screen:?}");
            assert!(y > screen.1 / 2.0 && y + size.1 < screen.1 * 0.83, "{y} on {screen:?}");
        }
        let (x, y) = answer_at((200.0, 100.0), (326.0, 150.0));
        assert!(x > 0.0 && y > 0.0, "the start of the text stays in sight");
    }
    #[test]
    fn it_does_not_cover_the_card_with_the_step() {
        let (screen, size) = ((1280.0, 800.0), (326.0, 150.0));
        let y = answer_at(screen, size).1;
        for (place, _) in PLACES {
            let (x, up) = card_at(place, screen, 326.0, None);
            let apart = x + 326.0 < (screen.0 - size.0) / 2.0 || x > (screen.0 + size.0) / 2.0;
            assert!(apart || matches!(up, Up::Top(top) if top + 300.0 < y), "{place}");
        }
    }
}
