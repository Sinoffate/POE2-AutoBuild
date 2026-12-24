//! Copying the player's own copy of a build as a Path of Building code.

use super::*;
use autobuild_core::own_copy::What;
use autobuild_core::pob::{encode, to_xml};
use autobuild_core::sources::{Found, Item};

fn skip_one(s: &mut State) {
    let node = *s.tracker.build().route.keys().find(|i| s.tracker.skip(**i).is_some_and(|k| k.cut.is_empty())).unwrap();
    s.change_build(What::Skip { node, around: false });
}
/// Presses the button, and gives back what is on the clipboard then, as XML.
fn shares(s: &mut State) -> String {
    s.share_copy();
    until(s, |s| !s.sharing.busy);
    let copied = s.post.ctx.output_mut(|o| std::mem::take(&mut o.commands));
    let Some(egui::OutputCommand::CopyText(code)) = copied.into_iter().next_back() else { panic!("nothing was copied: {:?}", s.share_said()) };
    to_xml(&code).unwrap()
}
/// The export with something that the app itself does not know about.
fn rich() -> String {
    export().replace("</Skills>", "</Skills><Config><Input name=\"theirs\" number=\"5\"/></Config>")
}

#[test]
fn a_changed_build_is_copied_with_all_that_its_author_wrote() {
    let home = Home::new();
    let mut s = home.open();
    s.share_copy();
    assert!(!s.sharing.busy, "there is nothing to share yet");
    s.add_build(&rich(), ["Theirs".into(), "Someone".into()]);
    s.share_copy();
    assert!(!s.sharing.busy, "it is not changed yet");
    skip_one(&mut s);
    let code = shares(&mut s);
    assert!(code.contains("theirs") && code.contains("Someone"));
    assert!(!s.share_said().unwrap().contains("not at hand"));
    // Also after a restart, and when the build that was copied is gone.
    let first = s.tracker.saved.builds[0].id.clone();
    s.tracker.remove(&first);
    s.save_all();
    drop(s);
    let mut s = home.open();
    assert!(s.share_said().is_none() && shares(&mut s).contains("theirs"));
    // Nothing is kept of builds that are gone altogether.
    let copy = s.tracker.build().id.clone();
    s.tracker.remove(&copy);
    s.save_all();
    drop(s);
    drop(home.open());
    assert!(!home.kept("exports.json").contains("own-"));
}

#[test]
fn a_listed_build_is_found_among_those_from_the_sites() {
    let home = Home::new();
    let url = "https://pobb.in/abcde";
    let found = Found { at: seconds(), items: vec![Item { url: url.into(), code: encode(&rich()), ..Default::default() }] };
    fs::write(home.own("popular.json"), serde_json::to_vec(&found).unwrap()).unwrap();
    let mut s = home.open();
    until(&mut s, |s| !s.builds.popular.busy);
    let listed = s.builds.popular.builds[0].clone();
    s.follow_build(listed);
    skip_one(&mut s);
    assert!(shares(&mut s).contains("theirs"));
}

#[test]
fn without_the_authors_export_it_says_what_is_missing() {
    let home = Home::new();
    let mut s = home.open();
    skip_one(&mut s);
    assert!(shares(&mut s).contains("PathOfBuilding2"));
    let sample = s.share_said().unwrap().to_owned();
    // A build that was added before the app kept exports, from a site that does not answer now.
    let b = Build { id: "own-1".into(), url: Some("https://pobb.in/abcde".into()), guide: None, ..Build::sample() };
    s.follow_build(b);
    assert!(s.share_said().is_none(), "that was about another build");
    skip_one(&mut s);
    shares(&mut s);
    assert!(s.share_said().unwrap().contains("not at hand") && s.share_said().unwrap() != sample);
}
