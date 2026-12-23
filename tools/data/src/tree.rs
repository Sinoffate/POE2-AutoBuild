//! `tree.json`: the passive tree, the ascendancies and the classes.

use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::f64::consts::PI;

#[derive(Deserialize)]
struct Tree {
    nodes: BTreeMap<u32, Node>,
    /// Group 1 is the first one.
    groups: Vec<Option<Group>>,
    constants: Constants,
    classes: Vec<Class>,
}

#[derive(Deserialize)]
struct Group {
    x: f64,
    y: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Constants {
    orbit_radii: Vec<f64>,
    orbit_angles_by_orbit: Vec<Vec<f64>>,
}

#[derive(Deserialize)]
struct Class {
    name: String,
    ascendancies: Vec<Ascendancy>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ascendancy {
    name: String,
    internal_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    #[serde(default)]
    name: String,
    #[serde(default)]
    stats: Vec<String>,
    /// Set when taking the node means choosing one of several effects.
    #[serde(default)]
    options: Choices,
    #[serde(default)]
    string_id: String,
    ascendancy_name: Option<String>,
    group: usize,
    orbit: usize,
    orbit_index: usize,
    #[serde(default)]
    connections: Vec<Connection>,
    #[serde(default)]
    classes_start: Vec<String>,
    #[serde(default)]
    is_only_image: bool,
    #[serde(default)]
    is_jewel_socket: bool,
    #[serde(default)]
    is_keystone: bool,
    #[serde(default)]
    is_notable: bool,
    #[serde(default)]
    is_ascendancy_start: bool,
    #[serde(default)]
    is_free_allocate: bool,
    /// One of the nodes behind a choice. Only the choice itself costs a point.
    #[serde(default)]
    is_multiple_choice_option: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Choices {
    List(Vec<Choice>),
    /// Strength, dexterity or intelligence, which the stats say already.
    Attribute(IgnoredAny),
}
impl Default for Choices {
    fn default() -> Self {
        Choices::List(vec![])
    }
}

#[derive(Deserialize)]
struct Choice {
    name: String,
    stats: Vec<String>,
}

#[derive(Deserialize)]
struct Connection {
    id: u32,
}

impl Node {
    fn effects(&self) -> Vec<String> {
        if self.is_jewel_socket {
            return vec!["Holds one jewel".into()];
        }
        if let Choices::List(options) = &self.options
            && self.stats.is_empty()
            && !options.is_empty()
        {
            let option = |o: &Choice| if o.stats.is_empty() { o.name.clone() } else { format!("{}: {}", o.name, o.stats.join(" ")) };
            return ["Choose one:".into()].into_iter().chain(options.iter().map(option)).collect();
        }
        let clearer = |s: &String| if s == "+5 to any Attribute" { "Choose +5 Strength, Dexterity or Intelligence".into() } else { s.clone() };
        self.stats.iter().map(clearer).collect()
    }
}

impl Tree {
    fn place(&self, id: u32, n: &Node) -> Result<(i64, i64), String> {
        let c = &self.constants;
        let group = n.group.checked_sub(1).and_then(|g| self.groups.get(g)?.as_ref());
        let angle = c.orbit_angles_by_orbit.get(n.orbit).and_then(|o| o.get(n.orbit_index));
        let (Some(g), Some(angle), Some(radius)) = (group, angle, c.orbit_radii.get(n.orbit)) else {
            return Err(format!("node {id} has no place on the tree"));
        };
        Ok(((g.x + angle.sin() * radius).round_ties_even() as i64, (g.y - angle.cos() * radius).round_ties_even() as i64))
    }

    /// Two nodes on one circle are joined by an arc, the short way round. All others by a straight line.
    fn edge(&self, (a, m): (u32, &Node), (b, n): (u32, &Node)) -> Value {
        if m.group != n.group || m.orbit != n.orbit {
            return json!([a, b]);
        }
        let angles = &self.constants.orbit_angles_by_orbit[m.orbit];
        let turn = angles[n.orbit_index] - angles[m.orbit_index];
        // As Path of Building does it: past half way, or at it, the line goes back round the other way.
        let clockwise = if turn.abs() >= PI { turn < 0.0 } else { turn > 0.0 };
        json!([a, b, self.constants.orbit_radii[m.orbit].round() as i64, u8::from(clockwise)])
    }
}

pub fn rows(text: &str) -> Result<Vec<Value>, String> {
    let tree: Tree = serde_json::from_str(text).map_err(|e| format!("tree.json: {e}"))?;
    // Pictures, and nodes that nothing leads to: the game keeps those for items and old seasons.
    let linked: HashSet<u32> = tree.nodes.iter().flat_map(|(a, n)| n.connections.iter().flat_map(|c| [*a, c.id])).collect();
    let in_use = tree.nodes.iter().filter(|(id, n)| !n.is_only_image && linked.contains(id));
    let (main, ascendancy): (BTreeMap<u32, &Node>, BTreeMap<u32, &Node>) = in_use.map(|(id, n)| (*id, n)).partition(|(_, n)| n.ascendancy_name.is_none());

    let mut rows = vec![];
    for (&id, n) in &main {
        let (x, y) = tree.place(id, n)?;
        let kind = match n {
            _ if !n.classes_start.is_empty() => "cstart",
            _ if n.is_jewel_socket => "jewel",
            _ if n.is_keystone => "key",
            _ if n.is_notable => "notable",
            _ => "small",
        };
        rows.push(json!({"kind": "n", "id": id, "x": x, "y": y, "t": kind, "n": n.name.trim(), "s": n.effects(), "k": n.string_id}));
    }

    for (&a, m) in &main {
        // In order of id, so that a new export of the same tree gives the same file.
        let mut to: Vec<u32> = m.connections.iter().map(|c| c.id).filter(|b| *b != a).collect();
        to.sort_unstable();
        let to = to.into_iter().filter_map(|b| Some((b, *main.get(&b)?)));
        rows.extend(to.map(|(b, n)| json!({"kind": "e", "e": tree.edge((a, m), (b, n))})));
    }

    for (id, n) in ascendancy {
        let to: Vec<u32> = n.connections.iter().map(|c| c.id).collect();
        let mut row = json!({"kind": "a", "id": id, "k": n.string_id, "n": n.name.trim(), "s": n.effects(), "a": n.ascendancy_name, "b": u8::from(n.is_notable), "z": u8::from(n.is_ascendancy_start), "c": to});
        if n.is_free_allocate || n.is_multiple_choice_option {
            row["f"] = 1.into();
        }
        rows.push(row);
    }

    for c in &tree.classes {
        let start = main.iter().find(|(_, n)| n.classes_start.contains(&c.name)).ok_or_else(|| format!("{} has no start on the tree", c.name))?.0;
        let (names, ids): (Vec<_>, Vec<_>) = c.ascendancies.iter().map(|a| (&a.name, &a.internal_id)).unzip();
        rows.push(json!({"kind": "c", "n": c.name, "s": start, "a": names, "i": ids}));
    }
    Ok(rows)
}
