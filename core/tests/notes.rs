//! Checks how patch notes are read, with made-up answers in the form GitHub and Steam send.

use autobuild_core::notes::{ALL_NEWS, NEWS, news, releases};

#[test]
fn releases_are_sorted_by_version_and_read_as_plain_lines() {
    let json = r##"[
        {"tag_name":"v0.9.0","published_at":"2027-01-02T00:00:00Z","body":"- One (#7)\r\n* Two (0.9.0) (#8)\r\n\r\n## Three (or so)\n"},
        {"tag_name":"v0.10.0","published_at":"2027-01-01T00:00:00Z","body":null},
        {"tag_name":"v0.11.0","published_at":null,"body":"- Not out yet","draft":true},
        {"tag_name":"v0.12.0","published_at":"2027-01-03T00:00:00Z","body":"- For testers","prerelease":true},
        {"tag_name":"nightly","published_at":"2027-01-03T00:00:00Z","body":"- Odd"}
    ]"##;
    let r = releases(json).unwrap();
    assert_eq!(r.iter().map(|r| r.version.as_str()).collect::<Vec<_>>(), ["0.10.0", "0.9.0"]);
    assert_eq!(r[1].changes, ["One", "Two", "Three (or so)"]);
    assert!(r[0].changes.is_empty());
}

fn item(title: &str, url: &str, date: i64, feed: &str, tags: &str) -> String {
    format!(r#"{{"gid":"1","title":"{title}","url":"{url}","contents":"W...","date":{date},"feedname":"{feed}"{tags}}}"#)
}
fn answer(items: &[String]) -> String {
    format!(r#"{{"appnews":{{"appid":2694490,"newsitems":[{}],"count":9}}}}"#, items.join(","))
}
const FEED: &str = "steam_community_announcements";
const URL: &str = "https://steamstore-a.akamaihd.net/news/externalpost/steam_community_announcements/1";

#[test]
fn news_keeps_the_developers_posts_and_knows_patches() {
    let list = news(&answer(&[
        item("0.5.4 Patch Notes", URL, 10, FEED, r#","tags":["patchnotes"]"#),
        item("Hotfix 3", URL, 11, FEED, r#","tags":["patchnotes"]"#),
        item("Content Update 0.5.0", URL, 9, FEED, ""),
        item("0.5.4 Patch Notes Preview", URL, 30, FEED, ""),
        item(" ", URL, 31, FEED, ""),
        item("Ten best builds", "https://example.com/", 40, "PCGamesN", ""),
    ]))
    .unwrap();
    assert_eq!(list.iter().map(|p| (p.title.as_str(), p.patch)).collect::<Vec<_>>(), [("0.5.4 Patch Notes Preview", false), ("Hotfix 3", true), ("0.5.4 Patch Notes", true), ("Content Update 0.5.0", true)]);
    assert!(list.iter().all(|p| p.url == URL));
}

#[test]
fn a_link_that_leaves_steam_is_not_opened() {
    for url in ["http://steamcommunity.com/x", "https://steamcommunity.com.example.com/", "file:///etc/passwd", "javascript:alert(1)"] {
        assert_eq!(news(&answer(&[item("Post", url, 1, FEED, "")])).unwrap()[0].url, ALL_NEWS, "{url}");
    }
}

/// The page keeps its saved list when reading fails, so an empty answer must not count as a list.
#[test]
fn an_empty_or_odd_answer_is_a_failure() {
    for json in ["[]", "{}", "<html>", r#"{"message":"Not Found"}"#] {
        assert!(releases(json).is_err(), "{json}");
        assert!(news(json).is_err(), "{json}");
    }
    assert!(news(&answer(&[])).is_err());
}

/// All that Steam's terms let the app keep.
#[test]
fn only_titles_dates_and_links_are_kept() {
    let json = r#"{"appnews":{"newsitems":[{"gid":"7","title":"Hotfix 3","url":"https://steamcommunity.com/x","author":"Someone","contents":"The full text","date":5,"feedname":"steam_community_announcements","tags":["patchnotes"]}]}}"#;
    let kept = serde_json::to_value(news(json).unwrap()).unwrap();
    let post = kept[0].as_object().unwrap();
    assert_eq!(post.keys().map(String::as_str).collect::<Vec<_>>(), ["at", "patch", "title", "url"]);
    assert!(!kept.to_string().contains("full text"));
    assert!(NEWS.contains("maxlength=1&"), "the text is not even asked for");
}
