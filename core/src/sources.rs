//! Loads shared Path of Building exports from the sites that host them.
//! Only these sites, and only ids made of plain characters, ever become a request.

use crate::build::{Build, Credit};
use crate::data::GameData;
use crate::newer::Posted;
use crate::pob::{self, Result};
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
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
/// Build links anywhere in a page, whatever its layout, in the order they appear, with what the page says about each, every time it is there.
fn links_in(page: &str, address: &str, now: u64) -> Vec<(String, Vec<Says>)> {
    let page = page.replace("\\u002F", "/").replace("\\u002f", "/").replace("\\/", "/").replace("&#x2F;", "/");
    let cards = cards(&page, address, now);
    let mut hits: Vec<_> = SITES.iter().filter(|s| s.listed).flat_map(|s| s.link.find_iter(&page).map(|m| (m.start(), m.as_str().to_owned()))).collect();
    hits.sort();
    let mut out: Vec<(String, Vec<Says>)> = vec![];
    let mut place: HashMap<String, usize> = HashMap::new();
    for (at, url) in hits {
        // Only the card that a link is in counts, never the one next to it.
        let says = cards.get(cards.partition_point(|c| c.0.end <= at)).filter(|c| c.0.contains(&at)).map(|c| c.1.clone());
        match place.get(&url) {
            Some(i) => out[*i].1.extend(says),
            None => {
                place.insert(url.clone(), out.len());
                out.push((url, Vec::from_iter(says)));
            }
        }
    }
    out
}
/// What a card on a page says about the builds in it.
#[derive(Clone, Default)]
struct Says {
    credit: Option<Credit>,
    posted: Option<Posted>,
}
/// Who made a build, from everyone that pages name for it. When they name different people, nobody is.
fn agreed(named: Vec<Credit>) -> Option<Credit> {
    let same = named.windows(2).all(|w| w[0].author == w[1].author);
    named.into_iter().next().filter(|_| same)
}

/// The cards on a PoE Builds page: which part of the page each one is, who it names as the author, and its age.
/// A page with another layout has none, and then its builds only lack those.
fn cards(page: &str, address: &str, now: u64) -> Vec<(Range<usize>, Says)> {
    static CARD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<div class="build-card[" ]"#).unwrap());
    static AGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"build-card-date-slot">([^<]{1,20})</span>\s*$"#).unwrap());
    static DIV: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<div\b|</div\b").unwrap());
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<a\s([^>]*)>([^<]*)</a>").unwrap());
    static HREF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\bhref="([^"]*)""#).unwrap());
    static CLASS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\bclass="([^"]*)""#).unwrap());
    let starts: Vec<usize> = CARD.find_iter(page).map(|m| m.start()).collect();
    let mut out = vec![];
    for (i, start) in starts.iter().enumerate() {
        let limit = starts.get(i + 1).copied().unwrap_or(page.len());
        // Up to where the card's own element closes. One that does not close is left out, because its end is not known.
        let mut depth = 0;
        let Some(end) = DIV.find_iter(&page[*start..limit]).find_map(|m| {
            depth += if m.as_str() == "<div" { 1 } else { -1 };
            (depth == 0).then_some(start + m.start())
        }) else {
            continue;
        };
        let links = |class: &str| -> Vec<(String, String)> {
            let found = LINK.captures_iter(&page[*start..end]).filter(|c| CLASS.captures(&c[1]).is_some_and(|k| k[1].split_whitespace().any(|x| x == class)));
            found.map(|c| (HREF.captures(&c[1]).map(|h| unescape(&h[1])).unwrap_or_default(), unescape(&c[2]))).collect()
        };
        let credit = match &links("build-card-tag--author")[..] {
            [(page, name)] => Credit::name(name).map(|author| {
                let site = address.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
                let guide = match &links("build-card-title")[..] {
                    [(url, _)] if expected(url) => Some(url.clone()),
                    _ => None,
                };
                Credit { author, page: AUTHOR.is_match(page).then(|| site + page), guide }
            }),
            _ => None,
        };
        // The age stands right in front of its card.
        let mut before = start.saturating_sub(120);
        while !page.is_char_boundary(before) {
            before += 1;
        }
        let posted = AGE.captures(&page[before..*start]).and_then(|c| Posted::ago(&c[1], now));
        out.push((*start..end, Says { credit, posted }));
    }
    out
}
/// An author's page on the site that lists builds, without the site.
static AUTHOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^/poe2/author/[A-Za-z0-9_-]{1,80}$").unwrap());
/// Whether a link is one that a listed build can have for its author: their page, or their guide.
pub fn known_page(url: &str) -> bool {
    expected(url) || url.strip_prefix("https://www.poebuilds.cc").is_some_and(|path| AUTHOR.is_match(path))
}
/// Whether this app lists the builds of a site with this name.
pub fn is_directory(name: &str) -> bool {
    static KNOWN: LazyLock<Sources> = LazyLock::new(Sources::default);
    KNOWN.directories.iter().any(|d| d.name == name)
}
/// Whether a link from a page is to a place where authors put their guides.
fn expected(url: &str) -> bool {
    const HOSTS: [&str; 6] = ["www.youtube.com", "youtube.com", "youtu.be", "www.twitch.tv", "mobalytics.gg", "maxroll.gg"];
    let Some((host, rest)) = url.strip_prefix("https://").and_then(|u| u.split_once('/')) else { return false };
    HOSTS.contains(&host) && url.len() < 300 && rest.bytes().all(|b| b.is_ascii_graphic() && !b"\"'<>\\".contains(&b))
}
/// The few codes that names and links on a page are written with.
fn unescape(text: &str) -> String {
    static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&(?:#(\d{1,7})|#[xX]([0-9a-fA-F]{1,6})|(amp|lt|gt|quot|apos));").unwrap());
    CODE.replace_all(text, |c: &Captures| {
        let number = c.get(1).and_then(|n| n.as_str().parse().ok()).or_else(|| u32::from_str_radix(c.get(2)?.as_str(), 16).ok());
        match (number.and_then(char::from_u32), c.get(3).map(|n| n.as_str())) {
            (Some(x), _) => x.to_string(),
            (_, Some("amp")) => "&".into(),
            (_, Some("lt")) => "<".into(),
            (_, Some("gt")) => ">".into(),
            (_, Some("quot")) => "\"".into(),
            (_, Some(_)) => "'".into(),
            _ => String::new(),
        }
    })
    .into_owned()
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
    /// Links to builds and authors' pages that are not to be shown, because the author asked for that.
    #[serde(default)]
    pub left_out: Vec<String>,
    /// The page of the author whose builds are loaded before others, because there are more than the app loads.
    #[serde(skip)]
    pub first: Option<String>,
}
impl Sources {
    /// Whether a build is not to be shown, because its author asked for that.
    fn unwanted(&self, url: &str, credit: &Option<Credit>) -> bool {
        self.left_out.iter().any(|x| x == url || credit.as_ref().and_then(|c| c.page.as_ref()) == Some(x))
    }
    /// Takes builds that are not to be shown out of a list saved by an earlier version.
    pub fn leave_out(&self, found: &mut Found) {
        found.items.retain(|i| !self.unwanted(&i.url, &i.credit));
    }
}
impl Default for Sources {
    fn default() -> Self {
        serde_json::from_str(include_str!("../../builds/sources.json")).expect("build sources")
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Item {
    pub url: String,
    /// The directory that listed it, if any.
    pub source: String,
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit: Option<Credit>,
    /// When its author shared it, as far as the directory tells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posted: Option<Posted>,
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
    let pages = each(from.directories.len(), |i| get(&from.directories[i].url, MAX_PAGE).map(|p| links_in(&p, &from.directories[i].url, now)));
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
    let mut want: Vec<(String, &str, Vec<Says>)> = from.builds.iter().filter_map(|b| Some((resolve(b)?.url, "", vec![]))).collect();
    let most = lists.iter().map(|l| l.1.len()).max().unwrap_or(0);
    want.extend((0..most).flat_map(|k| {
        lists.iter().filter_map(move |(n, l)| {
            let (url, says) = l.get(k)?.clone();
            Some((url, *n, says))
        })
    }));
    // The same build on two pages is one build.
    let mut said: HashMap<String, Vec<Says>> = HashMap::new();
    let mut seen = HashSet::new();
    want.retain_mut(|w| {
        said.entry(w.0.clone()).or_default().append(&mut w.2);
        seen.insert(w.0.clone())
    });
    let have: HashMap<&str, &Item> = old.items.iter().map(|i| (i.url.as_str(), i)).collect();
    let mut about = |url: &str| {
        let (old, all) = (have.get(url), said.remove(url).unwrap_or_default());
        let posted: Vec<Posted> = all.iter().filter_map(|s| s.posted).collect();
        let named: Vec<Credit> = all.into_iter().filter_map(|s| s.credit).collect();
        // A page that names no author or age any more does not take away what it said before.
        let credit = if named.is_empty() { old.and_then(|o| o.credit.clone()) } else { agreed(named) };
        let posted = if posted.is_empty() { old.and_then(|o| o.posted) } else { posted.first().copied().filter(|p| posted.iter().all(|x| x == p)) };
        Says { credit, posted }
    };
    let mut want: Vec<_> = want
        .into_iter()
        .map(|(url, source, _)| {
            let c = about(&url);
            (url, source, c)
        })
        .collect();
    want.retain(|w| !from.unwanted(&w.0, &w.2.credit));
    if from.first.is_some() {
        want.sort_by_key(|w| w.2.credit.as_ref().and_then(|c| c.page.as_ref()) != from.first.as_ref());
    }
    want.truncate(MAX_BUILDS);

    // A shared export never changes, so one that was loaded before is not asked for again.
    let got = each(want.len(), |i| {
        let (url, source, says) = &want[i];
        let load = || {
            code(url, get).or_else(|_| {
                thread::sleep(RETRY); // a busy site often answers the second time
                code(url, get)
            })
        };
        let code = have.get(url.as_str()).map_or_else(|| load().map(|c| (c, true)), |x| Ok((x.code.clone(), false)));
        code.map(|(code, fresh)| (Item { url: url.clone(), source: (*source).into(), code, credit: says.credit.clone(), posted: says.posted }, fresh))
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
    items.extend(old.items.iter().filter(|i| !urls.contains(&i.url) && !from.unwanted(&i.url, &i.credit)).cloned());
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
        (b.credit, b.found_on, b.posted) = (i.credit.clone(), i.source.clone(), i.posted);
        out.push(b);
    }
    let skipped = found.items.len() - out.len();
    (out, skipped)
}
