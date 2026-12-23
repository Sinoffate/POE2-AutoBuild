//! The few things that differ between operating systems: where the pointer is, which window is in front,
//! and whether one of three keys is down. Nothing here opens the game's process, reads its screen or sends input.

use autobuild_core::overlay::Signal;
use std::thread;
use std::time::Duration;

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
const ESCAPE: u8 = 27;
const ENTER: u8 = 13;
const GAME_TITLE: &str = "Path of Exile";

/// Watches the tree key, Esc and Enter, and only while the game is in front.
/// `send` gets `None` when this system cannot do that, and returns false once it is no longer needed.
pub fn watch_keys(tree_key: u8, send: impl Fn(Option<Signal>) -> bool + Send + 'static) {
    thread::spawn(move || {
        let Some(mut keys) = os::Keys::open([tree_key, ESCAPE, ENTER]) else {
            send(None);
            return;
        };
        let (mut front, mut was, mut tick) = (None, [false; 3], 0u32);
        loop {
            if tick.is_multiple_of(8) {
                let now = keys.front_title().is_some_and(|t| t.starts_with(GAME_TITLE));
                if front != Some(now) {
                    front = Some(now);
                    was = [true; 3]; // a key already held when the game comes forward does not count
                    if !send(Some(Signal::Front(now))) {
                        return;
                    }
                }
            }
            tick = tick.wrapping_add(1);
            if front == Some(true) {
                let down = keys.down();
                for (i, s) in [Signal::TreeKey, Signal::Escape, Signal::Enter].into_iter().enumerate() {
                    if down[i] && !was[i] && !send(Some(s)) {
                        return;
                    }
                }
                was = down;
            }
            thread::sleep(Duration::from_millis(25));
        }
    });
}

/// The pointer's place on the whole desktop. In pixels, except on macOS, where it is in points.
pub fn pointer() -> Option<(f32, f32)> {
    os::pointer()
}
/// Whether [`pointer`] is already in points.
pub const POINTER_IN_POINTS: bool = cfg!(target_os = "macos");

#[cfg(windows)]
mod os {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, GetWindowTextW};

    pub struct Keys([u8; 3]);
    impl Keys {
        pub fn open(keys: [u8; 3]) -> Option<Self> {
            Some(Keys(keys))
        }
        pub fn front_title(&mut self) -> Option<String> {
            let mut buf = [0u16; 128];
            // SAFETY: the buffer outlives the call, and its length is passed with it.
            let n = unsafe { GetWindowTextW(GetForegroundWindow(), buf.as_mut_ptr(), buf.len() as i32) };
            (n > 0).then(|| String::from_utf16_lossy(&buf[..n as usize]))
        }
        pub fn down(&mut self) -> [bool; 3] {
            // SAFETY: takes a plain number and has no other requirements.
            self.0.map(|k| unsafe { GetAsyncKeyState(k as i32) } < 0)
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
            _ => return None,
        })
    }
    pub struct Keys([u16; 3]);
    impl Keys {
        pub fn open(keys: [u8; 3]) -> Option<Self> {
            Some(Keys([mac_key(keys[0])?, mac_key(keys[1])?, mac_key(keys[2])?]))
        }
        pub fn front_title(&mut self) -> Option<String> {
            Some(NSWorkspace::sharedWorkspace().frontmostApplication()?.localizedName()?.to_string())
        }
        pub fn down(&mut self) -> [bool; 3] {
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
    use x11rb::connection::Connection;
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
            27 => 0xff1b,
            192 => 0x60,
            _ => 0,
        }
    }
    pub struct Keys {
        c: RustConnection,
        root: u32,
        atoms: Atoms,
        codes: [u8; 3],
    }
    impl Keys {
        pub fn open(keys: [u8; 3]) -> Option<Self> {
            let (c, screen) = x11rb::connect(None).ok()?;
            let (lo, hi, root) = (c.setup().min_keycode, c.setup().max_keycode, c.setup().roots[screen].root);
            let map = c.get_keyboard_mapping(lo, hi - lo + 1).ok()?.reply().ok()?;
            let per = map.keysyms_per_keycode as usize;
            let code = |vk| map.keysyms.chunks(per).position(|k| k.contains(&keysym(vk))).map(|i| lo + i as u8);
            let codes = [code(keys[0])?, code(keys[1])?, code(keys[2])?];
            let atoms = Atoms::new(&c).ok()?.reply().ok()?;
            Some(Keys { c, root, atoms, codes })
        }
        pub fn front_title(&mut self) -> Option<String> {
            let w = self.c.get_property(false, self.root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW, 0, 1).ok()?.reply().ok()?.value32()?.next()?;
            let title = |name: u32, kind: u32| Some(self.c.get_property(false, w, name, kind, 0, 64).ok()?.reply().ok()?.value).filter(|t| !t.is_empty());
            // Older programs only set the plain name.
            let t = title(self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING).or_else(|| title(AtomEnum::WM_NAME.into(), AtomEnum::ANY.into()))?;
            Some(String::from_utf8_lossy(&t).into_owned())
        }
        pub fn down(&mut self) -> [bool; 3] {
            let Some(k) = self.c.query_keymap().ok().and_then(|r| r.reply().ok()) else { return [false; 3] };
            self.codes.map(|c| k.keys[c as usize / 8] & (1 << (c % 8)) != 0)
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
