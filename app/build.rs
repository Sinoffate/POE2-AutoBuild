//! Puts the name and version in the Windows file, where Properties, Details shows them.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=AUTOBUILD_VERSION");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let version = std::env::var("AUTOBUILD_VERSION").unwrap_or(env!("CARGO_PKG_VERSION").into());
    let number = version.split('.').fold(0, |all, n| all << 16 | n.parse::<u64>().expect("a version such as 1.2.3")) << 16;
    let mut r = winresource::WindowsResource::new();
    r.set("ProductName", "POE2 AutoBuild").set("FileDescription", "POE2 AutoBuild").set("ProductVersion", &version).set("FileVersion", &version);
    r.set_version_info(winresource::VersionInfo::PRODUCTVERSION, number).set_version_info(winresource::VersionInfo::FILEVERSION, number);
    r.compile().expect("the Windows file details");
}
