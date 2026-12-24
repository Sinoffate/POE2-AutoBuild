//! The few things that differ between operating systems: where the pointer is, which window is in front,
//! and whether one of a few keys is down. Nothing here opens the game's process, reads its screen or sends input.

use crate::programs::{self, Programs};
use autobuild_core::overlay::{Point, Rests, Runs, Side, Signal, side};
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
/// How often to look which window is in front, where the system does not say when that changes.
const LOOK: Duration = Duration::from_millis(200);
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
    /// Whether the game runs, when that changed.
    Runs(bool),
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
/// It only does so while the game is in front. While it is not, it says whether the game still runs.
/// `send` returns false once this is no longer needed.
pub fn watch_keys(tree_key: u8, worth_key: u8, looks: Looks, send: impl Fn(Seen) -> bool + Send + 'static) {
    thread::spawn(move || {
        let Some(mut keys) = os::Keys::open([tree_key, ESCAPE, ENTER, C, worth_key, LEFT_CTRL, RIGHT_CTRL]) else {
            send(Seen::Key(None));
            return;
        };
        let (mut runs, mut programs) = (Runs::new(programs::EVERY.as_secs_f64()), Programs::default());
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
                if let Some(on) = runs.see(now, begun.elapsed().as_secs_f64(), || programs.any(programs::is_game))
                    && !send(Seen::Runs(on))
                {
                    return;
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
                // There is only the window in front to look at, and for a moment longer whether the pointer still rests.
                tick = 0;
                keys.sleep(if rests.on.is_some() { LOOK } else { Duration::from_secs(1) });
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
    use super::{KEYS, LOOK};
    use std::time::Duration;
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
        pub fn sleep(&mut self, most: Duration) {
            std::thread::sleep(most.min(LOOK));
        }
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
    use super::{KEYS, LOOK};
    use objc2_app_kit::NSWorkspace;
    use std::ffi::c_void;
    use std::time::Duration;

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
        pub fn sleep(&mut self, most: Duration) {
            std::thread::sleep(most.min(LOOK));
        }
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
    use super::{KEYS, LOOK};
    use rustix::event::{PollFd, PollFlags, poll};
    use std::time::Duration;
    use x11rb::connection::Connection;
    use x11rb::protocol::Event;
    use x11rb::protocol::xinput::{ConnectionExt as _, Device, EventMask, XIEventMask};
    use x11rb::protocol::xproto::{AtomEnum, ChangeWindowAttributesAux, ConnectionExt, EventMask as CoreMask};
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
        /// Whether another window came to the front since the last look.
        news: bool,
        /// The title of the window in front, and how many looks it still counts for.
        title: Option<String>,
        looks: u8,
        /// The keys that the X server told about since they were last looked at.
        pub(super) told: [bool; KEYS],
    }
    impl Keys {
        /// The X server says when another window comes to the front. It does not say when that window changes its title,
        /// so that is asked again after this many looks: a second while the game is in front, and 5 seconds while it is not.
        const LOOKS: u8 = 5;
        pub fn open(keys: [u8; KEYS]) -> Option<Self> {
            Self::on(None, keys)
        }
        pub(super) fn on(display: Option<&str>, keys: [u8; KEYS]) -> Option<Self> {
            let (c, screen) = x11rb::connect(display).ok()?;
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
            c.change_window_attributes(root, &ChangeWindowAttributesAux::new().event_mask(CoreMask::PROPERTY_CHANGE)).ok()?;
            Some(Keys { c, root, atoms, codes, between, news: true, title: None, looks: 0, told: [false; KEYS] })
        }
        /// Takes in what the X server said by itself. This does not wait for it. False if there is no X server any more.
        fn hear(&mut self) -> bool {
            loop {
                match self.c.poll_for_event() {
                    Ok(Some(Event::PropertyNotify(e))) => self.news |= e.atom == self.atoms._NET_ACTIVE_WINDOW,
                    Ok(Some(Event::XinputRawKeyPress(e))) => {
                        self.codes.iter().zip(&mut self.told).filter(|(c, _)| u32::from(**c) == e.detail).for_each(|(_, t)| *t = true);
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => return true,
                    Err(_) => {
                        self.news = true;
                        return false;
                    }
                }
            }
        }
        /// Has presses told that begin and end between two looks. Only while the game is in front.
        pub fn watch(&mut self, on: bool) {
            self.told = [false; KEYS]; // what was pressed while the game was not in front does not count
            if self.between {
                let mask = if on { XIEventMask::RAW_KEY_PRESS } else { XIEventMask::default() };
                let _ = self.c.xinput_xi_select_events(self.root, &[EventMask { deviceid: Device::ALL_MASTER.into(), mask: vec![mask] }]);
                let _ = self.c.flush();
            }
        }
        pub fn front_title(&mut self) -> Option<String> {
            self.hear();
            if std::mem::take(&mut self.news) || self.looks == 0 {
                self.looks = Self::LOOKS;
                self.title = self.ask_title();
                if self.title.as_deref() == Some("") {
                    // The game's window can come to the front a moment before it has its title.
                    self.looks = 1;
                }
            }
            self.looks -= 1;
            self.title.clone()
        }
        /// Sleeps, but not past the moment when another window comes to the front.
        pub fn sleep(&mut self, most: Duration) {
            if !self.hear() {
                std::thread::sleep(most.min(LOOK)); // the X server is gone
            } else if !self.news
                && let Ok(most) = most.try_into()
            {
                // Everything that already came was heard above, so only something new ends this.
                let _ = poll(&mut [PollFd::new(self.c.stream(), PollFlags::IN)], Some(&most));
            }
        }
        /// Empty for a window that has no title, or none yet.
        fn ask_title(&self) -> Option<String> {
            let w = self.c.get_property(false, self.root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW, 0, 1).ok()?.reply().ok()?.value32()?.next().filter(|w| *w != 0)?;
            let title = |name: u32, kind: u32| Some(self.c.get_property(false, w, name, kind, 0, 64).ok()?.reply().ok()?.value).filter(|t| !t.is_empty());
            // Older programs only set the plain name.
            let t = title(self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING).or_else(|| title(AtomEnum::WM_NAME.into(), AtomEnum::ANY.into())).unwrap_or_default();
            Some(String::from_utf8_lossy(&t).into_owned())
        }
        pub fn down(&mut self) -> [bool; KEYS] {
            let Some(k) = self.c.query_keymap().ok().and_then(|r| r.reply().ok()) else { return [false; KEYS] };
            let mut down = self.codes.map(|c| k.keys[c as usize / 8] & (1 << (c % 8)) != 0);
            // They came before the answer above.
            self.hear();
            down.iter_mut().zip(std::mem::take(&mut self.told)).for_each(|(d, told)| *d |= told);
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
}

#[cfg(all(test, target_os = "linux"))]
mod x11 {
    use super::os::Keys;
    use super::{C, ENTER, ESCAPE, KEYS, LEFT_CTRL, RIGHT_CTRL};
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, CreateWindowAux, PropMode, WindowClass};
    use x11rb::rust_connection::RustConnection;
    use x11rb::wrapper::ConnectionExt as _;

    struct Screen(Child);
    impl Drop for Screen {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    /// A screen of its own that nobody sees, and its name. Nothing where that program is not installed.
    fn screen() -> Option<(Screen, String)> {
        let mut x = Screen(Command::new("Xvfb").args(["-displayfd", "1", "-noreset"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?);
        let mut number = String::new();
        BufReader::new(x.0.stdout.take()?).read_line(&mut number).ok()?;
        Some((x, format!(":{}", number.trim())))
    }
    /// Does what a window manager and the programs do.
    struct Desk(RustConnection, u32);
    impl Desk {
        fn window(&self, title: &str) -> u32 {
            let w = self.0.generate_id().unwrap();
            self.0.create_window(0, w, self.1, 0, 0, 9, 9, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new()).unwrap();
            self.call(w, title);
            w
        }
        fn call(&self, w: u32, title: &str) {
            self.0.change_property8(PropMode::REPLACE, w, AtomEnum::WM_NAME, AtomEnum::STRING, title.as_bytes()).unwrap();
            self.0.sync().unwrap();
        }
        fn front(&self, w: u32) {
            let active = self.0.intern_atom(false, b"_NET_ACTIVE_WINDOW").unwrap().reply().unwrap().atom;
            self.0.change_property32(PropMode::REPLACE, self.1, active, AtomEnum::WINDOW, &[w]).unwrap();
            self.0.sync().unwrap();
        }
    }

    #[test]
    fn the_window_in_front_is_noticed_at_once_and_seldom_asked_for() {
        let Some((_screen, name)) = screen() else { return };
        let (c, n) = x11rb::connect(Some(&name)).unwrap();
        let root = c.setup().roots[n].root;
        let desk = Desk(c, root);
        let mut keys = Keys::on(Some(&name), [b'P', ESCAPE, ENTER, C, 118, LEFT_CTRL, RIGHT_CTRL]).unwrap();
        assert_eq!(keys.front_title(), None);
        let (game, other) = (desk.window("Path of Exile 2"), desk.window("Notes"));
        for _ in 0..3 {
            desk.front(game);
            assert_eq!(keys.front_title().as_deref(), Some("Path of Exile 2"));
            keys.watch(true);
            // Looking for keys in between must not lose the news of another window.
            desk.front(other);
            keys.down();
            assert_eq!(keys.front_title().as_deref(), Some("Notes"));
        }

        // What was typed elsewhere before the game came to the front is none of the app's business.
        keys.told = [true; KEYS];
        keys.watch(true);
        assert_eq!(keys.down(), [false; KEYS]);

        // The game's window can come to the front before it has its title.
        let bare = desk.window("");
        desk.front(bare);
        keys.front_title();
        desk.call(bare, "Path of Exile 2");
        assert_eq!(keys.front_title().as_deref(), Some("Path of Exile 2"));
        desk.front(other);
        keys.front_title();

        // The same window is not asked for its title each time, but a new title is still found.
        desk.call(other, "Path of Exile");
        let looks = (1..=20).find(|_| keys.front_title().as_deref() == Some("Path of Exile")).unwrap();
        assert!((2..=5).contains(&looks), "{looks}");

        // Looking at the window must not lose a press that was over before the keys were looked at. No test sends real
        // keys, so this only pretends that the X server told about one.
        keys.down();
        keys.told[3] = true;
        keys.front_title();
        assert_eq!(keys.down(), std::array::from_fn::<_, KEYS, _>(|i| i == 3));
        assert_eq!(keys.down(), [false; KEYS]);
    }
    #[test]
    fn sleeping_ends_when_another_window_comes_to_the_front() {
        let Some((screen, name)) = screen() else { return };
        let (c, n) = x11rb::connect(Some(&name)).unwrap();
        let root = c.setup().roots[n].root;
        let desk = Desk(c, root);
        let mut keys = Keys::on(Some(&name), [b'P', ESCAPE, ENTER, C, 118, LEFT_CTRL, RIGHT_CTRL]).unwrap();
        let game = desk.window("Path of Exile 2");
        keys.front_title();
        let slept = |keys: &mut Keys, most| {
            let from = Instant::now();
            keys.sleep(Duration::from_millis(most));
            from.elapsed().as_millis()
        };
        assert!(slept(&mut keys, 300) >= 300, "nothing happened");

        // The news came along with another answer, before the sleep.
        desk.front(game);
        keys.down();
        assert!(slept(&mut keys, 9000) < 4000);
        assert_eq!(keys.front_title().as_deref(), Some("Path of Exile 2"));

        // It comes during the sleep.
        thread::scope(|s| {
            s.spawn(|| {
                thread::sleep(Duration::from_millis(200));
                desk.front(desk.window("Notes"));
            });
            assert!((150..4000).contains(&slept(&mut keys, 9000)));
        });
        assert_eq!(keys.front_title().as_deref(), Some("Notes"));

        // Without an X server it still sleeps, so that it does not keep the processor busy.
        drop(screen);
        keys.front_title();
        assert!(slept(&mut keys, 300) >= 200);
        assert!(slept(&mut keys, 300) >= 200);
    }
}
