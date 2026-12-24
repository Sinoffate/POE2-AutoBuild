// No console window next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod craft;
mod damage;
mod dialog;
mod gear;
mod guide;
mod map;
mod net;
mod notes;
#[cfg(target_os = "linux")]
mod over_game;
mod overlay_ui;
mod pictures;
mod platform;
mod prices;
mod programs;
mod state;
mod theme;
mod time;
mod update;
mod way_back;
mod with_game;
mod worth;

use autobuild_core::graphics::Graphics;
use eframe::egui::{self, ViewportBuilder, ViewportCommand};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use state::{Monitor, Msg, Post, Shortcut, State};
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

type Shared = Arc<Mutex<State>>;
fn lock(s: &Shared) -> MutexGuard<'_, State> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

const SHORTCUTS: [(Code, Shortcut); 11] = [
    (Code::KeyO, Shortcut::Guide),
    (Code::KeyH, Shortcut::Hide),
    (Code::KeyN, Shortcut::CopyName),
    (Code::KeyF, Shortcut::CopyLoad),
    (Code::KeyA, Shortcut::LineUp),
    (Code::KeyT, Shortcut::ToggleBox),
    (Code::KeyK, Shortcut::SetUp),
    (Code::KeyD, Shortcut::Done),
    (Code::KeyP, Shortcut::MoveCard),
    (Code::KeyW, Shortcut::Wear),
    (Code::KeyS, Shortcut::Names),
];

/// The overlay's shortcuts, which exist only while it shows. Dropping this gives the keys back.
struct Hotkeys(GlobalHotKeyManager, Vec<HotKey>);
impl Hotkeys {
    /// Also returns the letters that another program already uses.
    fn new(post: Post) -> Result<(Self, Vec<String>), String> {
        let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
        let keys: Vec<_> = SHORTCUTS.iter().map(|(c, s)| (HotKey::new(Some(Modifiers::ALT | Modifiers::SHIFT), *c), *s)).collect();
        let (mut mine, mut taken) = (vec![], vec![]);
        for (k, _) in &keys {
            match manager.register(*k) {
                Ok(()) => mine.push(*k),
                Err(_) => taken.push(k.key.to_string().replace("Key", "")),
            }
        }
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            if e.state == HotKeyState::Pressed
                && let Some((_, s)) = keys.iter().find(|(k, _)| k.id() == e.id)
            {
                post.send(Msg::Shortcut(*s));
            }
        }));
        Ok((Hotkeys(manager, mine), taken))
    }
}
impl Drop for Hotkeys {
    fn drop(&mut self) {
        let _ = self.0.unregister_all(&self.1);
    }
}

/// The window's outside and inside, and whether it fills the screen.
type Seen = (Option<egui::Rect>, Option<egui::Rect>, bool);
/// The title of the overlay's window.
const OVERLAY: &str = "POE2 AutoBuild overlay";
const SETTLES: Duration = Duration::from_millis(700);

struct App {
    shared: Shared,
    guide: guide::Guide,
    hotkeys: Option<Hotkeys>,
    /// Whether the overlay was on the screen last time, so changes are noticed.
    overlay: bool,
    /// The monitor the overlay was last sent to, and how often it has been moved there.
    placed: Option<Monitor>,
    /// How many times the guide was drawn. Its window is put back during the first two.
    drawn: u8,
    /// Where the guide window was the last time, to notice when it changes.
    seen: Option<Seen>,
    /// When it was put back. The system needs a moment for that, and what it says until then is not worth keeping.
    put: Option<Instant>,
    moves: Arc<AtomicU8>,
    /// When the overlay's window was opened or sent to another monitor, and how often it has asked again for clicks to pass through.
    opened: Instant,
    asked: Arc<AtomicU8>,
    /// Asked for at the start, because the answer changes once an update is in place.
    exe: Option<PathBuf>,
}

/// The text size can be changed on the Settings page, and with Ctrl and plus or minus.
const ZOOM: std::ops::RangeInclusive<f32> = 0.8..=2.0;
const SMALLEST: egui::Vec2 = egui::vec2(420.0, 420.0);
/// The smallest window at this text size. Only the width grows with it: pages scroll, and a higher one would not fit on a small screen.
fn smallest(zoom: f32) -> egui::Vec2 {
    egui::vec2(SMALLEST.x, SMALLEST.y / zoom.max(1.0))
}

/// Keeps the text size, and what is measured in it, in step with what the window uses now.
fn follow_zoom(ctx: &egui::Context, s: &mut State) {
    let (was, now) = (s.settings.zoom.unwrap_or(1.0), ctx.zoom_factor());
    if (now - was).abs() < 0.001 {
        return;
    }
    if !ZOOM.contains(&now) {
        return ctx.set_zoom_factor(was);
    }
    s.settings.placement.rescale(now / was);
    s.settings.zoom = Some(now).filter(|z| (z - 1.0).abs() > 0.001);
    s.touch();
    ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(smallest(now)));
    ctx.request_repaint_of(state::overlay_id());
}

/// Systems place new windows differently when monitors have different scales, so check where it ended up and correct it.
fn settle(ui: &egui::Ui, s: &mut State, m: &Monitor, size: egui::Vec2, moves: &AtomicU8) {
    let ppp = ui.ctx().pixels_per_point();
    let Some(r) = ui.input(|i| i.viewport().inner_rect) else { return };
    let (at, want) = (r.min.to_vec2() * ppp, egui::vec2(m.origin.0, m.origin.1));
    s.overlay.at = Some(((at.x, at.y), ppp));
    let off = (at - want).length() > 2.0;
    let small = (r.size() * ppp - size * m.scale).length() > 4.0;
    if (off || small) && moves.fetch_add(1, Ordering::Relaxed) < 6 {
        let ctx = ui.ctx();
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition((want / ppp).to_pos2()));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size * m.scale / ppp));
        ctx.request_repaint_after(Duration::from_millis(200));
    } else if off || small {
        moves.store(6, Ordering::Relaxed);
    }
}

/// Keeps the game in sight around what the overlay shows, and the overlay in front of it.
#[cfg(target_os = "linux")]
fn show_over_game(ctx: &egui::Context, corner: (f32, f32), opened: Instant) {
    // The window, and when it was opened.
    thread_local!(static WINDOW: Cell<Option<(over_game::Window, Instant)>> = const { Cell::new(None) });
    let known = WINDOW.take().filter(|(_, at)| *at == opened);
    let is_new = known.is_none();
    let Some((mut w, at)) = known.or_else(|| Some((over_game::Window::find(OVERLAY)?, opened))) else { return };
    w.fit(ctx);
    if is_new {
        std::thread::spawn(move || {
            // By then it is on screen.
            for wait in [100, 400] {
                std::thread::sleep(Duration::from_millis(wait));
                over_game::come_up(corner);
            }
        });
    }
    WINDOW.set(Some((w, at)));
}

/// Asks again for clicks to pass through, a few times after the overlay opens.
///
/// The first time is before the window manager has put its own frame around the overlay. Openbox only passes later
/// requests on to that frame, so without this the frame would take every click meant for the game.
fn let_clicks_through(ctx: &egui::Context, opened: Instant, asked: &AtomicU8) {
    const AFTER: [Duration; 3] = [Duration::from_millis(300), Duration::from_secs(1), Duration::from_secs(4)];
    let (n, age) = (asked.load(Ordering::Relaxed), opened.elapsed());
    let Some(due) = AFTER.get(n as usize) else { return };
    if age >= *due {
        asked.store(n + 1, Ordering::Relaxed);
        ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(true)); // draws once more, which waits for the next time
    } else {
        ctx.request_repaint_after(*due - age);
    }
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let mut state = State::new(&cc.egui_ctx);
        state.graphics = drawn_by(cc.gl.as_deref());
        let look = &state.settings;
        theme::colours(&cc.egui_ctx, look.contrast, look.clear);
        if let Some(z) = look.zoom.filter(|z| ZOOM.contains(z)) {
            cc.egui_ctx.set_zoom_factor(z);
            cc.egui_ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(smallest(z)));
        }
        let guide = guide::Guide::new(&state);
        App {
            shared: Arc::new(Mutex::new(state)),
            guide,
            hotkeys: None,
            overlay: false,
            placed: None,
            drawn: 0,
            seen: None,
            put: None,
            moves: Arc::default(),
            opened: Instant::now(),
            asked: Arc::default(),
            exe: std::env::current_exe().ok(),
        }
    }

    /// Moves the guide window to where it was. Asking for this when the window is made would be off on Windows
    /// when screens have different scales. The first time is before it shows, so that it does not jump there.
    /// The second is after, because Linux places new windows itself and ignores maximizing hidden ones.
    fn put_back(&mut self, ctx: &egui::Context, s: &State, frame: &eframe::Frame) {
        let Some(w) = frame.winit_window() else { return };
        if self.drawn < 2 {
            if let (Some(at), Ok(mut p)) = (s.settings.place, w.outer_position())
                && state::reachable(at, w.outer_size().width as f32, &s.monitors)
            {
                (p.x, p.y) = at;
                w.set_outer_position(p);
            }
            if self.drawn == 1 && s.settings.maximized {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
            }
            ctx.request_repaint();
            ctx.request_repaint_after(SETTLES);
            self.put = Some(Instant::now());
        }
        self.drawn = self.drawn.saturating_add(1);
    }

    /// Starts the new version, and closes this one only if that worked.
    fn restart(&mut self, ctx: &egui::Context, s: &mut State) {
        s.save_all();
        s.party.end(); // the new copy connects with the same keys
        self.hotkeys = None; // so the new copy can have them
        let started = self.exe.as_ref().ok_or("the app cannot find its own file".to_owned()).and_then(|e| Command::new(e).spawn().map_err(|e| e.to_string()));
        match started {
            Ok(_) => {
                s.replaced = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Err(e) => {
                self.overlay = false; // takes the shortcuts back
                s.reopen_party();
                s.say = (format!("The other version could not be started: {e}"), true);
            }
        }
    }

    fn overlay(&mut self, ctx: &egui::Context, s: &mut State) {
        let on = s.overlay_shows();
        if on != self.overlay {
            self.overlay = on;
            self.hotkeys = None;
            if on {
                match Hotkeys::new(s.post.clone()) {
                    Ok((h, taken)) => {
                        self.hotkeys = Some(h);
                        if !taken.is_empty() {
                            s.say = (format!("Another program already uses Alt+Shift+{}, so that shortcut will not work here.", taken.join(", Alt+Shift+")), true);
                        }
                    }
                    Err(e) => s.say = (format!("Shortcuts are not available: {e}"), true),
                }
            }
        }
        // Without the overlay there is only a window while an item shows. It is a new one each time, because showing a
        // hidden one again would bring it in front of the game.
        let Some(m) = s.monitor().filter(|_| on || s.items.in_sight()).cloned() else {
            self.placed = None; // its window closes, and the next one starts over
            return;
        };
        // One pixel short of the full height: Windows would otherwise treat it as a full-screen game and lose the transparency.
        let (size, zoom) = (egui::vec2(m.size.0, m.size.1 - 1.0) / m.scale, ctx.zoom_factor());
        let builder = ViewportBuilder::default()
            .with_title(OVERLAY)
            .with_app_id("poe2-autobuild")
            .with_position(egui::pos2(m.origin.0, m.origin.1) / m.scale / zoom)
            .with_inner_size(size / zoom)
            .with_clamp_size_to_monitor_size(false)
            .with_transparent(true)
            .with_decorations(false)
            .with_resizable(false)
            .with_has_shadow(false)
            .with_taskbar(false)
            .with_active(false)
            .with_always_on_top()
            // X11 only. Most window managers put a full screen game above windows that ask to be on top, so this one is out of their hands.
            .with_override_redirect(true)
            .with_mouse_passthrough(true);
        if self.placed.as_ref() != Some(&m) {
            (self.placed, self.moves) = (Some(m.clone()), Arc::default());
            (self.opened, self.asked) = (Instant::now(), Arc::default());
        }
        let (shared, moves) = (self.shared.clone(), self.moves.clone());
        let (opened, asked) = (self.opened, self.asked.clone());
        // Deferred, so the overlay keeps drawing while the guide is minimised.
        ctx.show_viewport_deferred(state::overlay_id(), builder, move |ui, _| {
            let mut s = lock(&shared);
            s.pump();
            settle(ui, &mut s, &m, size, &moves);
            if cfg!(target_os = "linux") {
                let_clicks_through(ui.ctx(), opened, &asked);
            }
            let screen = ui.max_rect().size();
            s.watch_sides(&m, (screen.x, screen.y));
            overlay_ui::draw(ui, &s);
            #[cfg(target_os = "linux")]
            show_over_game(ui.ctx(), m.origin, opened);
            if s.raise || !(s.overlay_shows() || s.items.in_sight()) {
                ui.ctx().request_repaint_of(state::GUIDE);
            }
        });
    }
}

impl eframe::App for App {
    /// Runs before each picture, and alone while no window shows.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let mut s = lock(&self.shared);
        s.pump();
        // The guide is minimised. It has to run once for the overlay's window to open, and once for it to close.
        let wanted = (s.overlay_shows() || s.items.in_sight()) && s.monitor().is_some();
        if wanted != self.placed.is_some() {
            ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint();
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let shared = self.shared.clone();
        let mut s = lock(&shared);
        if let Some(w) = frame.winit_window() {
            let seen: Vec<Monitor> = w
                .available_monitors()
                .enumerate()
                .map(|(i, m)| {
                    let (o, z) = (m.position(), m.size());
                    Monitor { name: m.name().unwrap_or_else(|| format!("Monitor {}", i + 1)), origin: (o.x as f32, o.y as f32), size: (z.width as f32, z.height as f32), scale: m.scale_factor() as f32 }
                })
                .collect();
            s.monitors = seen;
            self.put_back(ui.ctx(), &s, frame);
        }
        if self.drawn > 1 {
            way_back::shown(); // one whole picture was drawn
        }
        s.pump();
        if std::mem::take(&mut s.raise) {
            ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(false));
            ui.ctx().send_viewport_cmd(ViewportCommand::Focus);
        }
        follow_zoom(ui.ctx(), &mut s);
        self.guide.ui(ui, &mut s);
        s.save();
        if std::mem::take(&mut s.restart) && !s.replaced {
            self.restart(ui.ctx(), &mut s);
        }
        // egui has already asked the system for these. Asking for the rest takes about as long as drawing a page,
        // so that only happens after a change.
        let (outer, inner, minimized, full) = ui.input(|i| {
            let v = i.viewport();
            (v.outer_rect, v.inner_rect, v.minimized == Some(true), v.maximized == Some(true) || v.fullscreen == Some(true))
        });
        let now = Some((outer, inner, full));
        if let (Some(w), Some(r)) = (frame.winit_window().filter(|_| self.put.is_some_and(|t| t.elapsed() >= SETTLES) && !minimized && self.seen != now), inner) {
            self.seen = now;
            let screen = w.current_monitor().map(|m| m.position()).and_then(|p| s.monitors.iter().find(|m| m.origin == (p.x as f32, p.y as f32)).cloned());
            // In points before the text size, because that is what the window is opened with.
            let zoom = ui.ctx().zoom_factor();
            s.keep_window(w.outer_position().ok().map(|p| (p.x, p.y)), (r.width() * zoom, r.height() * zoom), full, screen);
        }
        if !s.replaced {
            self.overlay(ui.ctx(), &mut s);
        }
    }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        let mut s = lock(&self.shared);
        s.save_all();
        s.party.end();
        drop(s);
        if self.drawn > 0 {
            way_back::started(); // closed by the person before the time was up
        }
        update::finish();
    }
}

/// Asks OpenGL what draws the app. It is slow to ask, so this is done once.
fn drawn_by(gl: Option<&eframe::glow::Context>) -> Graphics {
    use eframe::glow::{HasContext, RENDERER};
    // SAFETY: the context was just made and is in use on this thread, and every version of OpenGL has this name.
    Graphics::new(&gl.map(|gl| unsafe { gl.get_parameter_string(RENDERER) }).unwrap_or_default())
}

/// What to tell when the app could not start, if drawing is what failed.
fn cannot_draw(e: &eframe::Error) -> Option<String> {
    use eframe::Error::{Glutin, NoGlutinConfigs, OpenGL};
    match e {
        NoGlutinConfigs(_, why) => Some(start_message(&why.to_string())), // without all the settings that were asked for
        Glutin(_) | OpenGL(_) => Some(start_message(&e.to_string())),
        _ => None,
    }
}

/// Runs the app. If it stops because it cannot draw, it says so, because on Windows nobody would see an error otherwise.
fn run(options: eframe::NativeOptions) -> eframe::Result {
    // The app itself is only made once drawing is ready, so whatever goes wrong after that has another cause.
    let draws = Cell::new(false);
    let creator: eframe::AppCreator<'_> = Box::new(|cc| {
        draws.set(true);
        Ok(Box::new(App::new(cc)))
    });
    let ended = catch_unwind(AssertUnwindSafe(|| eframe::run_native("POE2 AutoBuild", options, creator)));
    let wrong = match &ended {
        _ if draws.get() => None,
        Ok(Ok(())) => None,
        Ok(Err(e)) => cannot_draw(e),
        Err(p) => p.downcast_ref::<String>().map(String::as_str).or(p.downcast_ref::<&str>().copied()).and_then(no_way_to_draw),
    };
    if let (true, Ok(Err(e))) = (draws.get(), &ended) {
        state::note_crash("the window", &e.to_string());
    }
    if let Some(text) = wrong {
        state::forget_crash();
        eprintln!("{text}");
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("POE2 AutoBuild cannot start").set_description(text).show();
    }
    ended.unwrap_or_else(|p| resume_unwind(p))
}
/// The same for a panic. The library stops with this one, not with an error, when the system offers no way to draw at all.
fn no_way_to_draw(panic: &str) -> Option<String> {
    panic.contains("matching configuration").then(|| start_message(panic))
}
fn start_message(error: &str) -> String {
    format!("The app could not start drawing. This is usually a missing or old graphics driver. Install the newest one from NVIDIA, AMD or Intel, restart your computer and open the app again.\n\n{}", error.trim())
}

fn main() -> eframe::Result {
    // An update is asked for its version before it is installed, to see that it runs here.
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("{}", update::version());
        return Ok(());
    }
    if damage::is_engine() || with_game::waited() {
        return Ok(());
    }
    if way_back::begin() {
        return Ok(());
    }
    state::note_crashes();
    let size = state::saved_window().unwrap_or((1180.0, 860.0));
    let viewport = ViewportBuilder::default()
        .with_title("POE2 AutoBuild")
        .with_app_id("poe2-autobuild")
        .with_inner_size([size.0, size.1])
        .with_min_inner_size(SMALLEST)
        .with_active(!with_game::opened_for_game())
        // The overlay can only be see-through if the first window asks for it too. This one paints a solid background.
        .with_transparent(true);
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    // Wayland does not let an app place its overlay, see which window is in front or read keys. So this always uses X11,
    // as the game does. Left to itself, it would try Wayland on a Wayland desktop and not start.
    #[cfg(target_os = "linux")]
    {
        use winit::platform::x11::EventLoopBuilderExtX11;
        options.event_loop_builder = Some(Box::new(|b| _ = b.with_x11()));
    }
    let ended = run(options);
    if cfg!(target_os = "linux") && matches!(ended, Err(eframe::Error::WinitEventLoop(_))) {
        eprintln!("POE2 AutoBuild needs X11. On a Wayland desktop, install XWayland (xorg-xwayland on Arch Linux) and sign in again.");
    }
    ended
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_failure_to_draw_blames_the_graphics_driver() {
        let old = eframe::Error::OpenGL("egui_glow requires opengl 2.0+. ".to_owned().into());
        let text = cannot_draw(&old).unwrap();
        assert!(text.contains("graphics driver") && text.ends_with("requires opengl 2.0+."), "{text}");
        assert_eq!(cannot_draw(&eframe::Error::AppCreation("the disk is full".into())), None);
        assert!(no_way_to_draw("failed to find a matching configuration for creating glutin config").is_some());
        assert_eq!(no_way_to_draw("Library libxkbcommon-x11.so could not be loaded."), None);
    }
}
