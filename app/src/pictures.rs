//! The pictures of passives and classes, and our own symbols.
//!
//! All of them are packed in `pictures.bin`, which `tools/pictures` makes. Only those of the chosen build are unpacked, on
//! another thread, into one small texture. Until it is there, the space of a picture stays empty.

use autobuild_core::data::{Gem, GemKind, Node, NodeKind};
use eframe::egui::{self, Color32, ColorImage, Context, CornerRadius, Id, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2, pos2, vec2};
use std::collections::HashMap;
use std::sync::Arc;
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};

use crate::theme::{self, look};

static PACK: &[u8] = include_bytes!("../pictures.bin");
/// How wide the texture is.
const WIDTH: usize = 480;
/// Free points around each picture, so that none shows a neighbour's edge.
const GAP: usize = 1;
/// The ring around a passive.
const RING: Color32 = Color32::from_rgb(0x9a, 0x7c, 0x4c);
/// How wide a class picture is for its height.
pub const CLASS_SHAPE: f32 = 260.0 / 165.0;

/// What to unpack: the nodes of a build and its class or ascendancy.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Wanted {
    pub nodes: Vec<u32>,
    pub class: String,
}

/// Reads the pack from the start. Numbers are little-endian and two bytes long, unless they say where something is.
struct Reader(&'static [u8]);
impl Reader {
    fn take(&mut self, n: usize) -> &'static [u8] {
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        a
    }
    fn number(&mut self) -> usize {
        self.take(2).iter().rev().fold(0, |n, b| n << 8 | *b as usize)
    }
    fn place(&mut self) -> usize {
        self.take(4).iter().rev().fold(0, |n, b| n << 8 | *b as usize)
    }
    fn text(&mut self) -> &'static str {
        let n = self.take(1)[0] as usize;
        std::str::from_utf8(self.take(n)).unwrap_or_default()
    }
}

/// What the pack holds, in the order it is written in.
struct Pack {
    /// The tables that JPEG files of one size begin with.
    heads: Vec<&'static [u8]>,
    /// Which of those tables a picture begins with, where the rest of it is, and how long that is.
    pictures: Vec<(usize, usize, usize)>,
    /// The picture of each node.
    nodes: HashMap<u32, usize>,
    classes: HashMap<&'static str, usize>,
    /// How large a symbol is, and how much of each of its points is filled.
    symbols: Vec<(&'static str, usize, &'static [u8])>,
    body: &'static [u8],
}
impl Pack {
    fn read() -> Pack {
        let mut r = Reader(PACK);
        let heads = (0..r.number())
            .map(|_| {
                let n = r.number();
                r.take(n)
            })
            .collect();
        let pictures = (0..r.number()).map(|_| (r.number(), r.place(), r.number())).collect();
        let nodes = (0..r.number()).map(|_| (r.number() as u32, r.number())).collect();
        let classes = (0..r.number()).map(|_| (r.text(), r.number())).collect();
        let symbols = (0..r.number())
            .map(|_| {
                let (name, size) = (r.text(), r.take(1)[0] as usize);
                (name, size, r.take(size * size))
            })
            .collect();
        Pack { heads, pictures, nodes, classes, symbols, body: r.0 }
    }
    fn unpack(&self, i: usize) -> Option<ColorImage> {
        let (head, at, len) = *self.pictures.get(i)?;
        let file = [*self.heads.get(head)?, self.body.get(at..at + len)?].concat();
        let mut d = JpegDecoder::new_with_options(ZCursor::new(&file[..]), DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB));
        let points = d.decode().ok()?;
        Some(ColorImage::from_rgb(d.dimensions()?.into(), &points))
    }
}

/// Puts pictures into the texture, in rows from the top.
struct Sheet {
    points: Vec<Color32>,
    /// Where the next picture goes, and how high its row is.
    at: (usize, usize),
    row: usize,
}
impl Sheet {
    /// Where it was put, in points.
    fn put(&mut self, size: [usize; 2], point: impl Fn(usize) -> Color32) -> Rect {
        let [w, h] = size;
        if self.at.0 + w > WIDTH {
            (self.at, self.row) = ((0, self.at.1 + self.row + GAP), 0);
        }
        let (x, y) = self.at;
        self.points.resize(self.points.len().max((y + h) * WIDTH), Color32::TRANSPARENT);
        for line in 0..h {
            for i in 0..w {
                self.points[(y + line) * WIDTH + x + i] = point(line * w + i);
            }
        }
        self.at.0 += w + GAP;
        self.row = self.row.max(h);
        Rect::from_min_size(pos2(x as f32, y as f32), vec2(w as f32, h as f32))
    }
}

/// Unpacked pictures, before the graphics card has them.
pub struct Ready {
    image: ColorImage,
    nodes: HashMap<u32, Rect>,
    symbols: HashMap<&'static str, Rect>,
    class: Option<Rect>,
}
pub fn unpack(w: &Wanted) -> Ready {
    let pack = Pack::read();
    let mut sheet = Sheet { points: vec![], at: (0, 0), row: 0 };
    let mut add = |i: usize| pack.unpack(i).map(|p| sheet.put(p.resolution(), |i| p.pixels()[i]));
    let mut done = HashMap::new();
    let nodes: HashMap<_, _> = w.nodes.iter().filter_map(|n| Some((*n, (*done.entry(*pack.nodes.get(n)?).or_insert_with_key(|i| add(*i)))?))).collect();
    let class = pack.classes.get(w.class.as_str()).and_then(|i| add(*i));
    let symbols: HashMap<_, _> = pack.symbols.iter().map(|(name, size, fill)| (*name, sheet.put([*size; 2], |i| Color32::from_white_alpha(fill[i])))).collect();
    let height = sheet.points.len() / WIDTH;
    let part = |r: Rect| Rect::from_min_max(pos2(r.min.x / WIDTH as f32, r.min.y / height as f32), pos2(r.max.x / WIDTH as f32, r.max.y / height as f32));
    Ready {
        image: ColorImage::new([WIDTH, height], sheet.points),
        nodes: nodes.into_iter().map(|(n, r)| (n, part(r))).collect(),
        symbols: symbols.into_iter().map(|(n, r)| (n, part(r))).collect(),
        class: class.map(part),
    }
}

/// The pictures that can be drawn now.
#[derive(Default)]
pub struct Pictures {
    sheet: Option<TextureHandle>,
    nodes: HashMap<u32, Rect>,
    symbols: HashMap<&'static str, Rect>,
    class: Option<Rect>,
}

/// Puts the pictures where both windows find them. The ones before are let go.
pub fn show(ctx: &Context, r: Ready) {
    let sheet = Some(ctx.load_texture("pictures", r.image, TextureOptions::LINEAR));
    let p = Arc::new(Pictures { sheet, nodes: r.nodes, symbols: r.symbols, class: r.class });
    ctx.data_mut(|d| d.insert_temp(Id::NULL, p));
}
pub fn of(ctx: &Context) -> Arc<Pictures> {
    ctx.data(|d| d.get_temp(Id::NULL)).unwrap_or_default()
}

/// What stands for a thing on a page or in a tooltip.
#[derive(Clone, Copy)]
pub enum Pic<'a> {
    None,
    Node(u32, NodeKind),
    Gem(&'a Gem),
    /// One of our symbols, on a plain tile.
    Symbol(&'static str),
    /// The symbol for a kind of item, and whether it is a unique.
    Item(&'static str, bool),
}
impl Pic<'_> {
    pub fn node(n: &Node) -> Self {
        Pic::Node(n.id, n.kind)
    }
}

impl Pictures {
    fn part(&self, p: &Painter, uv: Option<&Rect>, to: Rect, round: f32, tint: Color32) {
        if let (Some(t), Some(uv)) = (&self.sheet, uv) {
            p.add(egui::epaint::RectShape::filled(to, CornerRadius::same(round as u8), tint).with_texture(t.id(), *uv));
        }
    }
    pub fn symbol(&self, p: &Painter, name: &str, centre: Pos2, size: f32, colour: Color32) {
        self.part(p, self.symbols.get(name), Rect::from_center_size(centre, Vec2::splat(size)), 0.0, colour);
    }
    /// Draws it into a square that is `size` wide. A `faint` one is for later.
    pub fn draw(&self, p: &Painter, pic: Pic, centre: Pos2, size: f32, faint: bool) {
        let tile = Rect::from_center_size(centre, Vec2::splat(size));
        let less = if faint { 0.55 } else { 1.0 };
        match pic {
            Pic::None => {}
            Pic::Node(id, kind) => {
                let ring = (size * 0.06).max(1.5);
                let r = size / 2.0 - ring;
                p.circle_filled(centre, r, theme::MAP);
                match self.nodes.get(&id) {
                    Some(uv) => self.part(p, Some(uv), Rect::from_center_size(centre, Vec2::splat(r * 2.0)), r, Color32::WHITE.gamma_multiply(less)),
                    None => self.symbol(p, "tree", centre, size * 0.5, look().dim),
                }
                p.circle_stroke(centre, r, Stroke::new(ring, RING));
                // The named ones have a second, thin ring, as in the game.
                if matches!(kind, NodeKind::Notable | NodeKind::Key) {
                    p.circle_stroke(centre, r - ring * 1.4, Stroke::new(ring * 0.4, theme::GOLD));
                }
            }
            Pic::Gem(g) if g.kind == GemKind::Support => stone(p, centre, size * 0.62, &g.colour, faint),
            Pic::Gem(g) => {
                let c = theme::gem_colour(&g.colour);
                // Skills that stay on, and take up Spirit, are round.
                let round = if g.kind == GemKind::Spirit { size / 2.0 } else { size * 0.2 };
                p.rect(tile.shrink(0.75), CornerRadius::same(round as u8), look().bg.lerp_to_gamma(c, 0.36 * less), Stroke::new(1.5, look().bg.lerp_to_gamma(c, 0.8 * less)), StrokeKind::Middle);
                self.symbol(p, gem_symbol(g), centre, size * 0.62, look().ink.gamma_multiply(less));
            }
            Pic::Symbol(name) => {
                p.rect_filled(tile, CornerRadius::same((size * 0.2) as u8), look().raised);
                self.symbol(p, name, centre, size * 0.6, look().ink.gamma_multiply(0.85 * less));
            }
            Pic::Item(name, unique) => {
                p.rect_filled(tile, CornerRadius::same((size * 0.2) as u8), look().raised);
                self.symbol(p, name, centre, size * 0.8, item_colour(unique).gamma_multiply(less));
            }
        }
    }
    /// The picture of the class, which fades out to the left, where text is, and to the bottom.
    pub fn class(&self, p: &Painter, to: Rect) {
        let (Some(t), Some(uv)) = (&self.sheet, self.class) else { return };
        let mut m = Mesh::with_texture(t.id());
        let light = [[0.10, 0.45, 0.95], [0.10, 0.45, 0.95], [0.0, 0.0, 0.0]];
        for (y, row) in [0.0, 0.5, 1.0].into_iter().zip(light) {
            for (x, l) in [0.0, 0.4, 1.0].into_iter().zip(row) {
                m.vertices.push(egui::epaint::Vertex { pos: to.lerp_inside(vec2(x, y)), uv: uv.lerp_inside(vec2(x, y)), color: Color32::WHITE.gamma_multiply(l) });
            }
        }
        for i in [0, 1, 3, 4] {
            m.add_triangle(i, i + 1, i + 3);
            m.add_triangle(i + 1, i + 4, i + 3);
        }
        p.add(m);
    }
    #[cfg(test)]
    pub fn has(&self, nodes: &[u32]) -> bool {
        nodes.iter().all(|n| self.nodes.contains_key(n))
    }
    pub fn has_class(&self) -> bool {
        self.class.is_some()
    }
    /// The middle of the class picture, for the narrow side panel.
    pub fn face(&self, p: &Painter, to: Rect) {
        let uv = self.class.map(|c| Rect::from_min_max(c.lerp_inside(vec2(0.33, 0.08)), c.lerp_inside(vec2(0.33 + 0.55 / CLASS_SHAPE, 0.63))));
        self.part(p, uv.as_ref(), to, 9.0, Color32::WHITE);
    }
}

/// A support gem: a cut stone, with a different cut for each colour.
pub fn stone(p: &Painter, centre: Pos2, size: f32, colour: &str, faint: bool) {
    const RED: &[(f32, f32)] = &[(-0.21, -0.44), (0.21, -0.44), (0.44, -0.21), (0.44, 0.21), (0.21, 0.44), (-0.21, 0.44), (-0.44, 0.21), (-0.44, -0.21)];
    const GREEN: &[(f32, f32)] = &[(0.0, -0.46), (0.47, 0.42), (-0.47, 0.42)];
    const BLUE: &[(f32, f32)] = &[(0.0, -0.48), (0.46, 0.0), (0.0, 0.48), (-0.46, 0.0)];
    let (cut, middle) = match colour {
        "str" => (RED, 0.0),
        "dex" => (GREEN, 0.12),
        _ => (BLUE, 0.0),
    };
    let c = theme::gem_colour(colour).gamma_multiply(if faint { 0.5 } else { 1.0 });
    let at = |k: f32, down: f32| cut.iter().map(|(x, y)| centre + vec2(x * k, y * k + down * (1.0 - k)) * size).collect::<Vec<_>>();
    p.add(Shape::convex_polygon(at(1.0, middle), c.gamma_multiply(0.35), Stroke::new((size * 0.07).max(1.2), c)));
    p.add(Shape::convex_polygon(at(0.5, middle), c, Stroke::NONE));
}

pub fn item_colour(unique: bool) -> Color32 {
    if unique { theme::GOLD } else { Color32::from_rgb(0xc3, 0xcd, 0xd9) }
}

/// The symbol for a kind of item, from its name in the item data, from a slot, or from words like "Unique helmet".
pub fn item_symbol(kind: &str) -> Option<&'static str> {
    // One that is part of another comes after it.
    const ALL: [(&str, &str); 35] = [
        ("helmet", "item-helmet"),
        ("body armour", "item-body"),
        ("gloves", "item-gloves"),
        ("boots", "item-boots"),
        ("belt", "item-belt"),
        ("amulet", "item-amulet"),
        ("jewel", "item-jewel"),
        ("flask", "item-flask"),
        ("charm", "item-charm"),
        ("dagger", "item-dagger"),
        ("claw", "item-claw"),
        ("sword", "item-sword"),
        ("axe", "item-axe"),
        ("mace", "item-mace"),
        ("flail", "item-flail"),
        ("spear", "item-spear"),
        ("crossbow", "item-crossbow"),
        ("bow", "item-bow"),
        ("staff", "item-staff"),
        ("wand", "item-wand"),
        ("sceptre", "item-sceptre"),
        ("focus", "item-focus"),
        ("shield", "item-buckler"),
        ("buckler", "item-buckler"),
        ("quiver", "item-quiver"),
        ("talisman", "item-talisman"),
        ("trap", "trap"),
        ("fishing rod", "item-staff"),
        ("transcendent", "item-gloves"),
        ("relic", "item-charm"),
        ("tablet", "path"),
        ("waystone", "path"),
        ("rune", "item-charm"),
        ("ring", "item-ring"),
        ("coin", "item-amulet"),
    ];
    let kind = kind.to_lowercase();
    ALL.iter().find(|(word, _)| kind.contains(word)).map(|a| a.1)
}

/// Our symbol for a skill, from what the game says it is and does. Skills of one kind share a symbol.
pub fn gem_symbol(g: &Gem) -> &'static str {
    let first = autobuild_core::tracker::first_sentence(&g.text).to_lowercase();
    let says = |words: &[&str]| words.iter().any(|w| first.contains(w));
    if says(&["curse "]) {
        return "curse";
    }
    if g.family == "Trap" || says(&["throw a trap", "throws a trap"]) {
        return "trap";
    }
    match g.family.as_str() {
        "Minion" | "Command" => return "minion",
        "Warcry" => return "horn",
        "Totem" => return "totem",
        "Mark" => return "mark",
        "Banner" => return "banner",
        "Blocking" => return "shield",
        "Shapeshift" => return "beast",
        "Buff" if g.text.contains("Minions") => return "minion",
        "Buff" => return "aura",
        _ => {}
    }
    if g.family == "Attack" {
        return if says(&["slam", "smash", "the ground"]) {
            "slam"
        } else if says(&["dash", "leap", "jump", "roll", "vault"]) {
            "dash"
        } else if matches!(g.weapon.as_str(), "Bow" | "Crossbow") || says(&["projectile", "arrow", "bolt", "throw", "volley", "fire "]) {
            "fan"
        } else {
            "slash"
        };
    }
    if says(&["fire", "flam", "burn", "ignit", "lava", "magma"]) {
        "flame"
    } else if says(&["cold", " ice", "icy", "chill", "freez", "frost"]) {
        "frost"
    } else if says(&["lightning", "shock", "thunder", "electr"]) {
        "bolt"
    } else {
        "spell"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use autobuild_core::build::Build;
    use autobuild_core::data::GameData;

    #[test]
    fn every_picture_can_be_unpacked() {
        let pack = Pack::read();
        for i in 0..pack.pictures.len() {
            let p = pack.unpack(i).unwrap_or_else(|| panic!("picture {i}"));
            assert!(p.resolution()[0] >= 30 && p.resolution()[0] <= WIDTH, "{:?}", p.resolution());
        }
        assert!(pack.symbols.iter().all(|(_, _, fill)| fill.iter().any(|f| *f > 200)));
    }

    #[test]
    fn the_sample_build_has_all_its_pictures() {
        let b = Build::sample();
        let w = Wanted { nodes: b.route.keys().chain(&b.ascendancy_nodes).copied().collect(), class: b.title().into() };
        let r = unpack(&w);
        assert_eq!(r.nodes.len(), w.nodes.len());
        assert!(r.class.is_some());
        // It is small enough to never matter: under 2 MB.
        assert!(r.image.pixels().len() * 4 < 2_000_000, "{:?}", r.image.resolution());
    }

    #[test]
    fn nodes_classes_and_skills_all_have_something_to_show() {
        let (pack, data) = (Pack::read(), GameData::get());
        let without: Vec<_> = data.nodes.iter().filter(|n| n.kind != NodeKind::Start && !pack.nodes.contains_key(&n.id)).map(|n| &n.name).collect();
        assert!(without.is_empty(), "{without:?}");
        let symbols: Vec<_> = pack.symbols.iter().map(|s| s.0).collect();
        for g in data.gems() {
            assert!(symbols.contains(&gem_symbol(g)), "{}", g.name);
        }
        for b in &autobuild_core::items::ItemData::get().bases {
            assert!(item_symbol(&b.kind).is_some_and(|s| symbols.contains(&s)), "{}", b.kind);
        }
        for (kind, symbol) in [("Two Hand Mace", "item-mace"), ("Crossbow", "item-crossbow"), ("Ring 2", "item-ring"), ("Unique amulet · level 44", "item-amulet"), ("Weapon 1", "none")] {
            assert_eq!(item_symbol(kind).unwrap_or("none"), symbol, "{kind}");
        }
    }

    #[test]
    fn a_skill_gets_the_symbol_of_its_kind() {
        let data = GameData::get();
        for (gem, symbol) in
            [("Whirling Blades", "fan"), ("Blade of Night", "slash"), ("Shroud", "dash"), ("Ravenous Swarm", "minion"), ("Ghost Dance", "aura"), ("Despair", "curse"), ("Null Trap", "trap"), ("Ice Nova", "frost")]
        {
            assert_eq!(gem_symbol(data.gem(gem).unwrap()), symbol, "{gem}");
        }
    }
}
