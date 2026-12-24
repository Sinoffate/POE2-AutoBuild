//! Presses real keys on Windows, with a window that has the game's title, and checks what the app notices. The app itself
//! never sends any. It only runs on GitHub's computer, so that nobody's own keyboard is disturbed.
#![cfg(windows)]

#[allow(dead_code)]
#[path = "../src/platform.rs"]
mod platform;
#[allow(dead_code)]
#[path = "../src/programs.rs"]
mod programs;

use autobuild_core::overlay::Signal;
use platform::{Seen, watch_keys};
use std::ptr::{null, null_mut};
use std::sync::mpsc::{Receiver, channel};
use std::thread::{self, sleep};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DispatchMessageW, GetForegroundWindow, GetMessageW, MSG, SetForegroundWindow, SetWindowTextW, WS_OVERLAPPEDWINDOW, WS_VISIBLE};

const C: u16 = 0x43;
const CTRL: u16 = 0xa2;
const SHORT: [(u16, bool); 4] = [(CTRL, true), (C, true), (C, false), (CTRL, false)];

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// A window that stands in for the game. Only its title changes, so that keys never go to another program.
struct Game(HWND);
impl Game {
    fn open() -> Self {
        let (tell, told) = channel();
        thread::spawn(move || {
            // SAFETY: the texts outlive the call, STATIC is one of Windows' own kinds of window, and `m` is a valid place to write to.
            unsafe {
                let w = CreateWindowExW(0, wide("STATIC").as_ptr(), wide("Path of Exile 2").as_ptr(), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 50, 50, 400, 300, null_mut(), null_mut(), null_mut(), null());
                SetForegroundWindow(w);
                tell.send(w as usize).unwrap();
                let mut m: MSG = std::mem::zeroed();
                while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&m);
                }
            }
        });
        let g = Game(told.recv().unwrap() as HWND);
        assert!(!g.0.is_null(), "no window");
        let from = Instant::now();
        while !g.in_front() {
            assert!(from.elapsed() < Duration::from_secs(10), "the window does not come to the front");
            sleep(Duration::from_millis(50));
        }
        g
    }
    fn in_front(&self) -> bool {
        // SAFETY: has no requirements.
        unsafe { GetForegroundWindow() == self.0 }
    }
    fn title(&self, s: &str) {
        // SAFETY: the window stays open, and the text outlives the call.
        assert!(unsafe { SetWindowTextW(self.0, wide(s).as_ptr()) } != 0);
    }
    /// Sends all of them at once, so nothing else can come in between.
    fn press(&self, keys: &[(u16, bool)]) {
        assert!(self.in_front(), "the keys would go to another program");
        let key = |&(k, down): &(u16, bool)| KEYBDINPUT { wVk: k, wScan: 0, dwFlags: if down { 0 } else { KEYEVENTF_KEYUP }, time: 0, dwExtraInfo: 0 };
        let all: Vec<_> = keys.iter().map(|k| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: key(k) } }).collect();
        // SAFETY: the list outlives the call, and its length and the size of an entry are passed with it.
        let sent = unsafe { SendInput(all.len() as u32, all.as_ptr(), size_of::<INPUT>() as i32) };
        assert_eq!(sent as usize, all.len(), "Windows did not take the keys");
    }
}

/// What it noticed until nothing came for a while.
fn noticed(from: &Receiver<Signal>) -> Vec<Signal> {
    std::iter::from_fn(|| from.recv_timeout(Duration::from_millis(500)).ok()).collect()
}

#[test]
fn real_key_presses_are_noticed_once() {
    if std::env::var_os("CI").is_none() {
        return;
    }
    let game = Game::open();
    let (tell, told) = channel();
    watch_keys(0x86, 0x87, Default::default(), move |s| match s {
        Seen::Key(Some(s)) => tell.send(s).is_ok(),
        _ => true,
    });
    assert_eq!(noticed(&told), [Signal::Front(true)]);

    for _ in 0..20 {
        game.press(&SHORT);
        sleep(Duration::from_millis(110));
    }
    assert_eq!(noticed(&told), [Signal::Copy; 20], "shorter than one look");

    game.press(&SHORT[..2]);
    sleep(Duration::from_millis(400));
    game.press(&SHORT[2..]);
    assert_eq!(noticed(&told), [Signal::Copy], "held");

    game.title("Another program");
    assert_eq!(noticed(&told), [Signal::Front(false)]);
    game.press(&SHORT);
    assert_eq!(noticed(&told), []);
    game.title("Path of Exile 2");
    assert_eq!(noticed(&told), [Signal::Front(true)], "it was pressed before the game came to the front");

    game.title("Another program");
    assert_eq!(noticed(&told), [Signal::Front(false)]);
    game.press(&SHORT[..2]);
    game.title("Path of Exile 2");
    assert_eq!(noticed(&told), [Signal::Front(true)], "it was held already");
    game.press(&SHORT[2..]);
    assert_eq!(noticed(&told), []);
    game.press(&SHORT);
    assert_eq!(noticed(&told), [Signal::Copy], "the next one counts");
}
