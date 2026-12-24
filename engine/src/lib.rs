//! Path of Building's own calculations, without its window.
//!
//! It runs in a process of its own, which the app starts by calling itself, and only once it is needed.
//! Requests and answers are lines of JSON.
//!
//! Builds come from strangers, so the Lua code can reach nothing but the files in `pob.zip`, which it can only read.
//! There is no `os`, `io`, `ffi`, `debug` or `package` library here, only stand-ins for the few functions that are used.

use mlua::chunk::ChunkMode;
use mlua::{Function, Lua, LuaOptions, LuaString, StdLib, Table, Value};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{self, BufRead, Cursor, Read, Write};
use std::rc::Rc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};
use zip::ZipArchive;

/// Path of Building's code and data, made by `cargo run -p game-data -- --engine`.
const FILES: &[u8] = include_bytes!("../pob.zip");
/// The game patch that these calculations are for. Change it by hand together with the files.
pub const PATCH: &str = "1.0.1";
/// Four times what the largest of 72 shared builds needed.
const MEMORY: usize = 2 << 30;

/// Numbers by Path of Building's own names for them, such as `Life`.
pub type Totals = BTreeMap<String, f64>;

/// One of Path of Building's settings about the fight, such as whether the enemy is shocked.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Setting {
    On(bool),
    Count(f64),
}
/// What each skill of the rotation does by itself, by its place in it. One that the character does not have is missing.
pub type Uses = BTreeMap<usize, Totals>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Ask {
    /// Loads a build. `worn` are newer items than it holds, by slot, as copied from the game.
    Open { xml: String, worn: BTreeMap<String, String> },
    /// How the build is played: the skills of its rotation by name, whether flasks are in use, whether charms are, and what is true in the fight.
    /// Ask this after comparing the totals with the save, because it changes them.
    Play { skills: Vec<String>, flasks: bool, charms: bool, conditions: BTreeMap<String, Setting> },
    /// Tries an item in a slot. `equip` really puts it on, which is slower but also right for items that change other slots.
    Try { slot: String, item: String, equip: bool },
    /// Tries a passive. One that the build has is taken out, with everything that hangs on it.
    /// Any other is taken with `nodes` before it, or if there are none, with the shortest way to it.
    /// `set` is 1 or 2 for a weapon set. `attributes` is what to pick for the nodes that let you choose one, and `other` for the rest of those.
    Passive { id: u32, set: u8, attributes: BTreeMap<u32, String>, other: String, nodes: Vec<u32> },
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub enum Answer {
    /// The totals of the build as it was saved, without the newer items.
    Opened {
        totals: Totals,
    },
    Tried {
        skill: String,
        before: Totals,
        after: Totals,
        uses: Uses,
    },
    Playing {
        uses: Uses,
    },
    Passive {
        /// Whether the build has it.
        taken: bool,
        /// All the passives that were counted.
        way: Vec<u32>,
        skill: String,
        before: Totals,
        after: Totals,
        uses: Uses,
    },
    Failed(String),
}

pub struct Engine {
    lua: Lua,
}

type Result<T> = std::result::Result<T, String>;
fn said(e: mlua::Error) -> String {
    e.to_string().lines().next().unwrap_or_default().to_owned()
}

impl Engine {
    /// Starts Path of Building. This takes a few seconds.
    pub fn new() -> Result<Engine> {
        let lua = closed().map_err(said)?;
        run(&lua, "HeadlessWrapper.lua").map_err(said)?;
        lua.load(include_str!("bridge.lua")).set_name("=bridge").exec().map_err(said)?;
        Ok(Engine { lua })
    }

    pub fn answer(&self, ask: Ask) -> Answer {
        let done = match ask {
            Ask::Open { xml, worn } => self.call("open", (xml, worn)).map(|totals| Answer::Opened { totals }),
            Ask::Try { slot, item, equip } => self.call("try", (slot, item, equip)).map(|(skill, before, after, uses)| Answer::Tried { skill, before, after, uses }),
            Ask::Passive { id, set, attributes, other, nodes } => {
                self.call("passive", (id, set, attributes, other, nodes)).map(|(taken, way, skill, before, after, uses)| Answer::Passive { taken, way, skill, before, after, uses })
            }
            Ask::Play { skills, flasks, charms, conditions } => {
                let conditions: BTreeMap<String, Value> = conditions
                    .into_iter()
                    .map(|(k, v)| {
                        (
                            k,
                            match v {
                                Setting::On(on) => Value::Boolean(on),
                                Setting::Count(n) => Value::Number(n),
                            },
                        )
                    })
                    .collect();
                self.call("play", (skills, flasks, charms, conditions)).map(|uses| Answer::Playing { uses })
            }
        };
        done.unwrap_or_else(|e| Answer::Failed(said(e)))
    }

    /// Takes off what the last `Try` really put on, and cleans up. Nobody has to wait for this.
    pub fn tidy(&self) -> Result<()> {
        self.call("tidy", ()).map_err(said)
    }

    /// The open build as Path of Building saves it. The app does not ask this, only the tests that see whether it understood a build.
    pub fn saved(&self) -> Result<String> {
        self.call("saved", ()).map_err(said)
    }

    fn call<R: mlua::FromLuaMulti>(&self, name: &str, with: impl mlua::IntoLuaMulti) -> mlua::Result<R> {
        self.lua.globals().get::<Table>("bridge")?.get::<Function>(name)?.call(with)
    }
}

/// How long one question may take. The app gives up sooner and ends the engine, so this only matters once the app is gone.
pub const LIMIT: Duration = Duration::from_secs(90);

/// Ends this process when a question takes longer than `limit`. Send it something when one starts and when it is done.
fn clock(limit: Duration) -> Sender<()> {
    let (tx, rx) = channel();
    thread::spawn(move || {
        while rx.recv().is_ok() {
            if rx.recv_timeout(limit) == Err(RecvTimeoutError::Timeout) {
                std::process::exit(1);
            }
        }
    });
    tx
}

/// Answers questions until the app closes the connection, or until one of them takes longer than `limit`.
pub fn serve(limit: Duration) {
    let clock = clock(limit);
    let mut out = io::stdout().lock();
    let mut engine = None;
    for line in io::stdin().lock().lines().map_while(io::Result::ok) {
        let _ = clock.send(());
        let answer = match serde_json::from_str(&line) {
            Ok(ask) => match engine.get_or_insert_with(Engine::new) {
                Ok(e) => e.answer(ask),
                Err(e) => Answer::Failed(e.clone()),
            },
            Err(e) => Answer::Failed(e.to_string()),
        };
        let Ok(text) = serde_json::to_string(&answer) else { return };
        if writeln!(out, "{text}").and_then(|_| out.flush()).is_err() {
            return;
        }
        // The answer is out, so nobody waits for this.
        if let Some(Ok(e)) = &engine
            && e.tidy().is_err()
        {
            return;
        }
        let _ = clock.send(());
    }
}

type Files = Rc<RefCell<ZipArchive<Cursor<&'static [u8]>>>>;
/// Reads a file of Path of Building. Names are looked up as they are, so a name cannot lead anywhere else.
fn read(files: &Files, name: &str) -> Option<Vec<u8>> {
    let name = match name.strip_prefix("../") {
        Some(n) => n.to_owned(),
        None => format!("src/{}", name.trim_start_matches("./").trim_start_matches('/')),
    };
    let mut files = files.borrow_mut();
    let mut file = files.by_name(&name).ok()?;
    let mut text = vec![];
    file.read_to_end(&mut text).ok()?;
    Some(text)
}

/// Loads text only. Lua's own functions also take compiled code, which can break out of Lua.
fn compile(lua: &Lua, text: &[u8], name: &str) -> mlua::Result<Function> {
    // The first line of a program may start with #.
    let start = if text.starts_with(b"#") { text.iter().position(|b| *b == b'\n').unwrap_or(text.len()) } else { 0 };
    lua.load(&text[start..]).set_mode(ChunkMode::Text).set_name(format!("@{name}")).into_function()
}
fn run(lua: &Lua, name: &str) -> mlua::Result<()> {
    lua.globals().get::<Function>("dofile")?.call(name)
}

/// Lua with nothing in it that reaches outside.
fn closed() -> mlua::Result<Lua> {
    let lua = Lua::new_with(StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::BIT | StdLib::JIT, LuaOptions::default())?;
    lua.set_memory_limit(MEMORY)?;
    let files: Files = Rc::new(RefCell::new(ZipArchive::new(Cursor::new(FILES)).map_err(mlua::Error::external)?));
    let g = lua.globals();
    for name in ["load", "loadstring", "loadfile", "dofile", "require", "module", "package", "io", "os", "debug", "ffi", "newproxy"] {
        g.set(name, Value::Nil)?;
    }
    g.get::<Table>("string")?.set("dump", Value::Nil)?;
    // The answers go out this way, so nothing else may be written there.
    g.set("print", lua.create_function(|_, _: mlua::MultiValue| Ok(()))?)?;

    // Like Lua's own, these two give back nil and a message instead of failing.
    let loaded = |lua: &Lua, f: mlua::Result<Function>| match f {
        Ok(f) => Ok((Value::Function(f), Value::Nil)),
        Err(e) => Ok((Value::Nil, Value::String(lua.create_string(e.to_string())?))),
    };
    g.set("loadstring", lua.create_function(move |lua, (text, name): (LuaString, Option<String>)| loaded(lua, compile(lua, &text.as_bytes(), &name.unwrap_or_default())))?)?;
    let f = files.clone();
    let load = move |lua: &Lua, name: &str| match read(&f, name) {
        Some(text) => compile(lua, &text, name),
        None => Err(mlua::Error::runtime(format!("there is no {name}"))),
    };
    let l = load.clone();
    g.set("loadfile", lua.create_function(move |lua, name: String| loaded(lua, l(lua, &name)))?)?;
    g.set("dofile", lua.create_function(move |lua, name: String| load(lua, &name)?.call::<mlua::MultiValue>(()))?)?;
    g.set("readfile", lua.create_function(move |lua, name: String| read(&files, &name).map(|t| lua.create_string(t)).transpose())?)?;
    g.set("now", lua.create_function(|_, ()| Ok(UNIX_EPOCH.elapsed().unwrap_or_default().as_secs_f64()))?)?;
    lua.load(include_str!("stand-ins.lua")).set_name("=stand-ins").exec()?;
    for name in ["readfile", "now"] {
        g.set(name, Value::Nil)?;
    }
    Ok(lua)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of everything that can be reached from the start, so that a new one is noticed.
    #[test]
    fn nothing_that_reaches_outside_is_left() {
        let lua = closed().unwrap();
        let gone = |code: &str| assert!(lua.load(code).eval::<Value>().unwrap().is_nil(), "{code} is still there");
        for code in [
            "debug",
            "package",
            "ffi",
            "load",
            "module",
            "newproxy",
            "string.dump",
            "readfile",
            "io.popen",
            "io.output",
            "io.input",
            "io.tmpfile",
            "os.execute",
            "os.exit",
            "os.setlocale",
            "os.tmpname",
            "os.difftime",
            "jit.util",
            "jit.attach",
            "jit.on",
            "jit.flush",
        ] {
            gone(code);
        }
        for code in ["os.getenv('PATH')", "os.remove('Launch.lua')", "os.rename('Launch.lua', 'x')", "io.open('Launch.lua', 'w')", "io.open('Launch.lua', 'a+')", "io.open('Launch.lua', 'r+')"] {
            gone(code);
        }
    }

    #[test]
    fn only_its_own_files_can_be_read() {
        let lua = closed().unwrap();
        let here = std::env::current_dir().unwrap().join("Cargo.toml").display().to_string().replace('\\', "/");
        for name in [&here, "/etc/passwd", "../../../../etc/passwd", "../Cargo.toml", "Cargo.toml", "C:/Windows/win.ini", "C:\\Windows\\win.ini", "../src/../../Cargo.toml", "", ".", "\0"] {
            for f in ["io.open", "loadfile"] {
                let got: Value = lua.globals().get::<Table>("io").and_then(|io| if f == "io.open" { io.get::<Function>("open") } else { lua.globals().get("loadfile") }).unwrap().call(name).unwrap();
                assert!(got.is_nil(), "{f} opened {name}");
            }
        }
        assert!(lua.load("return io.open('Launch.lua'):read('*a')").eval::<String>().unwrap().contains("Path of Building"));
    }

    #[test]
    fn compiled_code_is_refused() {
        let lua = closed().unwrap();
        let bytes = compile(&lua, b"return 1", "x").unwrap().dump(true);
        assert!(bytes.starts_with(b"\x1bLJ"));
        // Hiding it behind a first line does not help either.
        for b in [bytes.clone(), [b"#\n".as_slice(), &bytes].concat()] {
            assert!(compile(&lua, &b, "x").is_err());
        }
    }

    #[test]
    fn text_from_outside_is_never_run() {
        let lua = closed().unwrap();
        for code in ["loadstring('return 1')", "loadstring('')", "loadstring(io.open('Launch.lua'):read('*a'))", "loadstring('return ' .. io.open('TreeData/1_0/tree.lua'):read('*a'))"] {
            assert!(lua.load(code).eval::<Value>().unwrap().is_nil(), "{code}");
        }
        assert!(lua.load("loadstring(io.open('TreeData/1_0/tree.lua'):read('*a'))").eval::<Value>().unwrap().is_function());
    }

    /// 1.0.1 added this passive to the tree of 1.0.
    #[test]
    fn says_which_patch_it_is_for() {
        let lua = closed().unwrap();
        let has: bool = lua.load("return io.open('TreeData/1_0/tree.lua'):read('*a'):find('Infinite Incantation', 1, true) ~= nil").eval().unwrap();
        assert_eq!(has, PATCH != "1.0", "correct PATCH");
    }

    #[test]
    fn memory_has_an_end() {
        let lua = closed().unwrap();
        lua.set_memory_limit(64 << 20).unwrap();
        let e = lua.load("local t = {} for i = 1, 1e9 do t[i] = ('x'):rep(1e6) .. i end").exec().unwrap_err();
        assert!(e.to_string().contains("memory"), "{e}");
    }
}
