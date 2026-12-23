//! Gets things from the web: builds from the sites in `autobuild_core::sources`, and updates from GitHub.
//! Nothing about the person is sent. pobb.in asks every app to say who it is and where its makers can be reached.

use autobuild_core::pob::Result;
use std::sync::LazyLock;
use std::time::Duration;
use ureq::config::RedirectAuthHeaders;
use ureq::tls::{RootCerts, TlsConfig};

const CONTACT: &str = env!("CARGO_PKG_REPOSITORY");
static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .user_agent(format!("POE2-AutoBuild/{} (contact: {CONTACT})", crate::update::version()))
        .timeout_global(Some(Duration::from_secs(25)))
        .https_only(true)
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
});

pub enum Failed {
    Status(u16),
    TooBig,
    Unreachable,
}
impl From<ureq::Error> for Failed {
    fn from(e: ureq::Error) -> Self {
        match e {
            ureq::Error::StatusCode(n) => Failed::Status(n),
            ureq::Error::BodyExceedsLimit(_) => Failed::TooBig,
            _ => Failed::Unreachable,
        }
    }
}
impl Failed {
    pub fn say(self, host: &str) -> String {
        match self {
            Failed::Status(404) => format!("{host} does not have that page any more."),
            Failed::Status(n) => format!("{host} answered with error {n}."),
            Failed::TooBig => format!("{host} sent too much data."),
            Failed::Unreachable => format!("{host} could not be reached."),
        }
    }
}

/// The app's own tests must not depend on other sites, or keep them busy.
fn allowed() -> std::result::Result<&'static ureq::Agent, Failed> {
    if cfg!(test) { Err(Failed::Unreachable) } else { Ok(&AGENT) }
}

pub fn get(url: &str, max: u64) -> Result<String> {
    let host = url.trim_start_matches("https://").split('/').next().unwrap_or(url);
    let page = || -> std::result::Result<String, Failed> { Ok(allowed()?.get(url).call()?.body_mut().with_config().limit(max).read_to_string()?) };
    page().map_err(|e| e.say(host))
}

/// Asks GitHub's API. The key goes to the API alone: it is dropped when GitHub sends the request on to its file storage,
/// and kept when a renamed repository has moved to another address on the API.
pub fn github(url: &str, key: Option<&str>, accept: &str, max: u64) -> std::result::Result<Vec<u8>, Failed> {
    let mut r = allowed()?.get(url).config().timeout_global(Some(Duration::from_secs(600))).redirect_auth_headers(RedirectAuthHeaders::SameHost).build().header("Accept", accept);
    if let Some(k) = key {
        r = r.header("Authorization", format!("Bearer {k}"));
    }
    Ok(r.call()?.body_mut().with_config().limit(max).read_to_vec()?)
}
