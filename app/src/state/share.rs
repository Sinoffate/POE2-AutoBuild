//! The player's own copy of a build as a Path of Building code on the clipboard, and what the authors of added builds shared,
//! so that the code has all of that too. It is in a file of its own, because an older version of the app would drop it.

use super::files::load_apart;
use super::{Msg, State};
use crate::net;
use autobuild_core::build::Build;
use autobuild_core::pob;
use autobuild_core::share::{Shared, share};
use autobuild_core::sources::{self, Found};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

pub struct Sharing {
    file: PathBuf,
    /// The codes that builds were added from, by the id of the build.
    exports: HashMap<String, String>,
    pub busy: bool,
    /// How it went, and for which build.
    said: Option<(String, String)>,
}
impl Sharing {
    pub(super) fn open(dir: &Path) -> Self {
        let (file, exports) = load_apart(dir, "exports");
        Sharing { file, exports, busy: false, said: None }
    }
}

impl State {
    /// Keeps the XML that a build was added from.
    pub(super) fn keep_export(&mut self, id: &str, xml: &str) {
        self.sharing.exports.insert(id.to_owned(), pob::encode(xml));
        self.save_exports();
    }
    fn save_exports(&self) {
        if !self.replaced {
            self.files.writer.save(&self.sharing.file, &self.sharing.exports);
        }
    }
    /// Forgets the exports of builds that are gone, unless there is still a copy of one.
    pub(super) fn tidy_exports(&mut self) {
        let saved = &self.tracker.saved;
        let copied = saved.copies.values().filter_map(|c| c.original());
        let used: HashSet<&str> = saved.builds.iter().chain(copied).map(|b| b.id.as_str()).collect();
        let before = self.sharing.exports.len();
        self.sharing.exports.retain(|id, _| used.contains(id.as_str()));
        if self.sharing.exports.len() < before {
            self.save_exports();
        }
    }
    /// Reads the jewels of builds that were added before the app did that, from what their authors shared.
    pub(super) fn read_jewels(&mut self) {
        for id in self.tracker.without_jewels() {
            let xml = self.sharing.exports.get(&id).and_then(|c| pob::to_xml(c).ok());
            let build = xml.and_then(|x| Build::from_export(pob::read_export(&x).ok()?, self.tracker.data).ok());
            if let Some(j) = build.and_then(|b| b.jewels) {
                self.tracker.add_jewels(&id, j);
                self.touch();
            }
        }
    }
    /// Copies the player's own copy of the followed build. The author's export can still have to come from its site first.
    pub fn share_copy(&mut self) {
        let Some(own) = self.tracker.own_copy().filter(|c| !c.changes.is_empty() && !self.sharing.busy).cloned() else { return };
        let (copy, data, post) = (self.tracker.build().clone(), self.tracker.data, self.post.clone());
        let kept = own.original().and_then(|b| self.sharing.exports.get(&b.id)).cloned();
        let popular = self.files.state.with_file_name("popular.json");
        (self.sharing.busy, self.sharing.said) = (true, None);
        thread::spawn(move || {
            let listed = |url: &str| {
                let found: Found = serde_json::from_slice(&fs::read(&popular).ok()?).ok()?;
                found.items.into_iter().find(|i| i.url == url).map(|i| i.code)
            };
            let url = own.original().and_then(|b| b.url.as_deref());
            let code = kept.or_else(|| listed(url?)).or_else(|| sources::code(url?, &net::get).ok());
            let xml = code.and_then(|c| pob::to_xml(&c).ok());
            let shared = share(&copy, &own, xml.as_deref(), data);
            post.send(Msg::Shared(copy.id, shared));
        });
    }
    pub(super) fn shared(&mut self, id: String, s: Shared) {
        self.sharing.busy = false;
        self.post.ctx.copy_text(s.code);
        let sample = self.tracker.saved.copies.get(&id).is_some_and(|c| c.original().is_none());
        let said = match (s.whole, sample) {
            (true, _) => "Copied.",
            (_, true) => "Copied. This build has no exact items, so the gear to look for is in the notes.",
            _ => "Copied. What its author shared was not at hand, so gem levels, item quality and settings are not in it.",
        };
        self.sharing.said = Some((id, said.into()));
    }
    /// How copying the followed build went.
    pub fn share_said(&self) -> Option<&str> {
        self.sharing.said.as_ref().filter(|(id, _)| *id == self.tracker.build().id).map(|s| s.1.as_str())
    }
}
