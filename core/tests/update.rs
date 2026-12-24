//! Checks how releases are read, with made-up answers from GitHub.

use autobuild_core::update::{intact, newer, unpack, version};
use std::io::Write;

fn release(tag: &str, url: &str, digest: &str) -> String {
    format!(
        r#"{{"tag_name":"{tag}","name":"x","assets":[{{"name":"other","url":"x","size":1}},{{"name":"poe2-autobuild-{tag}-app.zip","url":"{url}","size":5,"digest":{digest}}},{{"name":"poe2-autobuild-{tag}.sigstore.json","url":"{url}2","size":5}}]}}"#
    )
}
const URL: &str = "https://api.github.com/repos/a/b/releases/assets/1";
// SHA-256 of "hello"
const HASH: &str = r#""sha256:2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824""#;

#[test]
fn versions_compare_as_numbers() {
    assert!(version("v0.10.0") > version("0.9.12"));
    assert_eq!(version("1.2"), None);
    assert_eq!(version("1.2.3-beta"), None);
}

#[test]
fn only_newer_releases_are_offered() {
    let j = release("v0.10.0", URL, HASH);
    assert_eq!(newer(&j, "0.10.0", "app").unwrap(), None);
    assert_eq!(newer(&j, "0.11.0", "app").unwrap(), None);
    let u = newer(&j, "0.9.0", "app").unwrap().unwrap();
    assert_eq!((u.version.as_str(), u.file.as_str()), ("0.10.0", "poe2-autobuild-v0.10.0-app.zip"));
    assert_eq!(u.proof, format!("{URL}2"));
    assert!(intact(&u, b"hello"));
    assert!(!intact(&u, b"hellO") && !intact(&u, b"hell") && !intact(&u, b""));
}

#[test]
fn a_release_that_cannot_be_checked_is_refused() {
    assert!(newer(&release("v9.0.0", URL, "null"), "0.1.0", "app").is_err());
    assert!(newer(&release("v9.0.0", "https://evil.example/app", HASH), "0.1.0", "app").is_err());
    assert!(newer(&release("v9.0.0", URL, HASH), "0.1.0", "missing").is_err());
    assert!(newer(&release("v9.0.0", URL, HASH).replace("sigstore", "other"), "0.1.0", "app").is_err());
    assert!(newer("<html>", "0.1.0", "app").is_err());
}

#[test]
fn the_app_comes_out_of_its_download() {
    let pack = |name: &str| {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"the app").unwrap();
        z.finish().unwrap().into_inner()
    };
    assert_eq!(unpack(&pack("poe2-autobuild.exe"), 100).unwrap(), b"the app");
    assert_eq!(unpack(&pack("poe2-autobuild"), 100).unwrap(), b"the app");
    assert_eq!(unpack(&pack("poe2-autobuild"), 3), None);
    assert_eq!(unpack(&pack("other"), 100), None);
    assert_eq!(unpack(b"not a zip", 100), None);
}
