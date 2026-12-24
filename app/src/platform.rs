//! The few things that differ between operating systems: where the pointer is, which window is in front,
//! and whether one of a few keys is down. Nothing here opens the game's process, reads its screen or sends input.

use autobuild_core::overlay::{Point, Rests, Side, Signal, side};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// A key the game can use for its passive tree, as a Windows key code.
pub const TREE_KEYS: &[(u8, &str)] = &[
    (65, "A"),
    (66, "B"),
    (67, "C"),
    (68, "D"),
    (69, "E"),
    (70, "F"),
    (71, "G"),
    (72, "H"),
    (73, "I"),
    (74, "J"),
    (75, "K"),
    (76, "L"),
    (77, "M"),
    (78, "N"),
    (79, "O"),
    (80, "P"),
    (81, "Q"),
    (82, "R"),
    (83, "S"),
    (84, "T"),
    (85, "U"),
    (86, "V"),
    (87, "W"),
    (88, "X"),
    (89, "Y"),
    (90, "Z"),
    (9, "Tab"),
    (192, "`"),
    (112, "F1"),
    (113, "F2"),
    (114, "F3"),
    (115, "F4"),
    (116, "F5"),
    (117, "F6"),
    (118, "F7"),
    (119, "F8"),
    (120, "F9"),
    (121, "F10"),
    (122, "F11"),
    (123, "F12"),
];
pub fn key_name(key: u8) -> String {
    TREE_KEYS.iter().find(|k| k.0 == key).map_or(format!("Key {key}"), |k| k.1.into())
}
/// Keys for looking up what an item is worth. The game uses F1 and F8 unless the person changed them, and nobody types these in chat.
pub const WORTH_KEYS: [u8; 10] = [118, 113, 114, 115, 116, 117, 120, 121, 122, 123];
const ESCAPE: u8 = 27;
const ENTER: u8 = 13;
/// The game copies the item under the pointer with Ctrl and C.
const C: u8 = b'C';
const LEFT_CTRL: u8 = 162;
const RIGHT_CTRL: u8 = 163;
/// The tree key, Esc, Enter, C, the key for an item's worth and both Ctrl keys.
const KEYS: usize = 7;
/// The game's window has exactly this title. A web page about the game has more in its own.
fn is_game(title: &str) -> bool {
    matches!(title, "Path of Exile 2" | "Path of Exile")
}

/// What the watcher noticed.
pub enum Seen {
    /// `None` when this system cannot watch keys.
    Key(Option<Signal>),
    Rests(Option<Side>),
    /// The pointer went away from the place in [`Look::near`].
    Left,
}
/// What to look for with the pointer, in the units of [`pointer`].
#[derive(Default)]
pub struct Look {
    /// The corner and the size of the screen on which to look where it rests.
    pub sides: Option<(Point, Point)>,
    /// A place, how far from it counts as having left it, and until when to look. This is said once.
    pub near: Option<(Point, f32, Instant)>,
}
pub type Looks = Arc<Mutex<Look>>;

/// What the keys mean that are down now and were not the last time. Both are in the order that [`watch_keys`] opens them in.
fn pressed(down: [bool; KEYS], was: [bool; KEYS], tree_key: u8) -> impl Iterator<Item = Signal> {
    // Steam presses and releases both within a moment for a controller, so Ctrl may be up again when C is seen.
    let ctrl = down[5] || down[6] || was[5] || was[6];
    [Signal::TreeKey, Signal::Escape, Signal::Enter, Signal::Copy, Signal::Similar].into_iter().enumerate().filter_map(move |(i, s)| {
        // C with Ctrl only copies, even when C alone opens the tree.
        let meant = match s {
            Signal::Copy => ctrl,
            Signal::TreeKey => !(ctrl && tree_key == C),
            _ => true,
        };
        (down[i] && !was[i] && meant).then_some(s)
    })
}

/// Watches the tree key, Esc, Enter, Ctrl+C and the key for an item's worth, and the pointer if `looks` asks for that.
/// It only does so while the game is in front. `send` returns false once this is no longer needed.
pub fn watch_keys(tree_key: u8, worth_key: u8, looks: Looks, send: impl Fn(Seen) -> bool + Send + 'static) {
    thread::spawn(move || {
        let Some(mut keys) = os::Keys::open([tree_key, ESCAPE, ENTER, C, worth_key, LEFT_CTRL, RIGHT_CTRL]) else {
            send(Seen::Key(None));
            return;
        };
        let (mut rests, begun) = (Rests::default(), Instant::now());
        let (mut front, mut was, mut tick) = (None, [false; KEYS], 0u32);
        loop {
            if tick.is_multiple_of(8) {
                let now = keys.front_title().is_some_and(|t| is_game(&t));
                if front != Some(now) {
                    front = Some(now);
                    was = [true; KEYS]; // a key already held when the game comes forward does not count
                    keys.watch(now);
                    if !send(Seen::Key(Some(Signal::Front(now)))) {
                        return;
                    }
                }
            }
            if tick.is_multiple_of(4) {
                let mut look = looks.lock().unwrap_or_else(PoisonError::into_inner);
                look.near.take_if(|n| n.2 <= Instant::now());
                let left = front == Some(true) && look.near.take_if(|(at, far, _)| pointer().is_some_and(|p| (p.0 - at.0).hypot(p.1 - at.1) > *far)).is_some();
                let on = look.sides.filter(|_| front == Some(true));
                drop(look);
                if left && !send(Seen::Left) {
                    return;
                }
                let there = on.and_then(|(at, size)| {
                    let p = pointer()?;
                    side(p.0 - at.0, size).filter(|_| (0.0..size.1).contains(&(p.1 - at.1)))
                });
                if (on.is_some() || rests.on.is_some()) && rests.see(there, begun.elapsed().as_secs_f64()) && !send(Seen::Rests(there)) {
                    return;
                }
            }
            tick = tick.wrapping_add(1);
            if front != Some(true) {
                // There is only the window in front to look at, so it can sleep until that is due.
                tick = 0;
                thread::sleep(Duration::from_millis(200));
                continue;
            }
            let down = keys.down();
            for s in pressed(down, was, tree_key) {
                if !send(Seen::Key(Some(s))) {
                    return;
                }
            }
            was = down;
            thread::sleep(Duration::from_millis(25));
        }
    });
}

/// Reads the clipboard's text once.
pub fn clipboard() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

/// The pointer's place on the whole desktop. In pixels, except on macOS, where it is in points.
pub fn pointer() -> Option<(f32, f32)> {
    os::pointer()
}
/// Whether [`pointer`] is already in points.
pub const POINTER_IN_POINTS: bool = cfg!(target_os = "macos");

#[cfg(windows)]
mod os {
    use super::KEYS;
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, GetWindowTextW};

    pub struct Keys([u8; KEYS]);
    impl Keys {
        pub fn open(keys: [u8; KEYS]) -> Option<Self> {
            Some(Keys(keys))
        }
        pub fn front_title(&mut self) -> Option<String> {
            let mut buf = [0u16; 128];
            // SAFETY: the buffer outlives the call, and its length is passed with it.
            let n = unsafe { GetWindowTextW(GetForegroundWindow(), buf.as_mut_ptr(), buf.len() as i32) };
            (n > 0).then(|| String::from_utf16_lossy(&buf[..n as usize]))
        }
        pub fn watch(&mut self, _on: bool) {}
        pub fn down(&mut self) -> [bool; KEYS] {
            // The lowest bit says that the key was pressed since the last look, for a press shorter than the time between
            // two. Another program can take that away, and then only a longer press counts.
            // SAFETY: takes a plain number and has no other requirements.
            self.0.map(|k| unsafe { GetAsyncKeyState(k as i32) } != 0)
        }
    }
    pub fn pointer() -> Option<(f32, f32)> {
        let mut p = POINT { x: 0, y: 0 };
        // SAFETY: `p` is a valid place to write to.
        (unsafe { GetCursorPos(&mut p) } != 0).then_some((p.x as f32, p.y as f32))
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::KEYS;
    use objc2_app_kit::NSWorkspace;
    use std::ffi::c_void;

    #[repr(C)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn CGEventCreate(source: *const c_void) -> *const c_void;
        fn CGEventGetLocation(event: *const c_void) -> CGPoint;
        fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
        fn CFRelease(object: *const c_void);
    }
    const COMBINED_SESSION: i32 = 0;

    /// Mac key codes follow the keyboard's layout, not the alphabet.
    fn mac_key(vk: u8) -> Option<u16> {
        const LETTERS: [u16; 26] = [0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6];
        const FUNCTION: [u16; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
        Some(match vk {
            b'A'..=b'Z' => LETTERS[(vk - b'A') as usize],
            112..=123 => FUNCTION[(vk - 112) as usize],
            9 => 48,
            192 => 50,
            27 => 53,
            13 => 36,
            162 => 59,
            163 => 62,
            _ => return None,
        })
    }
    pub struct Keys([u16; KEYS]);
    impl Keys {
        pub fn open(keys: [u8; KEYS]) -> Option<Self> {
            let mut codes = [0; KEYS];
            for (code, key) in codes.iter_mut().zip(keys) {
                *code = mac_key(key)?;
            }
            Some(Keys(codes))
        }
        pub fn front_title(&mut self) -> Option<String> {
            Some(NSWorkspace::sharedWorkspace().frontmostApplication()?.localizedName()?.to_string())
        }
        pub fn watch(&mut self, _on: bool) {}
        pub fn down(&mut self) -> [bool; KEYS] {
            // SAFETY: takes plain numbers and has no other requirements.
            self.0.map(|k| unsafe { CGEventSourceKeyState(COMBINED_SESSION, k) })
        }
    }
    pub fn pointer() -> Option<(f32, f32)> {
        // SAFETY: the event is checked, used once and released.
        unsafe {
            let e = CGEventCreate(std::ptr::null());
            if e.is_null() {
                return None;
            }
            let p = CGEventGetLocation(e);
            CFRelease(e);
            Some((p.x as f32, p.y as f32))
        }
    }
}

/// X11, which is also what the game itself uses on a Wayland desktop.
#[cfg(target_os = "linux")]
mod os {
    use super::KEYS;
    use x11rb::connection::Connection;
    use x11rb::protocol::Event;
    use x11rb::protocol::xinput::{ConnectionExt as _, Device, EventMask, XIEventMask};
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    use x11rb::rust_connection::RustConnection;

    x11rb::atom_manager! {
        Atoms: AtomsCookie { _NET_ACTIVE_WINDOW, _NET_WM_NAME, UTF8_STRING, }
    }
    fn keysym(vk: u8) -> u32 {
        match vk {
            b'A'..=b'Z' => vk as u32 + 32,
            112..=123 => 0xffbe + (vk as u32 - 112),
            9 => 0xff09,
            13 => 0xff0d,
            162 => 0xffe3,
            163 => 0xffe4,
            27 => 0xff1b,
            192 => 0x60,
            _ => 0,
        }
    }
    pub struct Keys {
        c: RustConnection,
        root: u32,
        atoms: Atoms,
        codes: [u8; KEYS],
        /// Whether the X server can say which keys were pressed in between.
        between: bool,
    }
    impl Keys {
        pub fn open(keys: [u8; KEYS]) -> Option<Self> {
            let (c, screen) = x11rb::connect(None).ok()?;
            let (lo, hi, root) = (c.setup().min_keycode, c.setup().max_keycode, c.setup().roots[screen].root);
            let map = c.get_keyboard_mapping(lo, hi - lo + 1).ok()?.reply().ok()?;
            let per = map.keysyms_per_keycode as usize;
            let code = |vk| map.keysyms.chunks(per).position(|k| k.contains(&keysym(vk))).map(|i| lo + i as u8);
            let mut codes = [0; KEYS];
            for (c, key) in codes.iter_mut().zip(keys) {
                // Some keyboards have no right Ctrl key. Code 0 is never down.
                *c = code(key).or((key == super::RIGHT_CTRL).then_some(0))?;
            }
            let atoms = Atoms::new(&c).ok()?.reply().ok()?;
            let between = c.xinput_xi_query_version(2, 1).ok().and_then(|r| r.reply().ok()).is_some_and(|v| (v.major_version, v.minor_version) >= (2, 1));
            Some(Keys { c, root, atoms, codes, between })
        }
        /// Has presses told that begin and end between two looks. Only while the game is in front.
        pub fn watch(&mut self, on: bool) {
            if self.between {
                let mask = if on { XIEventMask::RAW_KEY_PRESS } else { XIEventMask::default() };
                let _ = self.c.xinput_xi_select_events(self.root, &[EventMask { deviceid: Device::ALL_MASTER.into(), mask: vec![mask] }]);
                let _ = self.c.flush();
            }
        }
        pub fn front_title(&mut self) -> Option<String> {
            let w = self.c.get_property(false, self.root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW, 0, 1).ok()?.reply().ok()?.value32()?.next()?;
            let title = |name: u32, kind: u32| Some(self.c.get_property(false, w, name, kind, 0, 64).ok()?.reply().ok()?.value).filter(|t| !t.is_empty());
            // Older programs only set the plain name.
            let t = title(self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING).or_else(|| title(AtomEnum::WM_NAME.into(), AtomEnum::ANY.into()))?;
            Some(String::from_utf8_lossy(&t).into_owned())
        }
        pub fn down(&mut self) -> [bool; KEYS] {
            let Some(k) = self.c.query_keymap().ok().and_then(|r| r.reply().ok()) else { return [false; KEYS] };
            let mut down = self.codes.map(|c| k.keys[c as usize / 8] & (1 << (c % 8)) != 0);
            // They came before the answer above, so this does not wait. Other keys are dropped here.
            while let Ok(Some(e)) = self.c.poll_for_event() {
                if let Event::XinputRawKeyPress(e) = e {
                    self.codes.iter().zip(&mut down).filter(|(c, _)| u32::from(**c) == e.detail).for_each(|(_, d)| *d = true);
                }
            }
            down
        }
    }
    pub fn pointer() -> Option<(f32, f32)> {
        thread_local!(static X: Option<(RustConnection, usize)> = x11rb::connect(None).ok());
        X.with(|x| {
            let (c, screen) = x.as_ref()?;
            let p = c.query_pointer(c.setup().roots[*screen].root).ok()?.reply().ok()?;
            Some((p.root_x as f32, p.root_y as f32))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{C, KEYS, pressed};
    use autobuild_core::overlay::Signal;

    /// What each look finds, with the keys that are down or were pressed since the one before.
    fn seen(looks: &[&[usize]], tree_key: u8) -> Vec<Signal> {
        let (mut was, mut out) = ([false; KEYS], vec![]);
        for l in looks {
            let down = std::array::from_fn(|i| l.contains(&i));
            out.extend(pressed(down, was, tree_key));
            was = down;
        }
        out
    }
    #[test]
    fn a_very_short_copy_counts_once() {
        const KEY_C: usize = 3;
        const CTRL: usize = 5;
        assert_eq!(seen(&[&[CTRL, KEY_C], &[]], b'P'), [Signal::Copy], "both within one look");
        assert_eq!(seen(&[&[CTRL], &[KEY_C], &[]], b'P'), [Signal::Copy], "Ctrl was up again already");
        assert_eq!(seen(&[&[CTRL], &[CTRL, KEY_C], &[CTRL, KEY_C], &[CTRL], &[]], b'P'), [Signal::Copy], "held by a person");
        assert_eq!(seen(&[&[KEY_C], &[]], b'P'), [], "C alone copies nothing");
        assert_eq!(seen(&[&[CTRL], &[], &[KEY_C]], b'P'), [], "Ctrl was long before");
        assert_eq!(seen(&[&[CTRL], &[0, KEY_C], &[]], C), [Signal::Copy], "it does not open the tree too");
    }

    #[test]
    fn only_the_game_itself_counts() {
        for title in ["Path of Exile 2", "Path of Exile"] {
            assert!(super::is_game(title));
        }
        for title in ["Path of Exile 2 - Forum - Google Chrome", "Path of Exile 2 — Mozilla Firefox", "Path of Exile 2 Wiki", "path of exile 2", " Path of Exile 2", ""] {
            assert!(!super::is_game(title), "{title}");
        }
    }

    /// Presses real keys, so it only runs on GitHub's computer. The function keys above F12 do nothing there, and stand in for the ones the app looks at.
    #[cfg(windows)]
    #[test]
    fn windows_tells_of_a_press_between_two_looks() {
        use super::os::Keys;
        use std::{thread::sleep, time::Duration};
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput};

        const KEY_C: u8 = 0x86;
        const CTRL: u8 = 0x87;
        if std::env::var_os("CI").is_none() {
            return;
        }
        // All at once, as nothing else can come in between.
        let send = |keys: &[(u8, bool)]| {
            let all: Vec<_> = keys
                .iter()
                .map(|&(k, down)| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k.into(), wScan: 0, dwFlags: if down { 0 } else { KEYEVENTF_KEYUP }, time: 0, dwExtraInfo: 0 } } })
                .collect();
            // SAFETY: the list outlives the call, and its length and the size of an entry are passed with it.
            let sent = unsafe { SendInput(all.len() as u32, all.as_ptr(), size_of::<INPUT>() as i32) };
            assert_eq!(sent as usize, all.len(), "Windows did not take the keys");
            sleep(Duration::from_millis(100)); // until it has worked through them
        };
        let short = [(CTRL, true), (KEY_C, true), (KEY_C, false), (CTRL, false)];
        // In the order of `watch_keys`: C is the fourth and Ctrl the sixth.
        let mut keys = Keys::open([0x83, 0x84, 0x85, KEY_C, 0x7f, CTRL, 0x7e]).unwrap();
        keys.watch(true);
        keys.down();
        let mut was = [false; KEYS];
        let mut look = |was: &mut [bool; KEYS]| {
            let down = keys.down();
            let seen: Vec<_> = pressed(down, *was, 0x83).collect();
            *was = down;
            seen
        };

        send(&short);
        assert_eq!(look(&mut was), [Signal::Copy], "shorter than one look");
        assert_eq!(look(&mut was), [], "only once");
        assert_eq!(was, [false; KEYS], "nothing is down any more");

        send(&short[..2]);
        assert_eq!(look(&mut was), [Signal::Copy], "held");
        for _ in 0..3 {
            sleep(Duration::from_millis(25));
            assert_eq!(look(&mut was), [], "still held");
        }
        send(&short[2..]);
        assert_eq!(look(&mut was), [], "let go");

        // What `watch_keys` starts from when the game comes to the front.
        send(&short);
        was = [true; KEYS];
        assert_eq!(look(&mut was), [], "it was pressed in another program");
        assert_eq!(look(&mut was), [], "and does not come later");
        send(&short);
        assert_eq!(look(&mut was), [Signal::Copy], "the next one counts");
    }
}
