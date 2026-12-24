//! Packs the pictures that the app shows into `app/pictures.bin`.
//!
//!     cargo run --release --manifest-path tools/pictures/Cargo.toml              use the newest passive tree that Grinding Gear Games published
//!     cargo run --release --manifest-path tools/pictures/Cargo.toml -- <folder>  use a copy of it that is already here
//!
//! The pictures of the passives and the classes come from [`REPO`]. The symbols are our own, in `assets/symbols`.
//! Needs `git`. `app/src/pictures.rs` reads the file, and says how it is laid out.

use image::{RgbImage, RgbaImage, imageops::FilterType};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use resvg::{tiny_skia, usvg};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::{env, fs};

const REPO: &str = "https://github.com/grindinggear/poe2-skilltree-export";
/// How large a passive's picture is at most, and how large a class picture is.
const PASSIVE: u32 = 56;
const CLASS: (u32, u32) = (260, 165);
/// The part of the round class picture that is kept: left, top and width, out of 1500.
const CLASS_PART: (u32, u32, u32) = (100, 250, 1100);
/// A symbol for the side panel is drawn 18 points wide, and one for a skill 27. Twice that keeps both sharp.
const SMALL: u32 = 36;
const LARGE: u32 = 54;
/// The symbols of items are drawn larger, on the Gear page.
const ITEM: u32 = 72;
/// The symbols of the side panel. The rest are for skills and steps.
const PANEL: &[&str] = &["ascendancy", "builds", "campaign", "feedback", "fixes", "gear", "gems", "history", "next", "notes", "characters", "overlay", "own", "party", "pin", "play", "settings", "shopping", "tree", "updates"];
/// Behind the see-through edge of a class picture.
const PANEL_COLOUR: [u8; 3] = [0x15, 0x18, 0x1c];

type Fail = Box<dyn std::error::Error>;

/// A picture as the app keeps it. All JPEG files of one size and quality begin with the same tables, so those are kept once.
struct Pack {
    heads: Vec<Vec<u8>>,
    /// The table it begins with, and where the rest is.
    pictures: Vec<(u16, u32, u16)>,
    body: Vec<u8>,
}
impl Pack {
    fn add(&mut self, p: &RgbImage, quality: u8) -> Result<u16, Fail> {
        let mut file = vec![];
        let mut e = Encoder::new(&mut file, quality);
        e.set_sampling_factor(SamplingFactor::F_2_2);
        e.encode(p, p.width() as u16, p.height() as u16, ColorType::Rgb)?;
        let scan = file.windows(2).position(|w| w == [0xff, 0xda]).ok_or("a JPEG file without a picture")?;
        let head = file[..scan].to_vec();
        let i = self.heads.iter().position(|h| *h == head).unwrap_or_else(|| {
            self.heads.push(head);
            self.heads.len() - 1
        });
        self.pictures.push((i as u16, self.body.len() as u32, u16::try_from(file.len() - scan)?));
        self.body.extend_from_slice(&file[scan..]);
        Ok(self.pictures.len() as u16 - 1)
    }
}

fn json(file: &Path) -> Result<Value, Fail> {
    Ok(serde_json::from_str(&fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?)?)
}
fn picture(file: &Path) -> Result<RgbaImage, Fail> {
    Ok(image::open(file).map_err(|e| format!("{}: {e}", file.display()))?.into_rgba8())
}
/// One picture out of a sheet of them.
fn cut(sheet: &RgbaImage, frame: &Value) -> Result<RgbaImage, Fail> {
    let n = |k: &str| frame["frame"][k].as_u64().map(|n| n as u32).ok_or("a frame without a place");
    Ok(image::imageops::crop_imm(sheet, n("x")?, n("y")?, n("w")?, n("h")?).to_image())
}
fn on(p: &RgbaImage, behind: [u8; 3]) -> RgbImage {
    RgbImage::from_fn(p.width(), p.height(), |x, y| {
        let [r, g, b, a] = p.get_pixel(x, y).0;
        let mix = |c: u8, d: u8| ((c as u32 * a as u32 + d as u32 * (255 - a as u32)) / 255) as u8;
        image::Rgb([mix(r, behind[0]), mix(g, behind[1]), mix(b, behind[2])])
    })
}

/// The passives' pictures, and which of them each node has.
fn passives(from: &Path, data: &Value, pack: &mut Pack) -> Result<Vec<(u16, u16)>, Fail> {
    let (frames, sheet) = (json(&from.join("assets/skills.json"))?, picture(&from.join("assets/skills.webp"))?);
    let frames = frames["frames"].as_object().ok_or("skills.json has no frames")?;
    // The same picture is there in up to three sizes. The largest is enough for all of them.
    let mut largest: BTreeMap<&str, &Value> = BTreeMap::new();
    let width = |f: &Value| f["frame"]["w"].as_u64();
    for (name, f) in frames {
        let Some((_, icon)) = name.split_once("Active:") else { continue };
        let kept = largest.entry(icon).or_insert(f);
        if width(f) > width(kept) {
            *kept = f;
        }
    }
    let (mut done, mut nodes) = (BTreeMap::new(), vec![]);
    for (id, n) in data["nodes"].as_object().ok_or("data.json has no nodes")? {
        let (Ok(id), Some(icon)) = (id.parse::<u16>(), n["icon"].as_str()) else { continue };
        let Some(f) = largest.get(icon) else { continue };
        let i = match done.get(icon) {
            Some(i) => *i,
            None => {
                let p = on(&cut(&sheet, f)?, [0; 3]);
                let size = p.width().min(PASSIVE);
                let i = pack.add(&image::imageops::resize(&p, size, size, FilterType::Lanczos3), 60)?;
                done.insert(icon, i);
                i
            }
        };
        nodes.push((id, i));
    }
    nodes.sort_unstable();
    Ok(nodes)
}

/// A picture of each class and ascendancy, by its name.
fn classes(from: &Path, data: &Value, pack: &mut Pack) -> Result<Vec<(String, u16)>, Fail> {
    let mut out = vec![];
    for c in data["classes"].as_array().ok_or("data.json has no classes")? {
        let class = c["name"].as_str().ok_or("a class without a name")?;
        let file = from.join(format!("assets/background-{}", class.to_lowercase()));
        // Classes that are not in the game yet have no picture.
        if !file.with_extension("json").exists() {
            continue;
        }
        let (frames, sheet) = (json(&file.with_extension("json"))?, picture(&file.with_extension("webp"))?);
        let ascendancies = c["ascendancies"].as_array().map_or(&[][..], Vec::as_slice);
        for (i, name) in std::iter::once(Some(class)).chain(ascendancies.iter().map(|a| a["name"].as_str())).enumerate() {
            let (Some(name), Some(f)) = (name, frames["frames"].get(format!("class{class}:Class{i}"))) else { continue };
            let (x, y, w) = CLASS_PART;
            let whole = on(&cut(&sheet, f)?, PANEL_COLOUR);
            let part = image::imageops::crop_imm(&whole, x, y, w, w * CLASS.1 / CLASS.0).to_image();
            out.push((name.to_owned(), pack.add(&image::imageops::resize(&part, CLASS.0, CLASS.1, FilterType::Lanczos3), 60)?));
        }
    }
    Ok(out)
}

/// How much of each point of a symbol is filled.
fn symbol(file: &Path, size: u32) -> Result<Vec<u8>, Fail> {
    let tree = usvg::Tree::from_str(&fs::read_to_string(file)?, &usvg::Options::default()).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut to = tiny_skia::Pixmap::new(size, size).ok_or("a symbol without a size")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(size as f32 / tree.size().width(), size as f32 / tree.size().height()), &mut to.as_mut());
    // White is all of the colour it is drawn in, and what is darker lets more of the tile through.
    Ok(to.pixels().iter().map(|p| p.red()).collect())
}

/// Downloads the newest version, without its history.
fn download() -> Result<PathBuf, Fail> {
    let to = env::temp_dir().join(format!("poe2-skilltree-export-{}", std::process::id()));
    let ok = Command::new("git").args(["clone", "--quiet", "--depth=1", REPO]).arg(&to).status()?.success();
    if ok { Ok(to) } else { Err("git could not download the passive tree".into()) }
}

fn run() -> Result<(), Fail> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (from, ours) = match env::args().nth(1) {
        Some(f) => (PathBuf::from(f), false),
        None => (download()?, true),
    };
    let data = json(&from.join("data.json"))?;
    let mut pack = Pack { heads: vec![], pictures: vec![], body: vec![] };
    let nodes = passives(&from, &data, &mut pack)?;
    let passives = pack.pictures.len();
    let classes = classes(&from, &data, &mut pack)?;
    if ours {
        fs::remove_dir_all(&from)?;
    }

    let mut out = vec![];
    let number = |out: &mut Vec<u8>, n: usize| u16::try_from(n).map(|n| out.extend(n.to_le_bytes()));
    let text = |out: &mut Vec<u8>, t: &str| {
        out.push(t.len() as u8);
        out.extend(t.as_bytes());
    };
    number(&mut out, pack.heads.len())?;
    for h in &pack.heads {
        number(&mut out, h.len())?;
        out.extend(h);
    }
    number(&mut out, pack.pictures.len())?;
    for (head, at, len) in &pack.pictures {
        out.extend(head.to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend(len.to_le_bytes());
    }
    number(&mut out, nodes.len())?;
    for (id, p) in &nodes {
        out.extend(id.to_le_bytes());
        out.extend(p.to_le_bytes());
    }
    number(&mut out, classes.len())?;
    for (name, p) in &classes {
        text(&mut out, name);
        out.extend(p.to_le_bytes());
    }
    let mut files: Vec<_> = fs::read_dir(root.join("assets/symbols"))?.map(|f| f.map(|f| f.path())).collect::<Result<_, _>>()?;
    files.retain(|f| f.extension().is_some_and(|e| e == "svg"));
    files.sort();
    number(&mut out, files.len())?;
    for f in &files {
        let name = f.file_stem().and_then(|n| n.to_str()).ok_or("a symbol without a name")?;
        let size = if PANEL.contains(&name) {
            SMALL
        } else if name.starts_with("item-") {
            ITEM
        } else {
            LARGE
        };
        text(&mut out, name);
        out.push(size as u8);
        out.extend(symbol(f, size)?);
    }
    out.extend(&pack.body);
    fs::write(root.join("app/pictures.bin"), &out)?;
    println!("{} passives have {passives} pictures, there are {} classes and {} symbols: {} KB", nodes.len(), classes.len(), files.len(), out.len() / 1000);
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
