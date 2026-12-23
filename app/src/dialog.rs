//! The system's file dialogs. On Linux they are a separate program that may not be installed, so this can tell a dialog
//! that was closed from one that never opened.

use rfd::FileHandle;
use std::path::PathBuf;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

/// The dialog library gives the same answer for both, and only writes the reason to the app's log.
struct Ear;
static ONCE: Once = Once::new();
static FAILED: AtomicBool = AtomicBool::new(false);
impl log::Log for Ear {
    fn enabled(&self, m: &log::Metadata) -> bool {
        // It tries the desktop's own dialog and then zenity. The module inside this one reports only the first of the two.
        m.level() == log::Level::Error && m.target() == "rfd::backend::xdg_desktop_portal"
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            FAILED.store(true, Ordering::Relaxed);
        }
    }
    fn flush(&self) {}
}

pub const NONE: &str = "No file dialog could be opened. Install xdg-desktop-portal-gtk or zenity, then try again.";

/// Waits for a dialog without holding up the app. `send` gets the choice, or `None` if this system has no dialog to show,
/// and is not called if the person closes the dialog.
pub fn answer(dialog: impl Future<Output = Option<FileHandle>> + Send + 'static, send: impl FnOnce(Option<PathBuf>) + Send + 'static) {
    ONCE.call_once(|| {
        if log::set_logger(&Ear).is_ok() {
            log::set_max_level(log::LevelFilter::Error);
        }
    });
    thread::spawn(move || {
        FAILED.store(false, Ordering::Relaxed);
        match pollster::block_on(dialog) {
            Some(f) => send(Some(f.path().to_owned())),
            None if FAILED.load(Ordering::Relaxed) => send(None),
            None => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn a_dialog_that_cannot_open_is_told_from_one_that_was_closed() {
        let (tx, rx) = channel();
        let closed = tx.clone();
        answer(async { None }, move |f| closed.send(f).unwrap());
        assert!(rx.recv_timeout(std::time::Duration::from_millis(200)).is_err());
        let second = tx.clone();
        let closed_zenity = async {
            log::error!(target: "rfd::backend::xdg_desktop_portal::portal::file_dialog", "OpenFile failed");
            None
        };
        answer(closed_zenity, move |f| second.send(f).unwrap());
        assert!(rx.recv_timeout(std::time::Duration::from_millis(200)).is_err());
        let failed = async {
            log::error!(target: "rfd::backend::xdg_desktop_portal", "Failed to pick file with zenity");
            None
        };
        answer(failed, move |f| tx.send(f).unwrap());
        assert_eq!(rx.recv().unwrap(), None);
    }
}
