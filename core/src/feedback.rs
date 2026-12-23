//! Turns feedback into a link to GitHub's new issue page, already filled in.
//!
//! The person sends it there with their own account. The app holds nothing that could write to GitHub.

use crate::graphics::Graphics;
use crate::market::escape;

/// The form in .github/ISSUE_TEMPLATE, which also adds the label. The names in the link below are the ids in it.
const NEW: &str = "https://github.com/Sinoffate/POE2-AutoBuild/issues/new?template=feedback.yml";
/// GitHub refuses links of about 8,000 characters. This leaves room for signing in first, which makes the link longer.
const LONGEST: usize = 6000;
/// The longest title, in characters.
const TITLE: usize = 70;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Idea,
    Problem,
}

/// What goes along with the feedback: the version, the system and what draws the app, and nothing about the person or
/// their character.
pub fn about(version: &str, graphics: &Graphics) -> String {
    let by = graphics.by().map(|by| format!(", drawn by {by}")).unwrap_or_default();
    format!("Version {version}, {}{by}", system())
}
/// The name of the system, as people write it.
pub fn system() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    }
}

/// The kind and the first line, cut off after a whole word where there is one.
fn title(kind: Kind, text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    let Some((cut, _)) = line.char_indices().nth(TITLE) else { return format!("{kind:?}: {line}") };
    let short = &line[..cut];
    let short = short.rsplit_once(char::is_whitespace).map_or(short, |(words, _)| words.trim_end());
    format!("{kind:?}: {short}…")
}

/// The page with everything filled in, or `None` when the text is too long for a link.
pub fn link(kind: Kind, text: &str, about: &str) -> Option<String> {
    let text = text.trim();
    // Every byte takes at least one character, so a very long text does not have to be written out to know.
    if text.len() > LONGEST {
        return None;
    }
    let link = format!("{NEW}&title={}&feedback={}&app={}", escape(&title(kind, text)), escape(text), escape(about));
    (link.len() <= LONGEST).then_some(link)
}
