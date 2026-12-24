//! Rebuilds the game data in `core/data` from Path of Building.
//!
//!     cargo run -p game-data                  use the newest version of Path of Building
//!     cargo run -p game-data -- <commit>      use one version of it
//!     cargo run -p game-data -- --patch 1.0.1 <commit>   also say which patch it is for, when that has no tree of its own
//!     cargo run -p game-data -- --engine <version>  pack its calculations into `engine/pob.zip`, such as from v0.27.0
//!     cargo run -p game-data -- --check       only say what would change, and end with code 3 if anything would
//!
//! Needs `git`. `core/data/rewards.json` and `core/data/sample.json` are written by hand and stay as they are.

mod by_hand;
mod describe;
mod engine;
mod gems;
mod items;
mod lua;
mod market;
mod tips;
mod tree;

use lua::{Lua, Table};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::{env, fs};

const REPO: &str = "https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2";
const BRANCH: &str = "dev";

/// The parts of Path of Building we read.
pub struct Source(PathBuf);
impl Source {
    pub fn has(&self, file: &str) -> bool {
        self.0.join(file).exists()
    }
    pub fn text(&self, file: &str) -> Result<String, String> {
        fs::read_to_string(self.0.join(file)).map_err(|e| format!("{file}: {e}")).map(|t| t.replace("\r\n", "\n"))
    }
    pub fn lua(&self, file: &str) -> Result<Vec<(String, Table)>, String> {
        let entries = lua::entries(&self.text(file)?).map_err(|e| format!("{file}: {e}"))?;
        if entries.is_empty() { Err(format!("{file} has no entries we can read")) } else { Ok(entries) }
    }
    pub fn lua_list(&self, file: &str) -> Result<Vec<Lua>, String> {
        lua::list(&self.text(file)?).map_err(|e| format!("{file}: {e}"))
    }
    /// The Lua files in a folder.
    pub fn list(&self, folder: &str) -> Result<Vec<String>, String> {
        let files = fs::read_dir(self.0.join(folder)).map_err(|e| format!("{folder}: {e}"))?;
        let mut files: Vec<_> = files.filter_map(|f| f.ok()?.file_name().into_string().ok()).filter(|f| f.ends_with(".lua")).map(|f| format!("{folder}/{f}")).collect();
        files.sort();
        Ok(files)
    }

    fn git(&self, args: &[&str]) -> Result<String, String> {
        let out = Command::new("git").arg("-C").arg(&self.0).args(args).output().map_err(|e| format!("git: {e}"))?;
        if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned()) } else { Err(format!("git {}: {}", args[0], String::from_utf8_lossy(&out.stderr).trim())) }
    }

    /// Downloads one version, without its history and the parts we do not read.
    fn download(folder: PathBuf, commit: &str, parts: &[&str]) -> Result<Source, String> {
        fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let s = Source(folder);
        s.git(&["init", "--quiet"])?;
        s.git(&["config", "core.autocrlf", "false"])?;
        s.git(&[&["sparse-checkout", "set", "--no-cone"], parts].concat())?;
        s.git(&["fetch", "--quiet", "--depth=1", "--filter=blob:none", REPO, commit])?;
        // Git needs to know where to get the files that the filter left out.
        s.git(&["config", "remote.origin.url", REPO])?;
        s.git(&["config", "remote.origin.promisor", "true"])?;
        s.git(&["checkout", "--quiet", "--force", "FETCH_HEAD"])?;
        Ok(s)
    }

    /// The newest passive tree it has, such as `1_0`. Each patch with a new league has its own.
    fn patch(&self) -> Result<String, String> {
        let text = self.text("src/GameVersions.lua")?;
        let list = text.split_once("treeVersionList = {").and_then(|(_, t)| t.split_once('}')).ok_or("src/GameVersions.lua lists no trees")?.0;
        let last = list.split('"').rfind(|v| v.starts_with(|c: char| c.is_ascii_digit()));
        last.map(str::to_owned).ok_or_else(|| "src/GameVersions.lua lists no trees".into())
    }

    /// Path of Building's own notice, without those of the programs it comes with.
    fn licence(&self) -> Result<String, String> {
        let text = self.text("LICENSE.md")?;
        let notice = text.split("*****").map(|p| p.trim_matches('*').trim()).find(|p| p.starts_with("Copyright") && p.contains("Permission is hereby granted"));
        Ok(format!("The game data in this app comes from Path of Building (PoE2):\n{REPO}\n\n{}\n", notice.ok_or("LICENSE.md has changed")?))
    }
}

/// Every file we make, by its path in the repository.
fn build(source: &Source) -> Result<BTreeMap<&'static str, Vec<Section>>, String> {
    let essences = items::essences(source)?;
    let one = |rows| vec![Section { name: "", rows }];
    let items = [("bases", items::bases(source)?), ("mods", items::mods(source, &essences)?), ("essences", items::essence_rows(&essences)), ("runes", items::runes(source)?)];
    Ok(BTreeMap::from([
        ("core/data/tree.json", one(tree::rows(&source.text(&format!("src/TreeData/{}/tree.json", source.patch()?))?)?)),
        ("core/data/gems.json", one(gems::rows(source)?)),
        ("core/data/items.json", items.into_iter().map(|(name, rows)| Section { name, rows }).collect()),
        ("core/data/market.json", market::sections(source)?),
        ("core/data/tips.json", tips::sections(source)?),
        ("core/data/refunds.json", one(refunds(source)?)),
        ("core/data/areas.json", one(items::areas(source)?)),
        ("core/tests/by-hand.json", by_hand::sections(source)?),
    ]))
}

/// The gold that one refund of a passive costs at each level.
fn refunds(source: &Source) -> Result<Vec<Value>, String> {
    let text = source.text("src/Data/Misc.lua")?;
    let list = text.split_once("data.goldRespecPrices = {").and_then(|(_, t)| t.split_once('}')).ok_or("src/Data/Misc.lua has no refund prices")?.0;
    let gold: Vec<u32> = list.split(',').map(str::trim).filter(|n| !n.is_empty()).map(|n| n.parse().map_err(|_| format!("{n} is not a refund price"))).collect::<Result<_, _>>()?;
    if gold.len() != 100 {
        return Err(format!("src/Data/Misc.lua has {} refund prices, not one for each of 100 levels", gold.len()));
    }
    Ok(gold.iter().enumerate().map(|(i, g)| json!({"n": format!("Refund at level {}", i + 1), "g": g})).collect())
}

/// A list in a data file. The name is empty when the file is only a list.
struct Section {
    name: &'static str,
    rows: Vec<Value>,
}

/// One row on each line, so that a change is easy to read in a pull request.
fn write(sections: &[Section]) -> String {
    let list = |s: &Section| format!("[\n{}\n]", s.rows.iter().map(Value::to_string).collect::<Vec<_>>().join(",\n"));
    match sections {
        [s] if s.name.is_empty() => list(s) + "\n",
        _ => format!("{{\n{}\n}}\n", sections.iter().map(|s| format!("\"{}\": {}", s.name, list(s))).collect::<Vec<_>>().join(",\n")),
    }
}

/// What to call a row: the name of an item, the id of a modifier, or the two ends of a line on the tree.
fn name(row: &Value) -> String {
    if row["kind"] == "e" {
        return format!("line {}-{}", row["e"][0], row["e"][1]);
    }
    let text = |k: &str| row[k].as_str().unwrap_or_default();
    match row["id"].as_u64() {
        Some(id) => format!("{} ({id})", text("n")),
        // Only modifiers have an origin. Many of them share a name.
        None if row["o"].is_string() => text("k").into(),
        None if row["id"].is_string() => text("id").into(),
        None => text("n").into(),
    }
}

/// What differs from the file we have, in a few lines. Nothing when it is the same.
fn compare(file: &str, old: &str, new: &str) -> Option<String> {
    let rows = |text| -> HashSet<&str> { str::lines(text).map(|l| l.trim_end_matches(',')).filter(|l| l.starts_with("{\"")).collect() };
    let (old, new) = (rows(old), rows(new));
    let names = |rows: HashSet<&str>| -> BTreeSet<String> { rows.into_iter().filter_map(|l| Some(name(&serde_json::from_str(l).ok()?))).collect() };
    let (gone, come) = (names(&old - &new), names(&new - &old));
    let mut out = vec![];
    for (what, names) in [("New", &come - &gone), ("Changed", &come & &gone), ("Gone", &gone - &come)] {
        if !names.is_empty() {
            let some: Vec<&str> = names.iter().take(12).map(String::as_str).collect();
            let more = if names.len() > some.len() { format!(" and {} more", names.len() - some.len()) } else { String::new() };
            out.push(format!("  {what}: {}{more}", some.join("; ")));
        }
    }
    (!out.is_empty()).then(|| format!("{file}\n{}", out.join("\n")))
}

/// Whether Path of Building's `manifest.xml` is the one of this version, such as `v0.28.1`.
fn is_version(manifest: &str, version: &str) -> bool {
    version.strip_prefix('v').is_some_and(|v| manifest.contains(&format!("<Version number=\"{v}\"")))
}

fn run() -> Result<bool, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("the tool is two folders down");
    if let [flag, version] = &env::args().skip(1).collect::<Vec<_>>()[..]
        && flag == "--engine"
    {
        // Players use released versions, so the engine has to be one too. Otherwise its numbers differ from theirs.
        if !version.strip_prefix('v').is_some_and(|v| v.bytes().all(|b| b.is_ascii_digit() || b == b'.')) {
            return Err(format!("{version} is not a released version, such as v0.27.0."));
        }
        let folder = root.join("target/path-of-building-engine");
        let tag = format!("refs/tags/{version}");
        fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        // The tag can come later than the release, or not at all. Its own updater gives players what is on master.
        let tagged = !Source(folder.clone()).git(&["ls-remote", REPO, &tag])?.is_empty();
        let source = Source::download(folder, if tagged { &tag } else { "refs/heads/master" }, &engine::PARTS)?;
        if !tagged {
            if !is_version(&source.git(&["show", "FETCH_HEAD:manifest.xml"])?, version) {
                return Err(format!("{version} has no tag, and the master branch holds another version."));
            }
            println!("{version} has no tag, so this takes the master branch, which says it is {version}.");
        }
        // A released version can be moved to other code, so remember which code it was.
        let pin = format!("{version} {}\n", source.git(&["rev-parse", "FETCH_HEAD^{commit}"])?);
        let old = fs::read_to_string(root.join("engine/pob-version.txt")).unwrap_or_default();
        if old != pin && old.split_whitespace().next() == Some(version) && old.split_whitespace().nth(1).is_some() {
            return Err(format!("{version} is no longer the same code. It was {}, and is now {}", old.trim(), pin.trim()));
        }
        let n = engine::pack(&source, &root.join("engine/pob.zip"))?;
        fs::write(root.join("engine/pob-version.txt"), pin).map_err(|e| e.to_string())?;
        println!("Packed {n} files of Path of Building {version}.");
        return Ok(true);
    }
    let (mut check, mut commit) = (false, BRANCH.to_owned());
    let (mut args, mut named) = (env::args().skip(1), None);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--patch" => named = Some(args.next().filter(|p| p.split('.').all(|n| n.parse::<u8>().is_ok())).ok_or("Name the patch, such as --patch 1.0.1.")?),
            "--check" => check = true,
            c if !c.is_empty() && c.bytes().all(|b| b.is_ascii_hexdigit()) => commit = a,
            _ => return Err(format!("{a} is not a commit. Use --check, a commit, or nothing.")),
        }
    }
    let source = Source::download(root.join("target/path-of-building"), &commit, &["/LICENSE.md", "/src/GameVersions.lua", "/src/Data/", "/src/TreeData/*/tree.json"])?;
    let mut same = true;
    // First, because on the day of a patch the rest can fail for want of the new tree.
    let patch = source.patch()?.replace('_', ".");
    if named.as_deref().is_some_and(|n| by_hand::after_patch(n, &patch).is_some()) {
        return Err(format!("The newest tree is for patch {patch}, so the patch has to be that or a smaller one after it."));
    }
    let ours: Value = serde_json::from_str(&fs::read_to_string(root.join("core/data/source.json")).unwrap_or_default()).unwrap_or_default();
    if let Some(text) = by_hand::after_patch(ours["patch"].as_str().unwrap_or("an unknown one"), &patch) {
        same = false;
        println!("{text}");
    }
    let files = build(&source)?;

    for (file, sections) in &files {
        if let Some(d) = compare(file, &fs::read_to_string(root.join(file)).unwrap_or_default(), &write(sections)) {
            same = false;
            println!("{d}");
        }
    }
    if check {
        return Ok(same);
    }

    let write_to = |file: &str, text: String| fs::write(root.join(file), text).map_err(|e| format!("{file}: {e}"));
    for (file, sections) in &files {
        write_to(file, write(sections))?;
    }
    write_to("core/data/LICENSE-Path-of-Building.txt", source.licence()?)?;
    let log = source.git(&["log", "-1", "--format=%H %cs"])?;
    let (commit, date) = log.split_once(' ').ok_or("git gave no date")?;
    let had = ours["patch"].as_str().filter(|p| by_hand::after_patch(p, &patch).is_none());
    let mut about = json!({"patch": named.as_deref().or(had).unwrap_or(&patch), "commit": commit, "date": date});
    if let Some(missing) = ours["missing"].as_array().filter(|m| !m.is_empty()) {
        println!("Look whether these are still missing, and correct \"missing\" in core/data/source.json: {}", ours["missing"]);
        about["missing"] = missing.clone().into();
    }
    write_to("core/data/source.json", format!("{about}\n"))?;
    println!("The data is now from Path of Building {} of {date}{}", &commit[..8], if same { ", and is the same as before." } else { "." });
    Ok(true)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(3),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_version_of_a_manifest() {
        let manifest = "<PoBVersion>\n\t<Version number=\"0.28.1\" />\n";
        assert!(is_version(manifest, "v0.28.1"));
        assert!(!is_version(manifest, "v0.28.0") && !is_version(manifest, "v0.28") && !is_version(manifest, "0.28.1"));
    }

    #[test]
    fn says_what_changed() {
        let rows = |rows| write(&[Section { name: "", rows }]);
        let old = rows(vec![json!({"n": "Spark", "t": 1}), json!({"n": "Arc", "t": 1}), json!({"n": "Comet", "t": 1})]);
        let new = rows(vec![json!({"n": "Spark", "t": 1}), json!({"n": "Arc", "t": 3}), json!({"n": "Frost Wall", "t": 1})]);
        assert_eq!(compare("gems", &old, &new).unwrap(), "gems\n  New: Frost Wall\n  Changed: Arc\n  Gone: Comet");
        assert_eq!(compare("gems", &old, &old.replace('\n', "\r\n")), None);
    }
}
