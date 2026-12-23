//! Writes the followed build for the game's own Build Planner.
//!
//! The game reads `.build` files from a folder it provides for this. The format is documented at
//! <https://web.poecdn.com/developer/docs/game> (version 1, experimental).

use crate::build::{Build, Set};
use crate::data::{GameData, GemKind};
use crate::follow::wine_documents;
use crate::pob::Item;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::{fs, io};

/// The one file this app writes there.
pub const FILE: &str = "POE2 AutoBuild.build";
/// Every file from this app says so, and only those are ever replaced or removed.
const MARK: &str = "Written by POE2 AutoBuild.";
/// The game's folder for its own files, inside `Documents`.
const GAME: &str = "My Games/Path of Exile 2";

#[derive(Serialize)]
struct Plan {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<String>,
    description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    ascendancy: Option<String>,
    passives: Vec<Entry>,
    skills: Vec<Entry>,
    inventory_slots: Vec<Slot>,
}
#[derive(Serialize)]
struct Entry {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    level_interval: Option<[u8; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    weapon_set: Option<u8>,
    #[serde(skip_serializing_if = "String::is_empty")]
    additional_text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    support_skills: Vec<Entry>,
}
#[derive(Serialize)]
struct Slot {
    inventory_id: &'static str,
    additional_text: String,
}

/// The build as the text of a `.build` file.
pub fn plan(b: &Build, data: &GameData) -> String {
    let mut route: Vec<_> = b.route.iter().collect();
    route.sort_by_key(|(i, (_, level))| (*level, **i));
    let mut passives: Vec<Entry> = route
        .into_iter()
        .filter_map(|(i, (set, level))| {
            let (weapon_set, only) = match set {
                Set::Shared => (None, String::new()),
                Set::One => (Some(1), " Use a weapon set 1 point.".into()),
                Set::Two => (Some(2), " Use a weapon set 2 point.".into()),
            };
            let attribute = b.attributes.get(i).map(|a| format!(" Choose {a}.")).unwrap_or_default();
            Some(entry(&data.node(*i)?.key, Some(*level), weapon_set, &format!("Take it at level {level}.{only}{attribute}")))
        })
        .collect();
    passives.extend(ascendancy_path(b, data).iter().enumerate().filter_map(|(k, i)| Some(entry(&data.ascendancy_node(*i)?.key, None, None, &format!("Step {} in your ascendancy.", k + 1)))));
    let skills = b.open_gems().iter().filter_map(|g| {
        let gem = data.gem(&g.skill).filter(|x| x.tier > 0 && !x.meta && x.kind != GemKind::Support)?;
        let from = data.skill_level(&g.skill);
        let mut e = entry(gem.item.as_deref()?, Some(from), None, &g.note);
        e.support_skills = g.supports.iter().flat_map(|s| supports(s, from, data)).collect();
        Some(e)
    });
    let mut worn = HashSet::new();
    let inventory_slots = b.open_items().iter().filter_map(|i| Some(Slot { inventory_id: slot(&i.slot).filter(|s| worn.insert(*s))?, additional_text: plain(&gear(i)) }));
    let plan = Plan {
        name: plain(&b.name),
        author: b.author().map(plain),
        description: plain(&format!("{MARK} {}", b.url.as_deref().unwrap_or_default())),
        ascendancy: data.ascendancy_id(&b.ascendancy).map(Into::into),
        passives,
        skills: skills.collect(),
        inventory_slots: inventory_slots.collect(),
    };
    serde_json::to_string_pretty(&plan).expect("a plan is always valid")
}

/// Skills in the build that the game's planner cannot show.
pub fn left_out<'a>(b: &'a Build, data: &GameData) -> Vec<&'a str> {
    b.open_gems().iter().map(|g| g.skill.as_str()).filter(|s| data.gem(s).is_some_and(|g| g.tier > 0 && g.meta)).collect()
}

fn entry(id: &str, from: Option<u8>, weapon_set: Option<u8>, text: &str) -> Entry {
    Entry { id: id.into(), level_interval: from.map(|l| [l, 100]), weapon_set, additional_text: plain(text), support_skills: vec![] }
}

/// The game reads `<b>{text}` as formatting, so a guide's own brackets are taken out. Shared builds can hold anything,
/// so control characters go too, and the length has a limit.
fn plain(text: &str) -> String {
    text.chars().filter(|c| !matches!(c, '<' | '>' | '{' | '}') && (*c == '\n' || !c.is_control())).take(MAX_TEXT).collect::<String>().trim().to_owned()
}
const MAX_TEXT: usize = 2000;

/// Every version of a support, each from the level it drops at until the next one does.
fn supports(name: &str, from: u8, data: &GameData) -> Vec<Entry> {
    let v = data.versions(name);
    (0..v.len())
        .filter_map(|k| {
            let first = v[k].area.max(from);
            let last = v.get(k + 1).map_or(100, |next| next.area.saturating_sub(1));
            let mut e = entry(data.gem(&v[k].name)?.item.as_deref()?, Some(first), None, "");
            e.level_interval = Some([first, last]);
            (first <= last).then_some(e)
        })
        .collect()
}

/// The build's ascendancy nodes in the order to take them, with the small ones on the way.
fn ascendancy_path(b: &Build, data: &GameData) -> Vec<u32> {
    let Some(start) = data.ascendancy_start(&b.ascendancy) else { return vec![] };
    let mut out = vec![start];
    for n in &b.ascendancy_nodes {
        // The shortest way from any node that is already taken.
        let mut came: HashMap<u32, Option<u32>> = out.iter().map(|i| (*i, None)).collect();
        let mut queue: VecDeque<u32> = out.iter().copied().collect();
        while let Some(i) = queue.pop_front() {
            for j in data.ascendancy_links(i) {
                came.entry(*j).or_insert_with(|| {
                    queue.push_back(*j);
                    Some(i)
                });
            }
        }
        let (mut leg, mut at) = (vec![], Some(*n));
        while let Some(i) = at.filter(|i| !out.contains(i)) {
            leg.push(i);
            at = came.get(&i).copied().flatten();
        }
        out.extend(leg.into_iter().rev());
    }
    out.split_off(1)
}

/// The game's name for a slot. Only the names in its documentation, so the second weapon has none.
fn slot(name: &str) -> Option<&'static str> {
    Some(match name {
        "Weapon 1" => "Weapon1",
        "Helmet" => "Helm1",
        "Body Armour" => "BodyArmour1",
        "Gloves" => "Gloves1",
        "Boots" => "Boots1",
        "Belt" => "Belt1",
        "Amulet" => "Amulet1",
        "Ring 1" => "Ring1",
        "Ring 2" => "Ring2",
        _ => return None,
    })
}
fn gear(i: &Item) -> String {
    let what = if i.base.is_empty() || i.base == i.name { i.name.clone() } else { format!("{}: {}", i.name, i.base) };
    [what].into_iter().chain(i.mods.iter().cloned()).chain([i.why.clone()]).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

/// The game's own folder for build files, for the copy of the game that was used last.
/// `log` is the log file being followed, which on Linux tells which Steam library the game is in.
pub fn folder(documents: &[PathBuf], log: Option<&Path>) -> Option<PathBuf> {
    let mut all = documents.to_vec();
    // On Linux each copy has its own `Documents`, under a number that is not the same on every computer.
    if let Some(steam) = log.and_then(|l| l.ancestors().find(|a| a.file_name().is_some_and(|n| n == "steamapps"))) {
        let copies = fs::read_dir(steam.join("compatdata")).into_iter().flatten().flatten();
        all.extend(copies.map(|c| c.path().join("pfx/drive_c/users/steamuser/Documents")));
    }
    // The same without Steam, for a log the person chose themselves.
    if let Some(drive) = log.and_then(|l| l.ancestors().find(|a| a.file_name().is_some_and(|n| n == "drive_c"))) {
        all.extend(wine_documents(drive));
    }
    all.into_iter().map(|d| d.join(GAME)).filter(|d| d.is_dir()).max_by_key(|d| fs::metadata(d).and_then(|m| m.modified()).ok()).map(|d| d.join("BuildPlanner"))
}

/// The folder for build files that goes with one the person chose: that folder itself, the game's own, or one it is in.
/// Nothing else is accepted, so that no file ends up where the game is installed or where it never looks.
pub fn chosen(d: &Path) -> Option<PathBuf> {
    let up = d.parent().filter(|_| d.ends_with("BuildPlanner"));
    let all = [up.map(Path::to_owned), Some(d.to_owned()), Some(d.join("Path of Exile 2")), Some(d.join(GAME))];
    all.into_iter().flatten().find(|g| g.ends_with(GAME) && g.is_dir()).map(|g| g.join("BuildPlanner"))
}

/// Whether the file is absent or was written by this app.
fn ours(file: &Path) -> io::Result<()> {
    #[derive(Deserialize)]
    struct Old {
        #[serde(default)]
        description: String,
    }
    match fs::read(file) {
        Ok(b) if serde_json::from_slice::<Old>(&b).is_ok_and(|o| o.description.starts_with(MARK)) => Ok(()),
        Ok(_) => Err(io::Error::other(format!("{} was not written by this app, so it was left alone", file.display()))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}
/// Puts the build in the folder, in place of the one this app put there before.
pub fn write(folder: &Path, plan: &str) -> io::Result<()> {
    let file = folder.join(FILE);
    ours(&file)?;
    fs::create_dir_all(folder)?;
    replace(&file, plan)
}
/// Writes a file in one of the game's folders. The game can read it at any time, so it must never see half of one.
pub(crate) fn replace(file: &Path, text: &str) -> io::Result<()> {
    let part = file.with_extension("part");
    let done = fs::write(&part, text).and_then(|()| fs::rename(&part, file));
    if done.is_err() {
        let _ = fs::remove_file(&part);
    }
    done
}
pub fn remove(folder: &Path) -> io::Result<()> {
    let file = folder.join(FILE);
    ours(&file)?;
    match fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
