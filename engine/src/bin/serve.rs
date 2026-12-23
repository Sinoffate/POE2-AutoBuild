//! The engine alone, to try it by hand or from a script. The app starts itself in the same way.
//! A number sets how many seconds a question may take.
use std::time::Duration;

fn main() {
    let limit = std::env::args().nth(1).map(|s| Duration::from_secs(s.parse().expect("a number of seconds")));
    engine::serve(limit.unwrap_or(engine::LIMIT));
}
