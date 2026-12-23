//! Checks the link that carries feedback to GitHub.

use autobuild_core::feedback::{Kind, about, link};
use autobuild_core::graphics::Graphics;

const ABOUT: &str = "Version 1.2.3, Linux";

/// Reads one value back out of a link, as GitHub does.
fn value(link: &str, name: &str) -> String {
    let (_, query) = link.split_once('?').unwrap();
    let raw = query.split('&').find_map(|p| p.strip_prefix(&format!("{name}="))).unwrap();
    let mut bytes = vec![];
    let mut rest = raw.bytes();
    while let Some(b) = rest.next() {
        bytes.push(if b == b'%' {
            let hex = [rest.next().unwrap(), rest.next().unwrap()];
            u8::from_str_radix(std::str::from_utf8(&hex).unwrap(), 16).unwrap()
        } else {
            b
        });
    }
    String::from_utf8(bytes).unwrap()
}

#[test]
fn everything_written_arrives_unchanged() {
    let text = "Größer & better: 50% #1?\n\n\"Quotes\" + <b>tags</b> = 日本語 &title=x&labels=bug";
    let l = link(Kind::Idea, &format!("\n  {text}  \n"), ABOUT).unwrap();
    assert!(l.starts_with("https://github.com/Sinoffate/POE2-AutoBuild/issues/new?template=feedback.yml&"));
    assert!(l.is_ascii() && !l.contains([' ', '"', '<', '#', '+']));
    assert_eq!(l.matches('&').count(), 3, "the text must not add values of its own");
    assert_eq!(value(&l, "feedback"), text);
    assert_eq!(value(&l, "app"), ABOUT);
    assert_eq!(value(&l, "title"), "Idea: Größer & better: 50% #1?");
}

#[test]
fn a_long_first_line_is_cut_after_a_word() {
    let title = |text: &str| value(&link(Kind::Problem, text, ABOUT).unwrap(), "title");
    assert_eq!(title(&"word ".repeat(30)), format!("Problem: {}…", ["word"; 14].join(" ")));
    assert_eq!(title(&"ü".repeat(71)), format!("Problem: {}…", "ü".repeat(70)));
    assert_eq!(title(&"ü".repeat(70)), format!("Problem: {}", "ü".repeat(70)));
}

#[test]
fn a_text_too_long_for_a_link_is_refused() {
    let fits = |text: String| link(Kind::Idea, &text, ABOUT).is_some_and(|l| l.len() <= 6000);
    assert!(fits("a".repeat(5000)));
    assert!(!fits("a".repeat(6000)));
    assert!(!fits("a".repeat(1_000_000)));
    // Letters outside English take up to nine characters each.
    assert!(fits("語".repeat(500)));
    assert!(!fits("語".repeat(700)));
}

#[test]
fn the_form_has_the_names_the_link_uses_and_sets_the_label() {
    // Read by line, because Windows checks the file out with other line ends.
    let form: Vec<_> = include_str!("../../.github/ISSUE_TEMPLATE/feedback.yml").lines().map(str::trim).collect();
    assert!(form.contains(&"labels: [feedback]"));
    let l = link(Kind::Idea, "x", ABOUT).unwrap();
    for id in l.split('&').skip(1).filter_map(|p| p.split('=').next()).filter(|n| *n != "title") {
        assert!(form.contains(&format!("id: {id}").as_str()), "{id}");
    }
    // GitHub answers 404 when someone who may not add labels opens a link that does.
    assert!(!l.contains("labels="));
}

#[test]
fn only_the_version_the_system_and_what_draws_go_along() {
    let a = about("1.2.3", &Graphics::new("NVIDIA GeForce RTX 4070/PCIe/SSE2"));
    assert!(["Windows", "Linux", "macOS"].iter().any(|s| a == format!("Version 1.2.3, {s}, drawn by NVIDIA GeForce RTX 4070")), "{a}");
    assert!(about("1.2.3", &Graphics::new("llvmpipe (LLVM 20.1.2, 256 bits)")).ends_with(", drawn by the processor"));
    assert!(!about("1.2.3", &Graphics::new("")).contains("drawn"));
}
