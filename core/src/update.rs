//! Reads what GitHub says about the newest release, and checks what was downloaded.

use crate::proof;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};

/// Where releases are announced.
pub const LATEST: &str = "https://api.github.com/repos/Sinoffate/POE2-AutoBuild/releases/latest";

/// The end of the download's name for this system, or nothing where releases are not built.
pub const SYSTEM: Option<&str> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some("windows-x64")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("linux-x64")
} else {
    None
};

pub type Version = (u32, u32, u32);
pub fn version(text: &str) -> Option<Version> {
    let mut n = text.trim().trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let v = (n.next()??, n.next()??, n.next()??);
    n.next().is_none().then_some(v)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, PartialEq)]
pub struct Update {
    pub version: String,
    pub url: String,
    pub size: u64,
    /// SHA-256 as hex.
    pub sha256: String,
    /// The name of the download, with the version in it.
    pub file: String,
    /// Where the proof of who made it is. See [`proof`].
    pub proof: String,
}

/// The update to install, or `None` when this version is the newest.
pub fn newer(json: &str, mine: &str, system: &str) -> Result<Option<Update>, String> {
    let r: Release = serde_json::from_str(json).map_err(|_| "GitHub sent something unexpected.")?;
    let (Some(theirs), Some(own)) = (version(&r.tag_name), version(mine)) else { return Err("The newest release has an unusual version number.".into()) };
    if theirs <= own {
        return Ok(None);
    }
    let v = r.tag_name.trim_start_matches('v').to_owned();
    let file = format!("poe2-autobuild-v{v}-{system}.zip");
    let ours = |a: &Asset| a.url.starts_with("https://api.github.com/repos/");
    let proof = format!("poe2-autobuild-v{v}.sigstore.json");
    let proof = r.assets.iter().find(|a| a.name == proof && ours(a)).map(|a| a.url.clone());
    let a = r.assets.into_iter().find(|a| a.name == file).ok_or_else(|| format!("Version {v} has no download for this system yet."))?;
    let sha256 = a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).filter(|d| ours(&a) && d.len() == 64).map(str::to_lowercase);
    let (Some(sha256), Some(proof)) = (sha256, proof) else { return Err("The newest release cannot be checked, so it was not installed.".into()) };
    Ok(Some(Update { version: v, url: a.url, size: a.size, sha256, file, proof }))
}

/// As hex.
pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}
/// Whether a download is complete and unchanged.
pub fn intact(u: &Update, bytes: &[u8]) -> bool {
    bytes.len() as u64 == u.size && sha256(bytes) == u.sha256
}

/// Whether this project's release workflow made the download.
pub fn ours(u: &Update, proof: &[u8]) -> bool {
    proof::shows(proof, proof::SIGNER, &u.file, &u.sha256)
}

/// Takes the app out of its download.
pub fn unpack(zip: &[u8], max: u64) -> Option<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(zip)).ok()?;
    let name = ["poe2-autobuild.exe", "poe2-autobuild"].into_iter().find(|n| zip.index_for_name(n).is_some())?;
    let mut app = vec![];
    zip.by_name(name).ok()?.take(max + 1).read_to_end(&mut app).ok()?;
    (app.len() as u64 <= max).then_some(app)
}
