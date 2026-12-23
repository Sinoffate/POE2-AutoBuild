//! Starts the app itself, as far as that works without a screen.
#![cfg(target_os = "linux")]

use std::process::Command;

/// A Wayland desktop sets WAYLAND_DISPLAY, and the app must still ask for X11, because it can only draw there.
/// With no X11 to be found it stops at once, and its message tells which of the two it looked for.
#[test]
fn a_wayland_desktop_does_not_make_the_app_use_wayland() {
    let home = std::env::temp_dir().join(format!("autobuild-start-{}", std::process::id()));
    let run = Command::new(env!("CARGO_BIN_EXE_poe2-autobuild")).env("AUTOBUILD_HOME", home).env("WAYLAND_DISPLAY", "wayland-none").env_remove("WAYLAND_SOCKET").env_remove("DISPLAY").output().unwrap();
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success());
    assert!(said.contains("needs X11") && said.contains("XNotSupported"), "{said}");
}
