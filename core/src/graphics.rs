//! Makes sense of the name that a graphics driver gives for what draws the app.

/// The longest name to show, in characters, and the longest full text.
const NAME: usize = 60;
const FULL: usize = 200;
/// Parts of the names of programs that draw on the processor, in small letters.
/// "llvm" alone is not one: drivers of real cards name it too.
const PROCESSOR: [&str; 7] = ["llvmpipe", "softpipe", "swiftshader", "gdi generic", "basic render", "software rasterizer", "software renderer"];

/// What draws the app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Graphics {
    /// The card's name, "Processor", or "Unknown" when the driver does not say.
    pub name: String,
    /// All that the driver says.
    pub full: String,
    /// The processor draws, not a graphics card.
    pub processor: bool,
}

impl Graphics {
    /// From OpenGL's name for the renderer.
    pub fn new(said: &str) -> Self {
        // Without marks that turn text around, because the name is shown and sent with feedback.
        let clean: String =
            said.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}')).collect();
        let full = clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(FULL).collect::<String>();
        let small = full.to_lowercase();
        let processor = PROCESSOR.iter().any(|p| small.contains(p));
        let name = if processor { "Processor".into() } else { name(&full) };
        Graphics { name, full, processor }
    }

    /// For the end of a sentence, or `None` when the driver does not say.
    pub fn by(&self) -> Option<&str> {
        match self.name.as_str() {
            _ if self.processor => Some("the processor"),
            "" | UNKNOWN => None,
            n => Some(n),
        }
    }
}
const UNKNOWN: &str = "Unknown";

/// Only the card, without what the driver adds around it.
fn name(full: &str) -> String {
    let mut t = full.to_owned();
    for mark in ["(R)", "(r)", "(TM)", "(tm)"] {
        t = t.replace(mark, "");
    }
    let mut t = t.trim();
    // These draw through another library, and name the card in brackets.
    if t.starts_with("D3D12") || t.starts_with("zink") {
        t = t.split_once('(').map_or(t, |(_, card)| card.trim_end_matches(')'));
    }
    for before in ["Mesa DRI ", "Mesa "] {
        t = t.strip_prefix(before).unwrap_or(t);
    }
    let t = t.split(['/', '(']).next().unwrap_or_default();
    let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAME).collect();
    if t.is_empty() { UNKNOWN.into() } else { t }
}
