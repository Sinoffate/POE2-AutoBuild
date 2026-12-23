//! Loads shared Path of Building exports from the sites that host them.
//! Only these sites, and only ids made of plain characters, ever become a request.

use crate::build::Build;
use crate::data::GameData;
use crate::pob::{self, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::thread;
use std::time::Duration;

struct Site {
    name: &'static str,
    link: Regex,
    /// Where the export is, with `{}` for the id.
    raw: &'static str,
    /// Whether links to it are also picked up from directory pages.
    listed: bool,
}
static SITES: LazyLock<Vec<Site>> = LazyLock::new(|| {
    [
        ("pobb.in", r"https://pobb\.in/((?:u/[\w-]+/)?[\w-]{5,})", "https://pobb.in/{}/raw", true),
        ("pob.codes", r"https://pob\.codes/b/([\w-]+)", "https://api.pob.codes/{}/raw", true),
        ("poe2db", r"https://poe2db\.tw/(?:\w\w/)?pob/([\w-]+)", "https://poe2db.tw/pob/{}/raw", false),
    ]
    .map(|(name, link, raw, listed)| Site { name, link: Regex::new(&format!("(?-u:{link})")).unwrap(), raw, listed })
    .into()
});

/// Most builds kept from the sites, so the first load stays small.
const MAX_BUILDS: usize = 72;
pub const MAX_CODE: u64 = 1 << 20;
pub const MAX_PAGE: u64 = 8 << 20;
/// Few enough at once to be gentle on the sites.
const AT_ONCE: usize = 3;

const RETRY: Duration = Duration::from_millis(1200);

/// Gets a web page as text, up to a size.
pub trait Get: Fn(&str, u64) -> Result<String> + Sync {}
impl<T: Fn(&str, u64) -> Result<String> + Sync> Get for T {}

#[derive(Debug, PartialEq)]
pub struct Link {
    /// The link without anything after the id.
    pub url: String,
    pub site: &'static str,
    raw: String,
}
/// Recognises a link to a shared build.
pub fn resolve(url: &str) -> Option<Link> {
    let url = url.trim();
    SITES.iter().find_map(|s| {
        let c = s.link.captures(url).filter(|c| c.get(0).unwrap().start() == 0)?;
        let end = c.get(0)?.end();
        (end == url.len() || url[end..].starts_with(['/', '?', '#'])).then(|| Link { url: url[..end].into(), site: s.name, raw: s.raw.replace("{}", &c[1]) })
    })
}
/// Build links anywhere in a page, whatever its layout, in the order they appear.
fn links_in(page: &str) -> Vec<String> {
    let page = page.replace("\\u002F", "/").replace("\\u002f", "/").replace("\\/", "/").replace("&#x2F;", "/");
    let mut hits: Vec<_> = SITES.iter().filter(|s| s.listed).flat_map(|s| s.link.find_iter(&page).map(|m| (m.start(), m.as_str().to_owned()))).collect();
    hits.sort();
    let mut seen = HashSet::new();
    hits.into_iter().map(|h| h.1).filter(|u| seen.insert(u.clone())).collect()
}

/// Loads the export code behind one link.
pub fn code(url: &str, get: &impl Get) -> Result<String> {
    let link = resolve(url).ok_or_else(|| {
        let site = url.trim().trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or("").trim_start_matches("www.").to_owned();
        match site.as_str() {
            "poe.ninja" | "maxroll.gg" => format!("{site} does not allow other apps to load builds from it. Open the link, copy the Path of Building export code, and paste that."),
            _ => "That site is not supported. Open the guide, copy its Path of Building export code, and paste that.".into(),
        }
    })?;
    let t = get(&link.raw, MAX_CODE)?.trim().to_owned();
    if t.len() < 100 || !t.bytes().all(|b| b.is_ascii_alphanumeric() || b.is_ascii_whitespace() || b"+/=-_".contains(&b)) {
        return Err(format!("{} did not return a build.", link.site));
    }
    Ok(t)
}

#[derive(Clone, Debug, Deserialize)]
pub struct Directory {
    pub name: String,
    pub url: String,
}
/// Where to look for builds.
#[derive(Clone, Debug, Deserialize)]
pub struct Sources {
    pub directories: Vec<Directory>,
    pub builds: Vec<String>,
}
impl Default for Sources {
    fn default() -> Self {
        serde_json::from_str(include_str!("../../builds/sources.json")).expect("build sources")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Item {
    pub url: String,
    /// The directory that listed it, if any.
    pub source: String,
    pub code: String,
}
/// What was loaded last time, kept on disk for the next start.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Found {
    /// Seconds since 1970.
    pub at: u64,
    pub items: Vec<Item>,
}

/// Runs `job` for every index below `n`, a few at a time.
fn each<T: Send>(n: usize, job: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let (next, out) = (AtomicUsize::new(0), Mutex::new(vec![]));
    thread::scope(|s| {
        for _ in 0..AT_ONCE.min(n) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= n {
                        break;
                    }
                    let x = job(i);
                    out.lock().unwrap().push((i, x));
                }
            });
        }
    });
    let mut out = out.into_inner().unwrap();
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

/// Looks for builds again. Gives the new list, or `None` when no site could be reached, and what went wrong.
pub fn refresh(from: &Sources, old: &Found, now: u64, get: &impl Get) -> (Option<Found>, Vec<String>) {
    let mut wrong: Vec<String> = vec![];
    let pages = each(from.directories.len(), |i| get(&from.directories[i].url, MAX_PAGE).map(|p| links_in(&p)));
    let mut lists = vec![];
    for (d, p) in from.directories.iter().zip(pages) {
        match p {
            Ok(l) => lists.push((d.name.as_str(), l)),
            Err(e) => {
                let e = format!("{}: {e}", d.name);
                if !wrong.contains(&e) {
                    wrong.push(e);
                }
            }
        }
    }
    let mut reached = !lists.is_empty();
    if reached && !lists.iter().any(|l| !l.1.is_empty()) {
        wrong.push("The build sites listed no builds.".into());
    }
    // One from each page in turn, so every class gets its share.
    let mut want: Vec<(String, &str)> = from.builds.iter().filter_map(|b| Some((resolve(b)?.url, ""))).collect();
    let most = lists.iter().map(|l| l.1.len()).max().unwrap_or(0);
    want.extend((0..most).flat_map(|k| lists.iter().filter_map(move |(n, l)| Some((l.get(k)?.clone(), *n)))));
    let mut seen = HashSet::new();
    want.retain(|w| seen.insert(w.0.clone()));
    want.truncate(MAX_BUILDS);

    // A shared export never changes, so one that was loaded before is not asked for again.
    let have: HashMap<&str, &Item> = old.items.iter().map(|i| (i.url.as_str(), i)).collect();
    let got = each(want.len(), |i| {
        let (url, source) = &want[i];
        let load = || {
            code(url, get).or_else(|_| {
                thread::sleep(RETRY); // a busy site often answers the second time
                code(url, get)
            })
        };
        let code = have.get(url.as_str()).map_or_else(|| load().map(|c| (c, true)), |x| Ok((x.code.clone(), false)));
        code.map(|(code, fresh)| (Item { url: url.clone(), source: (*source).into(), code }, fresh))
    });
    let failed = got.iter().filter(|g| g.is_err()).count();
    if failed > 0 {
        wrong.push(format!("{failed} of {} builds could not be loaded.", want.len()));
    }
    let got: Vec<_> = got.into_iter().flatten().collect();
    reached |= got.iter().any(|g| g.1);
    if !reached {
        return (None, wrong);
    }
    let mut items: Vec<Item> = got.into_iter().map(|g| g.0).collect();
    let urls: HashSet<String> = items.iter().map(|i| i.url.clone()).collect();
    items.extend(old.items.iter().filter(|i| !urls.contains(&i.url)).cloned());
    items.truncate(MAX_BUILDS);
    (Some(Found { at: now, items }), wrong)
}

/// Turns what was found into builds, and counts the ones that are for another patch or game.
pub fn builds(found: &Found, data: &GameData) -> (Vec<Build>, usize) {
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut out = vec![];
    for i in &found.items {
        let made = pob::to_xml(&i.code).and_then(|x| pob::read_export(&x)).and_then(|e| Build::from_export(e, data));
        let Ok(mut b) = made else { continue };
        if b.gems.is_empty() {
            b.name = format!("{} tree, no gems listed", b.title());
        }
        let n = names.entry(b.name.clone()).or_default();
        *n += 1;
        if *n > 1 {
            b.name = format!("{} {n}", b.name);
        }
        b.id = i.url.clone();
        b.url = Some(i.url.clone());
        out.push(b);
    }
    let skipped = found.items.len() - out.len();
    (out, skipped)
}
