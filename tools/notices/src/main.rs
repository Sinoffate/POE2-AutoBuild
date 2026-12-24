//! Writes the licence notices of every library and font in the app, for the download. Or of every library in the party server.
//!
//!     cargo run -p notices -- <target, such as x86_64-pc-windows-msvc> <file to write> [server]
//!
//! Stops when a library has a licence that is not in [`APPROVED`], or comes without a notice we can pass on.

use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::{env, fs};

const APP: &str = "poe2-autobuild";
const SERVER: &str = "poe2-autobuild-party";
/// Licences that let us pass the app on in any form, as long as the notice goes along. MPL-2.0 also asks us to say where
/// the source is, which the list of libraries does.
const APPROVED: &[&str] =
    &["0BSD", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0", "CC0-1.0", "CDLA-Permissive-2.0", "ISC", "MIT", "MIT-0", "MPL-2.0", "OFL-1.1", "Ubuntu-font-1.0", "Unicode-3.0", "Unlicense", "Zlib"];
/// Its copy of the Apache licence stands in for libraries that offer that licence but come without its text.
const APACHE_FROM: (&str, &str) = ("serde", "LICENSE-APACHE");

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    resolve: Resolve,
}
#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    version: String,
    license: Option<String>,
    #[serde(default)]
    authors: Vec<String>,
    repository: Option<String>,
    /// Nothing for the parts of this project.
    source: Option<String>,
    manifest_path: PathBuf,
}
#[derive(Deserialize)]
struct Resolve {
    nodes: Vec<Used>,
}
#[derive(Deserialize)]
struct Used {
    id: String,
    deps: Vec<Dep>,
}
#[derive(Deserialize)]
struct Dep {
    pkg: String,
    dep_kinds: Vec<Kind>,
}
#[derive(Deserialize)]
struct Kind {
    /// Nothing for a normal one. The others are only used to build or test.
    kind: Option<String>,
}

/// What is only used to build stays out of the app, except for the source code of C libraries, such as `luajit-src`.
fn ends_up_in_app(kind: &Kind, name: &str) -> bool {
    match kind.kind.as_deref() {
        None => true,
        Some("build") => name.ends_with("-src"),
        Some(_) => false,
    }
}

/// Every library that ends up in this program, by name.
fn inside<'a>(m: &'a Metadata, program: &str) -> Result<Vec<&'a Package>, String> {
    let packages: HashMap<&str, &Package> = m.packages.iter().map(|p| (p.id.as_str(), p)).collect();
    let used: HashMap<&str, &Used> = m.resolve.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let app = m.packages.iter().find(|p| p.name == program).ok_or("the program is missing")?;
    let (mut seen, mut next) = (BTreeSet::new(), vec![app.id.as_str()]);
    while let Some(id) = next.pop() {
        if seen.insert(id) {
            next.extend(used[id].deps.iter().filter(|d| d.dep_kinds.iter().any(|k| ends_up_in_app(k, &packages[d.pkg.as_str()].name))).map(|d| d.pkg.as_str()));
        }
    }
    let mut all: Vec<_> = seen.into_iter().map(|id| packages[id]).filter(|p| p.source.is_some()).collect();
    all.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    Ok(all)
}

/// Whether we may pass on something with this licence, such as `(MIT OR Apache-2.0) AND Unicode-3.0`.
fn allowed(licence: &str) -> bool {
    let spaced = licence.replace('/', " OR ").replace('(', " ( ").replace(')', " ) ");
    let words: Vec<&str> = spaced.split_whitespace().collect();
    let mut at = 0;
    any(&words, &mut at) == Some(true) && at == words.len()
}
fn any(words: &[&str], at: &mut usize) -> Option<bool> {
    let mut ok = every(words, at)?;
    while words.get(*at) == Some(&"OR") {
        *at += 1;
        ok |= every(words, at)?;
    }
    Some(ok)
}
fn every(words: &[&str], at: &mut usize) -> Option<bool> {
    let mut ok = one(words, at)?;
    while words.get(*at) == Some(&"AND") {
        *at += 1;
        ok &= one(words, at)?;
    }
    Some(ok)
}
fn one(words: &[&str], at: &mut usize) -> Option<bool> {
    let word = *words.get(*at)?;
    *at += 1;
    if word == "(" {
        let ok = any(words, at)?;
        let closed = words.get(*at) == Some(&")");
        *at += 1;
        return closed.then_some(ok);
    }
    if words.get(*at) == Some(&"WITH") {
        *at += 2; // an exception only ever gives more rights
    }
    Some(APPROVED.contains(&word))
}

/// Whether a file holds a licence or notice, going by its name. Fonts keep theirs in text files next to them.
fn is_notice(file: &Path) -> bool {
    let name = file.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let code = [".rs", ".c", ".h", ".py", ".toml", ".json", ".html"].iter().any(|e| name.ends_with(e));
    let named = ["license", "licence", "copying", "copyright", "notice", "unlicense"].iter().any(|n| name.contains(n));
    let font = name.ends_with(".txt") && file.parent().is_some_and(|d| d.ends_with("fonts"));
    (named && !code) || font
}
fn notices(folder: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    for f in fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))? {
        let f = f.map_err(|e| e.to_string())?;
        let kind = f.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            notices(&f.path(), out)?;
        } else if kind.is_file() && is_notice(&f.path()) {
            out.push(f.path());
        }
    }
    Ok(())
}
fn read(file: &Path) -> Result<String, String> {
    let b = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(String::from_utf8_lossy(&b).replace("\r\n", "\n").trim_matches('\n').to_owned())
}

/// The licence of another library from the same repository, such as `mlua` for `mlua-sys`.
fn from_sibling(p: &Package, all: &[&Package]) -> Result<Option<String>, String> {
    for other in all.iter().filter(|o| o.name != p.name && o.repository.is_some() && o.repository == p.repository && o.license == p.license) {
        let folder = other.manifest_path.parent().expect("a manifest is in a folder");
        let mut files = vec![];
        notices(folder, &mut files)?;
        files.sort();
        if let Some(f) = files.iter().find(|f| f.parent() == Some(folder)) {
            return read(f).map(Some);
        }
    }
    Ok(None)
}

/// The whole file: a list of everything, then each text once with what it belongs to.
fn collect(m: &Metadata, server: bool, font: String) -> Result<String, String> {
    let all = &inside(m, if server { SERVER } else { APP })?[..];
    let folder = |p: &Package| p.manifest_path.parent().expect("a manifest is in a folder").to_owned();
    let apache = m.packages.iter().find(|p| p.name == APACHE_FROM.0).ok_or("the Apache licence was not found")?;
    let apache = read(&folder(apache).join(APACHE_FROM.1))?;

    let mut list = String::new();
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::from([(apache.clone(), vec!["Rust standard library".into()])]);
    if !server {
        texts.insert(font, vec!["Inter (font)".into()]);
    }
    let mut wrong = vec![];
    for p in all {
        let name = format!("{} {}", p.name, p.version);
        let licence = p.license.as_deref().unwrap_or("no licence");
        if !allowed(licence) {
            wrong.push(format!("{name} has a licence that is not approved: {licence}"));
        }
        let by = if p.authors.is_empty() { String::new() } else { format!(", by {}", p.authors.join(", ")) };
        list += &format!("- {name}{by}. {licence}. {}\n", p.repository.as_deref().unwrap_or("https://crates.io"));
        let mut files = vec![];
        notices(&folder(p), &mut files)?;
        files.sort();
        let own = files.iter().any(|f| f.parent() == Some(&folder(p)));
        for f in files {
            texts.entry(read(&f)?).or_default().push(name.clone());
        }
        if !own {
            // The Boost licence asks for no notice in a program that is already built.
            if licence.contains("Apache-2.0") {
                texts.entry(apache.clone()).or_default().push(name);
            } else if let Some(text) = from_sibling(p, all)? {
                texts.entry(text).or_default().push(name);
            } else if licence != "BSL-1.0" {
                wrong.push(format!("{name} comes without its licence: {licence}"));
            }
        }
    }
    if !wrong.is_empty() {
        return Err(wrong.join("\n"));
    }
    let mut out = String::from(match server {
        true => "The party server of POE2 AutoBuild is made with the libraries below.",
        false => "POE2 AutoBuild is made with the libraries and fonts below. Path of Building's notice is in a file of its own.",
    });
    out += "\n\n- Rust standard library, by The Rust Project Developers. MIT OR Apache-2.0. https://github.com/rust-lang/rust\n";
    if !server {
        out += "- Inter (font), by The Inter Project Authors. OFL-1.1. https://github.com/rsms/inter\n";
    }
    out += &list;
    for (text, mut names) in texts {
        names.dedup();
        out += &format!("\n{}\n{}\n\n{text}\n", "=".repeat(80), names.join(", "));
    }
    Ok(out)
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let (target, file, server) = match &args[..] {
        [target, file] => (target, file, false),
        [target, file, program] if program == "server" => (target, file, true),
        _ => return Err("Give a target and the file to write.".into()),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("the tool is two folders down");
    let out = Command::new("cargo").current_dir(root).args(["metadata", "--locked", "--format-version=1", "--filter-platform", target]).output().map_err(|e| format!("cargo: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    let m: Metadata = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let text = collect(&m, server, read(&root.join("assets/Inter-LICENSE.txt"))?)?;
    fs::write(file, text).map_err(|e| format!("{file}: {e}"))
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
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
    fn only_approved_licences_pass() {
        for ok in ["MIT", "MIT/Apache-2.0", "GPL-3.0 OR MIT", "(MIT OR GPL-3.0) AND Unicode-3.0", "Apache-2.0 WITH LLVM-exception", "GPL-3.0 AND GPL-2.0 OR MIT"] {
            assert!(allowed(ok), "{ok}");
        }
        for bad in ["", "GPL-3.0", "MIT AND GPL-3.0", "(MIT OR ISC) AND AGPL-3.0", "(MIT", "MIT GPL-3.0", "MIT OR"] {
            assert!(!allowed(bad), "{bad}");
        }
    }

    #[test]
    fn source_code_of_c_libraries_counts() {
        let kind = |k: Option<&str>| Kind { kind: k.map(Into::into) };
        assert!(ends_up_in_app(&kind(None), "mlua") && ends_up_in_app(&kind(Some("build")), "luajit-src"));
        assert!(!ends_up_in_app(&kind(Some("build")), "cc") && !ends_up_in_app(&kind(Some("dev")), "luajit-src"));
    }

    #[test]
    fn finds_notices_by_name() {
        for yes in ["LICENSE", "LICENSE-MIT", "license.md", "COPYING", "fonts/OFL.txt"] {
            assert!(is_notice(Path::new(yes)), "{yes}");
        }
        for no in ["src/license.rs", "README.md", "notes/OFL.txt"] {
            assert!(!is_notice(Path::new(no)), "{no}");
        }
    }
}
