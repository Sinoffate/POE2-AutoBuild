//! Patch notes: what each version of this app changed, and what Grinding Gear Games has posted about the game.
//!
//! Of the game's posts only the title, the date and the link are kept. The terms of Grinding Gear Games' website do not
//! allow copying its text or reading the site with a program, so neither happens here.

use crate::update::version;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::sync::LazyLock;

pub const RELEASES: &str = "https://api.github.com/repos/Sinoffate/POE2-AutoBuild/releases?per_page=100";
/// Steam's news service for apps. The feed holds the developer's own posts, without the articles by other sites, and
/// `maxlength` leaves out their text.
pub const NEWS: &str = "https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/?appid=2694490&count=100&maxlength=1&feeds=steam_community_announcements";
const FEED: &str = "steam_community_announcements";
/// Every post on Steam, for one whose own link cannot be used.
pub const ALL_NEWS: &str = "https://store.steampowered.com/news/app/2694490";
/// The official patch notes, for the browser only.
pub const FORUM: &str = "https://www.pathofexile.com/forum/view-forum/2212";

/// A version of this app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    /// When it came out, as GitHub writes it, such as 2026-12-23T07:39:45Z.
    pub date: String,
    pub changes: Vec<String>,
}

/// A post by Grinding Gear Games.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Post {
    pub title: String,
    pub url: String,
    /// In seconds since 1970.
    pub at: i64,
    /// It holds the notes of a patch.
    pub patch: bool,
}

/// Reads GitHub's list of releases, newest version first.
pub fn releases(json: &str) -> Result<Vec<Release>, String> {
    #[derive(Deserialize)]
    struct Raw {
        tag_name: String,
        published_at: Option<String>,
        body: Option<String>,
        #[serde(default)]
        draft: bool,
        #[serde(default)]
        prerelease: bool,
    }
    let raw: Vec<Raw> = serde_json::from_str(json).map_err(|_| "GitHub sent something unexpected.")?;
    let mut list: Vec<_> = raw
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease && version(&r.tag_name).is_some())
        .map(|r| Release {
            version: r.tag_name.trim_start_matches('v').to_owned(),
            date: r.published_at.unwrap_or_default(),
            changes: r.body.iter().flat_map(|b| b.lines()).map(change).filter(|c| !c.is_empty()).collect(),
        })
        .collect();
    list.sort_by_key(|r| Reverse(version(&r.version)));
    if list.is_empty() { Err("GitHub lists no versions yet.".into()) } else { Ok(list) }
}
/// A line of the notes without its bullet, and without the pull request and version at its end.
fn change(line: &str) -> String {
    static END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\s*\((#\d+|v?\d+\.\d+\.\d+)\))+\s*$").unwrap());
    END.replace(line.trim().trim_start_matches(['-', '*', '#']).trim(), "").into_owned()
}

/// Reads Steam's answer, newest post first.
pub fn news(json: &str) -> Result<Vec<Post>, String> {
    #[derive(Deserialize)]
    struct Raw {
        title: String,
        url: String,
        date: i64,
        feedname: String,
        #[serde(default)]
        tags: Vec<String>,
    }
    #[derive(Deserialize)]
    struct App {
        newsitems: Vec<Raw>,
    }
    #[derive(Deserialize)]
    struct Answer {
        appnews: App,
    }
    let raw: Answer = serde_json::from_str(json).map_err(|_| "Steam sent something unexpected.")?;
    let mut list: Vec<_> = raw
        .appnews
        .newsitems
        .into_iter()
        .filter(|n| n.feedname == FEED)
        .map(|n| {
            let title = n.title.split_whitespace().collect::<Vec<_>>().join(" ");
            let small = title.to_lowercase();
            // The post for a large patch has no tag, and one that only announces a patch can have "patch notes" in its title.
            let named = (small.contains("patch notes") || small.starts_with("content update")) && !small.contains("preview");
            let patch = named || n.tags.iter().any(|t| t == "patchnotes");
            Post { title, url: if official(&n.url) { n.url } else { ALL_NEWS.into() }, at: n.date, patch }
        })
        .filter(|p| !p.title.is_empty())
        .collect();
    list.sort_by_key(|p| Reverse(p.at));
    if list.is_empty() { Err("Steam sent no news.".into()) } else { Ok(list) }
}
/// Whether a link goes to Steam. Its news links start on the first of these.
fn official(url: &str) -> bool {
    ["https://steamstore-a.akamaihd.net/", "https://store.steampowered.com/", "https://steamcommunity.com/"].iter().any(|s| url.starts_with(s))
}
