//! Gets pages from the web. Only the build sites in `autobuild_core::sources` are asked, and nothing about the person is sent.

use autobuild_core::pob::Result;
use std::sync::LazyLock;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .user_agent(concat!("POE2-AutoBuild/", env!("CARGO_PKG_VERSION")))
        .timeout_global(Some(Duration::from_secs(25)))
        .https_only(true)
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
});

pub fn get(url: &str, max: u64) -> Result<String> {
    let host = url.trim_start_matches("https://").split('/').next().unwrap_or(url);
    let say = |e: ureq::Error| match e {
        ureq::Error::StatusCode(404) => format!("{host} does not have that page any more."),
        ureq::Error::StatusCode(n) => format!("{host} answered with error {n}."),
        ureq::Error::BodyExceedsLimit(_) => format!("{host} sent too much data."),
        _ => format!("{host} could not be reached."),
    };
    AGENT.get(url).call().map_err(say)?.body_mut().with_config().limit(max).read_to_string().map_err(say)
}
